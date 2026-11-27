// 战斗引擎世界：实体状态、rAF 主循环、update 管线编排、伤害统一结算（damageVirus）、掉落与 finish。
// 协作模块（均为纯结构拆分，语义不变）：worldTypes 类型/纯函数；grid 空间网格；fx 特效池；
// render Canvas 绘制；weapons 副武器行为；bossBehavior Boss 遭遇战；virusBehavior 病毒类型分支；
// spawning 波次与病毒生成；combatFlow 投射物/命中管线；aiMove 自动作战走位装配。
import {
  AURA_SMALL_RANGE_BY_RANK, BOMB_DROP_CHANCE, DEVOURER_TICK,
  ITEM_DEFS, ITEM_DROP_RATE,
  MAX_ENTITIES,
  SLOW_DURATION, SLOW_FACTOR, SPORE_CLOUD_TTL_RANK, SPORE_CLOUD_RANK_R_MUL, SPORE_CLOUD_R,
  VIRUS_DEFS,
  VIRUS_MIN_RADIUS,
  coinValueOf, battleRow, hitCoinValue, HIT_COIN_THROTTLE_MS, levelBonus, playerStats, virusRadius, virusRadiusForTier, wingTracksOf,
  DAMAGE_CAP_RATIO, BOSS_DPS_CAP_RATIO, CONTINUOUS_TICK, SPAWN_PER_FRAME, spawnAliveCapFor,
  FROST_AURA_RANGE, FROST_FREEZE_MS, HEAL_RECEIVE_BUCKET, HEAL_RECEIVE_REGEN, REFLECT_ABSORB_RATE, SPLIT_CHILD_UNFOLD_MS,
} from './config'
import { genLevel, squadHpMul } from './levels'
import { SpawnDirector } from './spawnScript'
import { nukeLimitedRoster } from './save'
import { ItemKind, LevelConfig, MotionPath, SaveData, VirusRank, VirusType } from './types'
import { Params, resolveWingman, threatScore, wingmanDef, WingmanDef, WINGMAN_IDS } from './wingmen'
import { AutoPilotBrain } from './autopilot'
import { createCombatMetrics, DamageSource, sourceMetrics } from './combat'
import { SeededRandom, randomSeed } from './random'
import { BOSS_ENCOUNTERS } from './bosses'
import { audio } from './audio'
import { abilityProfile, abilitySpeed, advanceAbility, beginAbility, initialAbilityState, shouldReleaseAbility, VirusAbilityState } from './virusAbilities'
import { applyMechanic } from './mechanics'
import { VirusGrid } from './grid'
import { FxPool } from './fx'
import { renderWorld } from './render'
import * as weapons from './weapons'
import { wingDamageSource } from './weapons'
import * as bossBehavior from './bossBehavior'
import * as virusBehavior from './virusBehavior'
import { stepMotionPath } from './motionPath'
import * as spawning from './spawning'
import * as combatFlow from './combatFlow'
import { autopilotMove } from './aiMove'
import { personaFor } from './aiPersonality'
import {
  BuffInfo, Bullet,
  ChainMark, childRank, Cloud, CoinDrop, COOP_REVIVE_RANGE, COOP_REVIVE_WINDOW, createWingState, DeferredSpawn,
  EnemyOrb, EXPLODE_PRIME, explodeRange, ItemDrop, KNOCK_TRANSFER_MIN,
  PLAYER_R, Ship, SpawnTask, Virus, WingState, WorldCallbacks,
} from './worldTypes'
// 兼容旧引用：这些类型原先由 world.ts 导出
export type { BuffInfo, EndResult, Ship, WorldCallbacks } from './worldTypes'
export { COOP_REVIVE_RANGE, COOP_REVIVE_WINDOW } from './worldTypes'

export class GameWorld {
  private canvas: WechatMiniprogram.Canvas
  // Canvas 2D 上下文（getContext('2d') 在 typings 中返回 any）
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private ctx: any
  W: number
  H: number
  readonly level: number
  save: SaveData
  private cb: WorldCallbacks
  readonly seed: number
  readonly metrics = createCombatMetrics()
  private gameRng: SeededRandom
  private fxRng: SeededRandom

  private lastTs = 0
  now = 0
  private running = false
  ended = false
  private disposed = false

  // 机体编队：单人模式只有 0 号玩家机；双人协作追加 1 号 TAS AI 搭档机。
  // px/py 等保留为 0 号机的访问兼容层（旧代码与模拟器直接读写）。
  readonly ships: Ship[] = []
  // 0 号机访问兼容层（模拟器/测试与旧代码直接读写；双人时触控只作用于 0 号机）
  get px(): number { return this.ships[0].x }
  set px(v: number) { this.ships[0].x = v }
  get py(): number { return this.ships[0].y }
  set py(v: number) { this.ships[0].y = v }
  get tx(): number { return this.ships[0].tx }
  set tx(v: number) { this.ships[0].tx = v }
  get ty(): number { return this.ships[0].ty }
  set ty(v: number) { this.ships[0].ty = v }
  get lives(): number { return this.ships[0].lives }
  set lives(v: number) { this.ships[0].lives = v }
  get maxLives(): number { return this.ships[0].maxLives }
  set maxLives(v: number) { this.ships[0].maxLives = v }
  get invincibleUntil(): number { return this.ships[0].invincibleUntil }
  set invincibleUntil(v: number) { this.ships[0].invincibleUntil = v }
  get slowUntil(): number { return this.ships[0].slowUntil }
  set slowUntil(v: number) { this.ships[0].slowUntil = v }
  get fireTimer(): number { return this.ships[0].fireTimer }
  set fireTimer(v: number) { this.ships[0].fireTimer = v }

  bullets: Bullet[] = []
  orbs: EnemyOrb[] = []
  viruses: Virus[] = []
  private readonly virusGrid = new VirusGrid()
  virusSeq = 1   // 实例级 id 序列：同进程多个 world（测试/模拟）互不干扰
  private readonly headless: boolean
  readonly abilityStates = new Map<number, VirusAbilityState>()
  coinDrops: CoinDrop[] = []
  itemDrops: ItemDrop[] = []
  bossLineages: Set<number> = new Set()  // Boss 分裂树的血统 id，享全量同屏上限
  clouds: Cloud[] = []
  // 特效池（飘字/粒子/激光束/冲击环/链式闪电/星空）：构造函数中随 fxRng 就绪后创建
  readonly fx: FxPool

waveIndex = -1
  private waveCleared = false
  spawnQueue: SpawnTask[] = []
  deferredSpawns: DeferredSpawn[] = []
  private waveDelayUntil = 0
  bannerText = ''
  bannerUntil = 0

  // ---------- 脚本化相位图（2026-09-26）----------
  /** 非空表示本关走相位图驱动；为 null 时沿用旧波次推进 */
  director: SpawnDirector | null = null
  /**
   * 每帧缓存的「非 Boss 存活数」。旧实现在 pop 循环里对每个 spawn 任务调用一次
   * aliveSwarmCount（O(V)），出怪越密越亏；改为每帧算一次，pop 循环、deferred 循环
   * 与 Director 快照共用。-1 = 本帧尚未计算。
   */
  swarmAliveCache = -1
  /** 本帧在 pop/deferred 两个循环里已经实际落地的非 Boss 数（见 aliveSwarm）。 */
  private spawnedSwarmThisFrame = 0

  /**
   * 本帧「非 Boss 存活数」= 帧首快照 + 本帧已落地数。
   * 旧实现在循环条件里逐任务调用 aliveSwarmCount（O(V)×任务数），这里用一次快照 + 增量，
   * 结果与逐次重算完全等价（两个出怪循环之间没有任何会改变存活集合的逻辑），
   * 所以 1-99 的闸门行为逐帧不变。
   */
  aliveSwarm(): number {
    const base = this.swarmAliveCache < 0 ? spawning.aliveSwarmCount(this) : this.swarmAliveCache
    return base + this.spawnedSwarmThisFrame
  }

  // 多人血倍率（与 genLevel 同口径：ships.length → SQUAD_HP_MUL）。
  // 金币预算按此折算回单人基准，保证多人通关金币与单机一致（血量膨胀只影响战斗难度）。
  get squadHpMul(): number {
    return squadHpMul(this.ships.length)
  }

  runCoins = 0
  // 命中金币节流（落地 4）：下一笔命中币可入账的时刻（ms）。全屏共享一个节流器，
  // 与击杀通道无关：真实命中即入账 runCoins/coinsEarned，0.09s 窗口内不重复发。
  private hitCoinAt = 0
  private buffs: Partial<Record<ItemKind, number>> = {}
  private bombDropped = false   // 清屏炸弹每局最多掉落一次
  private loopAlive = false
  private loopGen = 0           // rAF 链代际：canvas 重建后作废旧链，防止双链或断链

  // 副武器运行时状态已并入 Ship.wing（双人协作每机一份）；
  // 核弹白闪是全屏特效，保持世界级；链式闪电轨迹在 fx 池。
  nukeFlashUntil = 0                     // 核弹：全屏白光闪截止

  // 顶部安全区（状态栏/刘海）与病毒活动区上边界
  topInset: number
  topPad: number

  constructor(
    canvas: WechatMiniprogram.Canvas,
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    ctx: any,
    width: number,
    height: number,
    level: number,
    save: SaveData,
    cb: WorldCallbacks,
    topInset = 44,
    seed = randomSeed(),
    options: { headless?: boolean } = {},
  ) {
    this.canvas = canvas
    this.ctx = ctx
    this.W = width
    this.H = height
    this.level = level
    this.save = save
    this.cb = cb
    this.seed = seed >>> 0
    this.headless = options.headless === true
    audio.setMuted(save.muted)
    this.gameRng = new SeededRandom(this.seed)
    this.fxRng = new SeededRandom(this.seed ^ 0x9e3779b9)
    this.levelSalt = this.seed
    this.topInset = topInset
    this.topPad = topInset + 64

    // 0 号玩家机；多人协作（2~10 人，v11）追加 N-1 台 TAS AI 搭档机。
    // 每台机的副武器直接取自存档 squadRoster（v11 起允许重复选举，长度 = squadSize，
    // normalizeCoop 已保证全员合法）；存档无效时按已解锁池回退，保证 world 侧永远拿到合法编队。
    // 2026-09-11 个体身份：persona 在造机时按「存档配置 → 机位确定性自动分配」落定
    // （personaFor 纯函数，同一存档 + 同一种子可复现），后续决策层每帧只读不改。
    const makeShip = (index: number, wingId: string, x: number): Ship => ({
      index,
      x, y: height - 100, tx: x, ty: height - 100,
      lives: 1, maxLives: 1,
      invincibleUntil: 0, slowUntil: 0, slowPct: 1, frozenUntil: 0, fireTimer: 0,
      wingId,
      downed: false, dead: false, rescueUntil: 0,
      brain: new AutoPilotBrain(), lastAiState: null,
      persona: personaFor(save, index, this.seed),
      wing: createWingState(),
    })
    this.ships.push(makeShip(0, save.wingSelected, width / 2))
    if (save.coop) {
      const roster = Array.isArray(save.squadRoster) && save.squadRoster.length >= 2
        ? save.squadRoster
        : [save.wingSelected, save.wingPartner || save.wingSelected]
      const n = Math.max(2, Math.min(10, Math.round(roster.length)))
      const pool = WINGMAN_IDS.filter(id => save.wingUnlocked[id])
      const pick = (id: string, i: number): string => {
        if (pool.indexOf(id) >= 0) return id
        const fallback = pool.length ? pool : WINGMAN_IDS
        return fallback[i % fallback.length]
      }
      const wingIds = nukeLimitedRoster(roster.slice(0, n).map((id, i) => (i === 0 ? save.wingSelected : pick(id, i))), pool)
      wingIds.slice(1).forEach((wingId, i) => {
        // 横向均布出生位，避免重叠
        const x = (width / (wingIds.length + 1)) * (i + 1)
        this.ships.push(makeShip(i + 1, wingId, x))
      })
    }

    // 特效池（星空初始化与原构造函数一致：40 颗星，同一 fxRng 取样序列）
    this.fx = new FxPool(this.headless, () => this.fxRandom(), width, height)
  }

