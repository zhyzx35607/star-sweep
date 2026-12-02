import { BOSS_ADAPTED_TYPES, progressionScale, virusHp } from './config'
import { SeededRandom } from './random'
import { FORMATION_MATRIX, isRingFamily, isStreamFamily } from './formations'
import { ActiveVirusPool, BossRole, LevelBudgetProfile, LevelConfig, SpawnEntry, VirusRank, VirusType, WaveConfig } from './types'
import { LEVEL_COUNT, LEVEL_TOTAL_HP } from './balanceCurve'
import { poolKindsForLevel } from './virusTypePool'
import { ScriptCtx, genScript, scriptToLevelConfig } from './spawnScript'

// Phase 7：MAX_LEVEL 1000→300。301+ 只预留常量（原 301-1000 的数据曲线与公式全部
// 收进 300 关内），不再实现 1000 关内容。
export const MAX_LEVEL = 300
// Phase 9：终局特别关（L300）专用标识。世界侧据此展示终局 banner，
// 避免把战场状态打进关卡配置（关卡配置只描述“出什么怪”）。
export const FINAL_LEVEL = 300
// 无尽模式起点（提交 E）：301+ 起由 bossPackSize 的每百循环公式推进
// （2026-09-11 出怪重构替代旧 ENDLESS_BOSS_COUNT 章节主题表）。
export const FUTURE_LEVEL_START = 301
// 纯 Boss 关起点（用户定稿 2026-09-23）：250 及以后的关卡整关内容 = bossPackSize(L) 只 Boss，
// 取消铺垫 / 加压 / 喘息 / 护卫 等全部小怪填充（200-249 仍保留原四段混合结构）。
export const PURE_BOSS_LEVEL = 250
// P2-C 重测序（2026-09-29）：按「机制原型危险度（层 A）」升序登场——增殖型
// (split/summoner/healer/devourer) 压轴 L85-100，基础位移占 L5-25。配合
// virusFirstAppearLevel 让每类机制先以普通波低压力亮相、再当 Boss（先教后考）。
// 见 reports/UNLOCK_DEBUT_AUDIT.md。核弹(w18)保持 L180 终局解锁不动。
export const VIRUS_UNLOCK_ORDER: VirusType[] = [
  'fast', 'mid', 'slow', 'tadpole', 'fan', 'spore', 'vampire', 'berserk', 'explode', 'charger',
  'magnet', 'reflector', 'frost', 'track', 'shield', 'ghost', 'devourer', 'healer', 'split', 'summoner',
]

// ---------- 出怪重构（2026-09-11 用户定稿）：200+ 每关出 Boss ----------
// 规则（用户两轮指令 + AskUserQuestion 档位确认「直推不加盖」）：
// 1) 200 起每一关都有 Boss：普通关第 4 波（原峰值段）替换为 Boss 收官波；
//    5/10 节点关取消第一波普通病毒波，开场第 1 波直接出 Boss（其余波次保留普通节奏）。
// 2) Boss 数量：b(L) = 1 + floor((L-201)/10)（每过十关口 +1）+ (L%5===0 ? 2 : 0)。
//    锚点：L201=1、L205=3、L210=3、L211=2、L215=4、L220=4、L221=3、L225=5、
//    L230=5、L240=6、L250=7、L260=8、L270=9、L275=10、L280=10、L290=11、L299=10。
//    （261-299 段峰值 12 只封顶前的极限 10~11 只；技能并发闸 max 2 + Boss 秒级限伤钳自动兜底。）
// 3) 300+（无尽）：每 100 关一个循环——套用 200-299 的关位表格公式，整体 +1/百档：
//    b(L) = bTableAt(200 + ((L-200)%100)) + floor((L-200)/100)，
//    即 L301=b(201)+1=2、L310=b(210)+1=4、L411=b(211)+2=4、L499=b(299)+2=12。
//    整百关（300/400/500…）为全 Boss 终局（20 种全出战 4 波 + 精英护卫团）。
// 4) Boss 类型全局轮转游标：从 200 起每出一只消耗一节固定洗牌序列，20 种轮一遍
//    前不重复（bossCursorAt/bossRotationAt，见轮转函数区）。
// 5) 精英及以上出现率逐百抬升（eliteRatioFor：200 起 .20 → 300 .24 → 400 .28 → …封顶 .40）。
export const FINAL_BOSS_COUNT = 20 // 整百终局：20 种病毒全部以 Boss 衔级出战
export function lateDifficultyTier(level: number): number {
  return Math.max(0, Math.floor((Math.min(MAX_LEVEL, Math.max(1, Math.round(level))) - 200) / 25))
}
export function isCenturyFinalLevel(level: number): boolean {
  const L = Math.max(1, Math.round(level))
  return L >= 300 && L % 100 === 0
}
// 200+ 非整百 Boss 数（含 300+ 无尽循环映射）：见上方规则 2)/3)。
export function bossPackSize(level: number): number {
  const L = Math.max(1, Math.round(level))
  if (isCenturyFinalLevel(L)) return FINAL_BOSS_COUNT
  if (L < 200) return 1 // 200 前不开启该轮换公式（Boss 关仍每 5 关一只）
  const mapped = 200 + ((L - 200) % 100)
  const cycle = Math.floor((L - 200) / 100)
  return 1 + Math.floor((mapped - 201) / 10) + (mapped % 5 === 0 ? 2 : 0) + cycle
}
// 300+ 每百的整个周期内，curl 指针：201..299 这 100 关位置的基础值之和。
// bossCursorAt(level) = Σ_{k=200}^{level-1} bossPackSize(k)
// （无尽 300+ 每百段与 200-299 全量一一对应，段内前缀和可加）。
// prefixSegment(k) = Σ_{j=0}^{k} bossPackSize(200+j)（k∈0..99）；totalCycle = 一整段 100 关的和。
const BOSS_CYCLE_PREFIX = (() => {
  const prefix = new Map<number, number>() // 段内位置 k → Σ 前 k+1 关
  let acc = 0
  for (let k = 0; k < 100; k++) {
    acc += bossPackSize(200 + k)
    prefix.set(k, acc)
  }
  return { prefix, totalCycle: acc }
})()
export function bossCursorAt(level: number): number {
  const L = Math.max(1, Math.round(level))
  if (L <= 200) return 0
  const offset = L - 200
  const cycle = Math.floor(offset / 100)
  const k = offset % 100 // 段内 0..99
  const before = k === 0 ? 0 : BOSS_CYCLE_PREFIX.prefix.get(k - 1)!
  return cycle * BOSS_CYCLE_PREFIX.totalCycle + before
}
// Boss 总血量份额：最多 0.95（旧 0.38 + 0.06×(只数-1)，2026-09-11 起对全部份 clamp ≤0.95，
// 防止 11+ 只的高度 1 阶段预算溢出；② 档位表 10+ 只的比例核定，见出怪重构报告）。
export const BOSS_PACK_HP_STEP = 0.06
export function bossTotalShareFor(packSize: number): number {
  const count = Math.max(1, Math.round(packSize))
  return Math.min(0.95, 0.38 + Math.max(0, count - 1) * BOSS_PACK_HP_STEP)
}
export const LATE_BOSS_ESCORT_ROUNDS = 1  // 原每档护卫轮次后台（200 起被新结构取代）——保留
export const ELITE_UNLOCK_LEVEL = 200      // 200 关后普通关精英比例翻倍（10%→20%）
// 侧翼入场变奏起始关（2026-09-21 出怪复杂化）：100 起 加压/峰值/收官散点开始从两侧入场
export const SIDE_FLANK_MIN_LEVEL = 100
// 精英及以上占比：200 前 10%；200-299 为 20%；300 起每百 +0.04（300→0.24、400→0.28），封顶 0.40
export function eliteRatioFor(level: number): number {
  const L = Math.max(1, Math.round(level))
  if (L < ELITE_UNLOCK_LEVEL) return 0.1
  if (L < 300) return 0.2
  return Math.min(0.4, 0.2 + 0.04 * Math.floor((L - 200) / 100))
}

// 出怪复杂化档位（2026-09-22）：0=早期（<100，保持原四段核心逻辑不变）；
// 1=100~199（侧翼已上线，本层再加波次细分/类型池重洗/段序变奏）；
// 2=200+（genLateLevel 再加跨段突袭浪与更细波次）。该档位仅作为"附加变化层"开关，
// 不改动四段节奏、血量预算守恒、威胁护栏、Boss 轮转等任何核心出怪契约。
export function complexityTier(level: number): 0 | 1 | 2 {
  const L = Math.max(1, Math.round(level))
  if (L >= 200) return 2
  if (L >= SIDE_FLANK_MIN_LEVEL) return 1
  return 0
}

// ---------- 脚本化相位图灰度开关（2026-09-26 出怪重构） ----------
// 出怪体系从「固定波次」升级为「相位图 + 运行时触发」。为让重构可分阶段验证、
// 且任何一步都能一键回退，新旧两条路径由本开关选择。
//
// 关键约束：useSpawnScript 必须在 genLevel 构造 SeededRandom（levels.ts:713）**之前**
// 求值（本函数不消费任何熵，保证旧路径随机流逐位不变）。
// 注意 tests.ts:3309 的自反式 deepEqual 抓不到跨版本漂移（新旧实现各自自洽都能通过），
// 真正守门的是 tools/spawnGolden.ts 的跨版本指纹比对。
// 2026-09-26：gate 已翻转为 enabled:true / minLevel:1（用户定稿"全部关卡启用含 1-99"）；
// 整百终局（L>=300 & %100==0）不进相位图，仍走 genCenturyFinalLevel 骨架（用户定稿"保持骨架内部增强"，P7 增强）。
export interface SpawnScriptGate {
  /** 总开关：false = 全部走旧路径 */
  enabled: boolean
  /** 段闸门：L >= minLevel 才走新路径 */
  minLevel: number
  /** 金丝雀：单关灰度 */
  whitelist: ReadonlySet<number>
  /** 逃生舱：某关出问题立刻关（初值含整百关） */
  blacklist: ReadonlySet<number>
}

export const SPAWN_SCRIPT_GATE: SpawnScriptGate = {
  enabled: true,
  minLevel: 1,
  whitelist: new Set<number>(),
  blacklist: new Set<number>(),
}

/**
 * 该关卡是否走脚本化相位图。
 * @param override 显式强制（新测试用 true 验证脚本、false 验证旧路径）；缺省听 gate。
 */
export function useSpawnScript(level: number, override?: boolean): boolean {
  if (override === true) return true
  if (override === false) return false
  const L = Math.max(1, Math.round(level))
  const g = SPAWN_SCRIPT_GATE
  if (!g.enabled) return false
  if (g.blacklist.has(L)) return false
  return L >= g.minLevel || g.whitelist.has(L)
}

// 加压/峰值的特殊病毒按机制系投入（Phase 8b 用户定稿，普通分支与 200+ 新分支共用）：
// 分裂/繁殖系与 buff/控制/防御等机制型；normal/fast/explode 炮灰不进压缩段。
export const MECHANIC_HEAVY: ReadonlySet<VirusType> = new Set([
  'split', 'mid', 'track', 'healer', 'shield', 'fan', 'tadpole', 'slow',
  'magnet', 'vampire', 'devourer', 'summoner', 'ghost', 'frost', 'spore',
  'charger', 'reflector', 'berserk',
])
export function heavyKindsOf(pool: VirusType[]): VirusType[] {
  const heavy = pool.filter(t => MECHANIC_HEAVY.has(t))
  return heavy.length ? heavy : pool.slice()
}
export function heavyLimitOf(pool: VirusType[]): number {
  return Math.max(2, Math.min(6, pool.length))
}

// ---------- 200+ Boss 类型全局轮转游标 ----------
// 规则 4）：Boss 序列 = 20 种特殊病毒固定种子洗牌一次（无随机源，确定性全局唯一），
// 从 200 起每出 Boss 一只消耗一节；同一循环内 20 种各自恰好一次，杜绝同关/近关重复。
// 洗牌种子固定为 20260911（2026-09-11 出怪重构定稿日），与关卡 salt 无关——轮转契约
// 必须跨关稳定，salt 只扰动波内结构、不扰动 Boss 身份。
const BOSS_SEQ_SEED = 20260911
export const BOSS_SEQUENCE: VirusType[] = (() => {
  const seq = VIRUS_UNLOCK_ORDER.slice()
  let s = BOSS_SEQ_SEED
  const next = () => {
    s = (s * 1103515245 + 12345) >>> 0
    return s / 4294967296
  }
  for (let i = seq.length - 1; i > 0; i--) {
    const j = Math.floor(next() * (i + 1))
    const tmp = seq[i]; seq[i] = seq[j]; seq[j] = tmp
  }
  return seq
})()
// 本关哪 1..N 节该出哪几种：从全局游标取连续 N 节（确定性子序列）。
export function bossTypeAtCursor(cursor: number): VirusType {
  return BOSS_SEQUENCE[((cursor % BOSS_SEQUENCE.length) + BOSS_SEQUENCE.length) % BOSS_SEQUENCE.length]
}
// 同关取 N 只且互不相同：从 cursor 起逐节取，跨循环不卡壳。
// count ≤ 20 时为严格连续切片（20 轮转窗口内天然互异）；count > 20（无尽每百
// 循环后段，如 L2995=39 只）则第 21 节起滚动重复，仍保持确定性。
// 返回的类型数组可被 bossComboOk 二次过滤（调用方保持确定性）。
export function bossTypesForCursor(cursor: number, count: number): VirusType[] {
  const n = Math.max(1, Math.round(count))
  const picked: VirusType[] = []
  for (let i = 0; i < n; i++) {
    const t = bossTypeAtCursor(cursor + i)
    if (picked.length >= BOSS_SEQUENCE.length || !picked.includes(t)) picked.push(t)
  }
  return picked
}

// ---------- Phase 9：多 Boss 技能调度（纯函数，供 world 与测试共用） ----------
// 世界级调度器：多 Boss 关把"同时 active 的技能数"限制在可读上限内，
// 被延迟的技能保留自身冷却，只顺延到下一个可读窗口（不静默取消）。
export type BossSkillKind =
  | 'dash'      // fast/track/fan/charger：冲锋/突进类（锁定+预警+主动单线）
  | 'area'      // mid/slow/frost/spore/explode：范围封锁
  | 'support'   // healer/shield/vampire/tadpole/summoner：召唤/治疗/护盾
  | 'burst'     // ghost/berserk：相位/爆发

export function bossSkillKind(type: string): BossSkillKind {
  switch (type) {
    case 'fast': case 'track': case 'fan': case 'charger': return 'dash'
    case 'mid': case 'slow': case 'frost': case 'spore': case 'explode': return 'area'
    case 'healer': case 'shield': case 'vampire': case 'tadpole': case 'summoner': return 'support'
    default: return 'burst'
  }
}

