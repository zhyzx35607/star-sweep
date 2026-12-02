// 脚本化相位图（2026-09-26 出怪重构）
// ---------------------------------------------------------------------------
// 把「固定 4 波」升级为「相位 DAG + 运行时触发」：相位之间可并行、可错峰、可按
// 场上态势（清场 / 存活数 / Boss 血量）响应式推进，而总血量预算仍然严格守恒。
//
// 设计边界（务必遵守）：
//   1. 本文件**不 import levels.ts**。levels.ts 会 import 本文件的 genScript，
//      若反向 import 会形成运行时循环依赖。所有关卡侧输入由 levels.ts 算好后
//      经 ScriptCtx 传入（与既有 GenCtx 同构）。
//   2. 触发条件只「门控时间」，永不「门控预算」——见 ScriptTriggerSet.deadlineMs。
//   3. 一切随机只来自 ctx.rand（SeededRandom），不碰 Math.random。
//   4. waves 是脚本的静态投影，保持既有执行层（spawnQueue 绝对时间戳）不变。

import { FORMATION_MATRIX, isRingFamily, isStreamFamily } from './formations'
import { threatScore } from './wingmen'
import type {
  LevelConfig, ScriptGroup,
  ScriptPhase, ScriptTrigger, ScriptTriggerSet, SpawnEntry, SpawnScript,
  VirusRank, VirusType, WaveConfig,
} from './types'

// ─────────────────────────────────────────────────────────────────────────────
// 0. 规模护栏：防止表配错把一关刷爆（生成期校验，见 inspectScript）
// ─────────────────────────────────────────────────────────────────────────────
export const SCRIPT_LIMITS = {
  maxPhases: 12,
  maxGroupsPerPhase: 8,
  maxTotalGroups: 40,
  maxCountPerGroup: 24,
} as const

// 时间标尺：相位推进的死线与错峰都以此为基准
const BEAT_MS = 4200