  start(): void {
    const stats = this.playerStatsSnapshot()
    for (const ship of this.ships) {
      ship.lives = stats.lives
      ship.maxLives = stats.lives
    }
    this.running = true
    this.lastTs = Date.now()
    // 虚拟时钟起点：now=0 只随 update 推进（loop 内 += dt），暂停/后台不流逝——
    // 全库 *Until 时戳、spawnQueue.at、Director 时钟都建立在 now 之上，自动一致。
    this.now = 0
    this.loopGen += 1
    this.loopAlive = true
    // 脚本化相位图：本关脚本存在则由 Director 驱动出怪，否则沿用旧波次推进
    const cfg = this.levelConfig()
    this.director = cfg.script ? new SpawnDirector(cfg.script) : null
    this.loop(this.loopGen)
  }

  pause(): void {
    // 仅置标志位，循环空转，不取消 rAF（规避 Skyline 下停帧/取消帧导致的卡死）
    this.running = false
  }

  resume(): void {
    if (this.ended || this.disposed) return
    this.running = true
    this.lastTs = Date.now()
    if (!this.loopAlive) {
      this.loopGen += 1
      this.loopAlive = true
      this.loop(this.loopGen)
    }
  }

  destroy(): void {
    this.disposed = true
    this.running = false
  }

  // 画布被弹窗卸载后重建（wx:if），恢复时用新节点继续渲染，世界状态保持不变；
  // 旧节点的 rAF 链可能已随卸载中断，标记断开由 resume 在新节点上重启
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  rebind(canvas: WechatMiniprogram.Canvas, ctx: any): void {
    this.canvas = canvas
    this.ctx = ctx
    this.loopAlive = false
  }

  // 全屏可飞：不限制活动区域
  setTouch(x: number, y: number): void {
    this.tx = Math.max(PLAYER_R, Math.min(this.W - PLAYER_R, x))
    this.ty = Math.max(PLAYER_R, Math.min(this.H - PLAYER_R, y))
  }

  // 触摸按下：优先判定画布上的暂停按钮，命中返回 true
  // （2026-09-24 按钮 cy 从 topInset+26 下移到 +46：躲开微信胶囊按钮压盖，判定矩形同步）
  tapAt(x: number, y: number): boolean {
    const cy = this.topInset + 46
    if (x >= this.W - 52 && x <= this.W - 4 && y >= cy - 22 && y <= cy + 22) {
      this.cb.onPauseRequest()
      return true
    }
    this.setTouch(x, y)
    return false
  }

  // ---------- 主循环 ----------
  // rAF 链一旦启动就不再中断（除非 destroy）：暂停/结算只是停止 update，
  // 保证任何状态下都不会触发 Skyline canvas 的停帧问题
  private loop(gen: number): void {
    // 代际不符：本链已作废（canvas 重建后由新链接管），直接退出
    if (this.disposed || gen !== this.loopGen) {
      if (gen === this.loopGen) this.loopAlive = false
      return
    }
    const t = Date.now()
    let dt = (t - this.lastTs) / 1000
    this.lastTs = t
    if (dt > 0.05) dt = 0.05
    if (dt < 0) dt = 0
    // 虚拟时钟（2026-09-28 修复 P1）：now 只随 update 推进——旧实现 now = Date.now()
    // 墙钟在暂停/后台期间照样流逝，恢复瞬间救援窗口被偷走（rescueUntil 一次性过期
    // 直接判亡）、Director 时钟快进（整关相位/出怪队列一次性倾泻）、全部 buff/预警/
    // 入场保护时戳同时过期。running=false（暂停/结算）时不推进。
    if (this.running) this.now += dt * 1000
    if (this.running) {
      // 兜住帧内异常：任何一帧出错都打印日志并停逻辑，避免无声卡死
      try {
        this.update(dt)
        this.render()
      } catch (e) {
        console.error('[star-sweep] 游戏循环异常', e)
        this.running = false
        if (typeof wx !== 'undefined' && typeof wx.showToast === 'function') {
          wx.showToast({ title: '游戏循环异常，请查看Console', icon: 'none' })
        }
      }
    }
    try {
      if (typeof this.canvas.requestAnimationFrame === 'function') {
        this.canvas.requestAnimationFrame(() => this.loop(gen))
      } else if (typeof requestAnimationFrame === 'function') {
        requestAnimationFrame(() => this.loop(gen))
      } else {
        this.loopAlive = false
      }
    } catch (e) {
      console.error('[star-sweep] rAF 调度失败', e)
      this.loopAlive = false
    }
  }

  // ---------- 逻辑更新 ----------
  private update(dt: number): void {
    // 结算后不再推进游戏逻辑
    if (this.ended) return

    // 波次推进不再等到场上完全清空才开下一段：只要上一段的出怪队列已经排完，
    // 就在一个带种子的短间隔后叠入下一段。这样仍保留四段节奏标记，但玩家感受到的是
    // 连续压力，而不是“清屏 -> 固定停顿 -> 下一波”的公式循环。
    // 每帧只扫一次全表算「非 Boss 存活数」，供出怪闸门、deferred 循环与 Director 共用。
    // 旧实现在 pop 循环条件里对每个 spawn 任务调用一次 aliveSwarmCount（O(V)），
    // 出怪越密越亏；这里改为一次计算 + 三处复用。
    this.swarmAliveCache = spawning.aliveSwarmCount(this)
    this.spawnedSwarmThisFrame = 0

    if (this.director) {
      // ---------- 脚本化相位图 ----------
      // Director 只决定"哪些相位该激活"，展开成 spawnQueue 仍走既有 scheduleEntries，
      // 因此 SPAWN_PER_FRAME / 同屏上限 / deferred 顺延四道闸门行为完全不变。
      this.director.tick(this, this.now)
      const due = this.director.pollOutbox()
      if (due.length > 0) spawning.scheduleEntries(this, due, this.now + 200)
      // 全部相位激活且场上清空 → 通关
      if (this.director.isComplete()
        && this.spawnQueue.length === 0
        && this.deferredSpawns.length === 0
        && this.viruses.length === 0) {
        this.finish(true)
        return
      }
    } else {
      const waves = this.levelConfig().waves
      // 非收尾段在出怪队列仅剩 ≤2 条时即叠入下一段（交叠衔接）；收尾段仍要求全清
      if (this.spawnQueue.length <= 2 && this.deferredSpawns.length === 0) {
            // 交叠衔接的残余上限必须压得很低：Boss 段叠着十几只小怪入场会把首秀关变成死局
        if (this.waveIndex < waves.length - 1 && this.viruses.length <= 4) {
          if (!this.waveCleared) {
            this.waveCleared = true
            this.waveDelayUntil = this.now + 320 + this.random() * 520
          }
          if (this.now >= this.waveDelayUntil) {
            this.waveCleared = false
            this.waveIndex += 1
            this.startWave(this.waveIndex)
          }
        } else if (this.waveIndex >= waves.length - 1 && this.viruses.length === 0) {
          if (!this.waveCleared) {
            this.waveCleared = true
            this.waveDelayUntil = this.now + 320 + this.random() * 520
          }
          if (this.now >= this.waveDelayUntil) {
            this.finish(true)
            return
          }
        }
      }
    }
    // 出怪。波次刷怪受两层约束：
    // 1) 刷怪潮软上限 SPAWN_ALIVE_CAP（用户定稿，2026-09-24）：场上「非 Boss 病毒」存活数达到即
    //    整体暂停，回落后再续——缓解后期（尤其 80 关起）的刷怪压力；Boss 分裂树不受此限。
    //    仅非 Boss 任务受此限，Boss 任务始终放行（避免 Boss 波被刷怪闸门顶住）。
    // 2) 每帧放行配额 SPAWN_PER_FRAME：编队/多任务即使同帧到期也只逐帧放行指定只数，
    //    把"一帧塞进几十只"的爆涌摊成多帧从最顶部排队入场。
    const swarmCap = spawnAliveCapFor(this.level)
    let spawnedThisFrame = 0
    while (this.spawnQueue.length > 0 && this.spawnQueue[0].at <= this.now
      && spawnedThisFrame < SPAWN_PER_FRAME
      && (this.spawnQueue[0].rank === 'boss' || this.aliveSwarm() < swarmCap)) {
      const task = this.spawnQueue[0]
      // 四维透传（2026-09-28 修复 P1：speedMul/drMul/splitCount/path 在此被丢弃，
      // 整个 motionPath 飞行路径与词条系统在相位图实战中从未生效——spawnQueue 是
      // 相位图 100% 的出怪通道，tests 直调 spawnVirus 绕过了本消费点故闸门无感）。
      if (this.spawnVirus(task.type, task.rank, { hp: task.hp, split: task.split, r: task.size !== undefined ? Math.round(virusRadius(this.W, task.rank) * task.size) : undefined, sizeTier: task.sizeTier, x: task.x, y: task.y, flank: task.flank, unfoldMs: task.unfoldMs, speedMul: task.speedMul, drMul: task.drMul, splitCount: task.splitCount, path: task.path })) {
        this.spawnQueue.shift()
        spawnedThisFrame++
        if (task.rank !== 'boss') this.spawnedSwarmThisFrame++
      } else {
        // 队头阻塞缓解（2026-09-28 修复 P2）：个体性失败（如 magnet 衔级上限）不再
        // 冻结整条管线——该任务顺延 100ms 按时序重插，继续尝试后续任务；全局满
        // （ALIVE_CAP/MAX_ENTITIES）时重插的 at 已在未来，循环自然终止。
        this.spawnQueue.shift()
        task.at = this.now + 100
        let idx = 0
        while (idx < this.spawnQueue.length && this.spawnQueue[idx].at <= task.at) idx++
        this.spawnQueue.splice(idx, 0, task)
      }
    }
    // 延迟分裂/召唤/C 树补刷：只有成功产出一只才出队；个体性失败的任务挪到队尾
    // 继续尝试下一个（2026-09-28 修复 P2：旧 break 会让队头卡住 Boss 分裂子代），
    // 每任务每帧至多尝试一次，全失败自然收敛。
    let tries = 0
    const deferredTotal = this.deferredSpawns.length
    while (this.deferredSpawns.length > 0 && tries < deferredTotal && this.viruses.length < MAX_ENTITIES) {
      tries++
      const task = this.deferredSpawns[0]
      if (task && task.rank !== 'boss' && this.aliveSwarm() >= swarmCap) break
      if (task && this.spawnVirus(task.type, task.rank, task.opts)) {
        this.deferredSpawns.shift()
        if (task.rank !== 'boss') this.spawnedSwarmThisFrame++
      } else {
        this.deferredSpawns.shift()
        this.deferredSpawns.push(task)
      }
    }

    this.updatePlayer(dt)
    this.updateBullets(dt)
    this.updateOrbs(dt)
    this.updateViruses(dt)
    this.handleBulletHits()
    this.handlePlayerHits()
    this.updateRescue()
    this.updateDrops(dt)
    this.updateFx(dt)
    // 观测：记录同时在场病毒峰值（验证波次刷怪潮软上限 SPAWN_ALIVE_CAP 生效）
    if (this.viruses.length > this.metrics.peakAlive) this.metrics.peakAlive = this.viruses.length
  }