// 单关同时 active 的 Boss 技能数上限：L225 起可 2（终局阶梯给读性留缝），此前 1
export function bossSkillConcurrencyLimit(level: number): number {
  return level >= 225 ? 2 : 1
}

// 全屏/大范围封锁类（area + burst）与冲锋（dash）是否冲突：同一帧不得同时开始
export function isConflictingBossSkill(aType: string, bType: string): boolean {
  const ka = bossSkillKind(aType)
  const kb = bossSkillKind(bType)
  return (ka === 'dash' && (kb === 'area' || kb === 'burst'))
    || (kb === 'dash' && (ka === 'area' || ka === 'burst'))
    || (ka === kb && (ka === 'area' || ka === 'burst'))
}

export function canStartBossSkill(level: number, activeKinds: string[], want: string): boolean {
  if (activeKinds.length >= bossSkillConcurrencyLimit(level)) return false
  // 冲突检查：与任意当前 active 的全屏/突进技能同帧开始会叠加成不可反制
  if (activeKinds.some(other => isConflictingBossSkill(other, want))) return false
  return true
}

export function virusUnlockLevel(type: VirusType): number {
  const index = VIRUS_UNLOCK_ORDER.indexOf(type)
  return index < 0 ? 1 : 5 * (index + 1)
}

// P2-C（2026-09-29）：机制「首次亮相」等级 = Boss 登场前 ~10 关以普通波低压力现身
// （先教后考）。仅影响普通出怪池的准入，不改 Boss 登场等级、不改总 HP 守恒。
export function virusFirstAppearLevel(type: VirusType): number {
  return Math.max(5, virusUnlockLevel(type) - 10)
}

// ---------- Phase 2a：战斗预算曲线（V4FLASH 数值重构 Phase 2 关卡战斗侧） ----------
// spec §4 Phase 2 推荐形式：progression(L) = clamp(1 + a×(1−exp(−L/tau)) + b×L, min, max)。
// Phase 0 基线实测（reports/APK_BALANCE_BASELINE.md）：当前预算曲线产生的关长普遍只有
// 目标的一半（L1 7.9s / L200 22.9s / L300 55.6s），且所需预算倍率非单调
// （早段 ×4、中段 ×2~3、L200 峰值 ×3+、L250+ 随多 Boss 阶梯回落到 ×1.5），
// 与单一 concave 曲线族不兼容（推导见 reports/PHASE2A_BUDGET_CURVE.md）。
// 因此按 spec 的 combatBudget/playerPowerBudget 两预算架构落地为「战斗预算乘区」：
// - 旧分段指数曲线保持不动（仍经 baseHp 锚定单只病毒 TTK、经 levelBonus 锚定经济）；
// - 战斗预算 = max(旧预算 × combatBudgetMul(L) + 新手 pad, lateFloor 软地板)；
// - 乘区曲线本体就是 spec 推荐形式（saturation + 线性段），200 后随多 Boss 阶梯
//   线性回落到 endMul（AGENTS.md：后期难度 = 机制组合 + Boss 数量/技能错峰 + 实体压力，
//   不能只靠 HP 膨胀）；
// - lateFloor 软地板 = APK 附录 B 平均预算（D=1 子弹单位 × aveHpUnit 校准）× floorK，
//   L80 起生效（APK 口径），floorK 按 spec 要求经 6/8/10 实验矩阵选定（不直接写死 10）。
// BUDGET_CURVE 为可变对象：tools/budgetCurveLab.ts 在实验进程内改写做候选扫掠；
// 运行时与测试只读。enabled=false 完全回到 Phase 0 旧曲线（对照组）。
export interface BudgetCurveParams {
  a: number         // 饱和指数项系数（spec 形式）
  b: number         // 线性项系数（spec 形式）
  tau: number       // 饱和时间常数（关）
  start: number     // 乘区起始关：此前恒 1（L20 实测对预算增量极敏感，track 首秀冻结，见报告）
  peakEnd: number   // 乘区峰值关（此后随多 Boss 阶梯线性回落到 endMul）
  endMul: number    // L300 末端乘区
  padK: number      // 新手 pad 斜率（Boss 关）：pad(L) = max(0, padEnd−L) × padK（Boss 首秀关实测脆弱，斜率受限）
  padEnd: number    // pad 终止关（L20）
  padKNormal: number// 新手 pad 斜率（普通关）：普通早段关实测耐压（L1-L4 ×9~12 仍 10/10），
                    // 需要远大于 Boss 关的斜率才能达到 30~45s 目标带（L6-L9/L11-L14 生成调度约束）
  padK2: number     // 早早段附加 pad 斜率（L1-L4 普通关，进一步补足 L1 数量需求）
  padEnd2: number   // 附加 pad 终止关（L5）
  floorK: number    // lateFloor(L80) 档：6/8/10 实验矩阵
  aveHpUnit: number // APK AVE(D=1) → 本项目 HP 量纲的校准常数
  // 数量耦合指数（分段，实测弹性驱动，见 countThetaAt）：
  // countBoost = (新预算/旧预算)^θ。纯 HP 预算对 L1/L200/L300 关长几乎无效
  // （生成调度/Boss 秒级限伤约束），预算提升必须转化为出怪数量/组成（AGENTS.md：实体压力）；
  // 但中段首秀关（L50 tadpole 实测）对数量敏感，θ 须分段时间。
  thetaEarly: number  // L≤30：早段生成调度约束 → 预算增量主要转数量
  thetaMid: number    // 50≤L≤150：中段 HP 弹性高、数量敏感（tadpole 等繁殖系）→ 主要转血量
  thetaLate: number   // L≥200：后段 Boss 限伤封顶 + 预热波调度约束 → 转数量
  enabled: boolean  // false = 纯旧曲线（Phase 0 口径）
}

// 默认值 = budgetCurveLab 实验矩阵选定档（选定过程见 reports/PHASE2A_BUDGET_CURVE.md）
// 2026-09-03 用户实测修正：padKNormal 400→30、padK2 600→20。原值把 L1 预算放大 ~30 倍
// （pad 10000 vs 基础 ~330），经数量耦合变成满屏 70 血病毒，新手关完全不可玩。
// 前 10 关从简：稀疏教学、缓慢加压（用户指示：估计值直接落地，后续按试玩反馈微调）。
export const BUDGET_CURVE: BudgetCurveParams = {
  a: 1.7, b: 0.0028, tau: 50, start: 20, peakEnd: 200, endMul: 1.0,
  padK: 60, padEnd: 20, padKNormal: 30, padK2: 20, padEnd2: 5, floorK: 10, aveHpUnit: 115,
  thetaEarly: 1, thetaMid: 0, thetaLate: 1.7, enabled: true,
}

export const LATE_FLOOR_START = 80 // APK：L80 后预算地板（spec 附录 B）

// 战斗预算乘区：spec 推荐曲线形式（saturation + 线性），start 前恒 1，
// peakEnd 后线性回落到 endMul（多 Boss 阶梯承接后期难度，避免纯 HP 膨胀）。
export function combatBudgetMul(level: number, p: BudgetCurveParams = BUDGET_CURVE): number {
  const L = Math.max(1, Math.round(level))
  if (L <= p.start) return 1
  const rise = (x: number) => 1 + p.a * (1 - Math.exp(-x / p.tau)) + p.b * x
  if (L <= p.peakEnd) return rise(L - p.start)
  const peak = rise(p.peakEnd - p.start)
  if (L >= MAX_LEVEL) return p.endMul
  return peak + (p.endMul - peak) * ((L - p.peakEnd) / (MAX_LEVEL - p.peakEnd))
}

// APK 附录 B 平均预算（C=L、D=1 子弹单位；经 aveHpUnit 校准到本项目 HP 量纲）。
// 仅作 lateFloor 软地板的独立校准指标（spec §1.1 第 19 条），不直接生成关卡预算。
export function apkAveReference(level: number, p: BudgetCurveParams = BUDGET_CURVE): number {
  const C = Math.max(1, Math.round(level))
  let units: number
  if (C <= 50) units = C * 2.7
  else if (C <= 100) units = Math.round((C - 50) * 0.5 + 50) * 2.7
  else if (C <= 200) units = Math.round((C - 100) * 0.25 + 75) * 2.7
  else units = 270
  return units * p.aveHpUnit
}

// 旧曲线（Phase 0 口径）：新手段血量加成 L1 +114 线性递减到 L20 +0。
// Phase 6A：L1-18 关长 27~40s 偏短、普通病毒实战 TTK <1s，抬高前 20 关预算而不影响中后期曲线。
export function legacyLevelHp(level: number): number {
  const L = Math.max(1, Math.round(level))
  return Math.round(200 * progressionScale(L) + Math.max(0, 20 - L) * 6)
}

// 繁殖系首秀关保护（Phase 2a 实测：L50 tadpole 对预算增量超线性敏感——血量 ↑ →
// 母体存活 ↑ → 后代波次 ↑ → 压力近指数；×1.76 → 6/10、×2 纯血量 → 3/10、×6 → 2/10。
// 预算冻结在旧曲线，满足「L50 不更差」硬约束；首秀编排归 Phase 3、繁殖机制归 Phase 4。）
export const BREED_DEBUT_TYPES: VirusType[] = ['tadpole', 'summoner']
export const BREED_DEBUT_LEVELS: ReadonlySet<number> = new Set(BREED_DEBUT_TYPES.map(t => virusUnlockLevel(t)))

// 关卡总血量（提交 B：APK 数值照搬）：2800 关内直接查 dbBug.total_hp 表，
// 2800 关之后 ×1.02^(L−2800) 连乘（APK 表穷尽后的可玩延续，spec 附录 C）。
// 该函数是关卡预算的唯一定锚：普通/Boss 预算、威胁预算、段落拆分全部由它派生出
// 的 hpBudget 分配（四段节奏、峰值 45% 护栏、deferred 治理机制层不动，见 genLevel）。
export function apkTotalHp(level: number): number {
  const L = Math.max(1, Math.round(level))
  if (L <= LEVEL_COUNT) return LEVEL_TOTAL_HP[L - 1]
  return Math.round(LEVEL_TOTAL_HP[LEVEL_COUNT - 1] * Math.pow(1.02, L - LEVEL_COUNT))
}

export function levelHpWith(level: number, p: BudgetCurveParams): number {
  const L = Math.max(1, Math.round(level))
  // enabled=false 仍回到 Phase 0 旧曲线（对照组，budgetCurveLab 扫掠用）；
  // enabled=true 即 APK 表口径（BUDGET_CURVE 的曲线/pad/floor 参数随之不再参与,
  // 仅保留 legacyLevelHp / apkAveReference 作为对照参考导出）。
  if (!p.enabled) return legacyLevelHp(L)
  return apkTotalHp(L)
}

export function levelHp(level: number): number {
  return levelHpWith(level, BUDGET_CURVE)
}

export function levelBudgetWith(level: number, p: BudgetCurveParams): LevelBudgetProfile {
  const L = Math.max(1, Math.round(level))
  // 提交 B：预算 = apkTotalHp(L)（301+ 无尽段直接在表内/×1.02 连乘区取值，
  // 不再叠加章节倍率——表本身已包含 2800 关内的全部增长）；威胁/间隔/并发等
  // 派生口径保持原样，机制层约束（峰值 45% 护栏等）不随数值照搬而变化。
  const hpBudget = Math.round(levelHpWith(L, p))
  return {
    hpBudget,
    threatBudget: Math.round(hpBudget * (1 + Math.min(2.4, L / 90))),
    categoryBudget: hpBudget,
    spawnInterval: Math.max(180, 760 - Math.min(520, L * 4)),
    concurrency: Math.min(180, 10 + Math.floor(L * 1.5)),
    entityPeak: Math.min(512, 32 + Math.floor(L * 3.2)),
  }
}

export function levelBudget(level: number): LevelBudgetProfile {
  return levelBudgetWith(level, BUDGET_CURVE)
}

export function threatCostFor(type: VirusType, rank: VirusRank = 'normal', count = 1): number {
  // Phase 6A 实测校正：track/fan/spore/ghost 死亡归因高于原成本档，slow 是命中放大器。
  const base: Record<VirusType, number> = {
    normal: 0.2, fast: 1, mid: 1, split: 4, track: 3, slow: 2, healer: 3, explode: 3,
    shield: 3, fan: 3, tadpole: 3, magnet: 3, vampire: 3, devourer: 4, summoner: 4,
    ghost: 4, frost: 2, spore: 3, charger: 3, reflector: 3, berserk: 2,
  }
  const rankMul = rank === 'boss' ? 3 : rank === 'miniboss' ? 2 : rank === 'elite' ? 1.35 : 1
  return base[type] * rankMul * Math.max(1, count)
}

export function activeVirusPool(level: number): ActiveVirusPool {
  const L = Math.max(1, Math.round(level))
  // P2-C（2026-09-29）：普通池准入用「首现等级」——机制先以普通波低调亮相，
  // 再在 virusUnlockLevel 处作为 Boss 首秀（先教后考）。
  const unlocked = VIRUS_UNLOCK_ORDER.filter(type => virusFirstAppearLevel(type) <= L)
  // 可出怪池容量：每 10 关 +1（L5 起 3 个，L15 4 个……，满 20 后不再增长）
  const capacity = Math.min(20, 3 + Math.floor(Math.max(0, L - 5) / 10))
  // FIFO：从最晚解锁的类型往前取 capacity 个；池满时最早的被顶掉
  const fifo = unlocked.slice(Math.max(0, unlocked.length - capacity))
  return { debutOrder: VIRUS_UNLOCK_ORDER.slice(0, Math.floor(L / 5)), fifo, capacity, active: fifo.slice() }
}

function S(
  type: VirusType,
  count: number,
  gap: number,
  rank?: VirusRank,
  hp?: number,
  phase?: SpawnEntry['phase'],
  formation?: SpawnEntry['formation'],
): SpawnEntry {
  const result: SpawnEntry = { type, count, gap }
  if (rank !== undefined) result.rank = rank
  if (hp !== undefined) result.hp = hp
  if (phase !== undefined) result.phase = phase
  if (formation !== undefined) result.formation = formation
  return result
}

// 普通关四段节奏的血量预算占比：铺垫 20% / 加压 35% / 喘息 15% / 峰值 30%
export const PHASE_HP_SHARE = { buildup: 0.2, press: 0.35, breather: 0.15, peak: 0.3 } as const
// 峰值段威胁成本占关卡威胁预算的上限（压力护栏）
export const PEAK_THREAT_CAP = 0.45
// 加压/峰值重型病毒的体型层级（sizeTier 4，config.ts SIZE_TIER_SCALE = 1.33×基准）：
// 高血配大体型，分裂子代按 VIRUS_SIZE_RATIO 逐代缩小、层级随代际降 1，
// 体量与血量双重存在感（Phase 8b 的 HEAVY_SIZE=1.25 在 Phase 3 并入 sizeTier 体系，
// 半径 52.5 → 55.9（+6.4%），仅影响普通关加压/峰值段，Boss 关无重型 entry）。
export const HEAVY_SIZE_TIER = 4