// ─────────────────────────────────────────────────────────────────────────────
// 1. 整数最大余额法（Hamilton）——预算守恒的地基
//    既有 levels.ts 之所以需要 ±8% 容差，纯粹是逐 entry 各自 Math.round 的累积误差。
//    改为「先分整数池、再派生单只血量」后，Σ 严格等于 total。
// ─────────────────────────────────────────────────────────────────────────────
export function apportion(total: number, weights: readonly number[]): number[] {
  const n = weights.length
  if (n === 0) return []
  const ws = weights.map(w => (Number.isFinite(w) ? Math.max(0, w as number) : 0))
  const sum = ws.reduce((a, b) => a + b, 0)
  if (sum <= 0) {
    // 权重全零：均分，余数前置（确定性）
    const base = Math.floor(total / n)
    const rest = total - base * n
    return ws.map((_, i) => base + (i < rest ? 1 : 0))
  }
  const raw = ws.map(w => (total * w) / sum)
  const base = raw.map(Math.floor)
  const rest = total - base.reduce((a, b) => a + b, 0)
  // 小数部分降序发 1；同分按 index 升序 —— 确定性 tie-break，与遍历顺序无关
  const order = raw
    .map((r, i) => ({ i, frac: r - Math.floor(r) }))
    .sort((a, b) => b.frac - a.frac || a.i - b.i)
  for (let k = 0; k < rest && k < n; k++) base[order[k].i] += 1
  return base
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. 三层预算分配：相位 → 分支 → 组
// ─────────────────────────────────────────────────────────────────────────────
export interface BudgetAlloc {
  /** key = `${phaseId}/${branchId}/${groupId}`（repeat 时为 `${phaseId}#${iter}/...`） */
  table: Record<string, number>
  /** Σ table，恒等于传入的 total */
  total: number
}

export function assignBudget(phases: readonly ScriptPhase[], total: number): BudgetAlloc {
  const table: Record<string, number> = {}
  // 相位层：repeat 相位按 share × times 预留
  const phaseW = phases.map(p => Math.max(0, p.share) * (p.repeat?.times ?? 1))
  const phasePools = apportion(total, phaseW)

  for (let pi = 0; pi < phases.length; pi++) {
    const p = phases[pi]
    const times = Math.max(1, Math.round(p.repeat?.times ?? 1))
    const iterPools = times > 1 ? apportion(phasePools[pi], new Array(times).fill(1)) : [phasePools[pi]]
    for (let it = 0; it < times; it++) {
      const pool = iterPools[it]
      const branchPools = apportion(pool, p.branches.map(b => Math.max(0, b.share)))
      for (let bi = 0; bi < p.branches.length; bi++) {
        const b = p.branches[bi]
        const groupPools = apportion(branchPools[bi], b.groups.map(g => Math.max(0, g.share)))
        for (let gi = 0; gi < b.groups.length; gi++) {
          const g = b.groups[gi]
          const key = times > 1 ? `${p.id}#${it}/${b.id}/${g.id}` : `${p.id}/${b.id}/${g.id}`
          table[key] = groupPools[gi]
        }
      }
    }
  }
  return { table, total }
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. 组 → SpawnEntry（含取整除不尽的守恒处理）
// ─────────────────────────────────────────────────────────────────────────────
export interface GroupEmit {
  entries: SpawnEntry[]
  /** 未能整除的余量，结转到下一组（保证总量不丢） */
  carry: number
}

/**
 * 把一组的血量池展开成 entry。
 * - 非编队组：取整除不尽时拆成两条 entry（{count-rest, hp} + {count:rest, hp+1}），
 *   与既有 scatterEntry 拆组语义同构，天然融入连续漏怪节奏。
 * - 编队组：成员必须同血同帧，无法拆分，改为 floor + 余量结转。
 */
export function groupToEntries(g: ScriptGroup, poolIn: number): GroupEmit {
  const count = Math.max(1, Math.min(SCRIPT_LIMITS.maxCountPerGroup, Math.round(g.count)))
  const pool = Math.max(count, poolIn) // 至少保证每只 1 血
  const hpEach = Math.max(1, Math.floor(pool / count))
  const rest = pool - hpEach * count

  const common: SpawnEntry = {
    type: g.type,
    count,
    gap: g.gapMs,
    hp: hpEach,
  }
  if (g.rank && g.rank !== 'normal') common.rank = g.rank
  if (g.sizeTier !== undefined) common.sizeTier = g.sizeTier
  if (g.split !== undefined) common.split = g.split
  if (g.legacyPhase) common.phase = g.legacyPhase
  if (g.formation) common.formation = g.formation
  if (g.flank) common.flank = g.flank
  if (g.entry) common.entry = g.entry
  if (g.path) common.path = g.path
  if (g.speedMul !== undefined) common.speedMul = g.speedMul
  if (g.drMul !== undefined) common.drMul = g.drMul
  if (g.splitCount !== undefined) common.splitCount = g.splitCount
  if (g.threatMul !== undefined) common.threatMul = g.threatMul
  if (g.leadMs) common.lead = g.leadMs

  // 编队：成员同血同帧，不拆分
  if (g.formation) return { entries: [common], carry: rest }

  if (rest > 0 && count - rest > 0) {
    const head: SpawnEntry = { ...common, count: count - rest, hp: hpEach }
    const tail: SpawnEntry = { ...common, count: rest, hp: hpEach + 1 }
    return { entries: [head, tail], carry: 0 }
  }
  return { entries: [common], carry: rest }
}

// ─────────────────────────────────────────────────────────────────────────────
// 4. 静态投影：脚本 → LevelConfig.waves
//    相位按数组顺序（= 拓扑序）一一映射为波；组展开为 entry。
//    保留 waves 是为了让既有测试与执行层（spawnQueue 绝对时间戳）零改动。
// ─────────────────────────────────────────────────────────────────────────────
/**
 * 逐相位展开 entry（运行时解释器与静态投影共用同一份结果）。
 *
 * 共用的意义：保证「Director 实际放出的怪」与「waves 投影」逐字节一致，
 * 于是既有读 cfg.waves 的测试依然能验证运行时行为。
 */
export function scriptPhaseEntries(script: SpawnScript): SpawnEntry[][] {
  const out: SpawnEntry[][] = []
  let carry = 0
  // 用持有对象而非裸变量：裸变量在闭包内赋值会被 TS 控制流收窄成 never
  const tail: { last: SpawnEntry | null } = { last: null }

  for (const p of script.phases) {
    const times = Math.max(1, Math.round(p.repeat?.times ?? 1))
    const list: SpawnEntry[] = []
    for (let it = 0; it < times; it++) {
      for (const b of p.branches) {
        for (const g of b.groups) {
          const key = times > 1 ? `${p.id}#${it}/${b.id}/${g.id}` : `${p.id}/${b.id}/${g.id}`
          const r = groupToEntries(g, (script.budgetTable[key] ?? 0) + carry)
          carry = r.carry
          // Boss 错峰：组内第 k 只经 leadMs/staggerMs 表达，scheduleEntries 串行累加
          for (const e of r.entries) {
            list.push(e)
            tail.last = e
          }
        }
      }
    }
    out.push(list)
  }

  // 末尾残余（编队组无法拆分导致，量级 < count）。
  // 不能直接 `last.hp += carry` —— hp 是**每只**的血量，加 carry 会变成加 carry×count，
  // 凭空造出血量（2026-09-26 实测 L2 因此偏差 0.23%）。
  // 正确做法沿用 groupToEntries 的整数技巧：找一条非编队 entry 拆成
  // {count-δ, hp} + {δ, hp+1}，总量恰好 +δ。编队成员必须同血同帧无法这样拆。
  if (carry > 0) {
    let done = false
    for (let pi = out.length - 1; pi >= 0 && !done; pi--) {
      const list = out[pi]
      for (let ei = list.length - 1; ei >= 0; ei--) {
        const e = list[ei]
        if (e.formation) continue
        const c = e.count ?? 1
        const h = e.hp ?? 1
        if (c > carry) {
          list.splice(ei, 1, { ...e, count: c - carry, hp: h }, { ...e, count: carry, hp: h + 1 })
          done = true
          break
        }
      }
    }
    // 兜底（倒着找不到可拆的非编队 entry，例如整关只剩编队组）：
    // 补一条 count=1 的散兵，血量恰为 carry —— 仍然严格守恒。
    // 2026-09-28 修复：散兵继承参照 entry 的衔级/分裂深度/体型等全部字段（旧实现
    // 只带 type/count/hp/gap——elite 组的结转尾巴会变成 normal 衔级 + 缺省 split 2，
    // 衔级与代际 EHP 双双失真）；formation 必须剥掉（count=1 的编队名非法）。
    if (!done && tail.last) {
      const { formation: _drop, ...inherit } = tail.last
      out[out.length - 1].push({ ...inherit, count: 1, hp: carry })
    }
  }
  return out
}

export function compileScriptToWaves(script: SpawnScript): WaveConfig[] {
  return scriptPhaseEntries(script).map(spawns => ({ spawns }))
}

/** 脚本总血量（从预算表直接求和，用于守恒断言） */
export function genScriptTotalHp(script: SpawnScript): number {
  let t = 0
  for (const k of Object.keys(script.budgetTable)) t += script.budgetTable[k]
  return t
}

/** 投影后的实际总血量（与 levels.genLevelTotalHp 同口径） */
export function compiledTotalHp(waves: readonly WaveConfig[]): number {
  let t = 0
  for (const w of waves) for (const s of w.spawns) t += (s.hp ?? 0) * s.count
  return t
}

// ─────────────────────────────────────────────────────────────────────────────
// 5. 脚本体检（供 spawnScriptLab / 测试使用）
// ─────────────────────────────────────────────────────────────────────────────
export interface ScriptReport {
  level: number
  phaseCount: number
  groupCount: number
  distinctTypes: number
  /** |实际 - 预算| / 预算，期望 ≈ 0 */
  budgetError: number
  bossCount: number
  /** 威胁负载 Σ threatScore(type)×count×threatMul（threatMul 的落地点：只记账不落实体） */
  threatLoad: number
  /** 命中的花样维度计数（入场 / 路径 / 移速 / 威胁 / EHP 类） */
  flavor: { entry: number; path: number; speed: number; threat: number; ehp: number }
  /** 含 Boss 的相位序号（用于 bossLast 校验） */
  bossPhases: number[]
  /** 拓扑序上最后一个含非 Boss 组的相位序号（-1 = 无非 Boss） */
  lastNonBossPhase: number
}

export function inspectScript(script: SpawnScript): ScriptReport {
  let groupCount = 0
  let bossCount = 0
  let threatLoad = 0
  const flavor = { entry: 0, path: 0, speed: 0, threat: 0, ehp: 0 }
  const types = new Set<VirusType>()
  const bossPhases: number[] = []
  let lastNonBossPhase = -1

  script.phases.forEach((p, pi) => {
    let phaseHasBoss = false
    let phaseHasNonBoss = false
    for (const b of p.branches) {
      for (const g of b.groups) {
        groupCount++
        types.add(g.type)
        // 威胁负载：threatScore(type, 1) 为满血基准权重，threatMul 是唯一的调节旋钮
        threatLoad += threatScore(g.type, 1) * Math.max(1, Math.round(g.count)) * (g.threatMul ?? 1)
        if (g.entry) flavor.entry++
        if (g.path) flavor.path++
        if (g.speedMul !== undefined) flavor.speed++
        if (g.threatMul !== undefined) flavor.threat++
        if (g.drMul !== undefined || g.splitCount !== undefined) flavor.ehp++
        if (g.rank === 'boss') { bossCount += g.count; phaseHasBoss = true }
        else phaseHasNonBoss = true
      }
    }
    if (phaseHasBoss) bossPhases.push(pi)
    if (phaseHasNonBoss) lastNonBossPhase = pi
  })

  const actual = compiledTotalHp(compileScriptToWaves(script))
  return {
    level: script.level,
    phaseCount: script.phases.length,
    groupCount,
    distinctTypes: types.size,
    budgetError: script.hpBudget > 0 ? Math.abs(actual - script.hpBudget) / script.hpBudget : 0,
    bossCount,
    threatLoad,
    flavor,
    bossPhases,
    lastNonBossPhase,
  }
}

/**
 * bossLast 不变量：**Boss 相位之后不得再有含非 Boss 的相位**。
 *
 * 注意不是「Boss 相位内不能有非 Boss」——既有实现里 Boss 收官波本来就带护卫
 * （bossWave 先 push bossEntry 再 push 护卫），语义是"整个收官波在最后"，
 * 而不是"护卫必须排在 Boss 之前"。因此判定条件为 lastNonBossPhase <= bossPhase。
 */
export function checkBossLast(script: SpawnScript): boolean {
  const r = inspectScript(script)
  if (r.bossPhases.length === 0) return true
  const bossPhase = Math.min(...r.bossPhases)
  return r.lastNonBossPhase <= bossPhase
}

// ─────────────────────────────────────────────────────────────────────────────
// 6. 生成入口
// ─────────────────────────────────────────────────────────────────────────────

/** 关卡侧输入。全部由 levels.ts 算好后传入，本模块不反向依赖。 */
export interface ScriptCtx {
  rawL: number
  L: number
  budget: number
  /** 在池类型（不含 normal，FIFO 窗口，与 levels.genLevel 同口径） */
  kinds: VirusType[]
  /** 全解锁类型（护卫选型用；与既有 bossWave 的 unlocked.slice(-3) 同口径） */
  unlocked: VirusType[]
  normalCount: number
  /** Boss 只数（250+/整百为全关 Boss 数；1-199 为 1） */
  bossCount: number
  bossTypes: VirusType[]
  /** Boss 占总预算份额 */
  bossShare: number
  /** 1-199 的每 5 关 Boss 首秀关 */
  isBoss: boolean
  /** 200+ 节点关（L%5==0）：Boss 开场直击 */
  isThrow: boolean
  centuryFinal: boolean
  /** 原型七维（levels.ts 已按 SpawnArchetype 求值） */
  shares: { buildup: number; press: number; breather: number; peak: number }
  countScale: number
  sizeTier: number
  formationBias: number
  flankDensity: number
  /** rawL >= SIDE_FLANK_MIN_LEVEL（100）：侧翼入场的开关由 levels 侧算好传进来 */
  sideFlank: boolean
  splitBias: number
  subWaves: readonly [number, number]
  rand: () => number
}

/** 触发：onTimer + 前驱完成，带兜底死线（非 timer 触发必须携带） */
function timedTrigger(atMs: number, deadlineMs: number): ScriptTriggerSet {
  return {
    any: [{ kind: 'onTimer', atMs }, { kind: 'onPrevComplete', residualMax: 2 }],
    deadlineMs,
  }
}

function gid(phaseId: string, i: number): string {
  return `${phaseId}_g${i}`
}

/**
 * 类型池按相位做「不相交切片」。
 * 既有实现的观感问题：整关只洗一次 kinds，四段反复用同一批类型。
 * 切片后每种类型在整关内基本只出现在某一个相位，可见种类数显著上升。
 */
export function sliceKinds(kinds: readonly VirusType[], parts: number, rand: () => number): VirusType[][] {
  const n = Math.max(1, Math.round(parts))
  const src = kinds.slice()
  // 确定性洗牌（只消费种子熵，保证同 seed 可复现）
  for (let i = src.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1))
    const t = src[i]; src[i] = src[j]; src[j] = t
  }
  const out: VirusType[][] = Array.from({ length: n }, () => [])
  // 轮流发牌：保证各片大小均衡，且不足时靠末尾复用兜底
  for (let i = 0; i < src.length; i++) out[i % n].push(src[i])
  // 空片用相邻片的类型兜底，避免某相位无怪可出
  for (let i = 0; i < n; i++) {
    if (out[i].length === 0) out[i] = [src[i % Math.max(1, src.length)] ?? 'normal']
  }
  return out
}