  private levelCfgCache: LevelConfig | null = null
  // 随机关卡盐：每次开局生成一次，同一关每次进入的病毒组合都不同
  private levelSalt = 0
  // 不可闪避机制同帧叠加禁令（§1.1 第 13 条）的帧奇偶轮换计数
  private undodgeableTick = 0

  levelConfig(): LevelConfig {
    if (!this.levelCfgCache) {
      // 多人协作：预算与生成数量按编队规模放大（见 levels.ts SQUAD_HP_MUL/SQUAD_COUNT_MUL）
      this.levelCfgCache = genLevel(this.level, this.levelSalt, this.ships.length)
    }
    return this.levelCfgCache
  }

  // ---------- 生成调度（实现已拆到 spawning.ts；以下为 update 管线与 tests 共用的委托） ----------
  startWave(index: number): void {
    spawning.startWave(this, index)
  }

  spawnVirus(
    type: VirusType,
    rank: VirusRank,
    opts: { x?: number; y?: number; hp?: number; r?: number; split?: number; sterile?: boolean; lineageId?: number; coinBudget?: number; sizeTier?: number; generation?: number; unfoldMs?: number; flank?: 'left' | 'right'; homing?: boolean; summonerDepth?: number; speedMul?: number; drMul?: number; splitCount?: number; path?: MotionPath } = {},
  ): boolean {
    return spawning.spawnVirus(this, type, rank, opts)
  }

  spawnOrDefer(type: VirusType, rank: VirusRank, opts: DeferredSpawn['opts']): void {
    spawning.spawnOrDefer(this, type, rank, opts)
  }

  random(): number {
    return this.gameRng.next()
  }

  /** Director 压力口径的待处理非 Boss 任务（spawnQueue + deferredSpawns）。
   *  2026-09-28 起 onPrevComplete/onAliveBelow 把它计入"场上压力"——不计时
   *  开局空场让状态类触发恒真，整关相位开局瞬间连锁激活。 */
  pendingCount(): number {
    let n = 0
    for (const t of this.spawnQueue) if (t.rank !== 'boss') n++
    for (const t of this.deferredSpawns) if (t.rank !== 'boss') n++
    return n
  }

  fxRandom(): number {
    return this.fxRng.next()
  }

  private updatePlayer(dt: number): void {
    // AI 与触控只负责更新目标坐标，实际位移统一走同一套连续插值。
    // 双人协作：玩家机按存档 autopilot 决定是否 AI 控制，搭档机永远 TAS 自动作战；
    // 两机共用同一份威胁快照，各自的 AutoPilotBrain 只写自己的 tx/ty。
    const aiShips = this.ships.filter(s => !s.downed && !s.dead && (s.index > 0 || this.save.autopilot))
    if (aiShips.length > 0) this.autopilotMove(aiShips)
    const stats = this.playerStatsSnapshot()
    for (const ship of this.ships) {
      if (ship.downed || ship.dead) continue // 倒地/阵亡：不动、不开火、不参与碰撞
      let k = Math.min(1, dt * 14)
      // 减速（slowExact 命中/霜冻领域 aura：slowPct 比例，默认 SLOW_FACTOR）
      if (this.now < ship.slowUntil) k *= ship.slowPct ?? SLOW_FACTOR
      // 寒霜“冻住”（2026-09-04 用户重规整）：root 期间不能移动（不可开火不受影响）
      if (this.now < ship.frozenUntil) k = 0
      ship.x += (ship.tx - ship.x) * k
      ship.y += (ship.ty - ship.y) * k

      const rateMul = this.buffActive('rate') ? 0.5 : 1
      const interval = stats.interval * rateMul
      ship.fireTimer -= dt * 1000
      if (ship.fireTimer <= 0) {
        audio.play('shoot')
        const dmgMul = this.buffActive('power') ? 2 : 1
        if (interval >= 17) {
          // 硬成长段（≥45ms）与道具翻倍（≥22.5ms）走既有口径：单轮发射 + 重置
          // （不补偿负余量），与 Phase 0~6 校准逐字一致。
          ship.fireTimer = interval
          const crit = this.random() < 0.1
          // 多弹道扇形散射（射速阶梯跨档提升弹道数）；两机主武器参数完全相同
          for (let i = 0; i < stats.bullets; i++) {
            const offset = (i - (stats.bullets - 1) / 2) * 0.09
            this.bullets.push({
              x: ship.x, y: ship.y - PLAYER_R - 4,
              vx: Math.sin(offset) * 620, vy: -Math.cos(offset) * 620,
              r: 4, dmg: stats.damage * dmgMul * (crit ? 2 : 1),
              homing: false, aoe: 0, source: 'main',
            })
          }
        } else {
          // Phase 7 软增长段：interval 可低于帧量子（≈16.7ms）。余量结转 + 同帧
          // 补射（≤4 轮/帧 ≈ 4.2ms 地板；2700 级裸射速 6.3ms 也不触顶，仅与
          // 射速翻倍道具叠加的极端情形按帧上限结算），让高等级射速是真实射速
          // 而非被帧率静默封顶。峰值实体压力「待真机验证」。
          let shots = 0
          while (ship.fireTimer <= 0 && shots < 4) {
            shots++
            ship.fireTimer += interval
            const crit = this.random() < 0.1
            for (let i = 0; i < stats.bullets; i++) {
              const offset = (i - (stats.bullets - 1) / 2) * 0.09
              this.bullets.push({
                x: ship.x, y: ship.y - PLAYER_R - 4,
                vx: Math.sin(offset) * 620, vy: -Math.cos(offset) * 620,
                r: 4, dmg: stats.damage * dmgMul * (crit ? 2 : 1),
                homing: false, aoe: 0, source: 'main',
              })
            }
          }
          if (ship.fireTimer <= 0) ship.fireTimer = 0 // 帧上限截断后清账，防滞后滚雪球
        }
      }

      // 副武器：每机独立结算（共享升级线 wingPower/wingRate）
      this.updateWingman(ship, dt)
    }
  }

  // ---------- 双人协作：救援 ----------
  // 一机命数耗尽进入待救（倒地不动、不参与碰撞）；搭档在 5s 内靠近（<60px）触碰复活
  // （复活后 1 条命 + 2s 无敌）。待救超时永久阵亡；双机同时待救/全灭才判负。
  private updateRescue(): void {
    if (this.ships.length < 2 || this.ended) return
    for (const ship of this.ships) {
      if (!ship.downed || ship.dead) continue
      if (this.now >= ship.rescueUntil) {
        ship.dead = true
        this.addText(ship.x, ship.y - 30, '战机坠毁', '#ff5b7f')
        continue
      }
      for (const other of this.ships) {
        if (other === ship || other.downed || other.dead) continue
        if (Math.hypot(other.x - ship.x, other.y - ship.y) < COOP_REVIVE_RANGE) {
          ship.downed = false
          ship.lives = 1
          ship.invincibleUntil = this.now + 2000
          ship.tx = ship.x
          ship.ty = ship.y
          this.metrics.revives += 1
          this.boom(ship.x, ship.y, '#5ef2e0', 16)
          this.addText(ship.x, ship.y - 34, '复活!', '#5ef2e0')
          audio.play('upgrade')
          break
        }
      }
    }
    // 双机同时待救或全灭：无人能救，直接判负
    if (this.ships.every(s => s.downed || s.dead)) this.finish(false)
  }

  // 距 (x,y) 最近的存活机体（追踪/冲锋/瞄准类病毒的统一索敌目标）；全灭时回退 0 号机
  // ---------- 自动作战 AI（实现已拆到 aiMove.ts；委托保持 updatePlayer 与 tests 的调用不变） ----------
  private autopilotMove(aiShips: Ship[]): void {
    autopilotMove(this, aiShips)
  }

  nearestShip(x: number, y: number): Ship {
    let best = this.ships[0]
    let bestD = Infinity
    for (const ship of this.ships) {
      if (ship.downed || ship.dead) continue
      const d = (ship.x - x) * (ship.x - x) + (ship.y - y) * (ship.y - y)
      if (d < bestD) {
        bestD = d
        best = ship
      }
    }
    return best
  }

  // 救援落点净距：与 autopilot 相同口径——radius 已含 PLAYER_R，返回值 = 距最近威胁的实际空隙。
  // 双人救援侧翼落点用（不想救人的机型一头扎进 Boss 碰撞区）。
  threatClearanceAt(x: number, y: number): number {
    let best = Infinity
    for (const v of this.viruses) {
      if (v.dead || this.isPhased(v) || v.enteringUntil > this.now) continue
      const d = Math.hypot(v.x - x, v.y - y) - v.r - PLAYER_R
      if (d < best) best = d
    }
    return best === Infinity ? 999 : best
  }

  // 每机独立结算：timer/部署物/充能都在 ship.wing 里，双人时两把不同副武器互不干扰
  // 各 archetype 行为已拆到 weapons.ts；这里只做参数解析（带开局缓存）与薄调度
  private updateWingman(ship: Ship, dt: number): void {
    const id = ship.wingId
    if (!this.save.wingUnlocked[id]) return
    const def = wingmanDef(id)
    const p = this.wingParams(id, def)
    const source = wingDamageSource(id)
    const ws = ship.wing

    ws.timer -= dt
    switch (def.archetype) {
      case 'bounce':
        weapons.updateBounceCannon(this, ship, ws, p, def, source)
        break
      case 'pulse':
        weapons.updatePulse(this, ship, ws, p, def, source)
        break
      case 'beam':
        weapons.updateBeamCannon(this, ship, ws, p, def, source)
        break
      case 'missile':
        weapons.updateMissiles(this, ship, ws, p, def, source)
        break
      case 'drone':
        weapons.updateDrones(this, ship, ws, dt, def.sub, p, def.color, source)
        break
      case 'boostline':
        weapons.updateBoostline(this, ship, ws, dt, p, source)
        break
      case 'field':
        weapons.updateSlowfield(this, ship, ws, p, source)
        break
      case 'reactive':
        weapons.updateSanctuary(this, ship, ws, p, def.color, source)
        break
      case 'nuke':
        weapons.updateNuke(this, ship, ws, p, source)
        break
      case 'chain':
        if (ws.timer <= 0) {
          ws.timer = p.interval
          weapons.fireChain(this, ship, ws, p, def.color, source)
        }
        break
      case 'saw':
        weapons.updateSaws(this, ship, ws, dt, p, source)
        break
      case 'bubble':
        weapons.updateBubbles(this, ship, ws, dt, p, source)
        break
      case 'blackhole':
        weapons.updateBlackholes(this, ship, ws, dt, p, def, source)
        break
      case 'blade':
        weapons.updateBlade(this, ship, ws, dt, p, def, source)
        break
      case 'tower':
        weapons.updateTower(this, ws, dt, p, source)
        break
    }
  }

  // 副武器参数缓存：全库共享双线（wingTracksOf，v14 起 18 把同一等级）在关卡
  // 进行中不变（升级在关卡外），resolveWingman 是纯函数，按 wingId 开局一次解析
  // 复用（与逐帧新建结果完全一致）
  private readonly wingParamsCache = new Map<string, Params>()
  // 主武器面板同理：playerStats(save) 为纯函数，开局一次快照复用
  private statsCache: ReturnType<typeof playerStats> | null = null

  private playerStatsSnapshot(): ReturnType<typeof playerStats> {
    if (!this.statsCache) this.statsCache = playerStats(this.save)
    return this.statsCache
  }

  private wingParams(id: string, def: WingmanDef): Params {
    let p = this.wingParamsCache.get(id)
    if (!p) {
      const t = wingTracksOf(this.save, id)
      // 2026-09-21：曲线索引行 = max(wingPower, 主炮战斗行)——副武永远以「主炮
      // 当前实际伤害行」为保底查表，经济档 wing 落后主炮 100+ 级时不再指数掉队
      // （修前单把翼输/主炮 0.1%，修后回档位目标 200~250%；reports/WING_INDEX_CLAMP…）。
      // 主炮行与 playerStats 同口径（内含 OVERDRIVE_ROWS 钳制），关卡内不变可缓存。
      const mainRow = battleRow(this.save.power, undefined, this.save.level)
      p = resolveWingman(def, t.dmg, t.rate, mainRow)
      this.wingParamsCache.set(id, p)
    }
    return p
  }

