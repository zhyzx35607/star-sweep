import { genLevel, genLevelTotalHp, levelHp, MAX_LEVEL } from '../miniprogram/game/levels'
import { WINGMAN_DEFS } from '../miniprogram/game/wingmen'
import { UPGRADE_MAX, WING_RATE_FULL, WING_TRACK_MAX } from '../miniprogram/game/config'
import { SAVE_VERSION } from '../miniprogram/game/save'
import { LevelConfig, SaveData } from '../miniprogram/game/types'
import { EndResult, GameWorld } from '../miniprogram/game/world'
import { CombatMetrics } from '../miniprogram/game/combat'
import { buildAt, EconBuild } from './econModel'

declare const process: { env: Record<string, string | undefined> }
declare const require: { main: unknown }
declare const module: unknown

const W = 375
const H = 700
const fakeCanvas = { requestAnimationFrame: () => 0, cancelAnimationFrame: () => undefined } as unknown as WechatMiniprogram.Canvas
const ctxStub: any = new Proxy({}, { get(_t, prop) { if (prop === 'canvas') return fakeCanvas; return () => undefined }, set() { return true } })
const RUNS = Math.max(1, Number(process.env.SIM_RUNS || 100))
const MAX_SECONDS = Math.max(30, Number(process.env.SIM_SECONDS || 360))
const STEP = Math.max(1, Number(process.env.SIM_FPS || 60))
// 模拟时间原点：start() 期间固定 Date.now() 到此常量，消除墙钟噪声（见 simulate() 注释）。
// 取 0：小数值时间原点的浮点舍入误差最小（ulp ~1e-13ms），轨迹最接近数学干净值；
// 大原点会重新引入舍入扰动（实测 origin=1e6 时 L20 固定种子出现 3/10 噪音败局，origin=0 为 0/10）。
const SIM_TIME_ORIGIN = 0
const AGENT = process.env.SIM_AGENT || (process.env.SIM_AUTOPILOT === '0' ? 'manual' : 'autopilot')
const AUTO = AGENT === 'autopilot'
// 双人协作：搭档机（TAS AI）携带 SIM_PARTNER 指定的副武器（须与玩家机不同）
const COOP = process.env.SIM_COOP === '1'
// SIM_ECON=1：养成等级用经济模型实算（econModel.buildAt），代替 1+floor(L/4.5) 经验公式
const ECON = process.env.SIM_ECON === '1'
// v11 冒烟：SIM_SQUAD=N 跑 N 人编队（2~10，默认 2）；roster 按已解锁池轮转，允许重复
const SIM_SQUAD = Math.max(2, Math.min(10, Math.round(Number(process.env.SIM_SQUAD) || 2)))

function partnerWeapon(weapon: string): string {
  const wanted = process.env.SIM_PARTNER
  if (wanted && wanted !== weapon && WINGMAN_DEFS.some(def => def.id === wanted)) return wanted
  const fallback = WINGMAN_DEFS.find(def => def.id !== weapon)
  return fallback ? fallback.id : 'w2'
}

function squadRosterFor(weapon: string, unlocked: Record<string, boolean>): string[] {
  const pool = WINGMAN_DEFS.filter(def => unlocked[def.id]).map(def => def.id)
  const ids = pool.length ? pool : WINGMAN_DEFS.map(def => def.id)
  const roster = [weapon]
  while (roster.length < SIM_SQUAD) roster.push(ids[roster.length % ids.length])
  return roster
}