/**
 * 护卫/伴军选型：从全解锁集里取「最新解锁的 k 种」（与既有 bossWave 的
 * unlocked.slice(-3) 同口径），排除已在场的类型。
 * 用 unlocked 而非 kinds 的原因：kinds 是 FIFO 窗口，apkKindsForLevel 往往只返回
 * 2~3 种，若只从 kinds 取护卫则 Boss 关可见类型数反而低于旧实现。
 */
function escortTypes(
  unlocked: readonly VirusType[],
  exclude: readonly VirusType[],
  k: number,
): VirusType[] {
  const cand = unlocked.filter(t => !exclude.includes(t))
  return cand.slice(-Math.max(1, k))
}

function mkGroup(
  id: string,
  type: VirusType,
  share: number,
  count: number,
  opts: Partial<ScriptGroup> = {},
): ScriptGroup {
  return { id, type, share, count, gapMs: 520, leadMs: 0, ...opts }
}

/**
 * 把一相位的小怪份额摊到该相位切片里的多种类型上。
 *
 * 这是「出怪种类加强」的关键：既有实现每个相位只用 1~2 种类型、四段反复复用同一批，
 * 观感重复；这里每个相位从自己的不相交切片里取最多 k 种，整关可见种类数显著上升。
 * 份额与只数都用 apportion 均分，保证总量守恒且不消费额外随机源。
 */
function groupsFromSlice(
  phaseId: string,
  slice: readonly VirusType[] | undefined,
  k: number,
  share: number,
  count: number,
  opts: Partial<ScriptGroup> = {},
): ScriptGroup[] {
  const types: VirusType[] = slice && slice.length ? slice.slice(0, Math.max(1, k)) : ['normal']
  const w = types.map(() => 1)
  const shareParts = apportion(1000, w).map(x => (share * x) / 1000)
  const countParts = apportion(Math.max(types.length, Math.round(count)), w)
  return types.map((t, i) =>
    mkGroup(gid(phaseId, i), t, Math.max(0.0001, shareParts[i]), Math.max(1, countParts[i]), opts),
  )
}

// ---------- 1-99：镜像脚本 ----------
// 结构与既有实现一致（教学固定首段 + 连续漏怪主时间线；Boss 关 预热 → Boss 收尾），
// 目的是让「脚本化」这一步可被差分验证：投影结果应与 legacy genLevel 高度一致。
// 打 legacyPhase 标签使既有四段份额断言继续成立。
function buildEarlyPhases(ctx: ScriptCtx): ScriptPhase[] {
  const P = ctx.shares
  const parts = sliceKinds(ctx.kinds, 3, ctx.rand)
  const n = Math.max(1, ctx.normalCount)
  const phases: ScriptPhase[] = []

  if (ctx.isBoss) {
    const boss: ScriptGroup = {
      id: 'p_boss_b0', type: ctx.bossTypes[0] ?? 'split', share: 1, count: 1,
      // split 不写死：与 legacy 同口径留给 spawnVirus 默认 rankSplitLevel('boss')=5。
      // 旧值 split:0 让相位图下所有 Boss（含吞噬病毒）死亡完全不分裂（用户实测回归）。
      gapMs: 3000, leadMs: 0, rank: 'boss', sizeTier: 6, legacyPhase: 'peak',
    }
    phases.push({
      id: 'p_preheat', share: 1 - ctx.bossShare, after: [],
      trigger: timedTrigger(0, 6000),
      branches: [{
        id: 'b_main', share: 1,
        groups: [
          ...groupsFromSlice('p_preheat_n', ['normal'], 1, 0.45, Math.max(2, Math.round(n * 0.5)), { legacyPhase: 'buildup' }),
          ...groupsFromSlice('p_preheat_s', parts[0], 3, 0.55, Math.max(1, Math.round(n * 0.3)), { legacyPhase: 'press' }),
        ],
      }],
    })
    phases.push({
      id: 'p_boss', share: ctx.bossShare, after: ['p_preheat'],
      trigger: timedTrigger(BEAT_MS, 12000),
      branches: [{
        id: 'b_boss', share: 1,
        // Boss 主体 + 少量护卫（沿用既有"护卫错峰到场"口径），顺带提升本关可见类型数
        groups: [
          { ...boss, share: 0.92 },
          ...groupsFromSlice('p_boss_esc', escortTypes(ctx.unlocked, [boss.type], 3), 3,
            0.08, Math.max(1, Math.round(n * 0.15)), { legacyPhase: 'peak', gapMs: 3200 }),
        ],
      }],
    })
    return phases
  }

  // 普通关：教学首段（buildup）+ 连续漏怪主时间线（press/breather/peak）
  const leak = P.press + P.breather + P.peak
  phases.push({
    id: 'p_teach', share: P.buildup, after: [],
    trigger: timedTrigger(0, 6000),
    branches: [{
      id: 'b_teach', share: 1,
      groups: [
        ...groupsFromSlice('p_teach_n', ['normal'], 1, 0.6, Math.max(2, Math.round(n * 0.4)), { legacyPhase: 'buildup' }),
        ...groupsFromSlice('p_teach_s', parts[0], 2, 0.4, 2, { legacyPhase: 'buildup' }),
      ],
    }],
  })
  phases.push({
    id: 'p_leak', share: leak, after: ['p_teach'],
    trigger: timedTrigger(BEAT_MS, 14000),
    branches: [{
      id: 'b_leak', share: 1,
      groups: [
        ...groupsFromSlice('p_leak_p', parts[1], 2, P.press / leak,
          Math.max(1, Math.round(n * 0.35)), { legacyPhase: 'press', sizeTier: ctx.sizeTier }),
        ...groupsFromSlice('p_leak_b', ['normal'], 1, P.breather / leak,
          Math.max(1, Math.round(n * 0.2)), { legacyPhase: 'breather' }),
        ...groupsFromSlice('p_leak_k', parts[2], 2, P.peak / leak,
          Math.max(1, Math.round(n * 0.25)), { legacyPhase: 'peak', sizeTier: ctx.sizeTier }),
      ],
    }],
  })
  return phases
}