  // 测试/模拟器直达原型行为的兼容委托（签名保持原样，逐个转发到 weapons.ts）
  pulseAttack(ship: Ship, ws: WingState, p: Params, def: WingmanDef, source: DamageSource): void {
    weapons.pulseAttack(this, ship, ws, p, def, source)
  }

  updateBoostline(ship: Ship, ws: WingState, dt: number, p: Params, source: DamageSource): void {
    weapons.updateBoostline(this, ship, ws, dt, p, source)
  }

  updateTower(ws: WingState, dt: number, p: Params, source: DamageSource): void {
    weapons.updateTower(this, ws, dt, p, source)
  }

  sawPositions(ship: Ship, count: number): Array<{ x: number; y: number }> {
    return weapons.sawPositions(this, ship, count)
  }

  updateSaws(ship: Ship, ws: WingState, dt: number, p: Params, source: DamageSource): void {
    weapons.updateSaws(this, ship, ws, dt, p, source)
  }

  updateBlackholes(ship: Ship, ws: WingState, dt: number, p: Params, def: WingmanDef, source: DamageSource): void {
    weapons.updateBlackholes(this, ship, ws, dt, p, def, source)
  }

  updateBubbles(ship: Ship, ws: WingState, dt: number, p: Params, source: DamageSource): void {
    weapons.updateBubbles(this, ship, ws, dt, p, source)
  }

  updateDrones(ship: Ship, ws: WingState, dt: number, sub: string, p: Params, color: string, source: DamageSource): void {
    weapons.updateDrones(this, ship, ws, dt, sub, p, color, source)
  }

  updateNuke(ship: Ship, ws: WingState, p: Params, source: DamageSource): void {
    weapons.updateNuke(this, ship, ws, p, source)
  }

  updateBlade(ship: Ship, ws: WingState, dt: number, p: Params, def: WingmanDef, source: DamageSource): void {
    weapons.updateBlade(this, ship, ws, dt, p, def, source)
  }

  fireChain(ship: Ship, ws: WingState, p: Params, color: string, source: DamageSource): void {
    weapons.fireChain(this, ship, ws, p, color, source)
  }

  knockUpVirus(v: Virus, power: number): void {
    weapons.knockUpVirus(this, v, power)
  }

  // 场上当前血量最高的病毒（跟踪导弹的主目标）
  highestHpVirus(): Virus | null {
    let best: Virus | null = null
    for (const v of this.viruses) {
      if (v.dead || v.priming || this.isPhased(v)) continue
      if (!best || v.hp > best.hp) best = v
    }
    return best
  }

  // 先锋僚机狙主目标：场上威胁分最高的存活病毒
  highestThreatVirus(): Virus | null {
    let best: Virus | null = null
    let bestScore = -Infinity
    for (const v of this.viruses) {
      if (v.hp <= 0 || v.priming || v.dead || this.isPhased(v)) continue
      const score = threatScore(v.type, v.hp / Math.max(1, v.maxHp))
      if (score > bestScore) {
        bestScore = score
        best = v
      }
    }
    return best
  }

  // ---------- 投射物/命中（实现已拆到 combatFlow.ts；以下为 update 管线与 tests 的委托） ----------
  private updateBullets(dt: number): void {
    combatFlow.updateBullets(this, dt)
  }

  private updateOrbs(dt: number): void {
    combatFlow.updateOrbs(this, dt)
  }

  private handleBulletHits(): void {
    combatFlow.handleBulletHits(this)
  }

  damageBulletTarget(v: Virus, b: Bullet, projectile: boolean): boolean {
    return combatFlow.damageBulletTarget(this, v, b, projectile)
  }

  private handlePlayerHits(): void {
    combatFlow.handlePlayerHits(this)
  }

  // 幽灵只在状态机的主动阶段相位化，预警和恢复窗口仍可被攻击。
  isPhased(v: Virus): boolean {
    return v.type === 'ghost' && this.abilityStates.get(v.id)?.phase === 'active'
  }

  injuredAlly(v: Virus, range: number, hpRatio: number, excludeType?: VirusType): Virus | null {
    let best: Virus | null = null
    let bestRatio = hpRatio
    for (const other of this.viruses) {
      if (other.id === v.id || other.dead || other.priming || (excludeType && other.type === excludeType)) continue
      if (Math.hypot(other.x - v.x, other.y - v.y) > range) continue
      const ratio = other.hp / Math.max(1, other.maxHp)
      if (ratio < bestRatio) {
        bestRatio = ratio
        best = other
      }
    }
    return best
  }

  // vampire 吸血供体（Phase 4，spec §1.2 第 2 条"吸血无上限"）：范围内当前血量
  // 最高且 >1 的友军（不要求供体已受伤、不按供体最大血量比例封顶）。
  // 2026-09-24 用户定稿：**同类放行**——吸血病毒可互相吸（超出上限的部分直接抬高
  // 上限，见 virusBehavior 结算处），不再排除同类。
  drainDonor(v: Virus, range: number): Virus | null {
    let best: Virus | null = null
    for (const other of this.viruses) {
      if (other.id === v.id || other.dead || other.priming) continue
      if (Math.hypot(other.x - v.x, other.y - v.y) > range) continue
      if (other.hp <= 1) continue
      if (!best || other.hp > best.hp) best = other
    }
    return best
  }

  // 射程内是否存在可互吸的同类吸血病毒（上限成长通路的门槛，2026-09-24）
  vampireDonorInRange(v: Virus, range: number): boolean {
    for (const other of this.viruses) {
      if (other.id === v.id || other.dead || other.priming || other.type !== 'vampire') continue
      if (other.hp <= 1) continue
      if (Math.hypot(other.x - v.x, other.y - v.y) <= range) return true
    }
    return false
  }

  // 治疗统一入口（Phase 4 同屏治疗总量闸）：所有病毒→病毒治疗必须经过这里。
  // 令牌桶与 Boss 秒级限伤同构（惰性满桶开局）：容量 HEAL_RECEIVE_BUCKET×maxHp、
  // 恢复 HEAL_RECEIVE_REGEN×maxHp/s。返回实际治疗量（被闸截断的部分不生效）。
  healVirus(target: Virus, amount: number): number {
    if (target.dead || target.hp <= 0 || amount <= 0) return 0
    const bucketMax = target.maxHp * HEAL_RECEIVE_BUCKET
    const regen = (target.maxHp * HEAL_RECEIVE_REGEN) / 1000
    const lastAt = target.healWindowAt || this.now
    const charge = target.healWindowSum === undefined || target.healWindowSum < 0
      ? bucketMax
      : Math.min(bucketMax, target.healWindowSum + Math.max(0, this.now - lastAt) * regen)
    const applied = Math.max(0, Math.min(amount, charge, target.maxHp - target.hp))
    target.healWindowSum = charge - applied
    target.healWindowAt = this.now
    target.hp += applied
    return applied
  }

  // 转化目标选取（用户定稿——只能吞噬"比它次一级"的单位）：
  //  - 衔级/类型轴：只能转化「次一级衔级」的个体，由 childRank 映射——
  //    boss 只能吞 miniboss、miniboss 只能吞 elite、elite 只能吞 normal；
  //    normal 已是最低衔级（childRank('normal')='normal'），无更低衔级。
  //  - 分裂级数轴：普通个体（normal）额外要求自身分裂级数严格高于目标
  //    （"只有分裂等级高于对方才会转化"）；高阶衔级靠衔级相邻已保证"次一级"，
  //    不再叠加分裂门槛。
  //  - devourer 不转化 devourer（避免传染链自噬）；体型守卫保留（小不能吞大）。
  devourTarget(v: Virus): Virus | null {
    let best: Virus | null = null
    let bestDistance = AURA_SMALL_RANGE_BY_RANK[v.rank] ?? AURA_SMALL_RANGE_BY_RANK.normal
    const belowRank = childRank(v.rank)
    for (const other of this.viruses) {
      if (other.id === v.id || other.dead || other.priming || other.type === 'devourer') continue
      if (other.rank !== belowRank) continue
      if (v.rank === 'normal' && v.splitLevel <= other.splitLevel) continue
      if (other.r > v.r) continue
      const distance = Math.hypot(other.x - v.x, other.y - v.y)
      if (distance < bestDistance) {
        bestDistance = distance
        best = other
      }
    }
    return best
  }

  // 转化结算（2026-09-06 用户定稿）：被转化个体变为与吞噬者同型同族的 devourer——
  // type/rank/体型（r、baseRadius）/分裂等级全部与吞噬者一致；目标保持存活
  // （转化不是击杀：不计金币、不触发分裂、不产生尸体）。
  // 血量（2026-09-19 用户定稿终版）：**血量完全不参与转化——hp 与 maxHp 一个都不动**。
  // 转化只改身份、不改血量：残血进去还是残血、满血进去还是满血，血条一格都不移。
  // 被推翻的两版旧口径，别再改回去：
  //   ① `prey.hp = prey.maxHp` 直接回满 —— devourer 的 hpMul = 1.4 是 VIRUS_DEFS
  //      最高之一，满血普通病毒被转化后凭空多出 40% 血量，残血的更是原地满血复活。
  //   ② 「只换上限、保留当前值」（maxHp 换成该衔级 devourer 基准 + hp 夹回）——当前值
  //      虽没动，但上限一变血条比例就变（满血怪掉到 71%，看着仍像掉血）；而且旧上限
  //      更大时（吸血病毒 elite = 1.0×3×1.5 > devourer 1.4×3）还得把 hp 夹下来。
  //      顺带纠正当时的误判：本作 hp > maxHp 本来就是合法状态（吸血取消血量上限，
  //      config.ts:211），"夹回"从来不是硬需求，是上一版自找的麻烦。
  // 调用方负责特效与吞噬者的成长/进化节拍。
  devourConvert(dev: Virus, prey: Virus): void {
    this.abilityStates.delete(prey.id)
    prey.type = 'devourer'
    prey.rank = dev.rank
    prey.r = dev.r
    prey.baseRadius = dev.baseRadius
    prey.sizeScale = dev.sizeScale
    // 体型层级同步（2026-09-24 用户实测 bug）：分裂子体半径按 sizeTier−1 查表，
    // 漏拷此键会让转化体死亡分裂出「转化前体型」的子代——必须与吞噬者一致。
    prey.sizeTier = dev.sizeTier
    prey.splitLevel = dev.splitLevel
    prey.shieldOn = false
    prey.shieldUntil = 0
    prey.priming = false
    // hp / maxHp 一律不动（见函数头注释）——转化只改身份，不改血量
    prey.actionTimer = DEVOURER_TICK
    this.fx.boom(prey.x, prey.y, '#9c27b0', 8)
    this.fx.addText(prey.x, prey.y - prey.r - 8, '转化!', '#9c27b0')
  }

