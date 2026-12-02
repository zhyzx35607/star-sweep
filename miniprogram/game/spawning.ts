// 关卡生成调度：波次铺排（四段/编队布点/串行增援）、病毒实例生成与同屏上限、延迟补刷。
// 从 world.ts 拆出（纯结构重构，方法体逐字搬运，this 换为传入的 world）；
// GameWorld 保留 startWave/spawnVirus/spawnOrDefer 同名委托供 update 管线与 tests 使用。
import { BOSS_ENCOUNTERS } from './bosses'
import {
  ALIVE_CAP, CHARGER_TICK, coinValueOf, defaultSizeTier, DEVOURER_TICK, effectiveSizeTier, FAN_CYCLE, FROST_CD, HEAL_TICK,
  MAGNET_ALIVE_CAP_BY_RANK,
  SPLIT_TREE_ONSCREEN_BUDGET,
  rankSplitLevel, splitCountOf, SUMMON_INTERVAL, TADPOLE_SPAWN, VIRUS_DEFS, VIRUS_MIN_RADIUS,
  virusHp, virusRadiusForTier, virusSizeSpeedMultiplier,
} from './config'
import { FINAL_LEVEL } from './levels'
import { formationPoint, isStreamFamily } from './formations'
import { MotionPath, SpawnEntry, VirusRank, VirusType } from './types'
import { initialAbilityState } from './virusAbilities'
import { DeferredSpawn } from './worldTypes'
import type { GameWorld } from './world'

/**
 * 把一批 entry 展开成绝对时间戳写入 world.spawnQueue。
 *
 * 2026-09-26：从 startWave 抽出，供「波次」与「脚本化相位图」两条路径共用——
 * 相位图只决定"什么时候往队列里塞什么"，展开与排序逻辑完全复用，
 * 因此执行层的 SPAWN_PER_FRAME / spawnAliveCapFor / deferredSpawns / MAX_ENTITIES
 * 四道闸门行为不变。
 */
export function scheduleEntries(world: GameWorld, spawns: readonly SpawnEntry[], baseAt: number): void {
    // 同一段内各编组并行错峰入场（独立起跑线），不同种类交错出现，
    // 不再是"一种全部出完才出下一种"的固定脚本。
    // 例外：count==1 且 gap≥2s 的 entry 是刻意的战中增援（Boss 护卫等），
    // gap 即入场延迟语义，串行累加保留节奏。
    let serialAt = baseAt
    // 侧翼坐标（2026-09-21 出怪复杂化）：出生点置于屏幕外缘（x<0 或 x>W），y 散布在
    // 屏内顶部带；初速度由 spawnVirus 按 flank 方向定（vx 指向场内）。入场期带
    // unfoldMs 0.6~1.0s 与顶部入口一致——显式 y∈场内的侧翼不能用 y<0 判入场期。
    const flankedPos = (side: 'left' | 'right', radius: number): { x: number; y: number; unfoldMs: number } => {
      const edgeGap = radius + 30 + world.random() * 90
      return {
        x: side === 'left' ? -edgeGap : world.W + edgeGap,
        y: radius + 20 + world.random() * world.H * 0.45,
        unfoldMs: 600 + world.random() * 400,
      }
    }
    for (let entryIndex = 0; entryIndex < spawns.length; entryIndex++) {
      const s = spawns[entryIndex]
      const rank = s.rank || 'normal'
      // 编队布点半径与实际出场半径同源：与 spawnVirus 同一体型推导（衔级下限 × 类型默认）
      const radius = virusRadiusForTier(world.W, effectiveSizeTier(s.type, rank, s.sizeTier), s.size ?? 1)
      // 侧翼与编队互斥（生成器不组合，此处兜底忽略）：编队的同帧阵型语义优先
      const side = s.flank !== undefined && !s.formation ? s.flank : undefined
      // 连续时间线（2026-09-23 漏怪重构）：lead = 本 entry 相对上一条 entry 起始的延迟，
      // 累加后驱动整条时间线（覆盖旧固定 380ms 等距）。缺省：战中增援（c1 且 gap>=2000）
      // 沿用 gap；其余沿用旧 380ms 节奏——旧生成器（纯 Boss / 200+ / 整百终局 / Boss 关）
      // 零变化，因为等距 380 累加 ≡ 旧绝对 now+200+380×idx。
      if (entryIndex > 0) {
        const lead = s.lead !== undefined ? s.lead
          : (s.count === 1 && s.gap >= 2000 ? s.gap : 380)
        serialAt += lead
      }
      let at = serialAt
      // 编队（除 stream 族纵队鱼贯外）成员同帧入场，按队形布点；散点保持原有逐只节奏
      const sameFrame = s.formation !== undefined && !isStreamFamily(s.formation)
      for (let i = 0; i < s.count; i++) {
        let x: number | undefined
        let y: number | undefined
        let unfoldMs: number | undefined
        let flankForAngle: 'left' | 'right' | undefined = side
        if (s.formation) {
          const p = formationPoint(world, s.formation, i, s.count, radius)
          x = p.x
          y = p.y
        } else if (side !== undefined) {
          const fp = flankedPos(side, radius)
          x = fp.x
          y = fp.y
          unfoldMs = fp.unfoldMs
        } else if (s.entry === 'corner') {
          // 上半屏顶角斜插入场（2026-09-23）：左上/右上顶角（x 出屏、y 出屏顶），初速对角内向；
          // 绝不从背后或下方入场（用户定稿）。unfoldMs 同顶部入口，给玩家反应时间。
          const fromLeft = world.random() < 0.5
          const g = radius + 20 + world.random() * 50
          x = fromLeft ? -g : world.W + g
          y = -g
          unfoldMs = 600 + world.random() * 400
          flankForAngle = fromLeft ? 'left' : 'right'
        } else if (s.entry === 'surround' || s.entry === 'alternate') {
          // 合围 / 左右交替（2026-09-26 出怪复杂化）：
          // surround = 组内按 i%3 分顶/左/右三路同时压上；alternate = 按奇偶左右横穿。
          // 两路侧翼都复用 flankedPos（y 落在上半屏带、x 出屏），**绝不从下方或背后入场**。
          // legacy 生成器不写这两个值，因此不会额外消费随机流（1-99 逐帧不变）。
          const lane = s.entry === 'surround' ? i % 3 : (i % 2 === 0 ? 1 : 2)
          if (lane !== 0) {
            const fs = lane === 1 ? 'left' : 'right'
            const fp = flankedPos(fs, radius)
            x = fp.x
            y = fp.y
            unfoldMs = fp.unfoldMs
            flankForAngle = fs
          }
        }
        world.spawnQueue.push({
          type: s.type, rank, at, hp: s.hp, split: s.split, size: s.size, sizeTier: s.sizeTier,
          x, y, flank: flankForAngle, unfoldMs,
          // 2026-09-26 脚本化相位图四维：随任务一起落到执行层，由 spawnVirus 消费。
          // legacy 各分支均不写这四个字段 → undefined → 1-99 行为逐字节不变。
          speedMul: s.speedMul, drMul: s.drMul, splitCount: s.splitCount, path: s.path,
        })
        if (!sameFrame) at += s.gap
      }
    }
    // spawnQueue 按入场时刻排序，保证并行 entry 的交错次序正确
    world.spawnQueue.sort((a, b) => a.at - b.at)
}