// ---------- 100-199：五相位 + 两个真运行时触发 ----------
function buildMidPhases(ctx: ScriptCtx): ScriptPhase[] {
  const parts = sliceKinds(ctx.kinds, 5, ctx.rand)
  const phases: ScriptPhase[] = []
  const n = Math.max(1, ctx.normalCount)
  // 每相位最多取 3 种（100-199 类型池容量已达 12~20，足以铺满且互不重复）
  const K = 3

  if (ctx.isBoss) {
    const boss: ScriptGroup = {
      id: 'p_boss_b0', type: ctx.bossTypes[0] ?? 'split', share: 1, count: 1,
      // split 不写死（同 buildEarlyPhases 注释）：留给 spawnVirus 默认 rankSplitLevel('boss')
      gapMs: 3000, leadMs: 0, rank: 'boss', sizeTier: 6, legacyPhase: 'peak',
    }
    phases.push({
      id: 'p_preheat', share: 1 - ctx.bossShare, after: [],
      trigger: timedTrigger(0, 6000),
      branches: [{
        id: 'b_main', share: 1,
        groups: [
          ...groupsFromSlice('p_preheat_n', ['normal'], 1, 0.4, Math.max(2, Math.round(n * 0.4)), { legacyPhase: 'buildup' }),
          ...groupsFromSlice('p_preheat_s', parts[0], K, 0.6, Math.max(1, Math.round(n * 0.4)), { legacyPhase: 'press' }),
        ],
      }],
    })
    phases.push({
      id: 'p_boss', share: ctx.bossShare, after: ['p_preheat'],
      trigger: timedTrigger(BEAT_MS, 12000),
      branches: [{
        id: 'b_boss', share: 1,
        groups: [
          { ...boss, share: 0.92 },
          ...groupsFromSlice('p_boss_esc', escortTypes(ctx.unlocked, [boss.type], 3), 3,
            0.08, Math.max(1, Math.round(n * 0.15)), { legacyPhase: 'peak', gapMs: 3200 }),
        ],
      }],
    })
    return phases
  }

  phases.push({
    id: 'p_probe', share: 0.12, after: [],
    trigger: timedTrigger(0, 6000),
    branches: [{
      id: 'b_probe', share: 1,
      groups: [
        ...groupsFromSlice('p_probe_n', ['normal'], 1, 0.5, Math.max(1, Math.round(n * 0.2)), { legacyPhase: 'buildup' }),
        ...groupsFromSlice('p_probe_s', parts[0], 2, 0.5, Math.max(1, Math.round(n * 0.15)), { legacyPhase: 'buildup' }),
      ],
    }],
  })
  phases.push({
    id: 'p_press', share: 0.28, after: ['p_probe'],
    trigger: { any: [{ kind: 'onPrevComplete', residualMax: 2 }], deadlineMs: 9000 },
    branches: [{
      id: 'b_press', share: 1,
      groups: [
        ...groupsFromSlice('p_press_a', parts[1], K, 0.5, Math.max(1, Math.round(n * 0.3 * ctx.countScale)), { legacyPhase: 'press', sizeTier: ctx.sizeTier }),
        ...groupsFromSlice('p_press_b', parts[2], K, 0.5, Math.max(1, Math.round(n * 0.2 * ctx.countScale)), { legacyPhase: 'press', sizeTier: ctx.sizeTier }),
      ],
    }],
  })
  // 真·运行时触发：场上清空到 3 只以下才推进（比固定计时更贴合"喘息"语义）
  phases.push({
    id: 'p_breather', share: 0.1, after: ['p_press'],
    trigger: { any: [{ kind: 'onAliveBelow', n: 3 }, { kind: 'onPrevComplete', residualMax: 1 }], deadlineMs: 20000 },
    branches: [{
      id: 'b_breather', share: 1,
      groups: groupsFromSlice('p_breather', ['normal'], 1, 1, Math.max(1, Math.round(n * 0.15)), { legacyPhase: 'breather', gapMs: 900 }),
    }],
  })
  phases.push({
    id: 'p_peak', share: 0.32, after: ['p_breather'],
    trigger: { any: [{ kind: 'onPrevComplete', residualMax: 2 }], deadlineMs: 26000 },
    branches: [{
      id: 'b_peak', share: 1,
      groups: [
        ...groupsFromSlice('p_peak_a', parts[3], K, 0.55, Math.max(1, Math.round(n * 0.3 * ctx.countScale)),
          { legacyPhase: 'peak', sizeTier: ctx.sizeTier, split: 1 + (ctx.splitBias > 0 ? 1 : 0) }),
        ...groupsFromSlice('p_peak_b', parts[4], K, 0.45, Math.max(1, Math.round(n * 0.25 * ctx.countScale)),
          { legacyPhase: 'peak', sizeTier: ctx.sizeTier }),
      ],
    }],
  })
  // 战中增援：场上稀疏时补压，maxAlive 护栏防止叠爆
  phases.push({
    id: 'p_reinforce', share: 0.18, after: ['p_peak'],
    trigger: { any: [{ kind: 'onAliveBelow', n: 2 }], deadlineMs: 34000 },
    maxAlive: 6,
    branches: [{
      id: 'b_reinforce', share: 1,
      groups: groupsFromSlice('p_reinforce', parts[2], 2, 1, Math.max(1, Math.round(n * 0.2 * ctx.countScale)), { legacyPhase: 'peak', gapMs: 1600 }),
    }],
  })
  return phases
}