  private hasAbilityTarget(v: Virus, range: number): boolean {
    if (v.type === 'healer') return this.injuredAlly(v, range, 0.75) !== null
    if (v.type === 'vampire') {
      if (this.drainDonor(v, range) === null) return false
      // 已达/超过上限仍可吸——但仅当射程内有同类（互吸上限成长通路，2026-09-24）；
      // 否则保持原门槛（hp < maxHp 才吸），避免满血吸普通怪白转。
      return v.hp < v.maxHp || this.vampireDonorInRange(v, range)
    }
    // 2026-09-06：精英+ 的转化节拍自带生长/进化（每 2s 释放一次即可体型 ×1.05），
    // 不依赖场上是否有可转目标，故只要 rank≠normal 恒有释放目标；普通衔级仍要求
    // 射程内存在可转目标才启动技能。
    if (v.type === 'devourer') return v.rank !== 'normal' || this.devourTarget(v) !== null
    // split 亡语感染：全衔级可释（2026-09-24 二次补充，普通个体也有）
    if (v.type === 'summoner') return !v.sterile
    if (v.type === 'frost' || v.type === 'charger') {
      const tp = this.nearestShip(v.x, v.y)
      return Math.hypot(tp.x - v.x, tp.y - v.y) <= Math.max(range, v.r + PLAYER_R)
    }
    return true
  }

  skillSpeedMultiplier(v: Virus, fastRatio: number): number {
    return (VIRUS_DEFS.fast.speed * fastRatio) / Math.max(1, v.speed)
  }

  private reflectorBlocks(v: Virus, projectileX: number, projectileY: number): boolean {
    const impactAngle = Math.atan2(projectileY - v.y, projectileX - v.x)
    const sectorAngle = v.phaseTimer * 1.25
    const delta = Math.atan2(Math.sin(impactAngle - sectorAngle), Math.cos(impactAngle - sectorAngle))
    return Math.abs(delta) <= 0.75
  }

  nearestVirus(x: number, y: number): Virus | null {    let best: Virus | null = null
    let bestD = Infinity
    for (const v of this.viruses) {
      if (v.priming || v.dead) continue
      const dx = v.x - x
      const dy = v.y - y
      const d = dx * dx + dy * dy
      if (d < bestD) {
        bestD = d
        best = v
      }
    }
    return best
  }

  // Boss 技能执行的兼容委托（tests 直达；实现已拆到 bossBehavior.ts）
  executeBossSkill(v: Virus): void {
    bossBehavior.executeBossSkill(this, v)
  }

  // 同一血缘的存活后代数量（召唤/繁殖硬上限计数用，不含自身）
  aliveOffspring(v: Virus): number {
    let count = 0
    for (const o of this.viruses) {
      if (!o.dead && o.id !== v.id && o.lineageId === v.lineageId) count += 1
    }
    return count
  }

  // 指定召唤者个体当前存活的后代数（按 summonerId 精确归属，2026-09-16 用户重定稿：
  // 召唤上限 = 每个召唤者独立同屏上限 SUMMONER_ALIVE_CAP_BY_RANK，后代死亡即释放额度，
  // cd 走完可再召；不再关心里程碑计数 SUMMONER_MAX_USES）
  aliveSummonsOf(v: Virus): number {
    let count = 0
    for (const o of this.viruses) {
      if (!o.dead && o.summonerId === v.id) count += 1
    }
    return count
  }

  // 持续伤害 tick 结算：把 0.1s 内按来源累积的伤害作为一次伤害事件应用
  private flushContinuous(v: Virus): void {
    if (!v.continuousAccum || v.continuousTickAt === 0 || this.now < v.continuousTickAt) return
    const accum = v.continuousAccum
    v.continuousAccum = null
    v.continuousTickAt = this.now + CONTINUOUS_TICK * 1000
    for (const [source, dmg] of accum) {
      this.damageVirus(v, dmg, source, { continuous: true, flush: true })
      if (v.dead || v.hp <= 0) break
    }
  }

  private updateViruses(dt: number): void {
    // 合并全表扫描（2026-09-07 性能重构）：mid/fan 活跃计数、frost/magnet 在场判定、
    // charger 冲锋计数原为 4 次独立 O(V) reduce/some + 每只 charger 一次 O(V)
    // .filter（满树 512 场景 O(V²) 热点）——统一收进一趟预备扫描。语序与旧实现
    // 等价：读的都是「帧首时点」的状态，mid/fan/charger 本帧内的新起/结束由
    // 主循环内的增减镜像还原（mid/fan 在技能释放分支、charger 在本块末尾）。
    let activeMidWaves = 0
    let activeFanSweeps = 0
    let frostAuraPresent = false
    let magnetPullPresent = false
    for (const v of this.viruses) {
      if (v.dead) continue
      if (v.type === 'mid' || v.type === 'fan') {
        const state = this.abilityStates.get(v.id)
        const on = state && (state.phase === 'telegraph' || state.phase === 'active')
        if (v.type === 'mid') { if (on) activeMidWaves += 1 } else if (on) activeFanSweeps += 1
      } else if (v.type === 'frost') {
        if ((FROST_AURA_RANGE[v.rank] ?? 0) > 0) frostAuraPresent = true
      } else if (v.type === 'magnet') {
        magnetPullPresent = true
      }
    }
    // 注：healer/vampire/devourer 的射程目标选取保留原全表扫描——375px 场地 + cell=128
    // 网格在独立查询半径（150~200px）下命中约 90% 世界格，无剪枝收益反付 Set/Key/数组
    // 分配（2026-09-07 实测混合场景 3.3ms 劣于旧 2.0ms）；网格仍供
    // aiMove/combatFlow/virusBehavior 的宽半径查询使用（那里才是真正剪枝场景）。
    // §1.1 第 13 条：不可闪避机制（frost 精英+ 霜冻领域 aura / magnet 持续牵引）不得同帧
    // 叠加。两者都是无预警、每帧连续施加的玩家侧效果；同屏竞争时按帧奇偶轮换放行
    // （各 50% 占空、另一种顺延不取消），单独在场不受限。slow 已改预警脉冲（可走位），
    // 不再属于不可闪避集（2026-09-04 用户重规整）。
    const undodgeableAllowed: 'frost' | 'pull' | 'both' = !(frostAuraPresent && magnetPullPresent)
      ? 'both'
      : (this.undodgeableTick++ % 2 === 0 ? 'frost' : 'pull')
    for (const v of this.viruses) {
      if (v.dead) continue
      this.flushContinuous(v)
      if (v.dead) continue
      // 场外入场期：只做匀速入场移动，不参与技能/撞人/索敌/受减速光环
      // （配合 spawnVirus 的 enteringUntil、玩家碰撞与 AI 索敌的过滤，给玩家反应时间）
      if (v.enteringUntil > this.now) {
        v.x += v.vx * dt
        v.y += v.vy * dt
        if (v.x < v.r) { v.x = v.r; v.vx = Math.abs(v.vx) }
        if (v.x > this.W - v.r) { v.x = this.W - v.r; v.vx = -Math.abs(v.vx) }
        continue
      }
      // 爆炸病毒蓄力中：原地不动，倒计时结束自爆
      // 2026-09-15 批 B：「拉开爆距或沉默」反制落地（mechanicBalanceSpec explode
      // 早已把沉默列为反制手段，实机从未生效）——沉默期内蓄力暂停不倒数，沉默结束
      // 继续倒计时引爆（沉默只推后、不取消爆炸；当前沉默源 = w18 核弹 3~5s）。
      if (v.priming) {
        if (v.silenceUntil <= this.now) {
          v.primeTimer -= dt
          if (v.primeTimer <= 0) {
            this.detonate(v)
          }
        }
        continue
      }
      // 中毒持续伤害
      if (v.dotUntil > this.now && v.dotDps > 0) {
        this.damageVirus(v, v.dotDps * dt, v.dotSource, { continuous: true })
        if (v.hp <= 0) continue
      }
      // 光束牢笼：定身
      if (v.rootedUntil > this.now) continue
      // 圣光庇护：弹飞状态（向上飞行，撞到其他病毒时传递并逐渐衰减）
      if (v.knockUntil > this.now) {
        v.x += v.vx * dt
        v.y += v.vy * dt
        if (v.x < v.r) v.x = v.r
        else if (v.x > this.W - v.r) v.x = this.W - v.r
        if (v.y < this.topPad + v.r) v.y = this.topPad + v.r
        const knockSpeed = Math.hypot(v.vx, v.vy)
        // 速度低于阈值后不再向外传递（弹飞状态本身持续到时间结束）
        if (knockSpeed >= KNOCK_TRANSFER_MIN) {
          for (const o of this.viruses) {
            if (o === v || o.dead || o.priming || o.knockUntil > this.now) continue
            const kdx = o.x - v.x
            const kdy = o.y - v.y
            const krr = v.r + o.r
            if (kdx * kdx + kdy * kdy >= krr * krr) continue
            // 传递：被撞者继承弹飞状态，速度 ×0.6（牵引机制衰减，Boss 只有 20%）
            this.knockUpVirus(o, knockSpeed * 0.6)
          }
        }
        continue
      }
      let speedMul = 1
      // 减速系数独立累计、位移前统一乘算：技能阶段的速度覆盖（fan 横扫直接给
      // speedMul 赋值、charger/berserk 用 Math.max 提速）不应吞掉减速——否则
      // 缓滞场/冰冻恰好在"最需要减速的冲锋/狂暴时刻"完全失效（试玩反馈减速像被砍没）。
      let slowMul = 1
      // 病毒减速（冰冻射线等）
      if (v.slowUntil > this.now) slowMul *= 1 - v.slowPct
      // 时间缓滞场（减速经机制抗性衰减：Boss 只受 50%；持续伤害同样按衔级衰减——
      // 力场是区域控制武器，Boss 级站在场内全程吃满 DPS 会让它变成单体 Boss 专长）
      // 双人：两机各自部署的力场都生效；倒地/阵亡机的部署物停摆（2026-09-28 修复
      // P2：倒地挂机黑洞/缓滞场磨 Boss 成无代价收益，与"倒地=退出战斗"语义冲突）
      for (const ship of this.ships) {
        if (ship.downed || ship.dead) continue
        for (const f of ship.wing.fieldsA) {
          const fdx = v.x - f.x
          const fdy = v.y - f.y
          if (fdx * fdx + fdy * fdy < f.radius * f.radius) {
            slowMul *= 1 - applyMechanic(v.rank, 'slow', f.slowPct)
            const dpsRankMul = v.rank === 'boss' ? 0.55 : v.rank === 'miniboss' ? 0.7 : v.rank === 'elite' ? 0.85 : 1
            this.damageVirus(v, f.dps * dpsRankMul * dt, f.source, { continuous: true })
            break
          }
        }
      }
      if (v.hp <= 0) continue
      // 黑洞牵引：绕圆心做逐渐偏向圆心的圆周运动（切向 + 向心合成），
      // 持续撕扯伤害，越靠近中心伤害越高；牵引走机制抗性（Boss 只受 20%）。
      // 倒地/阵亡机的黑洞停摆（同 fieldsA 口径，2026-09-28 修复 P2）。
      for (const ship of this.ships) {
        if (ship.downed || ship.dead) continue
        for (const h of ship.wing.holes) {
          const hdx = h.x - v.x
          const hdy = h.y - v.y
          const hd = Math.sqrt(hdx * hdx + hdy * hdy) || 1
          if (hd < h.radius) {
            const eff = applyMechanic(v.rank, 'pull', h.pull)
            const tanX = (-hdy / hd) * h.dir
            const tanY = (hdx / hd) * h.dir
            v.x += (tanX * eff + (hdx / hd) * eff) * dt
            v.y += (tanY * eff + (hdy / hd) * eff) * dt
            this.damageVirus(v, h.dps * (1.6 - hd / h.radius) * dt, h.source, { continuous: true })
          }
        }
      }
      if (v.hp <= 0) continue

      const ability = abilityProfile(v.type, v.rank)
      let abilityState = this.abilityStates.get(v.id) || initialAbilityState(v.type, v.id, this.now / 1000)
      abilityState = advanceAbility(abilityState, ability, this.now / 1000)
      const abilityTarget = this.hasAbilityTarget(v, ability.range)
      // 冲锋并发闸：同屏 in-dash 至多 2 只（Boss/首代豁免另见下）。原实现每只 charger
      // 全表 .filter 现 O(V²)；改由预备扫描 + 本帧新起/到期增减镜像（块尾对齐，见下）
      const midSlot = v.type !== 'mid' || activeMidWaves < 2
      // 风扇错峰：同屏同时横扫（telegraph+active）至多 1 只，避免多只弧线同时封死全场；
      // 2026-09-04 用户重规整：代际衰减作废——所有分裂代际都可继承弧线横扫（config
      // FAN_SWEEP_INHERIT_GEN=∞），只保留同屏并发 ≤1 的门。
      const fanSlot = v.type !== 'fan' || activeFanSweeps < 1
      const usesEncounterSkill = (v.rank === 'boss' || v.rank === 'miniboss') && BOSS_ENCOUNTERS[v.type] !== undefined
      // 2026-09-05 修复（用户实测：Boss 吞噬病毒技能形同虚设）：devourer/summoner 的
      // Boss/小Boss 技能由行为层全量托管——bossBehavior.updateBossEncounter 对这两类
      // 直接重置节奏返回、从不进入预警-执行序列，于是 usesEncounterSkill 门会把常规
      // 释放一起掐死（abilityState 永远停在 'ready'，吞食/召唤分支因 phase 非 'active'
      // 永不点火）。这两类放行常规技能状态机。
      const behaviorHostedByBehavior = usesEncounterSkill && (v.type === 'devourer' || v.type === 'summoner')
      // 沉默（核弹）：不能释放技能；telegraph/active 中的技能直接取消回 recovery
      const silenced = v.silenceUntil > this.now
      if (silenced && (abilityState.phase === 'telegraph' || abilityState.phase === 'active')) {
        abilityState = { ...abilityState, phase: 'recovery', endsAt: this.now / 1000 + ability.recovery }
      }
      if (!silenced && (behaviorHostedByBehavior || (!usesEncounterSkill && midSlot && fanSlot)) && shouldReleaseAbility(v.type, v.rank, abilityState, this.now / 1000, abilityTarget, v.maxHp > 0 ? v.hp / v.maxHp : 0)) {
        abilityState = beginAbility(abilityState, ability, this.now / 1000, abilityTarget ? -1 : 0)
        if (v.type === 'mid') activeMidWaves += 1
        if (v.type === 'fan') activeFanSweeps += 1
        if (v.type === 'mid' || v.type === 'fan' || v.type === 'healer' || v.type === 'tadpole'
          || v.type === 'vampire' || v.type === 'devourer' || v.type === 'summoner'
          || v.type === 'ghost' || v.type === 'frost' || v.type === 'charger'
          || v.type === 'slow' || v.type === 'split') v.actionTimer = 0
        if (v.type === 'ghost') {
          const tp = this.nearestShip(v.x, v.y)
          v.abilityTargetX = Math.max(v.r, Math.min(this.W - v.r, tp.x))
          v.abilityTargetY = Math.max(this.topPad + v.r, Math.min(this.H - v.r, tp.y - 200))
          this.fx.rings.push({ x: v.abilityTargetX, y: v.abilityTargetY, r: 8, maxR: v.r + 24, ttl: ability.telegraph, maxTtl: ability.telegraph, color: VIRUS_DEFS.ghost.color })
        }
        this.metrics.abilityReleases[v.type] = (this.metrics.abilityReleases[v.type] || 0) + 1
        if (ability.telegraph > 0) this.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: Math.max(v.r + 18, ability.warningRadius), ttl: ability.telegraph, maxTtl: ability.telegraph, color: VIRUS_DEFS[v.type].color })
        if (ability.telegraph > 0) this.metrics.abilityTelegraphs[v.type] = (this.metrics.abilityTelegraphs[v.type] || 0) + 1
      }
      this.abilityStates.set(v.id, abilityState)
      if (abilityState.phase === 'active') {
        // charger 冲刺是绝对速度（普通/精英由行为层按 CHARGER_DASH_SPEED 直接驱动、
        // Boss 由 executeBossSkill 设值），不乘通用技能倍率，避免把绝对速度再次放大
        //（2026-09-07 冲锋重规整；其余类型仍走 skillSpeed/baseSpeed 缩放）。
        if (v.type !== 'charger') speedMul *= abilitySpeed(v.type, v.rank, true) / Math.max(0.01, ability.baseSpeed)
        this.metrics.abilityActiveSeconds[v.type] = (this.metrics.abilityActiveSeconds[v.type] || 0) + dt
      }
      speedMul *= bossBehavior.updateBossEncounter(this, v, dt)