function makeSave(level: number, weapon = 'w1', buildLevel = Math.max(1, 1 + Math.floor(level / 4.5)), explicitWingLevel?: number, explicitBuild?: EconBuild): SaveData {
  // 经验公式在后期严重低估真实玩家（L300 公式 67 级 vs 经济模型软段等级）；
  // SIM_ECON=1 时改用"打到这关实际买得起多少级"的经济快照。
  // Phase 7（V4FLASH）：四条线软增长至 2700——UPGRADE_MAX/WING_TRACK_MAX 现为 2700，
  // 下面的 clamp 对默认经验公式（≤67）与武器闸门（build 22）均无实际约束，行为不变。
  const econ = ECON ? buildAt(level) : null
  const powerLv = explicitBuild ? explicitBuild.power : (econ ? econ.power : Math.min(UPGRADE_MAX.power, Math.max(1, buildLevel)))
  const rateLv = explicitBuild ? explicitBuild.rate : (econ ? econ.rate : Math.min(UPGRADE_MAX.rate, Math.max(1, buildLevel)))
  const wingLv = explicitBuild ? explicitBuild.wingPower : explicitWingLevel === undefined
    ? (econ ? econ.wingPower : Math.min(50, buildLevel))
    // 显式 wing 等级按 WING_TRACK_MAX（现为 2700 软增长上限）封顶（旧 50 封顶是升级线
    // 上限 50 时代的遗留，附录 A 七快照需要 60/90/100 档）；默认分支的 50 封顶保持不变（经验公式口径）
    : Math.min(WING_TRACK_MAX, Math.max(1, explicitWingLevel))
  const wingRateLv = explicitBuild ? explicitBuild.wingRate : (econ ? econ.wingRate : wingLv)
  const wingUnlocked: Record<string, boolean> = {}
  for (const def of WINGMAN_DEFS) wingUnlocked[def.id] = level >= def.unlockLevel
  if (WINGMAN_DEFS.some(def => def.id === weapon)) wingUnlocked[weapon] = true
  else weapon = 'w1'
  const partner = partnerWeapon(weapon)
  if (COOP) wingUnlocked[partner] = true
  // v13：共享双线（wingPower/wingRate）——全库 17 把共用一个等级，一次升级全库 +1
  return {
    saveVersion: SAVE_VERSION, coins: 0, cheatCoins: 0, level,
    power: powerLv,
    rate: rateLv, life: 3, cheat: false,
    autopilot: AUTO, autoNext: false, autoRestart: false,
    wingPower: Math.min(WING_TRACK_MAX, Math.max(1, wingLv)),
    // 强度线满级 WING_RATE_FULL（36）
    wingRate: Math.min(WING_RATE_FULL, Math.max(1, wingRateLv)),
    wingUnlocked, wingSelected: weapon, muted: true,
    coop: COOP, wingPartner: partner,
    squadSize: COOP ? SIM_SQUAD : 1,
    squadRoster: COOP ? squadRosterFor(weapon, wingUnlocked) : undefined,
  }
}

export interface SimResult {
  level: number; seed: number; outcome: 'win' | 'lose' | 'timeout'; seconds: number
  deaths: number; coins: number; autoCoins: number; deferredSpawns: number
  damageTaken: number; deathReason: string
  aiDodges: number
  aiRescueFrames: number
  // 2026-09-11 编队协同：占用目标去重数累计 / 协同决策帧数（单人恒 0）
  aiSpreadSum: number
  aiSpreadFrames: number
  revives: number
  metrics: CombatMetrics
  controlSeconds: number
  overkillDamage: number
  peakAlive: number
  // Boss 衔级有效承伤（不含过量伤害；经 world.damageVirus 统一入口统计，world.ts:969）
  bossDamage: number
  // Boss 在场且可参与战斗的累计秒数（排除场外入场期 enteringUntil）
  bossAliveSeconds: number
  // Boss 有效 DPS = bossDamage / bossAliveSeconds（非 Boss 关为 0）
  bossDps: number
  // Phase 5 Boss 战口径：每只 Boss（rank==='boss'）的可战斗存活秒数（入场完成 → 死亡）
  bossSurvivals: number[]
  // Phase 5 Boss 战口径：Boss 战窗口 = 首只 Boss 可战斗 → 末只 Boss 死亡（秒）
  bossWindow: number
  // Phase 5 Boss 战口径：有效承伤按目标分桶——Boss 分裂树子体（boss 血统非 boss 衔级）
  treeDamage: number
  // Phase 5 Boss 战口径：其他目标（护卫/预热/普通波非 Boss 血统）
  otherDamage: number
  agent: 'manual' | 'autopilot'
}