// ---------- 200-249 ----------
function buildLatePhases(ctx: ScriptCtx): ScriptPhase[] {
  const parts = sliceKinds(ctx.kinds, 4, ctx.rand)
  const n = Math.max(1, ctx.normalCount)
  const K = 4
  const mob = Math.max(0, 1 - ctx.bossShare)
  const bossGroups: ScriptGroup[] = []
  for (let b = 0; b < ctx.bossCount; b++) {
    bossGroups.push({
      id: `boss_${b}`, type: ctx.bossTypes[b] ?? 'split', share: 1, count: 1,
      // 错峰登场：沿用既有 levels.ts 收官波口径 2600 + b*1400
      // split 不写死（同 buildEarlyPhases 注释）：留给 spawnVirus 默认 rankSplitLevel('boss')
      gapMs: 2600 + b * 1400, leadMs: b * 1400,
      rank: 'boss', sizeTier: 6, legacyPhase: 'peak',
    })
  }

  if (ctx.isThrow) {
    // 节点关：开场直击 Boss，之后加压/喘息/峰值
    return [
      {
        id: 'p_boss_first', share: ctx.bossShare, after: [],
        trigger: timedTrigger(0, 8000),
        branches: [{
          id: 'b_boss', share: 1,
          groups: [
            ...bossGroups.map(g => ({ ...g, share: 0.94 / Math.max(1, bossGroups.length) })),
            ...groupsFromSlice('p_bossfirst_e', escortTypes(ctx.unlocked, ctx.bossTypes, 3), 3, 0.06, 2,
              { legacyPhase: 'peak', rank: 'elite', sizeTier: 4, gapMs: 4000 }),
          ],
        }],
      },
      {
        id: 'p_press', share: mob * 0.45, after: ['p_boss_first'],
        trigger: { any: [{ kind: 'onPrevComplete', residualMax: 4 }], deadlineMs: 16000 },
        branches: [{
          id: 'b_press', share: 1,
          groups: [
            ...groupsFromSlice('p_press_a', parts[0], K, 0.5, Math.max(1, Math.round(n * 0.3 * ctx.countScale)), { legacyPhase: 'press', sizeTier: ctx.sizeTier }),
            ...groupsFromSlice('p_press_n', ['normal'], 1, 0.5, Math.max(1, Math.round(n * 0.3)), { legacyPhase: 'press' }),
          ],
        }],
      },
      {
        id: 'p_breather', share: mob * 0.2, after: ['p_press'],
        trigger: { any: [{ kind: 'onAliveBelow', n: 4 }], deadlineMs: 24000 },
        branches: [{
          id: 'b_breather', share: 1,
          groups: groupsFromSlice('p_breather', ['normal'], 1, 1, Math.max(1, Math.round(n * 0.2)), { legacyPhase: 'breather', gapMs: 900 }),
        }],
      },
      {
        id: 'p_peak', share: mob * 0.35, after: ['p_breather'],
        trigger: { any: [{ kind: 'onPrevComplete', residualMax: 2 }], deadlineMs: 32000 },
        branches: [{
          id: 'b_peak', share: 1,
          groups: [
            ...groupsFromSlice('p_peak_a', parts[1], K, 0.5, Math.max(1, Math.round(n * 0.2 * ctx.countScale)), { legacyPhase: 'peak', sizeTier: ctx.sizeTier }),
            ...groupsFromSlice('p_peak_b', parts[2], K, 0.5, Math.max(1, Math.round(n * 0.2 * ctx.countScale)), { legacyPhase: 'peak', sizeTier: ctx.sizeTier }),
          ],
        }],
      },
    ]
  }

  // 普通关：铺垫 → 加压 → 喘息 → Boss 收官（Boss 恒在最后）
  return [
    {
      id: 'p_open', share: mob * 0.28, after: [],
      trigger: timedTrigger(0, 8000),
      branches: [{
        id: 'b_open', share: 1,
        groups: [
          ...groupsFromSlice('p_open_n', ['normal'], 1, 0.5, Math.max(1, Math.round(n * 0.3)), { legacyPhase: 'buildup' }),
          ...groupsFromSlice('p_open_s', parts[0], 2, 0.5, Math.max(1, Math.round(n * 0.2)), { legacyPhase: 'buildup' }),
        ],
      }],
    },
    {
      id: 'p_press', share: mob * 0.37, after: ['p_open'],
      trigger: { any: [{ kind: 'onPrevComplete', residualMax: 4 }], deadlineMs: 16000 },
      branches: [{
        id: 'b_press', share: 1,
        groups: [
          ...groupsFromSlice('p_press_a', parts[1], K, 0.5, Math.max(1, Math.round(n * 0.3 * ctx.countScale)), { legacyPhase: 'press', sizeTier: ctx.sizeTier }),
          ...groupsFromSlice('p_press_b', parts[2], K, 0.5, Math.max(1, Math.round(n * 0.25 * ctx.countScale)), { legacyPhase: 'press', sizeTier: ctx.sizeTier }),
        ],
      }],
    },
    {
      id: 'p_breather', share: mob * 0.15, after: ['p_press'],
      trigger: { any: [{ kind: 'onAliveBelow', n: 4 }], deadlineMs: 24000 },
      branches: [{
        id: 'b_breather', share: 1,
        groups: groupsFromSlice('p_breather', ['normal'], 1, 1, Math.max(1, Math.round(n * 0.2)), { legacyPhase: 'breather', gapMs: 900 }),
      }],
    },
    {
      // 收官：Boss + 精英 + 普通压阵（沿用既有 eliteShare 0.06 / escortNormalShare 0.02 口径）。
      // 触发要求"前一相位基本清场且场上 ≤6"，治既有"第 4 波 Boss 叠着十几只小怪入场"
      // 的死局风险（world.ts:312 注释点名）。
      id: 'p_finish', share: ctx.bossShare, after: ['p_breather'],
      trigger: { any: [{ kind: 'onPrevComplete', residualMax: 4 }, { kind: 'onAliveBelow', n: 6 }], deadlineMs: 40000 },
      branches: [{
        id: 'b_finish', share: 1,
        groups: [
          ...bossGroups.map(g => ({ ...g, share: 0.92 / Math.max(1, bossGroups.length) })),
          ...groupsFromSlice('p_finish_e', escortTypes(ctx.unlocked, ctx.bossTypes, 2), 2, 0.06, 2,
            { legacyPhase: 'peak', rank: 'elite', sizeTier: 4, gapMs: 5000 }),
          ...groupsFromSlice('p_finish_n', ['normal'], 1, 0.02, Math.max(1, Math.round(n * 0.1)),
            { legacyPhase: 'peak', gapMs: 650 }),
        ],
      }],
    },
  ]
}

// ---------- 250+：纯 Boss ----------
function buildPureBossPhases(ctx: ScriptCtx): ScriptPhase[] {
  const P = ctx.shares
  const bossCount = Math.max(1, ctx.bossCount)
  const phaseCount = Math.min(4, Math.max(1, Math.ceil(bossCount / 2)))
  const weights: number[] = []
  for (let i = 0; i < phaseCount; i++) {
    weights.push(
      i === 0 ? P.buildup + P.press : i === 1 ? P.breather : i === 2 ? P.peak : Math.max(0.05, P.peak * 0.5),
    )
  }
  const alloc = apportion(bossCount, weights)
  // §5.3（审计 §5.3）：增殖型（devourer/healer/split/summoner）跨波错峰——同波至多
  // PROLIF_PER_WAVE 只，避免单波瞬间压垮节奏。C 需求允许同关多只同型（排列组合），
  // 但「集中同波」是另一回事，故在「类型→波位」分配时把增殖型打散到不同波。
  // 整百终局由 genCenturyFinalLevel 单独控 ≤1，此处只覆盖 250+ 非整百纯 Boss 关。
  // 集合本地镜像（spawnScript 禁止反向 import levels，见文件头设计边界）。
  const PROLIFERATION_TYPES: ReadonlyArray<VirusType> = ['devourer', 'healer', 'split', 'summoner']
  const PROLIF_PER_WAVE = 2
  const types = ctx.bossTypes.slice(0, bossCount)
  const prolifIdx: number[] = []
  const otherIdx: number[] = []
  for (let i = 0; i < types.length; i++) {
    if (PROLIFERATION_TYPES.includes(types[i])) prolifIdx.push(i)
    else otherIdx.push(i)
  }
  // 波位槽：phase i 有 alloc[i] 个槽；先轮转填增殖型（每波 ≤ PROLIF_PER_WAVE），再补其余。
  const slots: number[][] = alloc.map((n) => new Array<number>(n).fill(-1))
  let waveCursor = 0
  const placeProlif = (idx: number): void => {
    for (let tries = 0; tries < phaseCount; tries++) {
      const ph = (waveCursor + tries) % phaseCount
      const used = slots[ph].filter((s) => s >= 0 && PROLIFERATION_TYPES.includes(types[s])).length
      if (used < PROLIF_PER_WAVE) {
        const empty = slots[ph].indexOf(-1)
        if (empty >= 0) { slots[ph][empty] = idx; return }
      }
    }
    // 所有波已封顶（极端全增殖情形）：塞进首个仍有空槽的波，§5.3 退化为尽力。
    for (let ph = 0; ph < phaseCount; ph++) {
      const empty = slots[ph].indexOf(-1)
      if (empty >= 0) { slots[ph][empty] = idx; return }
    }
  }
  for (const idx of prolifIdx) { placeProlif(idx); waveCursor = (waveCursor + 1) % phaseCount }
  let oi = 0
  for (let ph = 0; ph < phaseCount; ph++) {
    for (let s = 0; s < slots[ph].length; s++) {
      if (slots[ph][s] === -1 && oi < otherIdx.length) slots[ph][s] = otherIdx[oi++]
    }
  }
  const phases: ScriptPhase[] = []
  let cursor = 0
  for (let i = 0; i < phaseCount; i++) {
    const groups: ScriptGroup[] = []
    for (let s = 0; s < alloc[i]; s++) {
      const tIdx = slots[i][s]
      const type = tIdx >= 0 ? types[tIdx] : 'split'
      groups.push({
        id: `boss_${cursor}`, type, share: 1, count: 1,
        gapMs: 1400 + s * 900, leadMs: s * 900,
        rank: 'boss', sizeTier: 6, legacyPhase: 'peak',
      })
      cursor++
    }
    if (groups.length === 0) continue
    phases.push({
      id: `p_boss${i}`, share: 1, after: i === 0 ? [] : [`p_boss${i - 1}`],
      trigger: {
        // 同屏 Boss 数门控：上一批打掉一些才放下一批，避免巨体糊屏。
        // 2026-09-28 修复 P1：纯 Boss 关 aliveSwarm 恒 0（Boss 血统不计入），
        // 并联 onPrevComplete(0) 恒真把本门控完全旁路——只留 onBossAliveBelow，
        // deadline 兜底保证终止。
        any: [{ kind: 'onBossAliveBelow', n: Math.max(1, alloc[i]) }],
        deadlineMs: 12000 + i * 8000,
      },
      branches: [{ id: `b_boss${i}`, share: 1, groups }],
      invariants: { bossOnly: true },
    })
  }
  return phases
}