/** 波次路径入口：取第 index 波展开，并处理波次横幅。 */
export function startWave(world: GameWorld, index: number): void {
    const wave = world.levelConfig().waves[index]
    scheduleEntries(world, wave.spawns, world.now + 200)
    // Phase 9：L300 终局特别关的终局感横幅（波 1 预热「最终集结」，波 2 五 Boss「最终决战」）
    if (world.level === FINAL_LEVEL) {
      const lastIndex = world.levelConfig().waves.length - 1
      world.bannerText = index === lastIndex ? '最终决战 ♠ 病毒集群' : '终局 · 最终集结'
    } else {
      world.bannerText = `第 ${index + 1} / ${world.levelConfig().waves.length} 波`
    }
    world.bannerUntil = world.now + 1500
  }
// 编队布点由 formations.ts 统一提供（FORMATION_MATRIX 矩阵解析 + 确定性几何，旧五名与 v2 逐位一致）。

// 同屏病毒总数上限：非 Boss 血统受 ALIVE_CAP（防怪太多刷脸）；
  // Boss 分裂树按 SPLIT_TREE_ONSCREEN_BUDGET 封顶（2026-09-07：原 MAX_VIRUSES 512
  // 全量豁免是卡顿根因之一——真机实测 512 实体在合批渲染/LOD/逻辑合并后仍卡；树超
  // 预算的部分由 world.ts 的 Boss 受阻复活机制折算成本体血量代价（不硬扩同屏）。
  export function onscreenMax(world: GameWorld, lineageId: number): number {
    if (world.bossLineages.has(lineageId)) return SPLIT_TREE_ONSCREEN_BUDGET
    return ALIVE_CAP
  }

/** 场上「非 Boss 血统」且存活的病毒数（普通刷怪潮的实时计数）。
 *  用于 SPAWN_ALIVE_CAP 闸门——Boss 分裂树不计入，避免 Boss 战把刷怪潮闸门顶满。 */
export function aliveSwarmCount(world: GameWorld): number {
  let n = 0
  const bl = world.bossLineages
  for (const v of world.viruses) {
    if (!v.dead && !bl.has(v.lineageId)) n++
  }
  return n
}