export interface SimOpts {
  // 逐伤害来源计数（tools 侧对照用）：按 world.damageVirus 的 source 字符串
  // 累计有效承伤（HP 净减少，同 bossDamage 口径）；不传则不启用，运行时零开销。
  countBySource?: Record<string, number>
  // 2026-09-16 深度档案对照：禁用副武器（主武 solo）。构造后清空 wingUnlocked，
  // 引擎 updateWingman 走「未解锁」分支，副武整局不开火；主武不受影响。
  disableWing?: boolean
  // 2026-09-16 深度档案对照：拦截主武器伤害（副武 solo）。source==='main' 的
  // damageVirus 结算整体跳过（等效主炮空射），其余来源照常。
  disableMain?: boolean
}

export function simulate(level: number, seed: number, weapon = 'w1', buildLevel = Math.max(1, 1 + Math.floor(level / 4.5)), wingLevel?: number, levelOverride?: LevelConfig, explicitBuild?: EconBuild, opts?: SimOpts): SimResult {
  const save = makeSave(level, weapon, buildLevel, wingLevel, explicitBuild)
  if (opts?.disableWing) save.wingUnlocked = {} // 主武 solo：整局不开副武
  let endResult: EndResult | undefined
  const world: any = new GameWorld(fakeCanvas, ctxStub, W, H, level, save, {
    onPauseRequest: () => undefined,
    onEnd: (r: EndResult) => { endResult = r },
  }, 44, seed, { headless: true })
  if (levelOverride) world.levelCfgCache = levelOverride
  // Boss 有效 DPS 埋点（仅 tools 侧包装，不改运行时）：在统一伤害入口 damageVirus
  // 外层累计 boss 衔级病毒的有效承伤（HP 净减少，不含过量伤害；治疗造成的负增量不计）。
  // Phase 5：同口径按目标血统分桶（Boss 分裂树子体 vs 护卫/其他），供 Boss 战报告。
  let bossDamage = 0
  let treeDamage = 0
  let otherDamage = 0
  const simOpts = opts
  const origDamageVirus = world.damageVirus.bind(world)
  world.damageVirus = (v: any, dmg: number, source: any, damageOpts?: any) => {
    if (simOpts?.disableMain && source === 'main') return 0 // 副武 solo：主炮空射
    const track = v && !v.dead && v.hp > 0
    const before = track ? v.hp : 0
    const r = origDamageVirus(v, dmg, source, damageOpts)
    if (track) {
      const applied = before - Math.max(0, v.hp)
      if (applied > 0) {
        if (v.rank === 'boss') bossDamage += applied
        else if (world.bossLineages.has(v.lineageId)) treeDamage += applied
        else otherDamage += applied
        if (simOpts && simOpts.countBySource && typeof source === 'string') {
          simOpts.countBySource[source] = (simOpts.countBySource[source] || 0) + applied
        }
      }
    }
    return r
  }
  // 固定种子可复现性（AGENTS.md「关卡生成」）：start() 用墙钟 Date.now() 初始化世界时钟
  // （world.ts:183-184），大数值时间原点（≈1.8e12 ms，ulp≈2.4e-4 ms）的浮点舍入随墙钟低位
  // 变化，扰动逐帧 <= 比较并经 AI 决策混沌放大，导致同种子跨进程结果漂移（实测 L250
  // seed4 在 35.9s / 39.8s 两种轨迹间跳动）。这里在 start() 期间把 Date.now 固定为常量，
  // 世界时钟原点归一；之后 sim 逐帧手动驱动 world.now，update 路径不再读墙钟（仅 loop()
  // 读，headless 下 loop 只执行一次）。仅 tools 侧临时补丁，真实运行时不受影响。
  const realDateNow = Date.now
  Date.now = () => SIM_TIME_ORIGIN
  try {
    world.start()
  } finally {
    Date.now = realDateNow
  }
  const stepMs = 1000 / STEP
  const maxMs = MAX_SECONDS * 1000
  let elapsed = 0
  let bossAliveSeconds = 0
  const startedAt = world.now as number
  // Phase 5：逐只 Boss 存活跟踪（入场完成 → 死亡/移除），死亡即离开 viruses 数组
  // （combatFlow handleBulletHits 过滤），故每帧扫描并记录失踪转换。
  const bossTracks = new Map<number, { type: string; combatAt: number; deadAt: number }>()
  while (!endResult && elapsed < maxMs) {
    elapsed += stepMs
    world.now = startedAt + elapsed
    if (!AUTO) {
      // Restricted manual proxy: continuous touch-like movement, no teleport or AI dodge.
      world.tx = W * (0.5 + 0.32 * Math.sin(elapsed / 1700))
      world.ty = H * (0.76 + 0.08 * Math.sin(elapsed / 2300))
    }
    world.update(stepMs / 1000)
    // Boss 在场且已过场外入场期（enteringUntil 内不参与碰撞/锁定，见 combatFlow.ts:232）
    if ((world.viruses as Array<{ rank: string; dead: boolean; hp: number; enteringUntil: number }>)
      .some(v => v.rank === 'boss' && !v.dead && v.hp > 0 && v.enteringUntil <= world.now)) {
      bossAliveSeconds += stepMs / 1000
    }
    const seen = new Set<number>()
    for (const v of world.viruses as Array<{ id: number; type: string; rank: string; dead: boolean; enteringUntil: number }>) {
      if (v.rank !== 'boss') continue
      seen.add(v.id)
      let track = bossTracks.get(v.id)
      if (!track) {
        track = { type: v.type, combatAt: -1, deadAt: -1 }
        bossTracks.set(v.id, track)
      }
      if (track.combatAt < 0 && !v.dead && v.enteringUntil <= world.now) track.combatAt = elapsed
      if (track.deadAt < 0 && v.dead) track.deadAt = elapsed
    }
    for (const [id, track] of bossTracks) {
      if (track.deadAt < 0 && !seen.has(id)) track.deadAt = elapsed
    }
  }
  const metrics = world.metrics
  // 双人：命数消耗按两机合计（倒地后复活回到 1 条命，这里只统计净消耗）
  const deaths = (world.ships as Array<{ lives: number; maxLives: number; dead: boolean }>)
    .reduce((n, s) => n + (s.maxLives - s.lives), 0)
  // Phase 5：逐只 Boss 存活时间与 Boss 战窗口（未入场/未死亡按整场兜底）
  const bossSurvivals: number[] = []
  let firstCombat = Infinity
  let lastDeath = 0
  for (const track of bossTracks.values()) {
    if (track.combatAt < 0) continue
    const deadAt = track.deadAt >= 0 ? track.deadAt : elapsed
    bossSurvivals.push(Math.round((deadAt - track.combatAt) / 100) / 10)
    if (track.combatAt < firstCombat) firstCombat = track.combatAt
    if (deadAt > lastDeath) lastDeath = deadAt
  }
  bossSurvivals.sort((a, b) => a - b)
  const bossWindow = bossSurvivals.length ? Math.round((lastDeath - firstCombat) / 100) / 10 : 0
  return {
    level, seed, outcome: endResult ? (endResult.win ? 'win' : 'lose') : 'timeout',
    seconds: Math.round(elapsed / 100) / 10, deaths,
    coins: metrics.coinsEarned, autoCoins: metrics.coinsAutoCollected,
    deferredSpawns: metrics.deferredSpawns, damageTaken: metrics.damageTaken,
    aiDodges: metrics.aiDodges,
    aiRescueFrames: metrics.aiRescueFrames,
    aiSpreadSum: metrics.aiSpreadSum,
    aiSpreadFrames: metrics.aiSpreadFrames,
    revives: metrics.revives,
    deathReason: metrics.deathReason || (endResult ? '' : 'timeout'),
    metrics,
    controlSeconds: metrics.controlSeconds,
    overkillDamage: metrics.overkillDamage,
    peakAlive: metrics.peakAlive,
    bossDamage: Math.round(bossDamage),
    bossAliveSeconds: Math.round(bossAliveSeconds * 10) / 10,
    bossDps: bossAliveSeconds > 0 ? Math.round(bossDamage / bossAliveSeconds) : 0,
    bossSurvivals,
    bossWindow,
    treeDamage: Math.round(treeDamage),
    otherDamage: Math.round(otherDamage),
    agent: AUTO ? 'autopilot' : 'manual',
  }
}