// ─────────────────────────────────────────────────────────────────────────────
// 6.5 花样卷动（2026-09-26 出怪复杂化）
//
// 预算守恒只保证「出场总血量」不变。这一层再给每组叠**不进预算**的观感维度：
//   入场方式（corner / surround / alternate）· 飞行路径（6 种）· 移速 · 威胁权重。
// 难度取向按用户定稿「同预算增花样，难度不变」：
//   - 移速按**对称对**抽签（疾行 1.3 ↔ 迟缓 0.75，等权重），整关期望净影响 ≈ 0；
//   - 入场/路径只改压迫节奏与走位观感，不改任何数值；
//   - threatMul 纯记账，只影响威胁预算校验，不落到实体；
//   - drMul / splitCount 会真实抬高有效血量（+EHP），属"加难度"，默认关闭
//     （FLAVOR_EHP = false）。改成 true 即把取向切到「同预算加压迫」。
// Boss 组与 250+/整百终局不参与卷动（Boss 不上侧翼、不改路径是既有不变量）。
// ─────────────────────────────────────────────────────────────────────────────

/** 是否启用会抬高有效血量的词条（drMul 减伤 / splitCount 多胎）。默认 false = 难度不变 */
export const FLAVOR_EHP = false

interface FlavorDef {
  id: string
  weight: number
  /** 起始生效关卡：低关卡保持"教学期"干净，随进度逐层解锁花样 */
  minL: number
  /** true = 会抬高有效血量，仅在 FLAVOR_EHP 打开时参与抽签 */
  ehp?: boolean
  mod: (g: ScriptGroup) => void
}

const FLAVORS: readonly FlavorDef[] = [
  // ---- 入场方式（零数值影响）----
  { id: 'entry_corner', weight: 2, minL: 10, mod: g => { g.entry = 'corner' } },
  { id: 'entry_surround', weight: 2, minL: 25, mod: g => { g.entry = 'surround' } },
  { id: 'entry_alternate', weight: 2, minL: 15, mod: g => { g.entry = 'alternate' } },
  // ---- 飞行路径（零数值影响，只改轨迹）----
  { id: 'path_drift', weight: 3, minL: 12, mod: g => { g.path = { kind: 'drift', amplitude: 26 + (g.count % 3) * 12, periodMs: 1000 + (g.count % 4) * 300 } } },
  { id: 'path_weave', weight: 2, minL: 20, mod: g => { g.path = { kind: 'weave', triggerYRatio: 0.22 + (g.count % 3) * 0.06, lateralSpeed: 90 } } },
  { id: 'path_hover', weight: 2, minL: 30, mod: g => { g.path = { kind: 'hover', holdYRatio: 0.18 + (g.count % 3) * 0.05, holdMs: 400 + (g.count % 4) * 150 } } },
  { id: 'path_ramp', weight: 2, minL: 20, mod: g => { g.path = { kind: 'ramp', accelPerSec: 1.08, cap: 1.9 } } },
  { id: 'path_dive', weight: 2, minL: 35, mod: g => { g.path = { kind: 'dive', triggerYRatio: 0.35, mul: 1.8 } } },
  { id: 'path_orbit', weight: 1, minL: 60, mod: g => { g.path = { kind: 'orbit', radius: 34, dir: (g.count % 2 === 0 ? 1 : -1) } } },
  // ---- 移速（对称对，期望净影响 0）----
  { id: 'speed_swift', weight: 3, minL: 1, mod: g => { g.speedMul = 1.3 } },
  { id: 'speed_lethargic', weight: 3, minL: 1, mod: g => { g.speedMul = 0.75 } },
  // ---- 威胁权重（纯记账，参与威胁预算校验，不落实体）----
  { id: 'threat_bruiser', weight: 2, minL: 20, mod: g => { g.threatMul = 1.5 } },
  { id: 'threat_decoy', weight: 1, minL: 40, mod: g => { g.threatMul = 0.6 } },
  // ---- EHP 类（默认关闭）----
  { id: 'hardened', weight: 2, minL: 40, ehp: true, mod: g => { g.drMul = 0.85 } },
  { id: 'breed', weight: 2, minL: 30, ehp: true, mod: g => { g.splitCount = (g.splitCount ?? 2) + 2 } },
]

/** 每组命中花样的概率（随关卡缓慢升高，保证 1-99 教学期不被花样淹没） */
function flavorChance(L: number): number {
  if (L < 10) return 0
  return Math.min(0.55, 0.12 + (L - 10) * 0.0035)
}

function eligibleFlavors(L: number): readonly FlavorDef[] {
  return FLAVORS.filter(f => f.minL <= L && (!f.ehp || FLAVOR_EHP))
}

export function rollFlavors(phases: ScriptPhase[], ctx: ScriptCtx): number {
  const pool = eligibleFlavors(ctx.rawL)
  if (pool.length === 0) return 0
  const totalW = pool.reduce((a, f) => a + f.weight, 0)
  let n = 0
  for (const p of phases) {
    for (const b of p.branches) {
      for (const g of b.groups) {
        // Boss / 纯 Boss 关 / 整百终局：保持既有不变量（Boss 不侧翼、不改路径）
        if (g.rank === 'boss' || ctx.centuryFinal || ctx.rawL >= 250) continue
        // 编队组不吃入场（formation 与侧翼互斥）；路径与移速仍可叠加
        if (ctx.rand() >= flavorChance(ctx.rawL)) continue
        let r = ctx.rand() * totalW
        for (const f of pool) {
          r -= f.weight
          if (r < 0) {
            // 编队与侧翼/顶角入场互斥（scheduleEntries 里 formation 分支优先），
            // 编队组跳过入场类词条，避免抽出一个实际不会生效的花样。
            if (g.formation && f.id.startsWith('entry_')) break
            f.mod(g)
            n++
            break
          }
        }
      }
    }
  }
  return n
}

// ─────────────────────────────────────────────────────────────────────────────
// 6.6 连续漏怪时间线（2026-09-23 漏怪重构的脚本侧落地）
//
// 旧实现的"不规则漏怪"是 2026-09-23 才加的观感核心：短稳漏 450~850ms 为主，
// 偶发 void（1.5~3.2s 长停顿）与 burst（220~420ms 短促密集），群投还要收紧群内间隔
// 形成"一团"观感。脚本化之后如果只靠相位触发，组内节奏会退化成 startWave 的固定
// 380ms 等距，等于**把已有的花样删掉**——所以相位图必须把 lead 也承载下来。
//
// 分布与 levels.applyContinuousLeads 完全一致（spawnScript 不 import levels，
// 因此在此复刻同一份常量；两处口径若需改动请同步，并有测试比对统计特征）。
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// 6.5b 编队 / 侧翼装饰（2026-09-26 补齐）
//
// 差分工具（spawnDiff）暴露的第一个"减花样"回归：legacy 在 L1-99 有 241 个编队组 +
// 大量侧翼组，而相位图第一版一项都没有 —— 编队矩阵（450 个命名阵型）和侧翼入场是
// 2026-09-15 / 2026-09-21 两次出怪复杂化的核心成果，脚本化不能把它们丢掉。
// 这里把 levels.decorateWithSide / pickFormation 的语义搬到组级（组 = 一条 entry 的
// 生成模板），口径逐条对齐：
//   - 侧翼候选 = count>=2 || elite || type!=='normal'（与 flankEligible 同）；
//   - 侧别按「已侧翼序号」奇偶交替，保证左右两侧都出现；
//   - 编队只给未侧翼、未带入场词条的组；ring 族成员 <4 回退 vee；stream 族收 gap。
// ─────────────────────────────────────────────────────────────────────────────

function pickGroupFormation(g: ScriptGroup, ctx: ScriptCtx): void {
  if (g.count < 2) return
  // 原型编队率：bias<1 按概率跳过（退化为散点）；bias=1 恒编队
  if (ctx.formationBias < 1 && ctx.rand() > ctx.formationBias) return
  let f = FORMATION_MATRIX[Math.floor(ctx.rand() * FORMATION_MATRIX.length)]
  if (isRingFamily(f) && g.count < 4) f = 'vee'
  if (isStreamFamily(f)) g.gapMs = Math.min(g.gapMs, 120)
  g.formation = f
}