// ---------- 出怪原型（archetype）：L>=100 起按种子抽签，驱动整关组合与入场模式 ----------
// 用户反馈「150/200 后出怪一成不变」——只做类型池洗牌不足以改变观感。原型直接改整关
// 的构成维度：相位血量分布（前压/后压）、子波密度、类型池倾向（虫潮小怪 / 重装机制）、
// 数量与体型缩放（多而碎 vs 少而悍）、编队率、侧翼密度、分裂倾向。
// 硬约束（核心出怪逻辑不变）：总血量预算守恒（份额叠加后重归一；hp×count 与 count 无关）、
// 峰值威胁仍过 clampPeakThreat 护栏、Boss 数量/收官位/节点首波不变、L>=100 侧翼仅限
// press/peak 且左右两侧都出现（tests.ts 侧翼契约）、L<100 不消费随机源（旧随机流逐位不变）。
export type SpawnArchetype = 'swarm' | 'heavy' | 'flank' | 'formation' | 'cascade' | 'mixed'

export interface ArchetypeProfile {
  shareBias: { buildup: number; press: number; breather: number; peak: number }
  subWaves: readonly [number, number]
  countScale: number
  sizeTierBias: number
  formationBias: number
  flankDensity: number
  splitBias: number
  pool: 'cheap' | 'heavy' | 'all'
}

export const SPAWN_ARCHETYPES: Record<SpawnArchetype, ArchetypeProfile> = {
  // 虫潮：铺垫/喘息拉长，大量小只低血、高编队率，靠数量与流速施压
  swarm: { shareBias: { buildup: 0.06, press: -0.05, breather: 0.05, peak: -0.06 }, subWaves: [2, 3], countScale: 1.6, sizeTierBias: -1, formationBias: 0.85, flankDensity: 0.5, splitBias: 0, pool: 'cheap' },
  // 重装：加压/峰值吃重，少而悍、大体型、低编队（散点推进）
  heavy: { shareBias: { buildup: -0.06, press: 0.07, breather: -0.04, peak: 0.03 }, subWaves: [1, 2], countScale: 0.55, sizeTierBias: 1, formationBias: 0.2, flankDensity: 0.95, splitBias: 0, pool: 'heavy' },
  // 包抄：侧翼密度拉满，散点从两侧交替压上（左右两侧契约仍满足）
  flank: { shareBias: { buildup: 0, press: 0.03, breather: -0.02, peak: -0.01 }, subWaves: [2, 3], countScale: 1.15, sizeTierBias: 0, formationBias: 0.35, flankDensity: 1, splitBias: 0, pool: 'all' },
  // 阵型：编队率拉满、子波少而整，同帧阵型齐射
  formation: { shareBias: { buildup: 0.02, press: 0, breather: 0.03, peak: -0.05 }, subWaves: [1, 2], countScale: 1.05, sizeTierBias: 0, formationBias: 1, flankDensity: 0.3, splitBias: 0, pool: 'all' },
  // 分裂潮：分裂深度偏置，峰值段制造分裂树
  cascade: { shareBias: { buildup: -0.03, press: 0.04, breather: -0.02, peak: 0.01 }, subWaves: [2, 3], countScale: 0.85, sizeTierBias: 0, formationBias: 0.3, flankDensity: 0.6, splitBias: 1, pool: 'all' },
  // 混编：基线（标准关，保留原节奏）
  mixed: { shareBias: { buildup: 0, press: 0, breather: 0, peak: 0 }, subWaves: [1, 2], countScale: 1, sizeTierBias: 0, formationBias: 0.55, flankDensity: 0.6, splitBias: 0, pool: 'all' },
}

export const ARCHETYPE_KEYS = Object.keys(SPAWN_ARCHETYPES) as SpawnArchetype[]

// 按种子确定性抽原型；L<100（tier 0）恒 mixed 且不消费随机源（保持旧随机流逐位不变）。
export function pickArchetype(rawL: number, rand: () => number): SpawnArchetype {
  if (complexityTier(rawL) < 1) return 'mixed'
  const i = Math.floor(rand() * ARCHETYPE_KEYS.length)
  return ARCHETYPE_KEYS[Math.min(i, ARCHETYPE_KEYS.length - 1)]
}

// 份额叠加后重归一：总血量预算守恒（四段之和恒为 1）。
export function archetypeShares(arch: SpawnArchetype): { buildup: number; press: number; breather: number; peak: number } {
  const b = SPAWN_ARCHETYPES[arch].shareBias
  const raw = {
    buildup: Math.max(0.08, PHASE_HP_SHARE.buildup + b.buildup),
    press: Math.max(0.18, PHASE_HP_SHARE.press + b.press),
    breather: Math.max(0.06, PHASE_HP_SHARE.breather + b.breather),
    peak: Math.max(0.2, PHASE_HP_SHARE.peak + b.peak),
  }
  const sum = raw.buildup + raw.press + raw.breather + raw.peak
  return { buildup: raw.buildup / sum, press: raw.press / sum, breather: raw.breather / sum, peak: raw.peak / sum }
}

// 原型子波数：区间内按种子取整数。
export function archetypeSubWaves(arch: SpawnArchetype, rand: () => number): number {
  const [lo, hi] = SPAWN_ARCHETYPES[arch].subWaves
  return lo + Math.floor(rand() * (hi - lo + 1))
}

// 原型类型池：cheap=非重型小怪流，heavy/all=机制池（all 为原行为）。
export function archetypeKinds(kinds: VirusType[], pool: ArchetypeProfile['pool']): VirusType[] {
  const heavy = heavyKindsOf(kinds)
  if (pool === 'cheap') {
    const set = new Set(heavy)
    const cheap = kinds.filter(k => !set.has(k))
    return cheap.length ? cheap : kinds
  }
  return heavy.length ? heavy : kinds
}

// 原型体型层级（钳 3..5，避免极端半径）。
export function archetypeSizeTier(arch: SpawnArchetype): number {
  return Math.max(3, Math.min(5, HEAVY_SIZE_TIER + SPAWN_ARCHETYPES[arch].sizeTierBias))
}

// 编队矩阵（formations.ts FORMATION_MATRIX，450 命名成员）：四段（铺垫/加压/喘息/峰值）
// 当 count>=2 均可编队（2026-09-15，旧「编队只用于加压/峰值段」撤销）：ring 族需足够
// 成员（<4 回退 vee），stream 族用短 gap 鱼贯
function pickFormation(rand: () => number, entry: SpawnEntry, bias = 1): void {
  if (entry.count < 2) return
  // 原型编队率：bias<1 时按概率跳过编队（退化为散点）；bias=1 恒编队，
  // 不消费额外随机源 → L<100 旧路径随机流逐位不变。
  if (bias < 1 && rand() > bias) return
  let f = FORMATION_MATRIX[Math.floor(rand() * FORMATION_MATRIX.length)]
  if (isRingFamily(f) && entry.count < 4) f = 'vee'
  if (isStreamFamily(f)) entry.gap = Math.min(entry.gap, 120)
  entry.formation = f
}

// ---------- 侧翼入场变奏（2026-09-21 出怪复杂化，用户「150/200 后出怪一成不变」） ----------
// 后期关卡（rawL>=100）加压/峰值散点从屏幕两侧交替入场，打破「永远顶部入」：
// - 只加 flank 标记（startWave/spawnVirus 按标记派生初始位置与初速度方向），
//   类型/数量/血量/计时全部不动 → 预算与威胁零变化；
// - 确定性：不消费随机源（同一次展开内每第 2 个候选 L/R 交替），同关同种子可复现；
// - 豁免由调用方 eligible 谓词表达：编队（同帧阵型契约，侧翼组不再编队）、
//   Boss（顶部入场 + 预警契约）、铺垫/喘息（节奏保序）、单只普通非精英（战中增援语义）；
// - allowFormation=false 的段（Boss 收官波/整百终局）不给未侧翼 entry 补编队，
//   保持该段原有的"纯散片"语义。
// - allowFormation=false 的段（Boss 收官波/整百终局）不给未侧翼 entry 补编队，
//   保持该段原有的"纯散片"语义。
// 注意：编队采样与打散分两遍执行（先全部 pickFormation、再全部 scatter），保持 L<100
// 旧路径的随机数消费顺序逐位不变（压段式/峰值段 = 先选形再打散）。
function decorateWithSide(
  entries: SpawnEntry[],
  rand: () => number,
  eligible: (e: SpawnEntry) => boolean,
  allowFormation: boolean,
  opts: { formationBias?: number; flankEvery?: number } = {},
): SpawnEntry[] {
  const formationBias = opts.formationBias ?? 1
  // 侧翼密度：flankEvery=2 → 每第 2 个候选侧翼（原行为）；=1 → 每个合格候选都侧翼。
  // 侧别按「已侧翼序号」奇偶交替，保证 flanked>=2 时左右两侧都出现（tests.ts 契约）。
  const flankEvery = Math.max(1, Math.round(opts.flankEvery ?? 2))
  let n = 0
  let flankIdx = 0
  for (const e of entries) {
    if (eligible(e)) {
      if (n % flankEvery === 0) {
        e.flank = flankIdx % 2 === 0 ? 'left' : 'right'
        flankIdx += 1
      }
      n += 1
    }
    if (allowFormation && e.flank === undefined) pickFormation(rand, e, formationBias)
  }
  const out: SpawnEntry[] = []
  for (const e of entries) out.push(...scatterEntry(rand, e))
  return out
}
// 加压/峰值常规候选：数量≥2、精英衔级、或单只特殊病毒（Boss 关峰值段大量 c1 特殊
// 病毒，全不出侧面就只剩顶部一种入口）；单只普通 = 战中增援语义，不侧翼。
function flankEligible(e: SpawnEntry): boolean {
  return e.count >= 2 || e.rank === 'elite' || e.type !== 'normal'
}

// ---------- Phase 3：波次结构参数（spec Phase 3 重点实验与落地档） ----------
// 口径：子波拆分只改"出怪调度结构"，不改任何预算（血量按只数守恒、段占比不变、
// 峰值威胁 45% 护栏在拆分前结算、编队 entry 不拆以保同帧入场）。
// 实验矩阵与选档过程见 reports/PHASE3_SPAWNING.md；WAVE_STRUCTURE 为落地默认，
// genLevel 的 structureOverride 仅供 tools/waveLab.ts 候选扫掠（不入运行时路径）。
export interface WaveStructureParams {
  wavesPerPhase: number     // 普通关四段（铺垫/加压/喘息/峰值）各自的子波数（1 = Phase 2a 每段单波）
  delayMs: number           // 子波内逐只入场间隔 ms（APK 延迟序列 0.12/0.15/0.18s 实验档）
  fixedFirstWave: boolean   // 普通关首波固定编排：类型/数量/延迟由关卡决定，种子只影响后续波
  bossPreheatWaves: number  // Boss 关预热波子波数（1 = 单波；首秀编排关的固定首波不拆）
  debutChoreo: boolean      // 首秀编排关（DEBUT_CHOREO_LEVELS）使用固定编排首波
  debutEscortDelayMs: number// 首秀编排关护卫入场基底延迟 ms（0 = 沿用 3000+rand×2000 现行节奏）
}

// 落地档选定（reports/PHASE3_SPAWNING.md §4/§5 实验矩阵）：
// - wavesPerPhase=1 / bossPreheatWaves=1：K×d 与预热波子波矩阵均为零效应或负效应
//   （早段关长缺口由预算斜率与"少而悍"组成决定，非调度结构；预热子波在 L200 反而
//   造成 deferred 42 与 Boss 波错位），维持 Phase 2a 结构；
// - fixedFirstWave=true：普通关首波固定编排（任务落地项），学习窗口；
// - debutEscortDelayMs=9000：L15 首秀关 7/10 → 9/10（choreo v1 矩阵选定档）。
export const WAVE_STRUCTURE: WaveStructureParams = {
  wavesPerPhase: 1, delayMs: 150, fixedFirstWave: true, bossPreheatWaves: 1,
  debutChoreo: true, debutEscortDelayMs: 9000,
}

// 首秀专用编排关（spec Phase 3 重点实验 5：L15 split / L20 track / L45 fan）。
// 沿用 BREED_DEBUT_LEVELS 的显式清单先例：清单内 Boss 关首波替换为确定性编排
// （首秀类型教学小组 + 普通兜底，预算与原预热波逐值一致），建立识别与学习窗口。
export const DEBUT_CHOREO_LEVELS: ReadonlySet<number> = new Set([15, 20, 45])

// 段内随机化：把大 entry 拆成 1~3 个随机子组，血量按 ±35% 抖动但总量守恒，
// 间隔按 0.6~1.5 倍抖动。总血量/威胁预算不变，但同一关不再"固定几只固定体型"。
// 编队成员必须同帧同血量，编队 entry 不拆。
function scatterEntry(rand: () => number, entry: SpawnEntry): SpawnEntry[] {
  // 两只也拆成 1+1，早期关卡否则永远落回固定的整组模板。
  if (entry.formation || entry.count < 2) {
    return [entry]
  }
  const groups = entry.count >= 6 ? 2 + Math.floor(rand() * 2) : 2
  const counts: number[] = []
  let left = entry.count
  for (let g = 0; g < groups; g++) {
    const remaining = groups - g
    const c = g === groups - 1 ? left : Math.max(1, Math.min(left - (remaining - 1), Math.round(left / remaining + (rand() - 0.5) * 2)))
    counts.push(c)
    left -= c
  }
  const totalHp = entry.hp !== undefined ? entry.hp * entry.count : 0
  const result: SpawnEntry[] = []
  const jitters = counts.map(() => 0.65 + rand() * 0.75)
  const jitterSum = jitters.reduce((a, b, i) => a + b * counts[i], 0)
  for (let g = 0; g < groups; g++) {
    const sub = S(entry.type, counts[g], Math.max(180, Math.round(entry.gap * (0.6 + rand() * 0.9))), entry.rank, undefined, entry.phase, entry.formation)
    if (entry.size !== undefined) sub.size = entry.size
    if (entry.sizeTier !== undefined) sub.sizeTier = entry.sizeTier
    if (entry.flank !== undefined) sub.flank = entry.flank // 侧翼标记随拆组继承：子组同侧入场
    if (entry.hp !== undefined) {
      // 血量抖动但整组守恒：jitter 按只数加权归一
      sub.hp = Math.max(1, Math.round(totalHp * jitters[g] / jitterSum))
    }
    result.push(sub)
  }
  return result
}