// 与 tests.ts 的 L20 回归闸门共用同一种子序列（tests.ts:1742 硬编码同一公式）
export function seedsFor(level: number, runs = RUNS): number[] {
  return Array.from({ length: runs }, (_, i) => ((level * 2654435761 + i * 1013904223) >>> 0))
}

export function medianOf(sorted: number[]): number {
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : 0
}

// 近邻秩 P95：小样本（如 10 轮）取接近 95 分位的有序元素
export function p95Of(sorted: number[]): number {
  return sorted.length ? sorted[Math.min(sorted.length - 1, Math.ceil(sorted.length * 0.95) - 1)] : 0
}

if (require.main === module) {
  // 默认只跑 1~MAX_LEVEL（300）；设置 SIM_ENDLESS=1 时开放 301+ 无尽关卡冒烟
  // （301 起由表/×1.02 曲线支撑，clamp 300 主池仍在生成层按 300 封顶语义工作）
  const levelCap = process.env.SIM_ENDLESS ? 99999 : MAX_LEVEL
  const levels = (process.env.SIM_LEVELS || '1,5,10,20,30,40,50,60,70,80,90,100')
    .split(',').map(Number).filter(n => n > 0 && n <= levelCap)
  let total = 0
  for (const level of levels) {
    const results = seedsFor(level).map(seed => simulate(level, seed, process.env.SIM_WEAPON || 'w1'))
    const wins = results.filter(r => r.outcome === 'win').length
    total += results.length
    const durations = results.filter(r => r.outcome !== 'timeout').map(r => r.seconds).sort((a, b) => a - b)
    const median = medianOf(durations)
    const p95 = p95Of(durations)
    const outcomes: Record<string, number> = {}
    const deathReasons: Record<string, number> = {}
    for (const r of results) {
      outcomes[r.outcome] = (outcomes[r.outcome] || 0) + 1
      for (const [reason, count] of Object.entries(r.metrics.deathsByReason)) {
        deathReasons[reason] = (deathReasons[reason] || 0) + count
      }
    }
    const budget = genLevelTotalHp(genLevel(level))
    // bossDps 仅 Boss 关（每 5 关）输出：多轮取有效 DPS 均值，无 Boss 在场则为 0
    const bossDps = level % 5 === 0
      ? Math.round(results.reduce((n, r) => n + r.bossDps, 0) / results.length)
      : 0
    const spreadFrames = results.reduce((n, r) => n + r.aiSpreadFrames, 0)
    const spreadAggregate = spreadFrames > 0 ? (results.reduce((n, r) => n + r.aiSpreadSum, 0) / spreadFrames).toFixed(2) : '-'
  console.log(`L${level}: ${wins}/${results.length} win  median=${median}s  p95=${p95}s  budget=${Math.round(levelHp(level))} actualHp=${Math.round(budget)} deaths=${results.reduce((n, r) => n + r.deaths, 0)} dodges=${results.reduce((n, r) => n + r.aiDodges, 0)} rescue=${results.reduce((n, r) => n + r.aiRescueFrames, 0)} revives=${results.reduce((n, r) => n + r.revives, 0)} spread=${spreadAggregate} peakAlive=${results.reduce((n, r) => Math.max(n, r.peakAlive), 0)} coins=${results.reduce((n, r) => n + r.coins, 0)} deferred=${results.reduce((n, r) => n + r.deferredSpawns, 0)}${level % 5 === 0 ? ` bossDps=${bossDps}` : ''} outcomes=${JSON.stringify(outcomes)} deathReasons=${JSON.stringify(deathReasons)}`)
  }
  console.log(`runs=${total} fps=${STEP} autopilot=${AUTO} weapon=${process.env.SIM_WEAPON || 'w1'} coop=${COOP ? 1 : 0} econ=${ECON ? 1 : 0}`)
}