export function decorateGroups(phases: ScriptPhase[], ctx: ScriptCtx): number {
  // Boss 关（250+ 纯 Boss / 整百终局）：Boss 顶部入场 + 预警契约，不侧翼不编队
  if (ctx.centuryFinal || ctx.rawL >= 250) return 0
  const flankEvery = ctx.flankDensity >= 0.9 ? 1 : 2
  let n = 0
  let cand = 0
  let flankIdx = 0
  for (const p of phases) {
    // 含 Boss 的相位（收官波）不给未侧翼组补编队 —— 与 legacy allowFormation=false 同口径
    const allowFormation = !p.branches.some(b => b.groups.some(g => g.rank === 'boss'))
    for (const b of p.branches) {
      for (const g of b.groups) {
        if (g.rank === 'boss') continue
        const eligible = g.count >= 2 || g.rank === 'elite' || g.type !== 'normal'
        if (ctx.sideFlank && eligible) {
          if (cand % flankEvery === 0) {
            g.flank = flankIdx % 2 === 0 ? 'left' : 'right'
            flankIdx += 1
          }
          cand += 1
        }
        if (allowFormation && g.flank === undefined) pickGroupFormation(g, ctx)
        n++
      }
    }
  }
  return n
}

/** 一次不规则漏怪间隙抽样（短稳漏 / void / burst 三态） */
export function leadRoll(rand: () => number): number {
  let lead = 450 + rand() * 400            // 短稳漏
  const roll = rand()
  if (roll < 0.16) lead = 1500 + rand() * 1700  // void：漏怪暂歇
  else if (roll > 0.85) lead = 220 + rand() * 200 // burst：短促密集
  return Math.round(lead)
}

export function applyPhaseLeads(phases: ScriptPhase[], ctx: ScriptCtx): number {
  // 纯 Boss / 整百终局有各自的错峰（leadMs 由 builder 直接给定），不参与连续漏怪
  if (ctx.centuryFinal || ctx.rawL >= 250) return 0
  let n = 0
  for (const p of phases) {
    // 教学段沿用 legacy 的确定性爬坡（450 + i*320），保证首关节奏可预期
    const isTeach = p.id.endsWith('teach') || p.id.endsWith('preheat') || p.id.endsWith('probe')
    let i = 0
    for (const b of p.branches) {
      for (const g of b.groups) {
        if (g.rank === 'boss') continue
        g.leadMs = isTeach ? 450 + i * 320 : (i === 0 ? Math.min(500, leadRoll(ctx.rand)) : leadRoll(ctx.rand))
        // 群投收紧群内间隔形成"一团"观感（与 applyContinuousLeads 同口径）
        if (!g.formation && g.count >= 2) g.gapMs = Math.max(160, Math.min(g.gapMs, 260))
        i++
        n++
      }
    }
  }
  return n
}

/**
 * 非 Boss 组的分裂深度随机化（2026-09-28 修复 P1：脚本路径此前不写 split，
 * 组落到 spawnVirus 缺省 rankSplitLevel——normal 恒 2 / elite 恒 3，代际 EHP
 * 普通×3 / 精英×4、实体 7~15 只失控。对齐 legacy randomizeSplitDepths 分布：
 * 普通档 0/1/2 ≈ 38%/45%/17%；带衔级（elite/miniboss）0/1 ≈ 55%/45%；
 * split 型 1/2/3 ≈ 20%/50%/30%。splitBias（cascade 原型 +1）同 legacy 加权。
 */
function randomScriptSplitDepth(type: VirusType, rank: VirusRank | undefined, rand: () => number, splitBias: number): number {
  const roll = rand()
  const hasRank = rank !== undefined && rank !== 'normal'
  if (type === 'split') {
    if (roll < 0.2) return Math.max(0, 1 + splitBias)
    if (roll < 0.7) return Math.max(0, 2 + splitBias)
    return Math.max(0, (hasRank ? 2 : 3) + splitBias)
  }
  if (hasRank) return Math.max(0, (roll < 0.55 ? 0 : 1) + splitBias)
  if (roll < 0.38) return Math.max(0, 0 + splitBias)
  if (roll < 0.83) return Math.max(0, 1 + splitBias)
  return Math.max(0, 2 + splitBias)
}

/** 生成关卡脚本（确定性：只消费 ctx.rand） */
export function genScript(ctx: ScriptCtx): SpawnScript {
  let phases: ScriptPhase[]
  if (ctx.rawL >= 250) phases = buildPureBossPhases(ctx)
  else if (ctx.rawL >= 200) phases = buildLatePhases(ctx)
  else if (ctx.rawL >= 100) phases = buildMidPhases(ctx)
  else phases = buildEarlyPhases(ctx)

  // 分裂深度随机化：显式 split 组（教学/峰值定向）保留，其余非 Boss 组按 legacy
  // 分布抽样；Boss 组不写死（走 rankSplitLevel('boss')=5，与 legacy 同口径）。
  for (const p of phases) {
    for (const b of p.branches) {
      for (const g of b.groups) {
        if (g.rank === 'boss' || g.split !== undefined) continue
        g.split = randomScriptSplitDepth(g.type, g.rank, ctx.rand, ctx.splitBias)
      }
    }
  }

  // 规模护栏（生成期硬校验，防表配错刷爆）。250+ 纯 Boss 关每组恰 1 只 Boss，
  // bossPackSize 无上限直推——组数上限按 Boss 数放宽，避免护栏撞到真实无尽关号。
  const totalGroups = phases.reduce((a, p) => a + p.branches.reduce((x, b) => x + b.groups.length, 0), 0)
  const groupCap = ctx.rawL >= 250 ? SCRIPT_LIMITS.maxTotalGroups + ctx.bossCount : SCRIPT_LIMITS.maxTotalGroups
  if (phases.length > SCRIPT_LIMITS.maxPhases || totalGroups > groupCap) {
    throw new Error(`[spawnScript] L${ctx.rawL} 规模超限：phases=${phases.length} groups=${totalGroups}`)
  }

  // 装饰顺序固定：先编队/侧翼（legacy 也是先选形再打散），再卷花样，最后铺漏怪节奏。
  // 三步都只改观感维度，不动 share → 不影响任何守恒断言。
  decorateGroups(phases, ctx)
  const flavorCount = rollFlavors(phases, ctx)
  // 连续漏怪：组间不规则间隙（同样不动 share）
  const leadCount = applyPhaseLeads(phases, ctx)

  const { table } = assignBudget(phases, ctx.budget)
  return {
    level: ctx.rawL,
    seed: -1,
    hpBudget: ctx.budget,
    phases,
    budgetTable: table,
    flavorCount,
    leadCount,
    invariants: {
      bossLast: !ctx.isThrow && !ctx.centuryFinal && ctx.rawL < 250,
      bossOnlyFrom: ctx.centuryFinal || ctx.rawL >= 250 ? ctx.rawL : undefined,
      maxPhases: SCRIPT_LIMITS.maxPhases,
    },
  }
}

/** 脚本 → LevelConfig（waves 为静态投影） */
export function scriptToLevelConfig(script: SpawnScript): LevelConfig {
  return { level: script.level, waves: compileScriptToWaves(script), script }
}

// ─────────────────────────────────────────────────────────────────────────────
// 7. 运行时解释器 SpawnDirector
// ─────────────────────────────────────────────────────────────────────────────
// 相位图里"什么组在第几个相位"是生成期定死的，只有**条件求值**发生在运行时。
// 这样把帧率依赖面压到最小：无论 60fps 还是 30fps，激活时刻都落在量化时钟的整数刻度上。

/** 脚本逻辑时钟步长 ms：所有触发条件的求值时点都对齐到它的整数倍 → 帧率无关 */
export const SCRIPT_TICK_MS = 100

/**
 * Director 需要的世界视图（结构类型，GameWorld 天然满足）。
 * 用结构类型而非 import GameWorld，避免 spawnScript → world → spawnScript 的循环依赖。
 */