function entryThreat(entry: SpawnEntry): number {
  return threatCostFor(entry.type, entry.rank || 'normal', entry.count)
}

// 压力护栏自纠正：峰值段威胁超过上限时，从威胁最大的 entry 开始逐只压缩数量
function clampPeakThreat(entries: SpawnEntry[], cap: number): void {
  let total = entries.reduce((sum, e) => sum + entryThreat(e), 0)
  while (total > cap) {
    const target = entries
      .filter(e => e.count > 1)
      .sort((a, b) => entryThreat(b) - entryThreat(a))[0]
    if (!target) break
    target.count -= 1
    total = entries.reduce((sum, e) => sum + entryThreat(e), 0)
  }
}

// ---------- 连续漏怪时间线工具（2026-09-23 漏怪重构） ----------
// 不规则漏怪间隙：短稳漏（450~850ms）为主，偶发 void（长停顿 1.5~3.2s）与偶发 burst
// （短促 220~420ms）；群投（count>=2 非编队）收紧群内间隔形成"一团"观感。lead 即
// startWave 的连续时间线入场延迟，随机源驱动（同盐可复现）→ 主时间线随种子扰动。
export function applyContinuousLeads(entries: SpawnEntry[], rand: () => number): void {
  for (const e of entries) {
    let lead = 450 + rand() * 400
    const roll = rand()
    if (roll < 0.16) lead = 1500 + rand() * 1700 // void：漏怪暂歇
    else if (roll > 0.85) lead = 220 + rand() * 200 // burst：短促密集
    if (!e.formation && e.count >= 2) e.gap = Math.max(160, Math.min(e.gap ?? 300, 260))
    e.lead = Math.round(lead)
  }
}

// 上半屏方向轮转（仅 rawL>=100 调用）：未侧翼 / 未编队 / 非 Boss 的 entry 约 1/3 改从
// 顶角斜插（entry:'corner'），其余保持顶部——与 flank（左上/右上）共同构成"顶部 / 左上 /
// 右上 / 顶角"四向轮转；确定性（不消费随机源）保证同关可复现，与 flank 契约一致。
export function addCornerVariety(entries: SpawnEntry[]): void {
  let i = 0
  for (const e of entries) {
    if (e.flank !== undefined || e.formation !== undefined || e.rank === 'boss') continue
    if (i % 3 === 1) e.entry = 'corner'
    i += 1
  }
}

// 多人缩放（Phase 7M 扩展，用户 2026-09-03 定稿：血量猛加、数量近 1——多人有互相救援+
// 无敌时间，血量天花板远高于单人；实体数量不随人数爆炸，由世界侧上限约束）。
// v11：编队 2~10 人，血量 = 2×人数（10 人 = 20 倍，线性不爆炸），单人恒为 1。
export const SQUAD_HP_MUL = [1, 4, 6, 8, 10, 12, 14, 16, 18, 20] // 下标 = 人数-1（1~10 人）
export const SQUAD_COUNT_MUL = [1, 1, 1.02, 1.04, 1.06, 1.08, 1.1, 1.12, 1.15, 1.2]
export function squadHpMul(squadSize: number): number {
  return SQUAD_HP_MUL[Math.max(1, Math.min(10, Math.round(squadSize))) - 1]
}
export function squadCountMul(squadSize: number): number {
  return SQUAD_COUNT_MUL[Math.max(1, Math.min(10, Math.round(squadSize))) - 1]
}
function squadMul(table: number[], squadSize: number): number {
  return table[Math.max(1, Math.min(10, Math.round(squadSize))) - 1]
}

// Boss 轮换：首秀关 Boss = 当期新病毒（亮相即 Boss，这是第一种病毒的教学规则）；
// 其余 Boss 关用"第几个 Boss 关"做环形索引，从轮换池里取类型，不连打同一只。
// Phase 5（spec §1.2 第 1 条 Boss 适配性）：轮换池中 Boss 适配类型（config.ts
// BOSS_ADAPTED_TYPES——机制在巨体衔级下质变）每循环出现两次，其余类型一次，
// 巨体机制质变的类型优先作为 Boss 载体；frost/ghost/track 等非适配高频杀手
// 的 Boss 衔级出场率相应摊薄（Phase 4 移交的 Boss 衔级残余低估按此数据处理）。
export function bossRotationPool(unlocked: VirusType[]): VirusType[] {
  const adapted = unlocked.filter(type => BOSS_ADAPTED_TYPES.has(type))
  return [...unlocked, ...adapted]
}

function pickBossType(L: number, unlocked: VirusType[]): VirusType {
  const debutChosen = unlocked.filter(type => virusUnlockLevel(type) === L)
  if (debutChosen.length) return debutChosen[0]
  const pool = bossRotationPool(unlocked)
  const bossNum = Math.floor(L / 5)
  return pool[(bossNum - 1) % pool.length] || 'normal'
}

// 多 Boss 组合约束（AGENTS.md）：同组合冲锋系（dash 类）≤2（全屏/突进叠加会把可读
// 预警变成不可反制）；healer+shield+vampire 续航三件套不同场（Phase 4 治疗总量闸 +
// 吸血释放闸已从机制侧压顶，选型侧再断组合）。冲突候选顺延到下一个合规类型（确定性，
// 不使用随机源——L300 固定骨架契约）。
function bossComboOk(picked: VirusType[], candidate: VirusType): boolean {
  const next = [...picked, candidate]
  if (next.filter(type => bossSkillKind(type) === 'dash').length > 2) return false
  if (next.includes('healer') && next.includes('shield') && next.includes('vampire')) return false
  return true
}

// P2-C（2026-09-29）：增殖型机制（split/summoner/healer/devourer）同关同场数量上限。
// 用户实测"多 BOSS 配合最离谱"的根因就是这几类指数膨胀机制同时登场（审计报告 §2/§5.3）：
// split 亡语感染 + summoner 复制链 + healer 续命 + devourer 同化，多只同场 = 多条独立
// 链相乘。生成层此前零组合约束（pickLateBossTypes 纯轮转），本上限直接掐断"同场 N 只
// 增殖 Boss"的基数（详见 reports/UNLOCK_DEBUT_AUDIT.md §7.3）。
export const PROLIFERATION_TYPES: VirusType[] = ['devourer', 'healer', 'split', 'summoner']
export const PROLIFERATION_CAP = 2

// 多 Boss 组合合法性（可被 200+ 生成层、测试共用）：
// ① 增殖型同关 ≤ PROLIFERATION_CAP（硬闸门，杜绝指数膨胀叠加）；
// ② 沿用 legacy bossComboOk 的技能协同约束（dash≤2 / 续航三件套不同场）——多 Boss 同场仍适用。
// 注：反制可达性闸门（玩家已持清场/爆发/控制/破盾武器）在 200+ 恒通过（L180 已全解锁）；
// 普通波首现等级也已落在对应反制武器解锁之后（审计报告 §4.2），故此处只校验组合结构。
export function bossComboLegal(
  roster: VirusType[],
  opts: { proliferationCap?: number } = {},
): boolean {
  const cap = opts.proliferationCap ?? PROLIFERATION_CAP
  const prolif = roster.filter(t => PROLIFERATION_TYPES.includes(t)).length
  if (prolif > cap) return false
  if (roster.filter(t => bossSkillKind(t) === 'dash').length > 2) return false
  if (roster.includes('healer') && roster.includes('shield') && roster.includes('vampire')) return false
  return true
}

// 数量耦合指数的分段取值：两段之间线性过渡，避免档位跳变。
// 分段依据（budgetCurveLab 实测）：早段生成调度约束（θ 大）、中段 HP 弹性高但
// 繁殖系首秀数量敏感（θ 小）、后段 Boss 限伤封顶 + 预热波调度约束（θ 大）。
export function countThetaAt(level: number, p: BudgetCurveParams = BUDGET_CURVE): number {
  const L = Math.max(1, Math.round(level))
  if (L <= 30) return p.thetaEarly
  if (L < 50) return p.thetaEarly + (p.thetaMid - p.thetaEarly) * ((L - 30) / 20)
  if (L <= 100) return p.thetaMid
  // L100~L200 线性过渡：L120/L150 与 L200 同为生成调度约束（玩家 DPS 饱和，纯血量无效）
  if (L < 200) return p.thetaMid + (p.thetaLate - p.thetaMid) * ((L - 100) / 100)
  return p.thetaLate
}

// 数量耦合（提交 B：绝对口径）：旧口径 countBoost = (新预算/旧曲线)^θ 把 APK 表
// 与旧公式的比值（早段 ×3~10）放大成出怪数量倍率；APK 表本身已是终值（不再有
// "相对旧曲线"的概念），数量由等级绝对公式直接决定（normalCount 等），
// 故固定 1。theta 实验参数保留仅供 tools/budgetCurveLab 候选扫掠时经
// budgetOverride.countBoost 覆盖使用（运行时路径不再消费）。
export function countBoostFor(_level: number, _hpBudget: number, _p: BudgetCurveParams = BUDGET_CURVE): number {
  return 1
}

export function genLevel(
  level: number,
  salt = 0,
  squadSize = 1,
  budgetOverride?: { hpBudget: number; threatBudget: number; countBoost?: number },
  structureOverride?: WaveStructureParams,
  /** 强制走/不走脚本化相位图（缺省听 SPAWN_SCRIPT_GATE）。新测试用它锁定某条路径。 */
  scriptOverride?: boolean,
): LevelConfig {
  // 必须在 new SeededRandom 之前求值：本函数不消费任何熵，保证旧路径随机流逐位不变
  const useScript = useSpawnScript(level, scriptOverride)
const rawL = Math.max(1, Math.round(level))
  const endless = rawL >= FUTURE_LEVEL_START
  // 提交 B：预算按原关号查 APK 表（301+ 由表/1.02 增长）；解锁池与机制骨架仍以
  // L300 封顶（后续章节不新增难度种类，只有数值）。
  // 2026-09-11 出怪重构：rawL>=300 且 %100==0 的整百关走全 Boss 终局；
  // rawL>=200 的非整百关全部走「每关出 Boss」新结构（节点关/普通关见 genLateLevel）。
  const L = endless ? MAX_LEVEL : rawL
  const centuryFinal = isCenturyFinalLevel(rawL)
  const hpMul = squadMul(SQUAD_HP_MUL, squadSize)
  const countMul = squadMul(SQUAD_COUNT_MUL, squadSize)
  const rng = new SeededRandom((rawL * 7919 + 17 + Math.floor(salt)) >>> 0)
  const rand = (): number => rng.next()
  // budgetOverride/structureOverride 仅供 tools 实验室做候选扫掠（不入运行时路径）
  const profile = budgetOverride || levelBudget(rawL)
  const structure = structureOverride || WAVE_STRUCTURE
  const budget = Math.round(profile.hpBudget * hpMul)
  const threatBudget = Math.round(profile.threatBudget * hpMul)
  // 绝对口径：数量由等级绝对公式决定，不再随"相对旧预算倍率"耦合（countBoostFor 恒 1；
  // 实验室扫掠可经 budgetOverride.countBoost 覆盖）。
  const countBoost = 1
  const isBoss = rawL % 5 === 0 && !centuryFinal && rawL < 200
  const unlocked = VIRUS_UNLOCK_ORDER.filter(type => virusUnlockLevel(type) <= L)
  const debut = unlocked.filter(type => virusUnlockLevel(type) === L)
  // P2-C（2026-09-29）：普通池准入用「首现等级」（先教后考）——机制先以普通波低调亮相；
  // Boss 登场与 sctx.unlocked 仍按 virusUnlockLevel 不变。
  const poolUnlocked = VIRUS_UNLOCK_ORDER.filter(type => virusFirstAppearLevel(type) <= L)
  // 提交 B（B5）：类型池由 dbBug 权重槽驱动（APK_18_TO_21 +
  // APK_EXTRA_TYPES 兜底），FIFO 语义与既有 activeVirusPool 同构（最新解锁在队尾）；
  // 普通病毒不进池：普通兜底由各段份额显式表达，normal 进池会让喘息"特殊位"
  // （kinds 尾部）在 shuffle 后落回 normal，破坏 铺垫/喘息 掺入特殊病毒的四段混合契约。
  const poolTypes = Array.from(new Set([...debut, ...poolKindsForLevel(L, poolUnlocked)])).filter(t => t !== 'normal')
  // P2-C（2026-09-29）：dbBug 权重表按"原版解锁顺序"萃取，重测序后"刚首秀的机制"在该
  // 等级权重为 0（原版此刻登场的是另一种病毒），纯从 kinds（含容量截断）取型的脚本路径会
  // 系统性漏掉它；而 legacy 首波教学 fixedFirstWaveEntries 取 unlocked[last] 必含最新机制，
  // 于是两条路径出现可见类型数落差（test 287）。此处把最新解锁类型置前并入池，使脚本路径
  // 同样在首波教学展示 newest mechanic——只改类型集合、不动预算/份额/随机流。对 legacy 是
  // 冗余（它本就经 fixedFirstWaveEntries 展示），对脚本路径补齐缺失的那一格。
  // 仅作用于 1-249（含教学首波的非纯 Boss 关）；250+ 纯 Boss 关无教学波、且注入会扰动
  // Director 必然终止契约，故跳过（该范围 test 287 本就无回归）。
  if (unlocked.length && rawL < 250) {
    const latest = unlocked[unlocked.length - 1]
    if (latest !== 'normal' && !poolTypes.includes(latest)) poolTypes.unshift(latest)
  }
  const kinds: VirusType[] = poolTypes.slice(0, activeVirusPool(L).capacity)
  // Keep a small seeded shuffle inside the active FIFO window without changing membership.
  for (let i = kinds.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1)); const tmp = kinds[i]; kinds[i] = kinds[j]; kinds[j] = tmp
  }
  // 普通病毒数量（绝对口径）：由等级决定，countBoost=1 不放大
  const normalCount = Math.min(72, Math.round((6 + Math.floor(L / 8)) * countMul * countBoost))
  const waves: WaveConfig[] = []

  // ---------- 2026-09-26 脚本化相位图 ----------
  // 走新路径时由 spawnScript 生成相位图，waves 只是它的静态投影；旧分支整体不进入。
  // 注意：本块在 SeededRandom 构造之后，但 useSpawnScript 已在函数入口求值（不消费熵），
  // 且上述 kinds/normalCount 的洗牌与旧路径完全一致，因此旧路径随机流不受影响。
  if (useScript && !centuryFinal) {
    const tier = complexityTier(rawL)
    const arch = pickArchetype(rawL, rand)
    const useArch = tier >= 1
    const bossCount = centuryFinal ? FINAL_BOSS_COUNT : rawL >= 200 ? bossPackSize(rawL) : 1
    const bossTypes: VirusType[] = centuryFinal
      ? VIRUS_UNLOCK_ORDER.slice(0, FINAL_BOSS_COUNT)
      : rawL >= PURE_BOSS_LEVEL
        ? genPureBossTypes(rawL, bossCount, rand)   // C：排列组合，允许同类型多只
        : rawL >= 200
          ? pickLateBossTypes(bossCursorAt(rawL), bossCount)
          : [pickBossType(L, unlocked)]
    // 250+ / 整百：预算 100% 给 Boss（与 genPureBossLevel / genCenturyFinalLevel 同口径）
    const bossShare = (centuryFinal || rawL >= PURE_BOSS_LEVEL) ? 1 : bossTotalShareFor(bossCount)
    const sctx: ScriptCtx = {
      rawL,
      L,
      budget,
      kinds,
      unlocked,
      normalCount,
      bossCount,
      bossTypes,
      bossShare,
      isBoss,
      isThrow: rawL >= 200 && rawL % 5 === 0,
      centuryFinal,
      shares: useArch ? archetypeShares(arch) : PHASE_HP_SHARE,
      countScale: useArch ? SPAWN_ARCHETYPES[arch].countScale : 1,
      sizeTier: useArch ? archetypeSizeTier(arch) : HEAVY_SIZE_TIER,
      formationBias: useArch ? SPAWN_ARCHETYPES[arch].formationBias : 1,
      flankDensity: useArch ? SPAWN_ARCHETYPES[arch].flankDensity : 0.6,
      sideFlank: rawL >= SIDE_FLANK_MIN_LEVEL,
      splitBias: useArch ? SPAWN_ARCHETYPES[arch].splitBias : 0,
      subWaves: SPAWN_ARCHETYPES[arch].subWaves,
      rand,
    }
    return scriptToLevelConfig(genScript(sctx))
  }

  // ---------- 2026-09-11 出怪重构：整百终局 / 200+ 每关 Boss ----------
  if (centuryFinal) {
    const ctx: GenCtx = { rawL, L, budget, threatBudget, normalCount, unlocked, kinds, rand, structure }
    return genCenturyFinalLevel(ctx)
  }
  if (!isBoss && rawL >= 200) {
    const ctx: GenCtx = { rawL, L, budget, threatBudget, normalCount, unlocked, kinds, rand, structure }
    return genLateLevel(ctx)
  }