export function spawnVirus(world: GameWorld, 
    type: VirusType,
    rank: VirusRank,
    opts: {
      x?: number; y?: number; hp?: number; r?: number; split?: number; sterile?: boolean
      lineageId?: number; summonerId?: number; coinBudget?: number; sizeTier?: number
      generation?: number; unfoldMs?: number; flank?: 'left' | 'right'; homing?: boolean
      summonerDepth?: number
      // 2026-09-26 脚本化相位图新增四维
      speedMul?: number; drMul?: number; splitCount?: number; path?: MotionPath
    } = {},
  ): boolean {
    const def = VIRUS_DEFS[type]
    // 体型层级：显式值（波次配置/分裂代际）优先，否则按类型默认（分裂系 4 / 标准 3 /
    // 小弱 2；split==0 即终叶再 −1 档），再与衔级下限取高（Boss=6、miniboss≥5、elite≥4）
    const sizeTier = effectiveSizeTier(type, rank, opts.sizeTier !== undefined
      ? opts.sizeTier
      : defaultSizeTier(type, opts.split === 0))
    let radius = opts.r !== undefined
      ? Math.max(VIRUS_MIN_RADIUS, opts.r)
      : virusRadiusForTier(world.W, sizeTier, 1)
    // 体型抖动 ±8%：同种病毒不再完全一个模子（Boss 衔级保持精确巨体；AI 读实际半径，公平）
    if (opts.r === undefined && rank !== 'boss') {
      radius = Math.max(VIRUS_MIN_RADIUS, Math.round(radius * (0.92 + world.random() * 0.16)))
    }
    const maxHp = opts.hp !== undefined ? opts.hp : virusHp(type, world.level, rank)
    const id = world.virusSeq++
    // 初速度方向：默认向下为主（顶部入场）；侧翼入场（2026-09-21 出怪复杂化）斜向偏下
    // （left → 右进、right → 左进），vx 恒指向场内，vy 向下（与顶部一致，后续
    // commonVirusMove 不重写 vx/vy）。2026-09-28 用户两次反馈「侧翼怪左右平移无威胁、
    // 病毒必须至少上下运动」：入射角 0.15~0.5 → 0.45~0.8 rad，纵向分量 15%~48% →
    // 43%~72% 基准速度，侧翼压上是明确的斜向下压，不再是横穿。
    const angle = opts.flank === 'left'
      ? 0.45 + world.random() * 0.35
      : opts.flank === 'right'
        ? Math.PI - 0.45 - world.random() * 0.35
        : Math.PI / 2 + (world.random() - 0.5) * 1.2
    const splitLevel = opts.split !== undefined ? opts.split : rankSplitLevel(rank)
    const rankSpeedMul = type === 'charger' && rank !== 'boss' ? 0.75 : 1
    const splitSpeedMul = type === 'charger' && rank !== 'boss' && splitLevel >= 2 ? 0.82 : 1
    // speedMul（2026-09-26 脚本化相位图 / 词条「疾行·迟缓」）：真实移速乘区，
    // 不入血量预算——它只改变单位时间内的压迫感，不改变这只怪的总血量。
    const speed = def.speed * virusSizeSpeedMultiplier(radius) * rankSpeedMul * splitSpeedMul * (0.85 + world.random() * 0.3) * (opts.speedMul ?? 1)
    // 血统归属：Boss 衔级自成一棵分裂树；其子体共享同一 lineageId。
    // 同屏总量上限优先保护普通分裂/召唤（防"怪太多刷脸"），Boss 子树保留全量机制。
    const lineageId = opts.lineageId !== undefined ? opts.lineageId : id
    if (rank === 'boss') world.bossLineages.add(lineageId)
    if (world.viruses.length >= onscreenMax(world, lineageId)) return false
    // 吸附病毒个体上限（2026-09-17 用户定稿）：按衔级 普通 5 / 精英 6 / 小Boss 7 /
    // Boss 10——同衔存活数到顶即 return false（spawnOrDefer / spawnQueue / deferred
    // 三条路径统一顺延重试，不静默丢弃；六只同衔磁吸体不再同时在场拉满全屏）。
    if (type === 'magnet') {
      let aliveMagnets = 0
      for (const mv of world.viruses) {
        if (mv.type === 'magnet' && mv.rank === rank && !mv.dead) aliveMagnets += 1
      }
      if (aliveMagnets >= MAGNET_ALIVE_CAP_BY_RANK[rank]) return false
    }
    world.viruses.push({
      id,
      type,
      rank,
      sizeTier,
      // 场外入场：普通病毒默认从屏幕上方之外出生（负 y），并带 ~0.6~1.0s 入场期；
      // 期间不参与碰撞/索敌（enteringUntil），给玩家反应时间。显式指定坐标（召唤/分裂/编队）不受影响。
      x: opts.x !== undefined ? opts.x : radius + world.random() * (world.W - radius * 2),
      y: opts.y !== undefined ? opts.y : -radius - 40 - world.random() * 120,
      vx: Math.cos(angle) * speed,
      vy: Math.abs(Math.sin(angle)) * speed,
      r: radius,
      baseRadius: radius,
      sizeScale: 1,
      hp: maxHp,
      maxHp,
      splitLevel,
      // splitCount 覆盖（2026-09-26）：SpuriousEntry.splitCount / 词条「繁育」可改每胎数量，
      // 缺省仍走 splitCountOf(type, rank)。SYNC: virusDemo.ts:880 spawnSplitChildren 自带
      // DEMO_SPLIT_COUNT 常量，改动 splitCountOf 口径时需同步。
      splitCount: opts.splitCount ?? splitCountOf(type, rank),
      generation: Math.max(0, opts.generation ?? 0),
      lineageId,
      coinBudget: opts.coinBudget !== undefined ? opts.coinBudget : coinValueOf(world.level),
      // 2026-09-26 新增：受击减伤与飞行路径。pathState 懒分配——只有非 straight 路径
      // 才会在首次求值时创建，直落路径零开销（每帧 if (!v.path) return 早退）。
      drMul: opts.drMul ?? 1,
      path: opts.path,
      bossSkillPending: false,
      bossWarningUntil: 0,
      bossRecoverUntil: 0,
      bossSkillWaiting: false,
      bossPhaseTwo: false,
      bossChargeDamage: 0,
      speed,
      dead: false,
      shieldOn: false,
      shieldUntil: 0,
      // 场外入场：普通病毒默认从屏幕上方之外出生（负 y），并带 ~0.6~1.0s 入场期；
      // 期间不参与碰撞/索敌（enteringUntil），给玩家反应时间。显式给定屏幕内坐标
      // （召唤/分裂/编队）不受影响；显式 y<0（屏幕外）仍保留入场期，避免编队
      // 刚飞出屏幕就立刻获得战斗判定（反馈：普通关刷怪"贴脸无反应时间"）。
      // unfoldMs（分裂子体展开保护，Phase 4）：显式优先，覆盖上述所有口径。
      enteringUntil: opts.unfoldMs !== undefined
        ? world.now + opts.unfoldMs
        : opts.y !== undefined && opts.y >= 0 ? 0 : world.now + 600 + world.random() * 400,
      phaseTimer: world.random() * FAN_CYCLE,
      actionTimer: type === 'tadpole'
        ? TADPOLE_SPAWN
        : type === 'charger'
          ? world.random() * CHARGER_TICK
          : type === 'frost'
            ? world.random() * FROST_CD
            : type === 'devourer'
              ? world.random() * DEVOURER_TICK
              : HEAL_TICK * (0.65 + world.random() * 0.35),
      skillTimer: BOSS_ENCOUNTERS[type]
        ? BOSS_ENCOUNTERS[type].cooldown * (0.6 + world.random() * 0.3)
        : SUMMON_INTERVAL,
      auraTimer: 0,
      shotTimer: 0,
      alerted: false,
      homing: opts.homing === true,
      priming: false,
      primeTimer: 0,
      dashUntil: 0,
      sterile: opts.sterile === true,
      summonerId: opts.summonerId,
      summonerDepth: opts.summonerDepth ?? 0,
      slowUntil: 0,
      slowPct: 0,
      dotDps: 0,
      dotUntil: 0,
      dotSource: 'dot',
      shredPct: 0,
      shredUntil: 0,
      orbCd: 0,
      rootedUntil: 0,
      knockUntil: 0,
      silenceUntil: 0,
      continuousAccum: null,
      continuousTickAt: 0,
      capNoticeAt: 0,
      capWindowAt: 0,
      capWindowSum: -1, // 令牌桶惰性满开局（-1 = 首次承伤时按满桶算）
      healWindowAt: 0,
      healWindowSum: -1, // 治疗接收桶惰性满开局（同上限伤桶口径）
      guardUntil: 0,
      abilityTargetX: 0,
      abilityTargetY: 0,
      fanLockAngle: 0,
      fanSweepAt: 0,
    })
    world.abilityStates.set(id, initialAbilityState(type, Math.floor(world.random() * 10000), world.now / 1000))
    return true
  }

export function spawnOrDefer(world: GameWorld, type: VirusType, rank: VirusRank, opts: DeferredSpawn['opts']): void {
    if (!spawnVirus(world, type, rank, opts)) {
      world.deferredSpawns.push({ type, rank, opts })
      world.metrics.deferredSpawns += 1
    }
  }