export interface DirectorHost {
  level: number
  viruses: readonly { dead: boolean; rank: VirusRank; hp: number; maxHp: number; lineageId: number }[]
  bossLineages: ReadonlySet<number>
  /** spawnQueue + deferredSpawns 中尚未落地的非 Boss 任务数（可选；2026-09-28 起
   *  onPrevComplete/onAliveBelow 把它计入"场上压力"口径——不计时开局空场恒真，
   *  整关相位 0.3s 内连锁激活，响应式触发失效）。 */
  pendingCount?: () => number
}

interface PhaseRuntime {
  id: string
  /** 前驱相位全部出场后的时钟刻度；-1 = 尚不可激活 */
  eligibleAt: number
  active: boolean
  activeAt: number
}

// 同屏 Boss 硬上限（D 需求 2026-09-3x）：任意时刻在场的 boss 衔级实体不超过此数。
// 达到上限则推迟激活含 Boss 的相位，Boss 死亡腾出名额后才续放——防止巨体糊屏。
const GLOBAL_BOSS_CAP = 5

export class SpawnDirector {
  /** 脚本逻辑时钟（ms，相对关卡开始），量化到 SCRIPT_TICK_MS 的整数倍 */
  private clock = 0
  private startAt = -1
  private phases: PhaseRuntime[]
  private entriesByPhase: SpawnEntry[][]
  private outbox: SpawnEntry[] = []
  private snap = { aliveSwarm: 0, aliveBoss: 0, bossHpRatio: 1, maxBossHpRatio: 0 }

  /** 激活记录：可序列化，用于帧率无关性的回归比对 */
  readonly activationLog: Array<{ phaseId: string; atMs: number }> = []

  constructor(private script: SpawnScript) {
    this.phases = script.phases.map(p => ({
      id: p.id, eligibleAt: -1, active: false, activeAt: -1,
    }))
    this.entriesByPhase = scriptPhaseEntries(script)
  }

  clockMs(): number { return this.clock }

  /** 每帧调用；内部按固定步长追平真实时间，10 次/秒而非每帧做 O(V) 扫描 */
  tick(host: DirectorHost, nowMs: number): void {
    if (this.startAt < 0) this.startAt = nowMs
    const t = nowMs - this.startAt
    while (this.clock + SCRIPT_TICK_MS <= t) {
      this.clock += SCRIPT_TICK_MS
      this.refresh(host)
      this.evaluate()
    }
  }

  /** O(V) 快照；每 tick 一次。结果同时供 world 的刷怪闸门复用（省掉每只 spawn 的重复扫描） */
  refresh(host: DirectorHost): void {
    let swarm = 0
    let boss = 0
    let ratio = 1
    let maxRatio = 0
    for (const v of host.viruses) {
      if (v.dead) continue
      if (v.rank === 'boss') {
        boss++
        const r = v.maxHp > 0 ? v.hp / v.maxHp : 0
        if (r < ratio) ratio = r
        if (r > maxRatio) maxRatio = r
      } else if (!host.bossLineages.has(v.lineageId)) {
        swarm++
      }
    }
    // 待处理队列计入压力口径（2026-09-28 修复 P1 触发器开局短路）：spawnQueue/
    // deferred 里未落地的非 Boss 任务也是"玩家还没打完的压力"，不计时开局空场
    // 让 onPrevComplete/onAliveBelow 恒真，整关相位 0.3s 内连锁激活。
    const pending = host.pendingCount ? host.pendingCount() : 0
    this.snap.aliveSwarm = swarm + pending
    this.snap.aliveBoss = boss
    this.snap.bossHpRatio = ratio
    this.snap.maxBossHpRatio = boss > 0 ? maxRatio : 0
  }

  snapshot(): { aliveSwarm: number; aliveBoss: number; bossHpRatio: number } {
    return { aliveSwarm: this.snap.aliveSwarm, aliveBoss: this.snap.aliveBoss, bossHpRatio: this.snap.bossHpRatio }
  }

  private predsEmitted(i: number): boolean {
    const p = this.script.phases[i]
    for (const id of p.after) {
      const j = this.phases.findIndex(x => x.id === id)
      if (j < 0 || !this.phases[j].active) return false
    }
    return true
  }

  private triggerHit(t: ScriptTrigger, phase: PhaseRuntime): boolean {
    switch (t.kind) {
      case 'onTimer': return this.clock >= (phase.eligibleAt < 0 ? 0 : phase.eligibleAt) + t.atMs
      case 'onPrevComplete': return this.snap.aliveSwarm <= (t.residualMax ?? 2)
      case 'onAliveBelow': return this.snap.aliveSwarm <= t.n
      case 'onBossAliveBelow': return this.snap.aliveBoss <= t.n
      case 'onBossHpBelow': return t.mode === 'all'
        ? this.snap.maxBossHpRatio <= t.ratio
        : this.snap.bossHpRatio <= t.ratio
      case 'onPhaseElapsed': return phase.activeAt >= 0 && this.clock >= phase.activeAt + t.ms
      default: return false
    }
  }

  /** 本相位包含的 Boss 实体数量（用于同屏 Boss 硬上限闸） */
  private bossUnitsInPhase(i: number): number {
    let n = 0
    for (const e of this.entriesByPhase[i]) if (e.rank === 'boss') n += e.count ?? 1
    return n
  }

  private evaluate(): void {
    // 本 tick 内已判定放行（但尚未被 world 下一帧 refresh 计入快照）的 Boss 数，
    // 防止同一 tick 内多相位连锁放行导致瞬时突破同屏上限。
    let committedBosses = 0
    for (let i = 0; i < this.phases.length; i++) {
      const rt = this.phases[i]
      if (rt.active) continue
      const p = this.script.phases[i]
      if (!this.predsEmitted(i)) continue
      if (rt.eligibleAt < 0) rt.eligibleAt = this.clock

      // 同屏压力护栏：太挤就再等等（deadline 兜底保证相位最终一定跑 → 预算守恒）
      if (p.maxAlive !== undefined && this.snap.aliveSwarm > p.maxAlive
        && this.clock < rt.eligibleAt + p.trigger.deadlineMs) continue

      // 同屏 Boss 硬上限（D 需求）：含 Boss 的相位在「当前在场 + 本 tick 已放行 +
      // 本相位将放行」超过上限时推迟，等 Boss 死亡腾位；deadline 兜底保证不永久卡死。
      const bossUnits = this.bossUnitsInPhase(i)
      if (bossUnits > 0 && this.snap.aliveBoss + committedBosses + bossUnits > GLOBAL_BOSS_CAP
        && this.clock < rt.eligibleAt + p.trigger.deadlineMs) continue

      let hit = false
      for (const t of p.trigger.any) {
        if (this.triggerHit(t, rt)) { hit = true; break }
      }
      // 兜底死线：任何非 onTimer 触发都必须携带，保证相位一定会跑
      if (!hit && this.clock >= rt.eligibleAt + p.trigger.deadlineMs) hit = true
      if (!hit) continue

      rt.active = true
      rt.activeAt = this.clock
      this.activationLog.push({ phaseId: rt.id, atMs: this.clock })
      let activatedUnits = 0
      for (const e of this.entriesByPhase[i]) {
        this.outbox.push(e)
        // 单 tick 连锁抑制：刚激活相位的怪要等 world 下一帧 schedule 进队列才会被
        // refresh 看到——先就地记入快照，防止后继相位在同一 tick 用旧快照短路。
        if (e.rank !== 'boss') activatedUnits += e.count ?? 1
        else committedBosses += e.count ?? 1
      }
      this.snap.aliveSwarm += activatedUnits
    }
  }

  /** 取出本帧应交给执行层的 entry（已按相位内顺序排好，lead 由 scheduleEntries 累加） */
  pollOutbox(): SpawnEntry[] {
    if (this.outbox.length === 0) return []
    const out = this.outbox
    this.outbox = []
    return out
  }

  /** 所有相位是否都已激活 */
  isComplete(): boolean {
    for (const rt of this.phases) if (!rt.active) return false
    return true
  }

  /** 已激活相位中已放出的组数（用于"不丢怪"断言） */
  activatedCount(): number {
    let n = 0
    for (const rt of this.phases) if (rt.active) n++
    return n
  }
}