if (isBoss) {
    // ---------- 遗留 Phase 9 阶梯（仅 1-199：每 5 关单 Boss 关，200 起移交 genLateLevel） ----------
    // 首秀关 Boss = 当期新病毒（亮相即 Boss 的教学规则）；其余 Boss 关从轮换池
    // 环形取型（Phase 5：Boss 适配类型双倍出场，见 bossRotationPool），不连打同一只。
    // 2026-09-11 起本分支只承接 L<200：多 Boss 档位公式/整百终局/无尽循环全部移入
    // genLateLevel 与 genCenturyFinalLevel（本分支 bossCount 恒 1，多 Boss 注释作废）。
    const bossCount = 1
    const bossTotalShare = bossTotalShareFor(bossCount)
    const bossHpTotal = Math.round(budget * bossTotalShare)
    const bossHpEach = Math.round(bossHpTotal / bossCount)
    // 波 1 预热：普通病毒，占非 Boss 预算的 75%（与 Phase 8 逻辑一致：
    // countBoost=1 时 L20 normalCount=min(18,4+1)=5，值分布与原版逐字相同，守住 L20 回归闸门；
    // Phase 2a 起数量随 countBoost 放大，把预算提升转化为生成调度长度而非纯血量）。
    const normalWaveCount = Math.max(4, Math.round(Math.min(18, 4 + Math.floor(L / 18)) * countBoost))
    const preCount = Math.max(2, Math.round(normalWaveCount * (bossCount === 1 ? 1 : 0.75)))
    const preHpTotal = Math.max(0, budget - bossHpTotal)
    const choreo = structure.debutChoreo && DEBUT_CHOREO_LEVELS.has(L) && debut.length > 0
    if (choreo) {
      // 首秀专用编排首波（Phase 3）：确定性编排（不使用 rand），建立识别与学习窗口；
      // 预算与原预热波逐值一致（preHpTotal×0.75），只改结构与类型组成。
      waves.push({ spawns: debutChoreoWave(debut[0], preCount, preHpTotal) })
    } else {
      // Phase 3：bossPreheatWaves>1 时预热波拆成子波（血量按只数守恒），拉长预热调度。
      const preEntries = scatterEntry(rand, S('normal', preCount, 600, undefined, Math.max(1, Math.round(preHpTotal * 0.75 / preCount)), 'buildup'))
      waves.push(...splitPhaseWave(preEntries, structure.bossPreheatWaves, structure.delayMs))
    }
    // 波 2：全部 Boss 同波、gap 错位入场；轮换池步进 7 错位取不同型（去重与组合
    // 约束兜底顺延，全程确定性无随机源——L300 骨架契约）
    const bossWave: SpawnEntry[] = []
    const picked: VirusType[] = []
    const rotation = bossRotationPool(unlocked)
    let rotationIdx = rotation.indexOf(pickBossType(L, unlocked))
    for (let b = 0; b < bossCount; b++) {
      let type = rotation[rotationIdx % rotation.length]
      while (picked.includes(type) || !bossComboOk(picked, type)) {
        rotationIdx += 1
        type = rotation[rotationIdx % rotation.length]
      }
      picked.push(type)
      const bossEntry = S(type, 1, 3000 + b * 2200, 'boss', bossHpEach, 'peak')
      bossEntry.sizeTier = 6 // spec §1.1 第 17 条：Boss 必须 6 级体型（2026-09-11 重构 v2 档差）
      bossWave.push(bossEntry)
      rotationIdx += 7
    }
    // 护卫：未担任 Boss 的已首秀老将 × 轮次（200 起每档 +1 轮）
    // 护卫预算 = 非 Boss 预算的 25%（与旧逻辑 escortTotal 只占非Boss预算 25% 一致）
    const escortBudget = Math.max(0, Math.round(preHpTotal * 0.25))
    const escorts = unlocked.filter(type => virusUnlockLevel(type) < L && !picked.includes(type)).slice(-3)
    // Phase 5 时长地板复核（reports/PHASE5_BOSSES.md §4）：60~90s 目标带在多 Boss 段由
    // 实体调度长度承接——Boss 本体被秒级限伤闸锁在 ~6.3s、分裂树深层子体在玩家一击线
    // 以下，HP 份额对关长无效（该节负面实验）；2 只段（L225-249）掉带，按调度补齐：
    // 护卫轮次 +1（该档单型只数已被 escortCap 顶住，轮数才是闸）。
    const escortRounds = 2 + lateDifficultyTier(L) * LATE_BOSS_ESCORT_ROUNDS
    const rounds: VirusType[][] = []
    for (let round = 0; round < escortRounds; round++) rounds.push([])
    let escortTotalCount = 0
    escorts.forEach(type => {
      // 护卫单型上限随 countBoost 放大（Phase 2a：默认 2，预算倍率抬升时数量承载预算）
      const escortCap = Math.max(2, Math.round(2 * countBoost))
      const count = Math.max(1, Math.min(escortCap, Math.floor((threatBudget * 0.15 / escorts.length) / threatCostFor(type))))
      for (let round = 0; round < escortRounds; round++) {
        if (round < count) { rounds[round].push(type); escortTotalCount += 1 }
      }
    })
    const escortHpEach = Math.max(1, Math.floor(escortBudget / Math.max(1, escortTotalCount)))
    // 首秀编排关可整体推迟护卫入场（debutEscortDelayMs > 0 时），把战中增援错峰到
    // Boss 分裂树第一轮之后，降低首秀关同屏叠加压力（Phase 3 实验项，见报告）。
    // Phase 5：5 只终局档（L300）护卫入场基底 3000→4200——该档 countBoost 回落到 1
    // 导致护卫只数撞 escortCap 地板补不动（§4 负面实验），拉长既有护卫的入场间隔
    // 是零新增实体的纯调度杠杆，把终局关长补进 60~90s 目标带。
    const escortGapBase = choreo && structure.debutEscortDelayMs > 0 ? structure.debutEscortDelayMs : bossCount >= 5 ? 4200 : 3000
    for (const round of rounds) {
      for (const type of round) bossWave.push(S(type, 1, escortGapBase + Math.floor(rand() * 2000), undefined, escortHpEach, 'peak'))
    }
    // 2026-09-21 出怪复杂化：遗留单 Boss 关（1-199 的 L%5==0）后期同样侧翼变奏——
    // 只标记护卫（同 decorateWithSide 规则，L<100 不启用），Boss 本身恒顶部入场。
    if (rawL >= SIDE_FLANK_MIN_LEVEL) {
      let n = 0
      for (const e of bossWave) {
        if (e.rank !== 'boss' && flankEligible(e)) {
          if (n % 2 === 0) e.flank = n % 4 === 0 ? 'left' : 'right'
          n += 1
        }
      }
    }
    waves.push({ spawns: bossWave })
    // 首秀编排首波已带显式 split=1 教学深度，不再参与随机分裂深度
    randomizeSplitDepths(waves, rand, choreo ? 1 : 0)
    return { level: rawL, waves }
  }

  // ---------- 普通关：铺垫 → 加压 → 喘息 → 峰值 ----------
  // 精英：30 关后出现；Phase 9 后期难度渐强，200 关后精英比例翻倍（10%→20%）。
  const eliteCount = L >= 30 ? Math.max(1, Math.floor(normalCount * (L >= ELITE_UNLOCK_LEVEL ? 0.2 : 0.1))) : 0

  // 出怪复杂化（2026-09-22）：档位仅决定"附加变化层"强度，不触碰核心契约。
  // L>=100 起波次细分翻倍（phaseWaves=2），制造更多短 burst 与清场门控节奏；
  // 类型池在下方按档位从"前后半拆分"改为"全池重洗"，使每关组合不再固定。
  const tier = complexityTier(rawL)
  // 出怪原型（L>=100 起）：按种子抽签，驱动相位血量分布、子波密度、类型池倾向、
  // 数量/体型缩放、编队率、侧翼密度、分裂倾向。tier 0（L<100）全部走基线值，
  // 随机流逐位不变（旧路径行为完全保留）。
  const arch = pickArchetype(rawL, rand)
  const useArch = tier >= 1
  const shares = useArch ? archetypeShares(arch) : PHASE_HP_SHARE
  const archSizeTier = useArch ? archetypeSizeTier(arch) : HEAVY_SIZE_TIER
  const archCountScale = useArch ? SPAWN_ARCHETYPES[arch].countScale : 1
  const archFormationBias = useArch ? SPAWN_ARCHETYPES[arch].formationBias : 1
  const archFlankEvery = useArch && SPAWN_ARCHETYPES[arch].flankDensity >= 0.9 ? 1 : 2
  const archSplitBias = useArch ? SPAWN_ARCHETYPES[arch].splitBias : 0

  // 铺垫：普通病毒为主体，按"混合出怪"需求掺入 1 个当前池里的特殊病毒
  // （吸取 2 波混合形式的优点，第 1 波不再是纯普通）。
  const buildCount = Math.max(2, Math.round(normalCount * 0.4))
  const buildSpecial = kinds[0]
  const buildHp = Math.max(1, Math.round(budget * shares.buildup))
  // 首波固定教学组成（种子无关、split=1、展示最新解锁）作为连续漏怪时间线的起点。
  let teaching: SpawnEntry[]
  if (structure.fixedFirstWave) {
    teaching = fixedFirstWaveEntries(unlocked, buildCount, buildHp, threatBudget)
  } else {
    // 回落：无固定首波时，铺垫段掺入 1 个当前池特殊病毒（旧混合形式优点保留）
    teaching = []
    if (buildSpecial) {
      // 特殊病毒占 = 优先给它 min(4只, buildCount 的 1/3) 的量，剩下普通病毒兜底（血量守恒）
      const specialShare = Math.min(4, Math.max(1, Math.round(buildCount * 0.25)))
      const specialCount = Math.min(specialShare, Math.max(1, Math.floor((threatBudget * 0.15) / threatCostFor(buildSpecial))))
      if (specialCount > 0) teaching.push(S(buildSpecial, specialCount, 650, undefined, Math.max(1, Math.round(buildHp * 0.35 / specialCount)), 'buildup'))
      const normalRemain = Math.max(1, buildCount - (specialCount > 0 ? specialCount : 0))
      teaching.push(S('normal', normalRemain, 650, undefined, Math.max(1, Math.round(buildHp * 0.65 / normalRemain)), 'buildup'))
    } else {
      teaching.push(S('normal', buildCount, 650, undefined, Math.max(1, Math.round(buildHp / buildCount)), 'buildup'))
    }
  }
  // 连续起点：教学组确定性格（种子无关，不用 rand，保首波契约），节奏稳而不死板
  teaching.forEach((e, i) => { if (e.split === undefined) e.split = 1; e.lead = 450 + i * 320; e.gap = Math.min(e.gap ?? 650, 360) })
  waves.push({ spawns: teaching })