      // ---- 基础种类行为（类型分支链已拆到 virusBehavior.ts；返回更新后的 speedMul） ----
      speedMul = virusBehavior.applyVirusTypeBehavior(this, v, dt, ability, abilityState, speedMul, undodgeableAllowed)
      // 冲锋结束恢复正常速度
      if (v.dashUntil > 0 && this.now > v.dashUntil) {
        v.dashUntil = 0
        const m = Math.sqrt(v.vx * v.vx + v.vy * v.vy) || 1
        v.vx = (v.vx / m) * v.speed
        v.vy = (v.vy / m) * v.speed
      }

      // 飞行路径（2026-09-26 脚本化相位图）：在位移前改写 vx/vy（drift 横摆 / dive 俯冲 /
      // hover 悬停 / weave 回旋 / ramp 渐加速 / orbit 绕行）。直落路径（path 为空或
      // straight）零开销——不建 pathState、不进求值，legacy 全部走这条早退分支。
      if (v.path && v.path.kind !== 'straight') {
        if (!v.pathState) v.pathState = {}
        v.pathState.age = (v.pathState.age ?? 0) + dt
        const ph = {
          x: v.x, y: v.y, vx: v.vx, vy: v.vy, r: v.r,
          speed: v.speed, H: this.H, ageSec: v.pathState.age, state: v.pathState,
        }
        stepMotionPath(ph, v.path, dt)
        // 求值器改的是视图上的 vx/vy（与 state 共享同一 pathState），显式写回实体
        v.vx = ph.vx
        v.vy = ph.vy
      }

      v.x += v.vx * speedMul * slowMul * dt
      v.y += v.vy * speedMul * slowMul * dt