// 加压/峰值的特殊病毒按 FIFO 池前后两半分配
  // Phase 8b：普通关"大量低血小怪潮"被反馈成无难度（贴图阵型 + 秒杀）。
  // 加压/峰值段只投"机制系"病毒（2026-09-04 用户重规整：hpMul 全线收敛 ≥1.0，
  // 旧"高血（hpMul≥0.9）"过滤会退化成全池，改为按机制投入——分裂/繁殖系与
  // buff/控制/防御等战斗系数型，normal/fast/explode 这类炮灰或自爆流不进压缩段）：
  // - 少而悍：count 上限压低到 6，个体血量按预算摊大 → 每只都有存在感
  // - 铺垫/喘息保留全池（含小怪）用于节奏铺垫
  // - 分裂后的子代继承高倍血量（高血病毒分裂后血也多，符合反馈诉求）
  // 加压/峰值的单组数量上限：重型病毒单只高血，不像大批小怪压屏
  const heavyLimit = (pool: VirusType[]) => Math.max(2, Math.min(6, pool.length))
  // 加压/峰值的类型池（2026-09-22 复杂化）：L>=100 起从全量机制池重新洗牌后切成两段，
  // 而非固定取"前半/后半"——同一关的加压型与峰值型构成随种子变化，组合更复杂多变；
  // L<100 保持原"前后半拆分"核心逻辑不变。
  let pressKinds: VirusType[]
  let peakKinds: VirusType[]
  if (tier >= 1) {
    const heavy = archetypeKinds(kinds, SPAWN_ARCHETYPES[arch].pool)
    const shuffled = heavy.slice()
    for (let i = shuffled.length - 1; i > 0; i--) {
      const j = Math.floor(rand() * (i + 1))
      const t = shuffled[i]; shuffled[i] = shuffled[j]; shuffled[j] = t
    }
    const half = Math.max(1, Math.ceil(shuffled.length / 2))
    pressKinds = shuffled.slice(0, half)
    peakKinds = shuffled.slice(half)
    if (peakKinds.length === 0) peakKinds = pressKinds.slice()
  } else {
    pressKinds = heavyKindsOf(kinds.slice(0, Math.ceil(kinds.length / 2)))
    peakKinds = heavyKindsOf(kinds.slice(Math.ceil(kinds.length / 2)))
  }
  // 喘息：少量普通病毒稀散入场，必须独立成波（同样掺入 1 个特殊病毒，保持 1-4 波混合）
  const breatherCount = Math.max(1, Math.round(normalCount * 0.15))
  const breatheHp = Math.max(1, Math.round(budget * shares.breather))
  const breatheSpecial = kinds[kinds.length - 1]
  const breatheEntries: SpawnEntry[] = []
  if (breatheSpecial) {
    const specialCount = Math.min(3, Math.max(1, Math.round((threatBudget * 0.1) / threatCostFor(breatheSpecial))))
    if (specialCount > 0) {
      breatheEntries.push(S(breatheSpecial, specialCount, 1100, undefined, Math.max(1, Math.round(breatheHp * 0.3 / specialCount)), 'breather'))
      const normalRemain = Math.max(1, breatherCount - Math.min(breatherCount, specialCount))
      if (normalRemain > 0) {
        breatheEntries.push(S('normal', normalRemain, 1100, undefined, Math.max(1, Math.round(breatheHp * 0.7 / normalRemain)), 'breather'))
      }
    } else {
      breatheEntries.push(S('normal', breatherCount, 1100, undefined, Math.max(1, Math.round(breatheHp / breatherCount)), 'breather'))
    }
  } else {
    breatheEntries.push(S('normal', breatherCount, 1100, undefined, Math.max(1, Math.round(breatheHp / breatherCount)), 'breather'))
  }
  // 普通病毒兜底份额在各段间分配，避免总只数随段数膨胀
  const restNormals = Math.max(1, normalCount - buildCount - breatherCount)

// 加压：前半特殊病毒入场（100+ 候选组交替侧翼）；池为空时退化为普通病毒加压
  const pressEntries: SpawnEntry[] = []
  if (pressKinds.length) {
    const hpEach = budget * shares.press / pressKinds.length
    const flagLimit = heavyLimit(pressKinds)
    for (const type of pressKinds) {
      const threatShare = threatBudget * 0.3 / pressKinds.length
      // 原型数量缩放：>1 多而碎（虫潮），<1 少而悍（重装）。hpEach/count 使
      // hp×count 恒等于该类型份额 → 总血量预算与 count 无关，仍然守恒。
      const base = Math.max(1, Math.min(flagLimit, Math.floor(threatShare / threatCostFor(type))))
      const count = Math.max(1, Math.round(base * archCountScale))
      const entry = S(type, count, Math.max(350, Math.round(6000 / count)), undefined, Math.max(1, Math.round(hpEach / count)), 'press')
      entry.sizeTier = archSizeTier
      pressEntries.push(entry)
    }
  } else {
    const count = Math.max(1, Math.ceil(restNormals / 2))
    pressEntries.push(S('normal', count, 600, undefined, Math.max(1, Math.round(budget * shares.press / count)), 'press'))
  }
  // 加压段：侧翼变奏（仅 rawL>=100，= 上半屏左上/右上）+ 编队；100+ 起细分更多短 burst。
  const pressDecorated: SpawnEntry[] = pressKinds.length > 0
    ? decorateWithSide(pressEntries, rand, e => flankEligible(e) && rawL >= SIDE_FLANK_MIN_LEVEL, true, { formationBias: archFormationBias, flankEvery: archFlankEvery })
    : pressEntries

  const breatheDecorated: SpawnEntry[] = breatheEntries.map(e => { pickFormation(rand, e); return scatterEntry(rand, e) }).flat()

  // 峰值：后半特殊病毒 + 精英，威胁成本受 PEAK_THREAT_CAP 护栏约束
  const peakEntries: SpawnEntry[] = []
  const peakBudget = budget * shares.peak
  if (peakKinds.length) {
    const specialBudget = eliteCount ? peakBudget * 0.8 : peakBudget
    const hpEach = specialBudget / peakKinds.length
    for (const type of peakKinds) {
      const threatShare = threatBudget * 0.4 / peakKinds.length
      const base = Math.max(1, Math.min(heavyLimit(peakKinds), Math.floor(threatShare / threatCostFor(type))))
      const count = Math.max(1, Math.round(base * archCountScale))
      const entry = S(type, count, Math.max(350, Math.round(6000 / count)), undefined, undefined, 'peak')
      entry.sizeTier = archSizeTier
      peakEntries.push(entry)
    }
    if (eliteCount) {
      // 精英类型随机化（2026-09-04 用户重规整 §23）：不再是硬编码 'normal'，
      // 从当前可用特殊类型池按本关种子随机取（池空回退普通病毒）。
      const eliteType = kinds.length ? kinds[Math.floor(rand() * kinds.length)] : 'normal'
      const eliteEntry = S(eliteType, eliteCount, 900, 'elite', Math.max(1, Math.round(peakBudget * 0.2 / eliteCount)), 'peak')
      eliteEntry.sizeTier = 4 // spec §1.1 第 17 条：精英 ≥4 级体型（tier4 = 1.35× 基准 56.7px，2026-09-11 档差原则）
      peakEntries.push(eliteEntry)
    }
    clampPeakThreat(peakEntries, threatBudget * PEAK_THREAT_CAP)
    for (const entry of peakEntries) {
      if (entry.hp === undefined) entry.hp = Math.max(1, Math.round(hpEach / entry.count))
    }
  } else {
    const normalPeak = Math.max(1, Math.floor(restNormals / 2))
    const specialBudget = eliteCount ? peakBudget * 0.8 : peakBudget
    peakEntries.push(S('normal', normalPeak, 700, undefined, Math.max(1, Math.round(specialBudget / normalPeak)), 'peak'))
    if (eliteCount) {
      const eliteType = kinds.length ? kinds[Math.floor(rand() * kinds.length)] : 'normal'
      const eliteEntry = S(eliteType, eliteCount, 900, 'elite', Math.max(1, Math.round(peakBudget * 0.2 / eliteCount)), 'peak')
      eliteEntry.sizeTier = 4
      peakEntries.push(eliteEntry)
    }
  }
// 峰值段同样打散（编队 entry 不拆，侧翼组按子组同侧散开）
  const peakDecorated: SpawnEntry[] = decorateWithSide(peakEntries, rand, e => flankEligible(e) && rawL >= SIDE_FLANK_MIN_LEVEL, peakKinds.length > 0, { formationBias: archFormationBias, flankEvery: archFlankEvery })
  // 连续漏怪时间线（2026-09-23 漏怪重构）：把 press/breather/peak 打散进同一条线，
  // 不再固定"加压→喘息→峰值"批次；血量/数量/类型不变 → 预算守恒。首波教学已在 waves[0]，
  // 主时间线为 waves[1]，由 startWave 按每条 entry 的 lead 连续铺排（不规则漏怪）。
  const main: SpawnEntry[] = [...pressDecorated, ...breatheDecorated, ...peakDecorated]
  // 100+ 起：三段顺序确定性洗牌（同 seed 可复现），打破固定段序；tier 0（L<100）保持原序。
  if (tier >= 1) {
    for (let i = main.length - 1; i > 0; i--) {
      const j = Math.floor(rand() * (i + 1)); const t = main[i]; main[i] = main[j]; main[j] = t
    }
  }
  // 上半屏方向轮转（仅 rawL>=100）：未侧翼/未编队/非 Boss 的 entry 补"顶角斜插 corner"，
  // 与 flank（左上/右上）共同构成"顶部 / 左上 / 右上 / 顶角"四向（绝不从背后/下方）。
  if (rawL >= SIDE_FLANK_MIN_LEVEL) addCornerVariety(main)
  // 不规则漏怪间隙：短稳漏 / 偶发 burst / 偶发 void；首条紧跟教学流
  applyContinuousLeads(main, rand)
  if (main.length > 0) main[0].lead = Math.min(main[0].lead ?? 600, 500)
  waves.push({ spawns: main })
  // 固定首波已带显式 split=1 教学深度，不再参与随机分裂深度
  randomizeSplitDepths(waves, rand, structure.fixedFirstWave ? 1 : 0, archSplitBias)
  // 随机分裂可能新增子组（无 lead）→ 补连续间隙，保证"分裂惊喜"也融入连续流
  for (const e of waves[1].spawns) if (e.lead === undefined) e.lead = Math.round(380 + rand() * 420)
  return { level: rawL, waves }
}

// ---------- 2026-09-11 出怪重构：200+ 每关出 Boss（非整百） ----------
// 用户两轮定稿 + AskUserQuestion「直推不加顶」：
// - 普通关（rawL%5!=0）：四段骨架 铺垫→加压→喘息→BOSS收官（第 4 波取代原峰值段）；
//   Boss 闭环波 = Boss×N（轮转游标取型）+ 精英余量 + 少量普通压阵，
//   血量自上而下守恒：前三段按 (1-bossShare)/(0.2:0.35:0.15) 等比例缩放。
// - 节点关（rawL%5==0）：第一波普通病毒波替换为直接出 Boss（开场即 Boss 关），
//   剩余三段 加压→喘息→峰值 正常铺（预算按 0.35:0.15:0.3 等比例缩放）。
// - Boss 数档位 bossPackSize(rawL)（每十关口 +1、5/10 节点 +2、300+ 每百外加）
// - Boss 类型：全局游标 bossCursorAt(rawL) → BOSS_SEQUENCE 固定洗牌子序列取型，
//   组合守卫 bossComboOk 冲突时顺延（确定性，不使用随机源）。
interface GenCtx {
  rawL: number
  L: number
  budget: number
  threatBudget: number
  normalCount: number
  unlocked: VirusType[]
  kinds: VirusType[]
  rand: () => number
  structure: WaveStructureParams
}

// 从全局游标取连续 N 节的严格切片（同关互异，绝不跳过轮转位）。
// 2026-09-11 定稿：200+ 大班 Boss 不适用"顺延替换"式组合守卫（守卫集不足时会破坏
// 「轮一遍前不重复」的连续 20 节契约，见 bossTypesForCursor 注释）。P2-C（2026-09-29）
// 改用"波位错峰"式约束：保持轮转切片返回的类型集合不变（不替换、不丢型 → 同关互异 /
// 跨关不重复 / distinct 数等契约零影响），只对数组**重排**为「非增殖型与增殖型交错」，
// 让 buildPureBossPhases 的顺序分波把增殖型摊到不同波（250+ 4 波各 ≤1 增殖型 → 不同步
// 协同），200-249 单波内增殖型按 1.4s gap 错位入场。用户实测"多 Boss 配合最离谱"的根因
// 就是 2~3 只增殖型同场同刻（split 亡语 + summoner 复制 + healer 续命 链乘），错峰即掐断协同。
// 注：硬"同关增殖型 ≤2"因 4 增殖型落在 20 节轮转、任意 11 连窗均值 2.2（鸽笼原理必有 ≥3
// 的窗）而无法在不破坏同关互异契约下达成，故以"波位错峰"达成等价目标（见 UNLOCK_DEBUT_AUDIT §7.3）。
function pickLateBossTypes(cursor: number, count: number): VirusType[] {
  const roster = bossTypesForCursor(cursor, count)
  const prolif = roster.filter(t => PROLIFERATION_TYPES.includes(t))
  const other = roster.filter(t => !PROLIFERATION_TYPES.includes(t))
  const out: VirusType[] = []
  let pi = 0, oi = 0, sinceProlif = 0
  // 交错：每放 ≤2 个非增殖型后才放 1 个增殖型，增殖型尽量分散到不同波位
  while (pi < prolif.length || oi < other.length) {
    if (pi < prolif.length && (sinceProlif >= 2 || oi >= other.length)) {
      out.push(prolif[pi++]); sinceProlif = 0
    } else {
      out.push(other[oi++]); sinceProlif++
    }
  }
  return out
}

// 250+ 纯 Boss 关（C 需求）：用关卡种子化随机流对全 20 种 Boss 类型做「有放回抽样」，
// 制造无数排列组合——同一只 Boss 类型可出场多只（如某关出 2 个治疗），打破「一关
// 同类型只一个」的旧契约（200-249 仍走 20 节严格轮转 pickLateBossTypes，不变）。
// bossPackSize 总数不变、预算守恒（每只均分 budget / bossCount）。rand 取自本关 SeededRandom，
// 与盐（salt）同源可复现。
function genPureBossTypes(_rawL: number, bossCount: number, rand: () => number): VirusType[] {
  const pool = VIRUS_UNLOCK_ORDER
  const out: VirusType[] = []
  for (let i = 0; i < bossCount; i++) out.push(pool[Math.floor(rand() * pool.length) % pool.length])
  return out
}

// ---------- 250+ 纯 Boss 关（用户定稿 2026-09-23）----------
// 250 起 Boss 数量已足够多，铺垫 / 加压 / 喘息 / 护卫 这些小怪填充意义不大 → 全部取消；
// bossPackSize(L) 只 Boss 按「出怪原型份额」铺进 4 个波位（Boss 当小怪分配），预算 100%
// 给 Boss（总血量 = budget 守恒），Boss 恒顶部错峰入场、不侧翼、不编队；出场顺序严格等于
// 20 节全局轮转顺序（tests 的「轮转不重复」契约按游标位置校验，故波内不洗牌）。
function genPureBossLevel(
  ctx: GenCtx,
  bossCount: number,
  bossTypes: VirusType[],
  isThrow: boolean,
): LevelConfig {
  const { rawL, budget, rand } = ctx
  // 出怪原型（250+ 恒启用）：驱动四段波位份额、入场节奏疏密
  const arch = pickArchetype(rawL, rand)
  const P = archetypeShares(arch)              // 原型份额（四段和恒为 1）
  const archCountScale = SPAWN_ARCHETYPES[arch].countScale
  const bossHpEach = Math.max(1, Math.round(budget / bossCount))
  // 波位权重：节点关首波直击（铺垫位权重并入首波，无独立铺垫波）
  const slotWeights = isThrow
    ? [P.buildup + P.press, P.breather, P.peak, 0]
    : [P.buildup, P.press, P.breather, P.peak]
  const slotPhase: Array<SpawnEntry['phase']> = ['buildup', 'press', 'breather', 'peak']
  // 按权重把 bossCount 只 Boss 整分到 4 个波位（总量恒等于 bossCount，不丢不多）
  const alloc = [0, 0, 0, 0]
  {
    const wsum = slotWeights.reduce((a, b) => a + b, 0) || 1
    const minEach = bossCount >= 4 ? 1 : 0
    let left = bossCount
    for (let i = 0; i < 4; i++) {
      alloc[i] = Math.max(minEach, Math.floor((bossCount * slotWeights[i]) / wsum))
      left -= alloc[i]
    }
    let i = 0
    while (left > 0) { alloc[i % 4] += 1; left -= 1; i += 1 }
    i = 0
    while (left < 0 && i < 40) {
      const j = i % 4
      if (alloc[j] > minEach) { alloc[j] -= 1; left += 1 }
      i += 1
    }
  }
  // 原型入场节奏：虫潮更密（gap 步长短）、重装更疏
  const gapStep = Math.round(900 * (archCountScale > 1 ? 0.7 : archCountScale < 1 ? 1.5 : 1))
  const waves: WaveConfig[] = []
  let cursor = 0
  for (let w = 0; w < 4; w++) {
    if (alloc[w] <= 0) continue
    const spawns: SpawnEntry[] = []
    for (let k = 0; k < alloc[w]; k++) {
      const e = S(bossTypes[cursor], 1, 1400 + k * gapStep, 'boss', bossHpEach, slotPhase[w])
      e.sizeTier = 6
      spawns.push(e)
      cursor += 1
    }
    waves.push({ spawns })
  }
  randomizeSplitDepths(waves, rand, 0)
  return { level: rawL, waves }
}

function genLateLevel(ctx: GenCtx): LevelConfig {
  const { rawL, L, budget, threatBudget, normalCount, unlocked, kinds, rand, structure } = ctx
  const bossCount = bossPackSize(rawL)          // 200+ 非整百公式（含 300+ 每百循环）
  const bossShare = bossTotalShareFor(bossCount)
  const isThrow = rawL % 5 === 0                // 节点：首波直接 Boss
  const tier = complexityTier(rawL)            // 200+ 恒为 2：附加变化层满强度（类型池重洗 / 相位序洗牌）
  // 200+ 维持 4 波骨架（铺垫/加压/喘息/收官）以满足出怪契约：tests 要求四波骨架、
  // 收官波恒在 waves[3]、节点首波即整组 Boss。复杂化只发生在「波内类型组合 / 相位顺序
  // / 侧翼」层面，不增加波数——故 phaseWaves 恒取 structure.wavesPerPhase（=1）。
  const phaseWaves = structure.wavesPerPhase
  const waves: WaveConfig[] = []
  let anchorFirst: WaveConfig[] = []            // 首锚：普通关=铺垫段；节点关=直击 Boss 波（恒在最前）
  const eliteCount = L >= 30 ? Math.max(1, Math.floor(normalCount * eliteRatioFor(rawL))) : 0
  const restNormals = Math.max(1, normalCount - Math.max(2, Math.round(normalCount * 0.4)) - Math.max(1, Math.round(normalCount * 0.15)))
  const commitCursor = bossCursorAt(rawL)
  const bossTypes = pickLateBossTypes(commitCursor, bossCount)
  if (bossTypes.length !== bossCount) throw new Error('pickLateBossTypes underfilled') // 守卫：20 序足够

  // 250+：整关内容 = bossPackSize(L) 只 Boss（不再有小怪填充，见 genPureBossLevel）
  if (rawL >= PURE_BOSS_LEVEL) return genPureBossLevel(ctx, bossCount, bossTypes, isThrow)

  // 200-249：沿用原「铺垫 / 加压 / 喘息 / 收官」四段结构（小怪 + 精英 + Boss 收官）
  const P = PHASE_HP_SHARE                     // 0.2 / 0.35 / 0.15 / 0.3

  // ---- 一段一段组装（普通关：铺垫; 节点关：Boss 直击）----
  if (!isThrow) {
    // 普通关：铺垫段（share 收缩）
    const buildShare = (1 - bossShare) * P.buildup / 0.7
    const buildCount = Math.max(2, Math.round(normalCount * 0.4))
    const buildHp = Math.max(1, Math.round(budget * buildShare))
    const buildSpecial = kinds[0]
    if (structure.fixedFirstWave) {
      anchorFirst = splitPhaseWave(fixedFirstWaveEntries(unlocked, buildCount, buildHp, threatBudget), phaseWaves, structure.delayMs)
    } else {
      const buildEntries: SpawnEntry[] = []
      if (buildSpecial) {
        const specialShare = Math.min(4, Math.max(1, Math.round(buildCount * 0.25)))
        const specialCount = Math.min(specialShare, Math.max(1, Math.floor((threatBudget * 0.15) / threatCostFor(buildSpecial))))
        if (specialCount > 0) buildEntries.push(S(buildSpecial, specialCount, 650, undefined, Math.max(1, Math.round(buildHp * 0.35 / specialCount)), 'buildup'))
        const normalRemain = Math.max(1, buildCount - (specialCount > 0 ? specialCount : 0))
        buildEntries.push(S('normal', normalRemain, 650, undefined, Math.max(1, Math.round(buildHp * 0.65 / normalRemain)), 'buildup'))
      } else {
        buildEntries.push(S('normal', buildCount, 650, undefined, Math.max(1, Math.round(buildHp / buildCount)), 'buildup'))
      }
      for (const e of buildEntries) pickFormation(rand, e)
      anchorFirst = splitPhaseWave(buildEntries.map(e => scatterEntry(rand, e)).flat(), phaseWaves, structure.delayMs)
    }
  } else {
    // 节点关：第 1 波 = 直接出 Boss（替换原预热普通波）
    const bossWave: SpawnEntry[] = []
    for (let b = 0; b < bossCount; b++) {
      const e = S(bossTypes[b], 1, 1400 + b * 900, 'boss', Math.round(budget * bossShare / bossCount), 'peak')
      e.sizeTier = 6
      bossWave.push(e)
    }
    anchorFirst = [{ spawns: bossWave }]
  }

  // ---- 加压（两种模式 share 不同）----
  const pressShare =
    isThrow ? (1 - bossShare) * P.press / 0.8
      : (1 - bossShare) * P.press / 0.7
  // 200+ 起加压/峰值类型池同样全池重洗（与 genLevel tier1 同口径）：不再前后半固定拆分
  const heavyAll = heavyKindsOf(kinds)
  const heavyShuf = heavyAll.slice()
  for (let i = heavyShuf.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1)); const t = heavyShuf[i]; heavyShuf[i] = heavyShuf[j]; heavyShuf[j] = t
  }
  const heavyHalf = Math.max(1, Math.ceil(heavyShuf.length / 2))
  const pressKinds = heavyShuf.slice(0, heavyHalf)
  const pressEntries: SpawnEntry[] = []
  if (pressKinds.length) {
    const hpEach = budget * pressShare / pressKinds.length
    const flagLimit = heavyLimitOf(pressKinds)
    for (const type of pressKinds) {
      const threatShare = threatBudget * 0.3 / pressKinds.length
      const count = Math.max(1, Math.min(flagLimit, Math.floor(threatShare / threatCostFor(type))))
      const entry = S(type, count, Math.max(350, Math.round(6000 / count)), undefined, Math.max(1, Math.round(hpEach / count)), 'press')
      entry.sizeTier = HEAVY_SIZE_TIER
      pressEntries.push(entry)
    }
  } else {
    const count = Math.max(1, Math.ceil(restNormals / 2))
    pressEntries.push(S('normal', count, 600, undefined, Math.max(1, Math.round(budget * pressShare / count)), 'press'))
  }
  const pressWaves: WaveConfig[] = splitPhaseWave(
    pressKinds.length > 0
      ? decorateWithSide(pressEntries, rand, e => flankEligible(e) && rawL >= SIDE_FLANK_MIN_LEVEL, true)
      : pressEntries,
    phaseWaves, structure.delayMs)

  // ---- 喘息 ----
  const breatheShare =
    isThrow ? (1 - bossShare) * P.breather / 0.8
      : (1 - bossShare) * P.breather / 0.7
  const breatherCount = Math.max(1, Math.round(normalCount * 0.15))
  const breatheHp = Math.max(1, Math.round(budget * breatheShare))
  const breatheSpecial = kinds[kinds.length - 1]
  const breatheEntries: SpawnEntry[] = []
  if (breatheSpecial) {
    const specialCount = Math.min(3, Math.max(1, Math.round((threatBudget * 0.1) / threatCostFor(breatheSpecial))))
    if (specialCount > 0) {
      breatheEntries.push(S(breatheSpecial, specialCount, 1100, undefined, Math.max(1, Math.round(breatheHp * 0.3 / specialCount)), 'breather'))
      const normalRemain = Math.max(1, breatherCount - Math.min(breatherCount, specialCount))
      if (normalRemain > 0) {
        breatheEntries.push(S('normal', normalRemain, 1100, undefined, Math.max(1, Math.round(breatheHp * 0.7 / normalRemain)), 'breather'))
      }
    } else {
      breatheEntries.push(S('normal', breatherCount, 1100, undefined, Math.max(1, Math.round(breatheHp / breatherCount)), 'breather'))
    }
  } else {
    breatheEntries.push(S('normal', breatherCount, 1100, undefined, Math.max(1, Math.round(breatheHp / breatherCount)), 'breather'))
  }
  const breatherWaves: WaveConfig[] = splitPhaseWave(breatheEntries.map(e => { pickFormation(rand, e); return scatterEntry(rand, e) }).flat(), phaseWaves, structure.delayMs)

  // ---- 第 4 波 / 节点峰值波 ----
  let peakWaves: WaveConfig[] = []   // 节点关峰值波（普通关无独立峰值波，收官由 finishWaves 承担）
  let finishWaves: WaveConfig[] = [] // 普通关 Boss 收官波（恒在最后）
  if (isThrow) {
    // 节点关：峰值 = 特殊病毒 + 精英（budget 余下 0.3/0.8 份额）
    const peakShare = (1 - bossShare) * P.peak / 0.8
    const peakBudget = budget * peakShare
    const peakKinds = heavyShuf.slice(heavyHalf).length ? heavyShuf.slice(heavyHalf) : pressKinds.slice()
    const peakEntries: SpawnEntry[] = []
    if (peakKinds.length) {
      const specialBudget = eliteCount ? peakBudget * 0.8 : peakBudget
      const hpEach = specialBudget / peakKinds.length
      for (const type of peakKinds) {
        const threatShare = threatBudget * 0.4 / peakKinds.length
        const count = Math.max(1, Math.min(heavyLimitOf(peakKinds), Math.floor(threatShare / threatCostFor(type))))
        const entry = S(type, count, Math.max(350, Math.round(6000 / count)), undefined, undefined, 'peak')
        entry.sizeTier = HEAVY_SIZE_TIER
        peakEntries.push(entry)
      }
      if (eliteCount) {
        const eliteType = kinds.length ? kinds[Math.floor(rand() * kinds.length)] : 'normal'
        const eliteEntry = S(eliteType, eliteCount, 900, 'elite', Math.max(1, Math.round(peakBudget * 0.2 / eliteCount)), 'peak')
        eliteEntry.sizeTier = 4
        peakEntries.push(eliteEntry)
      }
      clampPeakThreat(peakEntries, threatBudget * PEAK_THREAT_CAP)
      for (const entry of peakEntries) {
        if (entry.hp === undefined) entry.hp = Math.max(1, Math.round(hpEach / entry.count))
      }
    } else {
      const normalPeak = Math.max(1, Math.floor(restNormals / 2))
      const specialBudget = eliteCount ? peakBudget * 0.8 : peakBudget
      peakEntries.push(S('normal', normalPeak, 700, undefined, Math.max(1, Math.round(specialBudget / normalPeak)), 'peak'))
      if (eliteCount) {
        const eliteType = kinds.length ? kinds[Math.floor(rand() * kinds.length)] : 'normal'
        const eliteEntry = S(eliteType, eliteCount, 900, 'elite', Math.max(1, Math.round(peakBudget * 0.2 / eliteCount)), 'peak')
        eliteEntry.sizeTier = 4
        peakEntries.push(eliteEntry)
      }
    }
    peakWaves = splitPhaseWave(
      decorateWithSide(peakEntries, rand, e => flankEligible(e) && rawL >= SIDE_FLANK_MIN_LEVEL, peakKinds.length > 0),
      phaseWaves, structure.delayMs)
  } else {
    // 普通关：第 4 波 = Boss 收官波（Boss + 精英 + 少量普通压阵）
    // 收官预算 = bossShare（≥0.38，即原峰值 0.3 挪平），切出精英 0.06 与普通压阵 0.02，
    // 余下全给 Boss×N；前三段已按 (1-bossShare) 等比例收缩，整关预算守恒。
    const eliteShare = 0.06
    const escortNormalShare = 0.02
    const bossHpTotal = Math.round(budget * Math.max(0, bossShare - eliteShare - escortNormalShare))
    const bossHpEach = Math.max(1, Math.round(bossHpTotal / bossCount))
    const eliteHpEach = eliteCount ? Math.max(1, Math.round(budget * eliteShare / eliteCount)) : 0
    const finishNormals = Math.max(4, Math.min(10, Math.round(normalCount * 1.2))) // 收官伴随压阵
    const normalHp = Math.max(1, Math.round(budget * escortNormalShare / finishNormals))
    const finishWave: SpawnEntry[] = []
    for (let b = 0; b < bossCount; b++) {
      const e = S(bossTypes[b], 1, 2600 + b * 1400, 'boss', bossHpEach, 'peak')
      e.sizeTier = 6
      finishWave.push(e)
    }
    if (eliteCount) {
      const eliteType = kinds.length ? kinds[Math.floor(rand() * kinds.length)] : 'normal'
      const eliteEntry = S(eliteType, eliteCount, 5000, 'elite', eliteHpEach, 'peak')
      eliteEntry.sizeTier = 4
      finishWave.push(eliteEntry)
    }
    finishWave.push(S('normal', finishNormals, 650, undefined, normalHp, 'peak'))
    // 收官波不拆子波（Boss 必须同波错峰入场）；仅散点拆组（Boss entry count==1 不拆）。
    // 100+ 侧翼：Boss 保持顶部，精英/压阵候选交替从两侧包抄（收官不加编队）。
    finishWaves = [{ spawns: decorateWithSide(finishWave, rand, e => e.rank !== 'boss' && flankEligible(e), false) }]
  }
  // 200+：首锚（铺垫 / 节点直击Boss）恒在最前，收官（Boss 收官波 / 节点峰值波）恒在最后，
  // 中间 加压/喘息 两段确定性洗牌（同 seed 可复现）制造多变节奏；各段血量/数量不变（预算守恒）。
  waves.push(...anchorFirst)
  const middle: WaveConfig[][] = [pressWaves, breatherWaves]
  if (tier >= 1) {
    for (let i = middle.length - 1; i > 0; i--) {
      const j = Math.floor(rand() * (i + 1)); const t = middle[i]; middle[i] = middle[j]; middle[j] = t
    }
  }
  for (const w of middle) waves.push(...w)
  if (isThrow) waves.push(...peakWaves)
  else waves.push(...finishWaves)
  randomizeSplitDepths(waves, rand, structure.fixedFirstWave && !isThrow ? 1 : 0)
  return { level: rawL, waves }
}