      // 侧壁与顶部反弹；病毒永不离场，全部击杀才过关
      // 入场期（enteringUntil）内场外负 y 不夹逼回场内，让其自然滑行入场留反应时间
      if (v.x < v.r) { v.x = v.r; v.vx = Math.abs(v.vx) }
      if (v.x > this.W - v.r) { v.x = this.W - v.r; v.vx = -Math.abs(v.vx) }
      if (v.y < this.topPad + v.r && v.enteringUntil <= this.now) { v.y = this.topPad + v.r; v.vy = Math.abs(v.vy) }
      // 到达底端后直接从上端重新入场
      if (v.y - v.r > this.H - 10) {
        v.y = this.topPad + v.r
        v.x = v.r + this.random() * (this.W - v.r * 2)
        v.vy = Math.abs(v.vy)
      }
    }
  }

  rebuildVirusGrid(): void {
    this.virusGrid.rebuild(this.viruses)
  }

  queryViruses(x: number, y: number, radius: number): Virus[] {
    return this.virusGrid.query(x, y, radius)
  }

  damageVirus(
    v: Virus,
    dmg: number,
    source: DamageSource,
    opts: { projectile?: boolean; continuous?: boolean; flush?: boolean; projectileX?: number; projectileY?: number } = {},
  ): boolean {
    const metric = sourceMetrics(this.metrics, source)
    if (v.dead || v.hp <= 0 || v.priming) return false
    const shieldBlocked = v.shieldOn
    if (this.isPhased(v) || shieldBlocked) {
      metric.blocked += 1
      if (opts.projectile) this.addText(v.x, v.y - v.r - 6, '格挡', '#9aa5ff')
      return false
    }
    if (opts.projectile && v.type === 'reflector'
      && opts.projectileX !== undefined && opts.projectileY !== undefined
      && this.reflectorBlocks(v, opts.projectileX, opts.projectileY)) {
      metric.blocked += 1
      this.addText(v.x, v.y - v.r - 6, '偏转', '#90a4ae')
      return false
    }
    if (opts.continuous && !opts.flush) {
      // 持续伤害进入 0.1s tick 缓冲：合并为一次伤害事件再结算（吃限伤），
      // 命中/尝试指标在 flush 时记账，避免每帧虚高。
      const accum = v.continuousAccum || (v.continuousAccum = new Map<DamageSource, number>())
      accum.set(source, (accum.get(source) || 0) + dmg)
      if (v.continuousTickAt === 0) v.continuousTickAt = this.now + CONTINUOUS_TICK * 1000
      return true
    }
    metric.attempts += 1
    let amount = opts.continuous ? Math.max(0, dmg) : Math.max(1, Math.round(dmg))
    if (amount <= 0) return false
    // 酸蚀减防：放大所有来源伤害（减防不是控制类，对 Boss 级同样全额生效）
    if (v.shredUntil > this.now && v.shredPct > 0) amount *= 1 + v.shredPct
    // 吸收（2026-09-04 用户重规整）：reflector 原投影扇区偏转保留，另按衔级被动吸收
    // 所受伤害——elite 30% / miniboss 40% / boss 50%（普通 0）；每次伤害事件独立掷随机。
    if (v.type === 'reflector') {
      const absorbRate = REFLECT_ABSORB_RATE[v.rank]
      if (absorbRate > 0 && this.random() < absorbRate) {
        metric.blocked += 1
        if (this.now >= v.capNoticeAt) {
          v.capNoticeAt = this.now + 200
          this.addText(v.x, v.y - v.r - 10, '吸收', '#90a4ae')
        }
        return false
      }
    }
    // 受击减伤（2026-09-26 脚本化相位图 / 词条「硬化」）：drMul 0.2 = 受伤 ×0.8。
    // **必须在限伤钳之前生效**：DAMAGE_CAP_RATIO 是"单次伤害 ≤ maxHp×ratio"的硬顶，
    // 若先钳后乘，超顶的伤害会被钳到 capValue 再乘，等于减伤被吃掉一部分；
    // 先乘后钳则减伤真实生效，且不会突破限伤上限。缺省 1（legacy 全部为 1，零变化）。
    const dr = v.drMul
    if (dr !== undefined && dr < 1) {
      amount = opts.continuous ? Math.max(0, amount * dr) : Math.max(1, Math.round(amount * dr))
    }
    const capRatio = DAMAGE_CAP_RATIO[v.rank]
    if (capRatio < 1) {
      const capValue = v.maxHp * capRatio
      if (amount > capValue) {
        amount = capValue
        this.metrics.damageCapHits += 1
        if (this.now >= v.capNoticeAt) {
          v.capNoticeAt = this.now + 500
          this.addText(v.x, v.y - v.r - 10, '限伤', '#ffd54a')
        }
      }
    }
    // Boss 每秒承伤上限（令牌桶）：单次限伤之上再限制单位时间总量，防止高射速
    // build 用"每秒几十次限伤"照样融化 Boss（试玩反馈"秒 Boss"）。桶容量 25%
    // maxHp 容忍爆发节奏（激光多段 tick、核弹连波不被整块吞掉），恢复 12%/s
    // 提供时长地板（开局满桶爆发 25%，之后持续压制至少 ~6s）。只限 boss 衔级：
    // miniboss 属分裂树，逐代加闸会把树型 Boss 战拖成马拉松。
    const dpsCap = BOSS_DPS_CAP_RATIO[v.rank]
    if (dpsCap < 1) {
      const bucketMax = v.maxHp * 0.25
      const regen = (v.maxHp * dpsCap) / 1000
      const lastAt = v.capWindowAt || this.now
      let charge = v.capWindowSum === undefined || v.capWindowSum < 0
        ? bucketMax
        : Math.min(bucketMax, v.capWindowSum + Math.max(0, this.now - lastAt) * regen)
      if (charge <= 0) {
        v.capWindowSum = 0
        v.capWindowAt = this.now
        this.metrics.bossDpsCapHits += 1
        if (this.now >= v.capNoticeAt) {
          v.capNoticeAt = this.now + 500
          this.addText(v.x, v.y - v.r - 10, '限伤', '#ffd54a')
        }
        return false
      }
      if (amount > charge) {
        amount = charge
        this.metrics.bossDpsCapHits += 1
        if (this.now >= v.capNoticeAt) {
          v.capNoticeAt = this.now + 500
          this.addText(v.x, v.y - v.r - 10, '限伤', '#ffd54a')
        }
      }
      charge -= amount
      v.capWindowSum = charge
      v.capWindowAt = this.now
    }
    const before = v.hp
    const actual = Math.min(before, amount)
    v.hp -= amount
    if (v.bossSkillPending) v.bossChargeDamage += actual
    metric.hits += 1
    metric.damage += actual
    const overkill = Math.max(0, amount - before)
    metric.overkill += overkill
    this.metrics.overkillDamage += overkill
    // 命中金币（落地 4 · 还原原版 Bug.hit 通道）：有效命中即发 coin_value，全屏
    // 共享 0.09s 节流（原版 hitCoinDelay 为类级静态字段）。击杀通道在 killVirus 分账，
    // 两者独立：持续伤害按 0.1s flush 仍只受此处节流约束，不会多发。
    // 2026-09-28 修复：命中通道漏乘 coin buff——「金币翻倍」道具此前只翻倍击杀零头。
    if (this.now >= this.hitCoinAt) {
      this.hitCoinAt = this.now + HIT_COIN_THROTTLE_MS
      const coin = hitCoinValue(this.level) * (this.buffActive('coin') ? 2 : 1)
      this.metrics.coinsEarned += coin
      this.runCoins += coin
    }
    // 伤害浮动数字已移除：数值膨胀后满屏白色小数字影响辨识，仅保留状态提示（限伤/打断等）
    if (v.hp <= 0) {
      metric.kills += 1
      if (v.type === 'explode' && !v.priming) {
        // 爆炸病毒：先蓄力预警，再自爆
        v.hp = 0
        v.priming = true
        v.primeTimer = EXPLODE_PRIME
        v.vx = 0
        v.vy = 0
      } else {
        this.killVirus(v)
      }
    }
    return true
  }

  // 爆炸病毒蓄力结束：自爆（范围内机体掉血），然后走正常死亡流程
  private detonate(v: Virus): void {
    v.priming = false
    const blastR = explodeRange(v.r, v.rank)
    this.boom(v.x, v.y, '#ff9248', 24)
    this.fx.rings.push({ x: v.x, y: v.y, r: 10, maxR: blastR, ttl: 0.3, maxTtl: 0.3, color: '#ff9248' })
    for (const ship of this.ships) {
      if (ship.downed || ship.dead) continue
      const dx = ship.x - v.x
      const dy = ship.y - v.y
      if (dx * dx + dy * dy < blastR * blastR) {
        // 2026-09-16 用户定稿：爆炸亡语 = 即死（无论剩几何生命条当场坠机）
        this.killShip(ship, 'explosion', v)
      }
    }
    this.killVirus(v)
  }

  private killVirus(v: Virus): void {
    // 幂等：同一病毒只结算一次死亡（金币/道具/分裂），防止 DoT/场地/炸弹等
    // 多伤害路径在同一帧内重复击杀导致重复分裂、重复发奖
    if (v.dead) return
    v.dead = true
    this.abilityStates.delete(v.id)
    v.hp = 0
    v.priming = false
    this.boom(v.x, v.y, VIRUS_DEFS[v.type].color, v.rank === 'boss' ? 30 : v.rank === 'miniboss' ? 20 : 12)
    audio.play(v.rank === 'boss' || v.rank === 'miniboss' || v.r >= 40 ? 'explode_big' : 'explode_small')

    const hasChildrenGate = v.splitLevel > 0
    // 亡语感染（2026-09-24 三次定稿）：技能影响的是分裂「数量」而非分裂「级数」——
    // 被感染个体本代按施放者口径份数分裂（血池 ×1.5 均分），级数链照旧逐代 −1；
    // **唯一例外 = 完全不能分裂的个体（splitLevel 0）被强制赋予一次分裂权利**，
    // 其子代若未被再次感染则彻底不能分裂（级数 0 不再 +1）。
    const inf = v.deathSpell
    const hasChildren = hasChildrenGate || (!!inf && v.splitLevel <= 0)
    const effCount = inf ? inf.count : v.splitCount
    // 提交 B：击杀金币查 APK coin_value 曲线（行 = 当前关卡号）
    const budget = Number.isFinite(v.coinBudget) ? v.coinBudget : coinValueOf(this.level)
    const baseAward = hasChildren ? Math.floor(budget / (effCount + 1)) : budget
    const coinMul = this.buffActive('coin') ? 2 : 1
    const total = baseAward * coinMul
    this.metrics.coinsEarned += total
    const pieces = Math.min(3, total)
    for (let i = 0; i < pieces; i++) {
      this.coinDrops.push({
        x: v.x + (this.random() - 0.5) * 20,
        y: v.y + (this.random() - 0.5) * 20,
        vy: 60,
        value: Math.floor(total / pieces) + (i === 0 ? total % pieces : 0),
      })
    }

    // 道具掉落（炸弹每局最多一次）
    if (this.random() < ITEM_DROP_RATE) {
      let kind: ItemKind
      if (!this.bombDropped && this.random() < BOMB_DROP_CHANCE) {
        kind = 'bomb'
        this.bombDropped = true
      } else {
        const kinds: ItemKind[] = ['coin', 'power', 'rate']
        kind = kinds[Math.floor(this.random() * kinds.length)]
      }
      this.itemDrops.push({ x: v.x, y: v.y, kind })
    }

// 分裂（所有病毒的基础特性）：子体血量分配与体型（2026-09-11 重构 v2 §1）。
    // 血量——split 型每子体 = floor(maxHp × 1.5 / splitCountOf)：每代总血量 = 1.5×
    // maxHp 均分共享（随分叉数 3/4/5/6 摊薄，二叉类型保持 1.0× 均分守恒）；
    // 与 splitFactor/splitTreeSlices 的威胁模型口径同源。2026-09-10 起核弹击杀
    // 不再豁免分裂（noDeathSpell 撤销）。
    if (hasChildren) {
      // 亡语感染（2026-09-24 二次定稿）：被分裂系技能标记的个体，本代死亡分裂 =
      // 施放者口径（份数 = deathSpell.count、血池按 split 型 ×1.5 均分）；子代类型
      // 保持自身、**不继承感染**（deathSpell 只作用于这一代，子代按原生亡语分裂）。
      const childHp = Math.max(1, (inf || v.type === 'split')
        ? Math.floor(v.maxHp * 1.5 / effCount)
        : Math.floor(v.maxHp / effCount))
      const childPool = Math.max(0, budget - baseAward)
      const nextRank = childRank(v.rank)
      // 子体半径 = virusRadiusForTier(tier−1) × ±8% 抖动（档差原则：体型层级驱动、
      // 每代严格降 1 档，不再用 ×0.82 + 衔级帽混合口径）——Boss 树 92.4→71.4→56.7→
      // 42→32.8→25.6 全链严格递减；抖动同种子可复现，AI/碰撞读实际半径，公平。
      const childR = Math.max(
        VIRUS_MIN_RADIUS,
        Math.round(virusRadiusForTier(this.W, Math.max(1, v.sizeTier - 1)) * (0.92 + this.random() * 0.16)),
      )
      for (let i = 0; i < effCount; i++) {
        // 子体中心至少间隔约两个子体直径，避免生成瞬间互相重叠成墙。
        const separation = childR * 1.8
        const angle = effCount === 2 ? (i === 0 ? Math.PI : 0) : (-Math.PI / 2 + i * Math.PI * 2 / effCount)
        const offsetX = Math.cos(angle) * separation
        const offsetY = Math.sin(angle) * separation
        const childBudget = Math.floor(childPool / effCount) + (i < childPool % effCount ? 1 : 0)
        this.spawnOrDefer(v.type, nextRank, {
          x: v.x + offsetX, y: v.y + offsetY, hp: childHp, r: childR,
          // 级数链照旧逐代 −1（感染只加数量不加级数）；强制分裂的 splitLevel 0
          // 个体子代钳 0——未被再次感染则彻底不能分裂（2026-09-24 三次定稿）
          split: Math.max(0, v.splitLevel - 1),
          lineageId: v.lineageId, coinBudget: childBudget,
          // 体型层级随代际降 1 级（Boss 树 6→5→4→3→2→1）；r 已由 tier 口径算出，
          // sizeTier 标签与实际半径同源（spawnVirus 对显式 r 不再二次抖动）。
          sizeTier: Math.max(1, v.sizeTier - 1),
          // 分裂代际 +1（Phase 4：横扫类机制按代际衰减，FAN_SWEEP_INHERIT_GEN）；
          // 展开保护 0.35s：出生帧不参与碰撞，贴脸杀父不再被子体瞬撞（可预警反制窗口）。
          generation: v.generation + 1,
          unfoldMs: SPLIT_CHILD_UNFOLD_MS,
        })
      }
    }

// 爆炸病毒的自爆在 detonate 中处理（蓄力后触发），此处只负责金币/道具/分裂
    // 孢子病毒：死亡留下吞噬子弹的孢子云（2026-09-10 起核弹击杀也照常留云）
    // 2026-09-04 用户重规整：云直径 = 本体半径 ×SPORE_CLOUD_RANK_R_MUL（无上限），
    // 持续 SPORE_CLOUD_TTL_RANK（普通 3s、精英+ 4s）
    if (v.type === 'spore') {
      this.clouds.push({
        x: v.x, y: v.y,
        r: Math.max(SPORE_CLOUD_R, Math.round(v.r * SPORE_CLOUD_RANK_R_MUL[v.rank])),
        until: this.now + SPORE_CLOUD_TTL_RANK[v.rank],
      })
    }

    // 连锁闪电：被标记的目标死亡时引爆闪电球，对周围病毒造成群体伤害。
    // 2026-09-28 修复（P3）：双机同带 w16 且锁同一目标时各自 map 各有一条同 id 标记，
    // 旧实现 break 只引爆第一台的那条——第二台的引爆伤害静默丢失。
    const marks: Array<{ ship: Ship; mark: ChainMark }> = []
    for (const ship of this.ships) {
      const mark = ship.wing.chainMarks.get(v.id)
      if (mark) {
        ship.wing.chainMarks.delete(v.id)
        marks.push({ ship, mark })
      }
    }
    for (const { mark } of marks) {
      if (mark.until > this.now) {
        this.boom(v.x, v.y, '#fff176', 14)
        this.fx.rings.push({ x: v.x, y: v.y, r: 10, maxR: mark.radius, ttl: 0.3, maxTtl: 0.3, color: '#fff176' })
        for (const o of this.viruses) {
          if (o === v || o.dead || o.priming || this.isPhased(o)) continue
          const mdx = o.x - v.x
          const mdy = o.y - v.y
          if (mdx * mdx + mdy * mdy < (mark.radius + o.r) * (mark.radius + o.r)) {
            this.damageVirus(o, mark.dmg, mark.source)
          }
        }
      }
    }
  }

  hitPlayer(ship: Ship, reason = 'collision', attacker?: Virus): void {
    if (ship.downed || ship.dead || this.now < ship.invincibleUntil || this.ended) return
    const ws = ship.wing
    // 圣光庇护：充能就绪时挡下病毒碰撞（不扣血），反击并弹开撞击者（仅本机携带时生效）
    if (attacker && !attacker.dead && ws.sanctuaryReady && ws.sanctuaryP) {
      weapons.triggerSanctuary(this, ship, ws, attacker, ws.sanctuaryP)
      return
    }
    ship.lives -= 1
    this.metrics.damageTaken += 1
    // 激光利刃：蓄力中受击，蓄力保留一半
    if (ws.bladeStillFor >= 0.25 && ws.bladeCharge > 0) ws.bladeCharge *= 0.5
    this.metrics.deathReason = reason
    this.metrics.deathsByReason[reason] = (this.metrics.deathsByReason[reason] || 0) + 1
    if (this.save.autopilot && !this.headless) {
      console.warn('[virus][auto]', {
        ship: ship.index,
        state: this.metrics.aiState, target: this.metrics.aiTarget, reason: this.metrics.aiReason,
        minClearance: this.metrics.aiMinClearance, deathReason: reason, seed: this.seed,
      })
    }
    this.boom(ship.x, ship.y, '#5ef2e0', 20)
    audio.play('hit')
    if (ship.lives <= 0) {
      if (this.ships.length > 1) {
        // 双人协作：命数耗尽进入待救，搭档 5s 内靠近可复活；双机同时倒下由 updateRescue 判负
        ship.downed = true
        ship.rescueUntil = this.now + COOP_REVIVE_WINDOW
        ship.tx = ship.x
        ship.ty = ship.y
        this.addText(ship.x, ship.y - 40, '待救援!', '#ff5b7f')
        audio.play('warning')
      } else {
        this.finish(false)
      }
      return
    }
    ship.invincibleUntil = this.now + 2000
  }

  // 爆炸刑亡转弯（2026-09-16 用户定稿）：爆炸病毒自爆接触即坠机——无论剩余生命条
  // 数量，一次命中直接 0 命进入坠亡/救援/判负结算（不逐条扣减）。与 hitPlayer 共用
  // 无敌窗口与圣光庇护判定（爆炸不是"穿透一切"的额外伤害源，仍可按常规窗口规避）。
  private killShip(ship: Ship, reason: string, attacker?: Virus): void {
    if (ship.downed || ship.dead || this.now < ship.invincibleUntil || this.ended) return
    const ws = ship.wing
    if (attacker && !attacker.dead && ws.sanctuaryReady && ws.sanctuaryP) {
      weapons.triggerSanctuary(this, ship, ws, attacker, ws.sanctuaryP)
      return
    }
    ship.lives = 0
    this.metrics.damageTaken += 1
    this.metrics.deathReason = reason
    this.metrics.deathsByReason[reason] = (this.metrics.deathsByReason[reason] || 0) + 1
    this.boom(ship.x, ship.y, '#ff9248', 20)
    audio.play('hit')
    if (this.ships.length > 1) {
      // 双人协作：即使坠机仍进待救，搭档 5s 内靠近可复活（复活恢复 1 命）
      ship.downed = true
      ship.rescueUntil = this.now + COOP_REVIVE_WINDOW
      ship.tx = ship.x
      ship.ty = ship.y
      this.addText(ship.x, ship.y - 40, '坠机!', '#ff5b7f')
      audio.play('warning')
    } else {
      this.finish(false)
    }
  }

  private updateDrops(dt: number): void {
    // 金币：实体化后自动飞向最近存活机体（共池，AI 不为金币改变路线）
    for (const c of this.coinDrops) {
      const tp = this.nearestShip(c.x, c.y)
      const dx = tp.x - c.x
      const dy = tp.y - c.y
      const d = Math.sqrt(dx * dx + dy * dy) || 1
      {
        const speed = 720
        c.x += (dx / d) * speed * dt
        c.y += (dy / d) * speed * dt
      }
      if (d < PLAYER_R + 8) {
        this.runCoins += c.value
        c.value = -1
        audio.play('coin')
      }
    }
    this.coinDrops = this.coinDrops.filter(c => c.value >= 0 && c.y < this.H + 20)

    // 道具：匀速下落，碰到任一存活机体生效（buff 为全场共享）
    for (const it of this.itemDrops) {
      it.y += 70 * dt
      for (const ship of this.ships) {
        if (ship.downed || ship.dead) continue
        const dx = it.x - ship.x
        const dy = it.y - ship.y
        if (dx * dx + dy * dy < (PLAYER_R + 12) * (PLAYER_R + 12)) {
          this.applyItem(it.kind, ship)
          it.y = this.H + 999
          break
        }
      }
    }
    this.itemDrops = this.itemDrops.filter(it => it.y < this.H + 20)
  }

  private applyItem(kind: ItemKind, ship: Ship = this.ships[0]): void {
    const def = ITEM_DEFS[kind]
    if (kind === 'bomb') {
      // 秒杀当前屏幕上所有病毒；被秒病毒仍正常分裂，子体不受影响
      this.boom(this.W / 2, this.H / 2, '#ffffff', 40)
      const targets = this.viruses.slice()
      for (const v of targets) {
        this.damageVirus(v, v.hp, 'bomb')
      }
      this.viruses = this.viruses.filter(v => v.hp > 0 || v.priming)
    } else {
      this.buffs[kind] = this.now + def.duration
    }
    this.addText(ship.x, ship.y - 30, def.name, def.color)
  }

  private buffActive(kind: ItemKind): boolean {
    const until = this.buffs[kind]
    return until !== undefined && until > this.now
  }

  private updateFx(dt: number): void {
    // 副武器部署物按机体独立清理（双人各一份）
    for (const ship of this.ships) {
      const ws = ship.wing
      if (ws.boostLine && ws.boostLine.until > this.now) this.metrics.boostlineCoverageSeconds += dt
      // 连锁闪电：主目标雷球持续灼烧（轮 9 机制层修复「本质单体」）
      // 主机（最大体型目标）在标记持续期间持续受到灼烧，使 w16 对单体/Boss 也有真实
      // DPS 地板；灼烧强度 burnScale 在 fireChain 内按孤立度预计算（群战链满时归零）。
      // 标记过期时清理；主机已死/已离场则跳过（死亡引爆在 killVirus 内单独结算）。
      for (const [id, mark] of ws.chainMarks) {
        if (mark.until <= this.now) { ws.chainMarks.delete(id); continue }
        if (mark.burn > 0) {
          const host = this.viruses.find(v => v.id === id && !v.dead && !v.priming && !this.isPhased(v))
          if (host) this.damageVirus(host, mark.burn * dt, mark.source, { continuous: true })
        }
      }
      ws.holes = ws.holes.filter(h => h.until > this.now)
      ws.fieldsA = ws.fieldsA.filter(f => f.until > this.now)
      if (ws.boostLine && ws.boostLine.until <= this.now) ws.boostLine = null
    }
    // 特效池衰减与清理（headless 下整体清空）；孢子云是玩法实体，留在这里按原口径过滤
    this.fx.update(dt)
    this.clouds = this.clouds.filter(c => c.until > this.now)
  }

  private addText(x: number, y: number, text: string, color: string): void {
    this.fx.addText(x, y, text, color)
  }

  private boom(x: number, y: number, color: string, count: number): void {
    this.fx.boom(x, y, color, count)
  }

  // 中途退出结算（2026-09-09 用户功能）：暂停返回主页/页面销毁前调用，把本局已获金币
  // 立即入账，不再等通关 finish。聚合口径与 finish 的 pendingCoins 一致（场上剩余
  // coinDrops 并入 runCoins），入账后清零——重复调用返回 0（onExit→onUnload 双触发幂等）。
  // ended 时返回 0：胜负已由 finish 通过 onEnd 结算，退出不再二次入账。
  settleRunCoins(): number {
    if (this.ended) return 0
    const pendingCoins = this.coinDrops.reduce((sum, coin) => sum + Math.max(0, coin.value), 0)
    if (pendingCoins > 0) {
      this.runCoins += pendingCoins
      this.metrics.coinsAutoCollected += pendingCoins
      this.coinDrops = []
    }
    const total = this.runCoins
    this.runCoins = 0
    return total
  }

  private finish(win: boolean): void {
    if (this.ended) return
    this.ended = true
    this.running = false
    if (!this.headless) console.log('[virus] finish, win=' + win)
    const pendingCoins = this.coinDrops.reduce((sum, coin) => sum + Math.max(0, coin.value), 0)
    if (pendingCoins > 0) {
      this.runCoins += pendingCoins
      this.metrics.coinsAutoCollected += pendingCoins
      this.coinDrops = []
    }
    // 提交 B：通关奖励 = 本关实际击杀总币 ×1.5（levelBonus 新口径；第二个参数由结算注入）
    const bonus = win ? levelBonus(this.level, this.metrics.coinsEarned) : 0
    this.runCoins += bonus
    try {
      this.cb.onEnd({ win, coins: this.runCoins - bonus, bonus, metrics: this.metrics, seed: this.seed })
      if (!this.headless) console.log('[virus] onEnd 完成')
    } catch (e) {
      console.error('[star-sweep] 结算回调异常', e)
      // headless / Web 环境没有 wx 命名空间，结算兜底安全守卫
      if (!this.headless && typeof wx !== 'undefined' && typeof wx.showToast === 'function') {
        wx.showToast({ title: '结算回调异常，请查看Console', icon: 'none' })
      }
    }
  }

  // 当前生效中的 buff/debuff（用于画布内倒计时条）
  activeBuffs(): BuffInfo[] {
    const buffs: BuffInfo[] = []
    const kinds: ItemKind[] = ['coin', 'power', 'rate']
    for (const k of kinds) {
      const until = this.buffs[k]
      if (until !== undefined && until > this.now) {
        buffs.push({
          name: ITEM_DEFS[k].name,
          color: ITEM_DEFS[k].color,
          percent: Math.max(0, Math.min(100, Math.round(((until - this.now) / ITEM_DEFS[k].duration) * 100))),
        })
      }
    }
    // 主机减速移入 activeDebuffs()（2026-09-24 负面状态条统一口径）
    return buffs
  }

  // 玩家主机（0 号机）负面状态条（2026-09-24 用户功能）：冻结 / 减速 / 磁吸牵引，
  // 与右上角增益倒计时条同款样式（render.ts renderHud）。
  // 百分比 = 剩余时间 / 本次施加时长——持续刷新型（寒霜光环 90ms 逐帧续期）恒接近满条，
  // 一次性长控（Boss 迟滞弹/寒霜弹）从满条正常衰减。
  activeDebuffs(): BuffInfo[] {
    const out: BuffInfo[] = []
    const ship = this.ships[0]
    if (!ship) return out
    const pct = (until: number, appliedAt: number | undefined, fallbackMs: number) => {
      const dur = Math.max(1, until - (appliedAt ?? until - fallbackMs))
      return Math.max(0, Math.min(100, Math.round(((until - this.now) / dur) * 100)))
    }
    if (this.now < ship.frozenUntil) {
      out.push({ name: '❄ 冻结', color: '#81d4fa', percent: pct(ship.frozenUntil, ship.frozenAppliedAt, FROST_FREEZE_MS) })
    }
    if (this.now < ship.slowUntil) {
      out.push({ name: '减速', color: '#7986cb', percent: pct(ship.slowUntil, ship.slowAppliedAt, SLOW_DURATION) })
    }
    if (this.now < (ship.pulledUntil ?? 0)) {
      // 磁吸牵引是刷新式持续效果：在拽期间恒满条
      out.push({ name: '磁吸牵引', color: '#f06292', percent: 100 })
    }
    return out
  }

  // ---------- 渲染 ----------
  // 绘制已整体拆到 render.ts（renderWorld）；这里只保留主循环入口
  private render(): void {
    renderWorld(this, this.ctx)
  }
}