// ---------- 整百终局（300/400/500…）：20 种全 Boss 纯终局（用户定稿 2026-09-23）----------
// 用户「整百关更应该纯 BOSS」：终局取消精英护卫团与普通伴军，整关 = 20 只 Boss 纯出战。
// 关内 4 波连打，每波 5 只 Boss（名单 = VIRUS_UNLOCK_ORDER 按序切片，20 种全部以 Boss 衔级
// 出场一次，无重复），预算 100% 给 Boss（bossHpEach = budget / 20，总血量守恒）。
// 骨架确定性：Boss 名单/血量/波数与关卡号绑定（不使用随机源），恒顶部错峰入场、不侧翼、
// 不编队；种子只扰动分裂深度（骨架外小扰动）。
//
// 2026-09-26 出怪复杂化 P7（骨架保持式增强）：在「4 波 × 5 只 / sizeTier6 / 预算 100% /
// 跨盐逐字节一致」四根骨架不动的前提下，给 20 种 Boss 按战斗定位归为四类角色，并让入场时序
// 跟随角色优先级错峰——tank 先入场承伤、dps 紧随倾泻、control 干扰、heal 最后进场续航。
// 这把"纯 Boss 糊屏"升级为"有节奏的 Boss 协奏"，但每只血量 / 总数 / 体型 / 预算 / 确定性
// 完全不变（role 仅为编排元数据，不入血量预算；world/spawning 不消费它，难度不变）。

/** 整百终局 Boss 角色归类：把 VIRUS_UNLOCK_ORDER 全部 20 种映射为 dps/control/heal/tank。
 *  归类依据：dps=正面倾泻型、control=干扰/限制/区域型、heal=治疗续航型、tank=装甲/重型承伤型。 */
export const BOSS_ROLE: Partial<Record<VirusType, BossRole>> = {
  // dps（9）：正面高威胁倾泻
  fast: 'dps', mid: 'dps', split: 'dps', track: 'dps', explode: 'dps',
  vampire: 'dps', charger: 'dps', berserk: 'dps', tadpole: 'dps',
  // tank（3）：装甲 / 重型承伤
  shield: 'tank', slow: 'tank', devourer: 'tank',
  // control（7）：干扰 / 限制 / 区域
  magnet: 'control', fan: 'control', summoner: 'control', ghost: 'control',
  frost: 'control', spore: 'control', reflector: 'control',
  // heal（1）：治疗续航
  healer: 'heal',
}

/** 角色入场优先级（值越小越先入场）：tank 承伤开路 → dps 倾泻 → control 干扰 → heal 续航垫后。 */
const ROLE_ENTER_PRIO: Record<BossRole, number> = { tank: 0, dps: 1, control: 2, heal: 3 }

/** 角色错峰入场基准（ms）：与旧口径（2200 + b*1600，末只 8600）同量级，仅把"按 index"换成"按角色"。 */
const ROLE_ENTER_BASE = 1600
const ROLE_ENTER_STEP = 1600

// 把 N 种（能被 waves 整除）重排为「每波 1 只增殖型」铺开：增殖型占各波首槽、其余保持原
// 相对序填充。只改顺序不改集合 → 不破坏「20 种全含 / 同关互异 / 跨盐确定性」等契约；用于
// 整百终局与 250+ 纯 Boss 关，把增殖型指数膨胀机制的"同波叠加"掐断为"跨波错峰"。
function spreadBossRoster(order: VirusType[], waves: number): VirusType[] {
  const perWave = Math.max(1, Math.floor(order.length / waves))
  const prolif = order.filter(t => PROLIFERATION_TYPES.includes(t))
  const rest = order.filter(t => !PROLIFERATION_TYPES.includes(t))
  const out: VirusType[] = new Array(order.length)
  let r = 0
  for (let w = 0; w < waves; w++) {
    if (w < prolif.length) out[w * perWave] = prolif[w]   // 每波首槽放 1 只增殖型
    for (let k = 1; k < perWave; k++) out[w * perWave + k] = rest[r++]
  }
  return out
}

export function genCenturyFinalLevel(ctx: GenCtx): LevelConfig {
  const { rawL, budget, rand } = ctx
  const bossHpEach = Math.max(1, Math.round(budget / FINAL_BOSS_COUNT))
  // P2-C（2026-09-29）：原"按序切片"把 4 增殖型（VIRUS_UNLOCK_ORDER 索引 16-19）全压进
  // 最后一波，正是审计 §5.3 首恶组合（四种指数膨胀机制同波叠加，healer 续命放大前三种）。
  // 入场前先把增殖型按"每波 1 只"重新铺开（只重排、不改集合；非增殖型保持原相对序），
  // 让四波分波把增殖型摊到 4 个波位——与 250+ 纯 Boss 关的错峰口径一致。
  const ordered = spreadBossRoster(VIRUS_UNLOCK_ORDER, 4)
  const waves: WaveConfig[] = []
  for (let w = 0; w < 4; w++) {
    const slice = ordered.slice(w * 5, w * 5 + 5)
    // 角色错峰：按 (角色优先级, 原切片序号) 排定入场顺序，再把顺序位置映射为 gap，
    // 让同角色聚拢入场、不同角色拉开节奏；spawns 数组仍保持原切片（类型序）不变。
    const order = slice
      .map((t, i) => ({ t, role: BOSS_ROLE[t]!, i }))
      .sort((a, b) => ROLE_ENTER_PRIO[a.role] - ROLE_ENTER_PRIO[b.role] || a.i - b.i)
    const gapByType = new Map<VirusType, number>()
    order.forEach((it, pos) => gapByType.set(it.t, ROLE_ENTER_BASE + pos * ROLE_ENTER_STEP))

    const spawns: SpawnEntry[] = []
    for (const t of slice) {
      const e = S(t, 1, gapByType.get(t)!, 'boss', bossHpEach, 'peak')
      e.sizeTier = 6
      e.role = BOSS_ROLE[t] // 角色元数据：驱动上文错峰，亦供 UI / 未来 AI 编排消费
      spawns.push(e)
    }
    // 纯 Boss 终局波：Boss 顶部错峰入场，无侧翼 / 无编队
    waves.push({ spawns })
  }
  randomizeSplitDepths(waves, rand, 0)
  return { level: rawL, waves }
}

// ---------- Phase 3：固定首波 / 首秀编排 / 段内子波（结构函数，预算守恒） ----------

// 普通关固定首波：类型/数量/延迟由关卡决定（不使用任何随机源），种子只影响后续波。
// 特殊位固定为最新解锁类型（含最近首秀），教学窗口展示当期 newest 威胁；
// 组成公式与随机版铺垫波一致（特殊 35% / 普通 65% 血量拆分），预算逐值不变。
function fixedFirstWaveEntries(unlocked: VirusType[], buildCount: number, buildHp: number, threatBudget: number): SpawnEntry[] {
  const special = unlocked[unlocked.length - 1]
  const entries: SpawnEntry[] = []
  if (special) {
    const specialShare = Math.min(4, Math.max(1, Math.round(buildCount * 0.25)))
    const specialCount = Math.min(specialShare, Math.max(1, Math.floor((threatBudget * 0.15) / threatCostFor(special))))
    if (specialCount > 0) {
      const e = S(special, specialCount, 650, undefined, Math.max(1, Math.round(buildHp * 0.35 / specialCount)), 'buildup')
      e.split = 1 // 固定教学深度：每只只分裂一代，可读
      entries.push(e)
    }
    const normalRemain = Math.max(1, buildCount - (specialCount > 0 ? specialCount : 0))
    const ne = S('normal', normalRemain, 650, undefined, Math.max(1, Math.round(buildHp * 0.65 / normalRemain)), 'buildup')
    ne.split = 1
    entries.push(ne)
  } else {
    // L1-L4 无特殊病毒（允许纯普通）
    const ne = S('normal', buildCount, 650, undefined, Math.max(1, Math.round(buildHp / buildCount)), 'buildup')
    ne.split = 1
    entries.push(ne)
  }
  return entries
}

// 首秀专用编排首波（DEBUT_CHOREO_LEVELS 的 Boss 关）：确定性编排（不使用随机源），
// 首秀类型教学小组（2 只、宽 gap）先行，普通病毒兜底；
// 总血量与原预热波逐值一致（preHpTotal×0.75），预算不变。
// 教学组强度按类型校准（waveLab choreo v1/v2 矩阵，reports/PHASE3_SPAWNING.md §3）：
// P2-C 重测序后首秀编排关 = DEBUT_CHOREO_LEVELS = [15, 20, 45]，分别首秀
// slow / tadpole / explode（VIRUS_UNLOCK_ORDER 索引 2/3/8）——机制本身即是教学，
// 故三关教学组统一薄血 ×0.25 + split=0（柔化受击、建立识别窗口）；
// split（原 L15）已后移至 L95，其全血一代分裂展示改由常规普通波承载。
const DEBUT_SHOWCASE: Partial<Record<VirusType, { hpMul: number; split: number }>> = {
  slow: { hpMul: 0.25, split: 0 },
  tadpole: { hpMul: 0.25, split: 0 },
  explode: { hpMul: 0.25, split: 0 },
}

function debutChoreoWave(debutType: VirusType, preCount: number, preHpTotal: number): SpawnEntry[] {
  const preHp = Math.max(1, Math.round(preHpTotal * 0.75))
  const showcase = DEBUT_SHOWCASE[debutType] ?? { hpMul: 1.0, split: 1 }
  const debutCount = 2
  const debutHpEach = Math.max(1, Math.round(preHp * 0.4 * showcase.hpMul / debutCount))
  const debutEntry = S(debutType, debutCount, 1400, undefined, debutHpEach, 'buildup')
  debutEntry.split = showcase.split
  const normalCount = Math.max(1, preCount - debutCount)
  // 教学组柔化释放的血量并给普通兜底组（首波总血量守恒）
  const normalHpTotal = Math.max(1, preHp - debutHpEach * debutCount)
  const normalEntry = S('normal', normalCount, 700, undefined, Math.max(1, Math.round(normalHpTotal / normalCount)), 'buildup')
  normalEntry.split = 1
  return [debutEntry, normalEntry]
}

// 段内子波拆分（spec Phase 3 波次结构实验）：把一段的 entry 列表拆成 K 个子波。
// 语义 = spec 的 waveBudget = stageBudget × waveShare：每个非编队 entry 的只数均分 K 份
// （余数前置），单只血量不变 → hp×count 总量守恒，每个子波都拿到该段约 1/K 的混合组成；
// 编队 entry 不拆（成员必须同帧同波入场），只数不足 K 的小组整组轮转分配（确定性）。
// 段标注不变；子波内非编队 entry 的逐只间隔统一为 delayMs（实验档）。全程不使用随机源。
function splitPhaseWave(entries: SpawnEntry[], k: number, delayMs: number): WaveConfig[] {
  const K = Math.max(1, Math.round(k))
  if (K <= 1 || entries.length === 0) return [{ spawns: entries }]
  const buckets: SpawnEntry[][] = Array.from({ length: K }, () => [])
  let cursor = 0
  for (const e of entries) {
    if (e.formation || e.count < K) {
      buckets[cursor % K].push(e.formation ? e : { ...e, gap: delayMs })
      cursor++
      continue
    }
    const base = Math.floor(e.count / K)
    const rem = e.count % K
    for (let w = 0; w < K; w++) {
      const c = base + (w < rem ? 1 : 0)
      if (c > 0) buckets[w].push({ ...e, count: c, gap: delayMs })
    }
  }
  return buckets.filter(b => b.length > 0).map(spawns => ({ spawns }))
}

// 同一血量预算下，分裂深度和每波数量不再是固定模板。
// 只改结构参数，不改 entry.hp * entry.count，因此总血量预算保持不变。
function randomSplitDepth(type: VirusType, rank: VirusRank | undefined, rand: () => number): number {
  if (rank === 'boss') return 0
  // 普通病毒以不分裂/浅分裂为主，少量深分裂制造“这一只会长出一棵树”的惊喜；
  // split 病毒保留三叉特色，但不再每只都固定两层。
  const roll = rand()
  if (type === 'split') {
    if (roll < 0.2) return 1
    if (roll < 0.7) return 2
    return rank ? 2 : 3
  }
  if (rank) return roll < 0.55 ? 0 : 1
  if (roll < 0.38) return 0
  if (roll < 0.83) return 1
  return 2
}

// skipWaves：跳过前 N 波（Phase 3 固定首波/首秀编排首波已带显式 split=1 教学深度，不参与随机化）
function randomizeSplitDepths(waves: WaveConfig[], rand: () => number, skipWaves = 0, splitBias = 0): void {
  for (const wave of waves.slice(skipWaves)) {
    // 不在 for-of 中边遍历边 push，避免一个随机拆组再次被处理而产生不可控的级联拆分。
    const original = wave.spawns.slice()
    const result: SpawnEntry[] = []
    for (const source of original) {
      if (source.rank === 'boss') {
        result.push(source)
        continue
      }
      const entry = { ...source, split: Math.max(0, randomSplitDepth(source.type, source.rank, rand) + splitBias) }
      // 把同一组中的少量个体抽出来使用另一种分裂深度；血量仍按只数守恒。
      // 编队组不抽（count 保持 >=2 的同帧承诺，抽分会制造 count<2 的编队名）。
      if (entry.count >= 2 && !entry.formation && rand() < 0.58) {
        const extracted = Math.max(1, Math.min(entry.count - 1, Math.floor(entry.count * (0.25 + rand() * 0.35))))
        entry.count -= extracted
        result.push(entry)
        result.push({
          ...entry,
          count: extracted,
          split: Math.max(0, randomSplitDepth(entry.type, entry.rank, rand) + splitBias),
          gap: Math.max(180, Math.round(entry.gap * (1.15 + rand() * 0.75))),
        })
      } else {
        result.push(entry)
      }
    }
    wave.spawns = result
  }
}

export function genLevelTotalHp(cfg: LevelConfig): number {
  let total = 0
  for (const wave of cfg.waves) for (const spawn of wave.spawns) {
    const rank = spawn.rank || 'normal'
    total += (spawn.hp !== undefined ? spawn.hp : virusHp(spawn.type, cfg.level, rank)) * spawn.count
  }
  return total
}
