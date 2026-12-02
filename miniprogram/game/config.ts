// 数值配置：病毒、衔级、关卡、升级、道具，数值方案参考 deep-research-report.md
import {
  ItemKind, SaveData, VirusDef, VirusRank, VirusType,
} from './types'
import { MAIN_CURVE, UPGRADE_ROWS, WING_CURVE_LVS, WING_COST_CURVE } from './balanceCurve'

// ---------- 病毒定义 ----------
// 所有病毒被打死都会分裂：血量按分裂数均分、体型缩小，直到分裂层数耗尽。
// 分裂病毒的特殊性在于一次分 3 个（其余为 2 个），总血量各代守恒。
// 2026-09-04 用户重规整：hpMul 全线收敛到 ≥1.0（“低 hpMul 炮灰化”作废——普通病毒也要
// 存在感），只保留少数重体型类型 >1.0 作为机制强度差。
export const VIRUS_DEFS: Record<VirusType, VirusDef> = {
  normal: { type: 'normal', name: '普通病毒', color: '#8be04e', hpMul: 1.0, speed: 56, splitCount: 2 },
  mid:    { type: 'mid',    name: '中型病毒', color: '#3ba55d', hpMul: 1.0, speed: 42, splitCount: 2 },
  fast:   { type: 'fast',   name: '快速病毒', color: '#f5c242', hpMul: 1.0, speed: 132, splitCount: 2 },
  split:  { type: 'split',  name: '分裂病毒', color: '#b565d8', hpMul: 1.2, speed: 46, splitCount: 3 },
  track:  { type: 'track',  name: '追踪病毒', color: '#ff6b6b', hpMul: 1.0, speed: 66, splitCount: 2 },
  healer: { type: 'healer', name: '治疗病毒', color: '#4dd0e1', hpMul: 1.0, speed: 46, splitCount: 2 },
  explode:{ type: 'explode',name: '爆炸病毒', color: '#ff9248', hpMul: 1.0, speed: 52, splitCount: 2 },
  shield: { type: 'shield', name: '护盾病毒', color: '#9aa5ff', hpMul: 1.0, speed: 46, splitCount: 2 },
  fan:    { type: 'fan',    name: '风扇病毒', color: '#eceff1', hpMul: 1.0, speed: 62, splitCount: 2 },
  tadpole:{ type: 'tadpole',name: '蝌蚪病毒', color: '#26a69a', hpMul: 1.3, speed: 40, splitCount: 2 },
  slow:   { type: 'slow',   name: '减速病毒', color: '#7986cb', hpMul: 1.0, speed: 52, splitCount: 2 },
  magnet: { type: 'magnet', name: '吸附病毒', color: '#ff4da6', hpMul: 1.1, speed: 38, splitCount: 2 },
  vampire:{ type: 'vampire',name: '吸血病毒', color: '#c2185b', hpMul: 1.0, speed: 58, splitCount: 2 },
  devourer:{ type: 'devourer',name:'吞噬病毒', color: '#9c27b0', hpMul: 1.4, speed: 32, splitCount: 2 },
  summoner:{ type: 'summoner',name:'召唤病毒', color: '#ffcc33', hpMul: 1.2, speed: 30, splitCount: 2 },
  ghost:  { type: 'ghost',  name: '幽灵病毒', color: '#b0bec5', hpMul: 1.0, speed: 44, splitCount: 2 },
  frost:  { type: 'frost',  name: '寒霜病毒', color: '#4fc3f7', hpMul: 1.0, speed: 34, splitCount: 2 },
  spore:  { type: 'spore',  name: '孢子病毒', color: '#7cb342', hpMul: 1.0, speed: 36, splitCount: 2 },
  charger:{ type: 'charger',name: '冲锋病毒', color: '#ff5722', hpMul: 1.0, speed: 50, splitCount: 2 },
  reflector:{ type: 'reflector',name:'偏转病毒', color: '#90a4ae', hpMul: 1.1, speed: 34, splitCount: 2 },
  berserk:{ type: 'berserk',name: '狂暴病毒', color: '#d81b60', hpMul: 1.2, speed: 42, splitCount: 2 },
}

// ---------- 衔级体系 ----------
export interface RankMod {
  hpMul: number    // 血量倍率
  splitDepth: number
  ring: string     // 光环颜色（空 = 无）
  label: string
}

// 2026-09-04 用户重规整：elite 血量 ×2.5→×3、boss ×9→×12（miniboss ×6 不变）。
// 精英“大号普通怪”定位被推翻：精英是盾构级威胁（血厚 + 机制强化）。
export const RANK_MODS: Record<VirusRank, RankMod> = {
  normal:   { hpMul: 1,   splitDepth: 2, ring: '',        label: '' },
  elite:    { hpMul: 3,   splitDepth: 3, ring: '#e8ecff', label: '精英' },
  miniboss: { hpMul: 6,   splitDepth: 4, ring: '#b565d8', label: '小Boss' },
  boss:     { hpMul: 12,  splitDepth: 5, ring: '#ffd54a', label: 'Boss' },
}

export function rankSplitLevel(rank: VirusRank): number {
  return RANK_MODS[rank].splitDepth
}

export const PLAYER_RADIUS = 16
export const VIRUS_MIN_RADIUS = PLAYER_RADIUS + 1
// Roots are intentionally more imposing; split children halve their body until
// the shared playable minimum is reached.
export const VIRUS_BASE_RADIUS = 42
// 分裂子体逐代缩小比例：0.82（历史口径）。
// 2026-09-11 重构 v2 §1：子体半径已改由体型层级驱动（virusRadiusForTier(tier−1)，
// 见 world.ts killVirus），本常量仅在旧测试与渲染兼容路径保留，不再参与分裂尺寸。
export const VIRUS_SIZE_RATIO = 0.82
// Boss 衔级的显式体型倍率：直径约半屏，压迫感来自统一、同步的尺寸状态，
// 分裂子体按 tier−1 逐代缩小（碰撞、预警、AI 感知同源）。
export const BOSS_SIZE_SCALE = 2.2

// ---------- sizeTier 体型层级（spec §1.1 第 17 条，2026-09-11 重构 v2 §1） ----------
// 与衔级（rank）正交的 1~6 级体型层级：Boss 必须 6 级、小 Boss ≥5 级、精英 ≥4 级、
// 普通衔级按类型默认（见 defaultSizeTier）且 ≥2 级。重建目的在于「档差原则」：
// 普通 < 精英 < 小Boss < Boss，任意两档不得同尺寸——四档锚点：
//   normal 42px（tier3=1.0，锚定统一基础碰撞体）< elite 56.7（tier4=1.35）
//   < miniboss 71.4（tier5=1.7）< boss 92.4（tier6=2.2 = BOSS_SIZE_SCALE）。
// 体型是显式、同步的机制状态：碰撞半径、视觉基准、预警与 AI 感知全部读同一
// 实际半径 v.r，sizeTier 是生成期决定半径的公开层级，不是隐藏倍率。
// 比例族参考 APK_SCALE [0.55, 0.70, 0.90, 1.20, 2.00]：以 tier3=1.0 与 tier6=2.2
// （锚定 BOSS_SIZE_SCALE）为不动点，tier1/2/4/5 按比例族内插（t6/t3 = 2.2，
// APK 2.0/0.9 = 2.22，偏差 <1%）。相邻层级比 0.78/0.78/1.35/1.26/1.29 保证全链
// 严格递减——分裂树 92.4→71.4→56.7→42→32.8→25.6 逐代收敛。
export const SIZE_TIER_MIN = 1
export const SIZE_TIER_MAX = 6
// 1 起下标：SIZE_TIER_SCALE[tier]，tier ∈ [1,6]
export const SIZE_TIER_SCALE: readonly number[] = [0, 0.60, 0.78, 1.0, 1.35, 1.7, BOSS_SIZE_SCALE]

// 衔级体型下限：boss=6 / miniboss=5 / elite=4 / normal≥2（2026-09-11 重构 v2 档差原则）
export const RANK_SIZE_TIER_FLOOR: Record<VirusRank, number> = {
  normal: 2, elite: 4, miniboss: 5, boss: 6,
}

export function clampSizeTier(tier: number): number {
  return Math.max(SIZE_TIER_MIN, Math.min(SIZE_TIER_MAX, Math.round(tier)))
}

// ---------- 击退体型系数（2026-09-23 轮 7：用户「击退要跟体型挂钩，体型大击退就弱」） ----------
// 击退是速度冲量（knockUpVirus 直接写 v.vy）：同等力度下**越重的东西飞得越慢**。
// 质量按体型层级取 SIZE_TIER_SCALE（半径），初速 ∝ 尺寸^(−EXP)——EXP 越大档差越狠。
// 以 tier3（普通标准怪，SIZE_TIER_SCALE = 1.0，锚定统一基础碰撞体 42px）为**不动点**：
// 最常见个体手感逐值不变，只有更大/更小的个体相对变化。
//   EXP = 0.6 → tier1 1.36 / tier2 1.16 / tier3 1.00 / tier4 0.84 / tier5 0.73 / tier6 0.62
//   （相邻档 ~12~17% 差分，全链 2.18× 跨度；与衔级抗性正交——Boss 的 pull 0.2 照旧，
//    tier6 又在体型上再弱一档，符合「巨体几乎推不动」的直觉）
// 消费点：weapons.knockUpVirus（圣光庇护反击弹开 + 弹飞传递继承），全库唯一入口。
export const KNOCKBACK_SIZE_EXP = 0.6
export const KNOCKBACK_SIZE_ANCHOR_TIER = 3
export function knockbackSizeScale(sizeTier: number | undefined): number {
  const raw = Number.isFinite(sizeTier as number) ? (sizeTier as number) : KNOCKBACK_SIZE_ANCHOR_TIER
  const t = clampSizeTier(raw)
  return Math.pow(SIZE_TIER_SCALE[t] / SIZE_TIER_SCALE[KNOCKBACK_SIZE_ANCHOR_TIER], -KNOCKBACK_SIZE_EXP)
}

// 普通衔级的类型默认档位（2026-09-11 重构 v2 §1：类型差分）：
// - 分裂/繁殖系（split/tadpole/devourer/summoner）→ 4：血统更厚、存在感更强
// - 标准系（其余 13 种）→ 3：锚定统一基础碰撞体 42px（AGENTS.md）
// - 小/弱系（fast/reflector/spore）→ 2：小快灵，体型差即强度差
// leaf（splitLevel===0，即当次生成就是最后一代）再 −1 档：终叶明显小于普通个体。
export function defaultSizeTier(type: VirusType, leaf = false): number {
  const base = type === 'split' || type === 'tadpole' || type === 'devourer' || type === 'summoner' ? 4
    : type === 'fast' || type === 'reflector' || type === 'spore' ? 2
    : 3
  return Math.max(SIZE_TIER_MIN, base - (leaf ? 1 : 0))
}

// 实体的有效大小档：衔级下限与（显式值或类型默认）取高。
export function effectiveSizeTier(type: VirusType, rank: VirusRank, explicit?: number): number {
  return clampSizeTier(Math.max(RANK_SIZE_TIER_FLOOR[rank], explicit ?? defaultSizeTier(type)))
}

export function virusRadius(_width: number, rank: VirusRank, sizeScale = 1): number {
  const rankScale = rank === 'boss' ? BOSS_SIZE_SCALE : 1
  return Math.max(VIRUS_MIN_RADIUS, Math.min(160, VIRUS_BASE_RADIUS * rankScale * sizeScale))
}

// 按体型层级求半径：与 virusRadius 同一夹取口径（[VIRUS_MIN_RADIUS, 160]）。
// tier3×1.0 与 virusRadius(普通) 逐值相等、tier6×2.2 与 virusRadius(boss) 逐值相等，
// 保证 sizeTier 接入不改变既有实体的基准半径（Phase 2a 冻结口径；2026-09-11 起
// 分型默认差分，普通衔级不再全部锚定 42px，见 defaultSizeTier）。
export function virusRadiusForTier(_width: number, tier: number, sizeScale = 1): number {
  const t = clampSizeTier(tier)
  return Math.max(VIRUS_MIN_RADIUS, Math.min(160, VIRUS_BASE_RADIUS * SIZE_TIER_SCALE[t] * sizeScale))
}

export function virusSizeSpeedMultiplier(radius: number): number {
  return Math.max(0.8, Math.min(2.4, Math.sqrt(VIRUS_BASE_RADIUS / Math.max(VIRUS_MIN_RADIUS, radius))))
}

export function virusSizeRange(base: number, radius: number): number {
  return base * Math.max(0.5, Math.min(1.8, radius / VIRUS_BASE_RADIUS))
}

// 衔级只改变血量、分裂深度与视觉标识，不附赠跨类型通用技能。
export const SUMMON_INTERVAL = 6        // 召唤间隔 s（小Boss/Boss）
export const SUMMON_COUNT = { miniboss: 1, boss: 2 }
export const HASTE_RANGE = 170          // 小Boss 群体加速光环范围
export const HASTE_MUL = 1.35           // 加速倍率
export const BOSS_HEAL_RANGE = 240      // Boss 群体回血范围（2026-09-15：对齐遭遇战实际行为，原 180 声明从未被消费的死键）
export const BOSS_HEAL_TICK = 3         // 回血间隔 s
export const BOSS_HEAL_RATIO = 0.05     // 每次回复最大血量比例
export const BOSS_SHOT_INTERVAL = 2.8   // Boss 弹幕反击间隔 s
export const BOSS_SHOT_SPEED = 130      // 弹幕速度 px/s

// ---------- 特殊行为常量 ----------
// 2026-09-04 用户重规整段：track 侦测 260→160、追击按衔级 {0.7,0.8,0.9,1.0}；
// mid/slow/shield/charger 冷却与范围按衔级分化（RANK 相关常量与
// virusAbilities.abilityProfile 的 RANK_CD_BY_RANK 共享）。
export const TRACK_RANGE = 160       // 追踪病毒侦测范围
// 追踪强度按衔级递进：追击速度相对快速病毒基准的比例、转向速率。
export const TRACK_CHASE_RATIO: Record<VirusRank, number> = { normal: 0.7, elite: 0.8, miniboss: 0.9, boss: 1.0 }
export const TRACK_TURN_RATE: Record<VirusRank, number> = { normal: 1.15, elite: 1.5, miniboss: 1.9, boss: 2.4 }
export const HEAL_RANGE = 180        // 治疗范围（2026-09-15 批 B：与能力谱/预警圈同源，原 150 与 180 规格态错位）
export const HEAL_TICK = 2.5         // 治疗间隔 s
// 治疗对高衔位目标衰减：防止治疗护卫把 Boss 战拖成纯消耗（L40 实测 +25% 承伤）
export const HEAL_RANK_MUL: Record<VirusRank, number> = { normal: 1, elite: 0.75, miniboss: 0.5, boss: 0.3 }
// 治疗病毒被动再生（2026-09-04 用户重规整 + 2026-09-16 大幅提升：普通 10% / 精英 9% /
// 小Boss 7% / Boss 6%，按自身 maxHp 每秒回涨；高衔级职责偏向群体治疗故再生低于普通——
// 不与治疗总量闸冲突——闸管病毒间治疗）
export const HEALER_SELF_REGEN: Record<VirusRank, number> = { normal: 0.10, elite: 0.09, miniboss: 0.07, boss: 0.06 }
// 治疗光环（A 需求）：主动技能 → 常驻被动光环。每秒回血比例按「自身衔级」
// （BOSS 4% / 小Boss 3% / 精英 2% / 普通 1%，占友军 maxHp）；影响范围随体型
// （AURA_SMALL_RANGE_BY_RANK）。单只回血上限始终比限伤上限低 2%（HEAL_AURA_CAP_PCT），
// 经 world.healVirus 单入口（治疗总量闸仍生效），杜绝「打不死」。
export const HEAL_AURA_RANK_PCT: Record<VirusRank, number> = { normal: 0.01, elite: 0.02, miniboss: 0.03, boss: 0.04 }
// 单只回血上限 = 限伤上限 − 2%（DAMAGE_CAP_RATIO[rank] − 0.02）：
//   normal 1 → 0.98（不限） / elite 0.10 → 0.08 / miniboss 0.075 → 0.055 / boss 0.05 → 0.03
// 恒低于单次限伤（5%/hit），boss 仍可被持续压血（boss 秒级限伤 12%/s > 3%/s 治疗）。
export function HEAL_AURA_CAP_PCT(rank: VirusRank): number {
  return Math.max(0, DAMAGE_CAP_RATIO[rank] - 0.02)
}
export const FAN_CYCLE = 4.7         // 风扇周期 s（后 1.2s 突进）
export const FAN_BURST = 2.2         // 风扇突进速度倍率
export const TADPOLE_SPAWN = 5       // 蝌蚪繁殖间隔 s（初始计时；实际周期由 profile 接管）
export const TADPOLE_CHILD_HP = 0.2  // 子病毒血量占自身比例（2026-09-04：0.1→0.2）
export const TADPOLE_CHILD_SIZE_RATIO = 0.5 // 子体体型 = 母体半径 ×0.5（2026-09-16 用户定稿）
export const TADPOLE_RANK_CHILDREN: Record<VirusRank, number> = { normal: 1, elite: 3, miniboss: 4, boss: 5 }
// 繁殖子代全屏追踪转向速率 rad/s（2026-09-22）：似跟踪导弹，灵敏智能；移动速度恒为
// 普通病毒速度 VIRUS_DEFS.normal.speed（56px/s），全屏无侦测距离限制锁定最近玩家。
export const BRED_HOMING_TURN_RATE = 2.4
export const MAX_VIRUSES = 512       // 全屏实体硬上限（deferred 队列兜底，实测不再被 Boss 树触达）
// 实体上限统一别名（AGENTS.md「达到实体上限时必须延迟或压缩生成」口径引用；
// 实际同屏游玩上限由 ALIVE_CAP / SPLIT_TREE_ONSCREEN_BUDGET 分层收敛）
export const MAX_ENTITIES = MAX_VIRUSES
export const ALIVE_CAP = 30          // 同屏病毒游玩上限（非 Boss 血统）：同时在场达此数即暂停刷怪/分裂/召唤，清出空间再续
// 分裂树同屏预算（2026-09-07 用户方案，2026-09-11 重构 v2 整撤受阻复活）：
// 真机实测 512 实体（原 Boss 树豁免全量）在合批渲染/LOD/逻辑合并后仍卡到"离谱"——
// 光靠降单实体成本不够，必须把 Boss 战的同屏上限收敛到 SPLIT_TREE_ONSCREEN_BUDGET。
// 2026-09-11 起该预算只做纯同屏封顶（树展开到位即停、多余枝条 defer 顺延），
// 不再配合"Boss 受阻复活扣血"系统（该系统随重构整撤，见 reports/MECHANIC_REFORM_20260911.md）。
export const SPLIT_TREE_ONSCREEN_BUDGET = 256  // Boss 血统同屏上限（旧值 MAX_VIRUSES=512）
// 用户定稿（2026-09-24）刷怪压力调节阀：80 关起「非 Boss 病毒」同屏存活硬上限 = 10
// （场上非 Boss 病毒 >10 即暂停刷怪，缓解后期、尤其 80 关起的刷怪压力）；
// 80 关前从既有 ALIVE_CAP(30) 线性收敛到 10，80 关平滑接入硬上限，避免前期手感被意外砍薄。
// Boss 分裂树不受此限（自有 SPLIT_TREE_ONSCREEN_BUDGET）。该闸门在 world.ts 出怪循环按
// 「非 Boss 同屏数」实时生效；spawnVirus 内的 ALIVE_CAP 作为全局总实体数的二级兜底。
export const SPAWN_ALIVE_CAP = 10
export function spawnAliveCapFor(level: number): number {
  const L = Math.max(1, Math.round(level))
  if (L >= 80) return SPAWN_ALIVE_CAP
  const t = (L - 1) / (80 - 1)
  return Math.round(SPAWN_ALIVE_CAP + (ALIVE_CAP - SPAWN_ALIVE_CAP) * (1 - t))
}
export const SPAWN_PER_FRAME = 8     // 每帧最多放行入场的波次病毒只数，把编队爆涌摊到多帧
// w1 能量炮反弹弹渲染透明度（2026-09-09 用户反馈：后期同屏留存弹上百发时满屏纯色圆盘
// 过刺眼）：该弹种统一降透明以减轻视觉噪点，其余弹种不透明。半透明对弹量收益不变——仅
// 渲染层，不改变任何伤害/判定/留存语义（tests.ts 渲染守卫断言 bounce 弹 alpha < 1）。
export const BULLET_BOUNCE_ALPHA = 0.72
// w1 能量炮反弹弹动态透明度（2026-09-17 S5）：固定 0.72 → 随同屏弹量递减——
// bounceAlpha(count) = clamp(0.72 − 0.004×(count−20), 0.30, 0.72)——≤20 发时保持
// 0.72、同屏 100 发 ≈ 0.40、125 发以上钳在 0.30 保底（弹幕越密越透明）；配合
// render.ts 里的 1px 深色描边维持弹丸轮廓可辨。纯渲染层，伤害/判定/留存语义零变化。
export function bounceAlpha(count: number): number {
  const a = BULLET_BOUNCE_ALPHA - 0.004 * (count - 20)
  return Math.max(0.30, Math.min(BULLET_BOUNCE_ALPHA, a))
}
export const SLOW_DURATION = 2600    // 减速持续 ms（2026-09-16 用户全面小幅提升：2s→2.6s）
export const SLOW_FACTOR = 0.4       // 减速后的移动系数
// 减速病毒迟滞脉冲（2026-09-04 用户重规整：移除贴身无预警光环，只保留可预警的范围脉冲；
// 命中减速 2.6s ×0.4 移动；2026-09-16 用户「全面小幅提升范围和时间」：范围 +40px/档；
// 范围与冷却按衔级分化，见 SLOW_RANGE_BY_RANK/SLOW_CD_BY_RANK）
export const SLOW_PULSE_SLOW = SLOW_DURATION // 迟滞脉冲减速时长 ms
export const SLOW_RANGE_BY_RANK: Record<VirusRank, number> = { normal: 210, elite: 240, miniboss: 280, boss: 340 }
export const SLOW_CD_BY_RANK: Record<VirusRank, number> = { normal: 3, elite: 2.5, miniboss: 2, boss: 2 }
// 吸附（2026-09-04 用户重规整 + 2026-09-16 全面强化）：被动牵引力按衔级（normal 70 /
// elite 95 / miniboss 110 / boss 130），范围同步提升（boss 390）；精英+ 由「只吸机体」
// 升级为「群体吸附」——范围内每个病毒个体同样被拽向本体，见病毒行为层。
// 范围随体型「小档」统一常量（B 需求）：吸附/吞噬/吸血/治疗 等机制统一归入此档，
// 与孢子/爆炸的「超大档」拉开差距（主要为增强爆炸范围）。按衔级（体型）分层：
//   普通 180 / 精英 200 / 小Boss 220 / Boss 240
export const AURA_SMALL_RANGE_BY_RANK: Record<VirusRank, number> = { normal: 180, elite: 200, miniboss: 220, boss: 240 }
// 吸附范围同步归入小档（旧 250/280/330/390 偏大，与小档统一）
export const MAGNET_RANGE_BY_RANK: Record<VirusRank, number> = AURA_SMALL_RANGE_BY_RANK
export const MAGNET_PULL_BY_RANK: Record<VirusRank, number> = { normal: 70, elite: 95, miniboss: 110, boss: 130 }
export const MAGNET_ACTIVE_PULL = 100 // 磁吸脉冲单次强制位移
// 吸附病毒同屏个体上限（2026-09-17 用户定稿）：普通 5 / 精英 6 / 小Boss 7 / Boss 10——
// 由 spawning.spawnVirus 入口按「同衔存活数」门（type==='magnet' 到顶即 return false
// 顺延 defer），波次/召唤/分裂任何来源都走同一闸。
export const MAGNET_ALIVE_CAP_BY_RANK: Record<VirusRank, number> = { normal: 5, elite: 6, miniboss: 7, boss: 10 }
export const VAMPIRE_HEAL = 0.3      // （已弃用，无引用）旧吸血比例口径；由 VAMPIRE_DRAIN_PCT 取代
// 吸血（2026-09-04 用户重规整 + 2026-09-16 用户重定稿：取消全部吸血血量上限——节拍吸血
// 与 Boss 连线吸血不再按「自身 maxHp」封顶（v.hp 可越过 maxHp 继续堆血），VAMPIRE_DRAIN
// RELEASE/VAMPIRE_BOSS_DRAIN_CAP 相关限闸整体撤销；供体只到 1 血不死（不杀人）；精英+
// 初始“血池”生命（VAMPIRE_RANK_HP_MULT，在 virusHp 折算）保留
export const VAMPIRE_DRAIN_PCT = 0.05
export const VAMPIRE_DRAIN_RANGE = 170
export const VAMPIRE_RANK_HP_MULT: Record<VirusRank, number> = { normal: 1, elite: 1.5, miniboss: 1.7, boss: 2 }
export const MINION_HP_MUL = 0.3     // 召唤小怪血量（相对关卡普通病毒）
// 新增病毒行为常量
// 吞噬（用户定稿——恢复"转化传染"语义，替代 09-04 的"吞没消失"口径）：
// 主动技能每 2s 试图把自身半径+100px 内的目标转化为同等级 devourer，但只能吞噬
// 「次一级」单位（由衔级与分裂级数决定）：boss 只能吞 miniboss、miniboss 只能吞
// elite、elite 只能吞 normal（childRank 映射）；普通个体（已是最低衔级）只能吞其他
// 普通个体，且自身分裂级数必须严格高于目标（"只有分裂等级高于对方才会转化"）；
// 转化后与本体同 type/rank/体型/分裂等级，不是击杀。精英+ 附带生长节拍：每次释放后
// 本身体型 ×1.05，体型长过下一级基准（virusRadius 下一衔）即进化（rank、splitLevel
// 同步 +1）；boss 不进化、仅膨胀至自身 ×1.75 上限。体型 = 真实半径 r（碰撞/渲染/
// 转化判定同源）。
export const DEVOURER_TICK = 2       // 转化间隔 s
export const DEVOURER_RANGE = 100    // 转化范围附加：自身半径 +100px
export const DEVOURER_GROW = 1.05    // 每次释放后体型增长比例（精英+）
export const DEVOURER_BOSS_CAP = 1.75 // boss 体型扩张上限（自身 ×cap）
// 召唤（2026-09-04 用户重规整 + 2026-09-16 用户重定稿：取消「至多召唤 2 次」的生命周期
// 次数限制，改为每个召唤者个体独立的同屏存活上限——boss/miniboss ≤2、elite ≤3、
// normal ≤5（只统计该召唤者自己召唤的后代，各召唤者独立判断；后代死亡释放额度，
// cd 走完即可再召；召唤者自身不进入召唤池的规则不变）
export const SUMMONER_TICK = 6       // 召唤间隔 s（初始计时）
export const SUMMONER_CHILD_HP = 0.5 // 子代血量比例（= 自身 maxHp 的 50%）
export const SUMMONER_ALIVE_CAP_BY_RANK: Record<VirusRank, number> = { normal: 5, elite: 3, miniboss: 2, boss: 2 }
// 召唤自我复制链最大代际（2026-09-22）：原生召唤者 depth=0 可召出 depth=1 的召唤者，
// depth=1 再召出 depth=2 的召唤者并把其 sterile 置真 → 链长封顶 3 代，避免无限链式爆炸；
// 每一代仍受自身 SUMMONER_ALIVE_CAP_BY_RANK 同屏上限约束。
export const MAX_SUMMON_CHAIN_DEPTH = 2
// 首次释放统一（2026-09-17 用户定稿）：全部主动技能病毒（periodic/conditional/
// threshold）达到「除 cd 以外释放条件均满足」后，首次释放间隔统一 2s（登场后快速
// 用出一次技能），此后恢复按衔级 cd 正常计算。召唤师「首召 2s」即此规则的母版，
// SUMMONER_FIRST_CD 保留为历史别名（tests 兼容引用）。
export const FIRST_ACTIVE_RELEASE_CD = 2  // 统一首放间隔 s（任意主动技能病毒首次释放）
export const SUMMONER_FIRST_CD = FIRST_ACTIVE_RELEASE_CD // 2026-09-16 首召别名（已并入统一口径）
export const GHOST_CYCLE = 5         // 幽灵周期 s（后 2s 相位）
export const GHOST_PHASE = 2
export const FROST_RANGE = 175       // 寒霜新星触发范围（2026-09-04：160→175，弱机制增强）
export const FROST_CD = 3            // 寒霜冷却 s（2026-09-04：6→3，与“冻住”重做配套）
export const FROST_FREEZE_MS = 2200  // 寒霜“冻住”时长 ms（与旧 FROST_SLOW 同值；语义改为冻结）
export const FROST_AURA_RANGE: Record<VirusRank, number> = { normal: 0, elite: 250, miniboss: 400, boss: 99999 } // 霜冻领域（精英+，boss 全屏）
export const FROST_AURA_SLOW_PCT = 0.7 // 霜冻领域减速 30%（slowPct 为速度乘数语义：0.7 = 保留 70% 移速；2026-09-08 修正原 0.3 误写成 "减速 70%"）
export const SPORE_CLOUD_R = 54      // 孢子云半径地板
export const SPORE_CLOUD_RANK_R_MUL: Record<VirusRank, number> = { normal: 2, elite: 2.6, miniboss: 2.6, boss: 2.6 } // 死亡云 = 本体半径×该倍率（2026-09-04：无 120px 上限）
// 爆炸范围（B 需求）：与孢子同属「超大档」，但爆炸要明显更大——普通 ×2.6 / 精英+
// ×3.2~3.6（孢子死亡云固定 ×2.6），与其他小档技能（≤240）拉开差距。
export const EXPLODE_RANK_R_MUL: Record<VirusRank, number> = { normal: 2.6, elite: 3.2, miniboss: 3.4, boss: 3.6 }
export const SPORE_CLOUD_TTL = 3000  // 孢子云持续 ms（2026-09-04：2400→3000）
export const SPORE_CLOUD_TTL_RANK: Record<VirusRank, number> = { normal: 3000, elite: 4000, miniboss: 4000, boss: 4000 }
export const CHARGER_TICK = 5        // 冲锋首发冷却扰动上界 s（与普通档 CD 5s 同源，2026-09-07）
// 偏转（2026-09-04 用户重规整）：Boss 主动爆弹移除；改为按衔级被动吸收——所受任何
// 攻击 30%/40%/50% 概率无效（damageVirus 结算入口），投影扇区偏转保留
export const REFLECT_ABSORB_RATE: Record<VirusRank, number> = { normal: 0, elite: 0.3, miniboss: 0.4, boss: 0.5 }
export const BERSERK_RAGE_SPEED = Math.round(VIRUS_DEFS.fast.speed * 1.7) // 狂暴固定速度 px/s = 快速病毒 ×1.7（2026-09-16 用户定稿：224）
export const BERSERK_ACTIVE_SPEED: Record<VirusRank, number> = { normal: 160, elite: 170, miniboss: 185, boss: 200 } // 主动加速（cd 4/duration 1.5s）
// 2026-09-07/2026-09-16 用户定稿（冲锋重规整）：普通/精英 CD 5s、冲刺 3s；小Boss/Boss
// CD 8s、冲刺 5s（CHARGER_BOSS_DASH_MS）。冲刺速度为绝对速度 = 快速病毒 ×2
// （132×2 = 264 px/s 全衔统一），不叠通用技能倍率（world 对 charger 跳过 skillSpeed）；
// 2026-09-16 起同屏冲锋数量 ≥2 的限制整体移除（不再有同时冲锋门）。
export const CHARGER_DASH_SPEED: Record<VirusRank, number> = {
  normal: Math.round(VIRUS_DEFS.fast.speed * 2),
  elite: Math.round(VIRUS_DEFS.fast.speed * 2),
  miniboss: Math.round(VIRUS_DEFS.fast.speed * 2),
  boss: Math.round(VIRUS_DEFS.fast.speed * 2),
}
export const CHARGER_BOSS_DASH_MS = 5000 // 小Boss/Boss 冲锋持续（2026-09-07 用户定稿）

// ---------- Phase 4：病毒机制再平衡（2026-09-04 用户重规整后保留） ----------
// <- 横扫继承：代际衰减作废（原本"FAN_SWEEP_INHERIT_GEN 代起分裂子体不扫"被用户推翻；
//    所有分裂代际都可继承弧线横扫，仅保留同屏并发 ≤1 的门）。
export const FAN_SWEEP_INHERIT_GEN = Infinity
// vampire 吸血（spec §1.2 第 2 条 + 2026-09-04/2026-09-16 重规整）：0.5s 周期抽 5%
// 自身 maxHp，供体只到 1 血不死；2026-09-16 起吸血无任何血量上限（v.hp 可越过 maxHp、
// Boss 连线不再有 12% 闸）——旧 VAMPIRE_DRAIN_RELEASE_CAP / VAMPIRE_BOSS_DRAIN_CAP
// 全部退役。
export const VAMPIRE_DRAIN_RELEASE_CAP = 0.35 // 兼容导出（已不消费；2026-09-16 上限移除）
// 同屏治疗总量闸（Phase 4，配合 healer 按目标最大血量百分比治疗的既有口径）：
// 每个病毒接受治疗走令牌桶——容量 15% maxHp、恢复 5% maxHp/s。单 healer
// （8%/3.5s ≈ 2.3%/s）不受限；多 healer 或 healer+vampire 组合被总量闸压顶，
// 保证 healer+shield+vampire 不无限续航（spec Phase 4 机制组合硬约束）。
export const HEAL_RECEIVE_BUCKET = 0.15
export const HEAL_RECEIVE_REGEN = 0.05
// berserk 狂暴化预警（Phase 4 强病毒反制可读性）：血量跌破 50% 立即触发（蓄力 0s，
// 2026-09-16 用户取消蓄力硬直评审），常驻快速病毒 ×1.7 固定速度（224px/s）。
export const BERSERK_RAGE_TELEGRAPH_MS = 0
// 分裂子体展开保护（Phase 4 强病毒反制可读性）：子体生成后 0.35s 内不参与碰撞
// （贴脸击杀父体不再被子体出生帧瞬撞），子弹/持续伤害不受影响。与场外入场
// 保护同字段（enteringUntil），统一碰撞豁免口径。
export const SPLIT_CHILD_UNFOLD_MS = 350
// 普通病毒群速（2026-09-04 用户重规整）：附近 ≥2 只同类（NORMAL_PACK_RANGE=150px）
// 时整群 +NORMAL_PACK_STEP×(x−1) 移速（x = 150px 内同类只数，含自身）。
// 抱团越密越快，铺垫段普通碛成为可读的群体压迫。
export const NORMAL_PACK_RANGE = 150
export const NORMAL_PACK_MIN = 2
export const NORMAL_PACK_SPEED_STEP = 0.12 // 每多一只同类 +12%
export function normalPackSpeed(sameTypeCount: number): number {
  return 1 + NORMAL_PACK_SPEED_STEP * Math.max(0, sameTypeCount - 1)
}

// ---------- Phase 5：Boss 总血量与技能调度 ----------
// 爆炸 Boss 技能重做（spec §1.2 第 5 条）：原「缺口爆环」弹幕可被子弹击碎、
// 实测近乎零击杀归因（Phase 4 基线 boss:explode/boss-orb 合计 <1 事件/10 轮），
// 更换为与自爆机制联动的「殉爆领域」——预警期 Boss 原地定格蓄力（与普通爆炸
// 病毒 priming 同一视觉语言），领域环即爆域边界；执行时领域引爆：域内机体
// 受击（'explosion' 归因，与自爆一致），域内其他病毒经 damageVirus 受一次
// 比例爆炸伤害（反制借刀：把领域引向 Boss 友军）。阶段强化追加一个锁定
// 玩家预警位置的子领域。
export const EXPLODE_BOSS_ZONE_R_MUL = 1.75  // 主领域半径 = 实际碰撞半径 × 倍率（巨体巨域，体型机制联动）
export const EXPLODE_BOSS_ZONE_MAX_R = 170   // 领域半径上限（保留走位出域空间）
export const EXPLODE_BOSS_ZONE_DMG = 0.1     // 域内其他病毒受到伤害 = 其 maxHp 比例（经 damageVirus 限伤/护盾）
export const EXPLODE_BOSS_ZONE_PHASE2_MUL = 0.75 // 阶段强化子领域半径比例
// Boss 适配类型（spec §1.2 第 1 条）：机制在巨体衔级下有质变的类型（分裂/召唤/
// 治疗/吸血/吞噬/繁殖系——机制作用半径/分裂树规模随体型放大），Boss 首秀轮换中
// 优先作为 Boss 载体（levels.ts bossRotationPool 每循环双倍出场）；威胁模型侧的
// 非线性放大（tools/balanceModel.ts bossAdaptAmp）与本清单同源。
export const BOSS_ADAPTED_TYPES: ReadonlySet<VirusType> = new Set(['devourer', 'healer', 'split', 'summoner', 'vampire', 'tadpole'])

// ---------- 血量 / 金币公式 ----------
// 分段成长：前 100 关逐步放缓，101 关后保持连续但只承诺兼容。
// Phase 7（300 关规模）：MAX_LEVEL 1000→300。末段速率从 1.03/段 降到 1.015/段，
// 使 300 关血量 ≈ 100 关的 35 倍（原 1000 关路径在 300 关只有 ~10 倍，压缩后
// 单关成长密度提高，后期仍有可感知的变强——同时避免 1.03^200 ≈ 340 倍把后期
// 血量推到天文数字、逼得成长曲线必须跟着指数爆炸）。
export function progressionScale(level: number): number {
  const L = Math.max(1, Math.round(level))
  // Phase 8b：前 20 关放缓（1.095→1.085，开局温和防劝退）；
  // 21~50 提到 1.080（解锁副武器后的'砍杀期'适度加压，配合武器解锁爽感）。
  const segments: Array<[number, number]> = [[20, 1.085], [50, 1.08], [100, 1.06], [300, 1.015]]
  let scale = 1
  let cursor = 1
  for (const [end, rate] of segments) {
    const steps = Math.max(0, Math.min(L, end) - cursor)
    scale *= Math.pow(rate, steps)
    cursor += steps
    if (cursor >= L) break
  }
  return scale
}

// 单只病毒基准血量：按"火力等级≈关卡数"养成参照（buildLevel = 1 + floor(L/4.5)），
// 使普通病毒 TTK 代理值（virusHp / 主武器 DPS）在 L1-100 落 1~2s。
// Phase 8b：病毒基准 41→50（+22%）+ 新手保护坡度：L1 按 0.82 起步（≈旧版 41），
// 线性放到 L15 恢复全额。配合玩家基础伤害 5→6（playerStats）：
// - 前 10 关 TTK 降约 15%（回应"无副武器开局太难"的试玩反馈）；
// - L15 起病毒全额 +22% 生效，且新经济下同级玩家等级更低，双重加压
//   （回应"解锁副武器后一路割草"）。
export function baseHp(level: number): number {
  const L = Math.max(1, Math.round(level))
  const earlyRamp = L >= 15 ? 1 : 0.82 + (0.18 * (L - 1)) / 14
  return Math.round(50 * progressionScale(L) * earlyRamp)
}

export function virusHp(type: VirusType, level: number, rank: VirusRank = 'normal'): number {
  // vampire 精英+ 血池（2026-09-04 用户重规整）：普通 ×1、精英 ×1.5、小Boss ×1.7、
  // Boss ×2 —— 高衔吸血病毒获得更多供体资本，配合 0.5s/5% 吸血节拍与 1 血下限。
  const vampireMult = type === 'vampire' ? VAMPIRE_RANK_HP_MULT[rank] : 1
  return Math.max(1, Math.round(baseHp(level) * VIRUS_DEFS[type].hpMul * RANK_MODS[rank].hpMul * vampireMult))
}

// 分裂数量（2026-09-04 用户重规整）：split 病毒按衔级扩裂——普通 3、精英 4、
// 小Boss 5、Boss 6（VIRUS_DEFS.split.splitCount 为普通基线；其他类型维持各自默认）。
// 主动分裂技能已移除（见 virusAbilities.ts），分裂只发生在击杀/倒地结算。
export function splitCountOf(type: VirusType, rank: VirusRank = 'normal'): number {
  if (type !== 'split') return VIRUS_DEFS[type].splitCount
  const SPLIT_RANK_BONUS: Record<VirusRank, number> = { normal: 0, elite: 1, miniboss: 2, boss: 3 }
  return VIRUS_DEFS.split.splitCount + SPLIT_RANK_BONUS[rank]
}

// 击杀金币 ≈ 血量 / 10（Phase 7 遗留口径：tools/ 旧经济报告与测试仍引用，
// B4 后世界结算已改走 coinValueOf，此函数保留仅供对照/兼容）
export function coinFor(maxHp: number): number {
  return Math.max(1, Math.round(maxHp / 10))
}

// 击杀金币（提交 B：APK 照搬）——按 dbButtle coin_value 升级轨取值
// （行 = 当前关卡号，≤2700；行号即关卡，与 APK 每关金币价值一致），
// L101 起经 coinSpendRamp 支出再锚定（线性 ×1→×3、L150 到顶，2026-09-11 起、2026-09-17 锚点提前，见下）。
// 分裂折减沿用 world.ts 既有"父体带子体按份数分账"逻辑，不在此重复。
export function coinValueOf(level: number): number {
  const row = Math.max(1, Math.min(UPGRADE_ROWS, Math.round(Number.isFinite(level) ? level : 1)))
  // 乘区非整数倍（如 ×1.4）会产生浮点尾差，金币按整数结算（UI/存档口径同）。
  return Math.max(1, Math.round(MAIN_CURVE.coinValue[row - 1] * coinSpendRamp(level)))
}

// 无尽段金币支出再锚定（2026-09-11，用户反馈「100+ 往后钱太少、升不动」根因修复）：
// 敌人总血量表与主炮伤害表同为 ×1.0526/关 的指数表——只要玩家每关买得起
// 1 级主炮，清关时距恒定；但 coin_value 表仅 +0.3%/关、主炮升级价 ×1.003~1.005/关，
// 实测收入/价格比在 L110 处就已跌破 1（0.95）、L150=0.69、L200=0.51——「一百关往后
// 刮痧」的主因在 110~200 已成形（每关只够 0.5~0.95 次主炮升级），200→300 继续滑到
// 0.57（L296：收入 4.24M vs 主炮一级 7.4M）、副武一级 10.76M 只够 0.4 次，火力以
// ~0.5~0.6 行/关线性掉队（刮痧、Boss 半小时），正是用户体感的根源。
// 修复 v2（2026-09-17，用户「L130 卡死」根因）：v1 的 ×3 锚点在 L200，100~180 段
// 实际收益仍不足——L110-130 收入/一级主炮 ≈1.0~1.15，卡关重刷一场只够一级不到，
// 墙关（L130 实测需领先经济档 60~80 级才 ≈5/6 胜）刷几十场也追不平。锚点提前：
//   M(L) = 1                            L≤100
//        = 1 + 2·(L−100)/50       101≤L≤150（1→3，+0.04/关）
//        = 3                            151+
// 101 起点不变（新手期富余不动），×3 锚点 L200→L150：L130 乘区 ×1.6→×2.2、
// L150 ×2→×3；实测 L110~150 段收入/主炮一级 1.22~1.38 → 1.7~2.1 次（L130 3.94M/2.3M
// ≈1.7、L150 6.20M/3.0M ≈2.1），与敌血/主炮 ×1.0526 指数匹配，墙关（需领先 60~80 级）
// 重刷从 60~85 场减到 35~45 场，见 reports/COIN_RAMP_V2_20260917.md（v1 留档
// reports/PROGRESS_ENDLESS_20260911.md）。
export function coinSpendRamp(level: number): number {
  const L = Math.max(1, Math.round(Number.isFinite(level) ? level : 1))
  if (L <= 100) return 1
  if (L <= 150) return 1 + (2 * (L - 100)) / 50
  return 3
}

// 命中金币（落地 4 · 还原原版 Bug.hit 通道）：原版每次命中怪即
// levelMoney.plus(Cfg.bJiaZhi)——注意 hitCoinDelay 是 Bug 类的静态字段（全屏共享），
// 即全屏所有命中合并为同一个 0.09s 全局节流（≈11.1 币/s 饱和），不是每怪一通道。
// 我们口径：真实有效命中（damageVirus 扣到血）触发，节流窗口内重复命中不再入账；
// 击杀通道（killVirus 分账）独立保留。命中 + 击杀 + 通关 ×1.5 三条收入线
// 合计构成经济主循环（tools/econModel.ts 同口径，见该文件注释）。
export const HIT_COIN_THROTTLE_MS = 90
export function hitCoinValue(level: number): number {
  return coinValueOf(level)
}

// 通关固定奖励（提交 B，2026-09-04 收紧）：= 本关实际总金币 ×1.5（击杀含 buff 倍率；
// 订阅×4 不实现）。×3 时挂机重刷收入过肥（实测 181 遍刷出超前 63 行 → ×238 碾压），
// 与 OVERDRIVE_ROWS 行钳配合：既砍挂机奶牛，又保证「失败后刷 20 场恢复通过」仍可行。
export function levelBonus(_level: number, coinsThisRun = 0): number {
  return Math.max(0, Math.round(coinsThisRun * 1.5))
}

// ---------- 衔级限伤与机制抗性 ----------
// 限伤：按“每一次伤害事件”计算，超出 maxHp 比例的部分截断（1 = 不限）。
// 目的：防止单发秒杀 Boss，保证爆发武器的舞台是“时长地板”而不是“打不动”。
export const DAMAGE_CAP_RATIO: Record<VirusRank, number> = {
  normal: 1,
  elite: 0.10,
  miniboss: 0.075,
  boss: 0.05,
}

// Boss 每秒承伤上限（令牌桶：占最大血量比例/秒，1 = 不限）：单次限伤之上的时长地板。
// 单次限伤管不住高射速 build（每秒几十次限伤照样秒杀）。桶容量 25% maxHp 容忍
// 爆发节奏（多段 tick/连波武器不被整块吞掉），恢复速率提供时长地板：开局满桶
// 爆发 25%，之后持续压制 boss 至少 ~6s。只限 boss 衔级：miniboss 全部来自
// Boss 分裂树，逐代加闸会让树型 Boss 战拖成马拉松（L20 实测追击树 6/10 团灭）；
// 普通/精英不设闸，保住清群爽感。
export const BOSS_DPS_CAP_RATIO: Record<VirusRank, number> = {
  normal: 1,
  elite: 1,
  miniboss: 1,
  boss: 0.12,
}

// 持续伤害（DoT/场地/牵引撕扯）统一按 0.1s tick 合并为一次伤害事件后再吃限伤，
// 避免高频小额度伤害绕过限伤，也避免不同刷新率的持续武器受到不公平待遇。
export const CONTINUOUS_TICK = 0.1

// 机制抗性：控制/打断/牵引/沉默效果按衔级衰减（0 = 免疫）。
// Boss 级无法被打断技能，其余机制大幅淡化；普通病毒全额生效。
// 2026-09-24 用户定稿「进一步强化」：精英/小Boss/Boss 全档效果乘数再降一档
//（缓滞 0.75/0.6/0.5 → 0.6/0.45/0.3，沉默/牵引/打断同步收紧）。
export type MechanicKind = 'interrupt' | 'silence' | 'pull' | 'slow' | 'root'
export const MECHANIC_RESIST: Record<VirusRank, Record<MechanicKind, number>> = {
  normal:   { interrupt: 1,    silence: 1,    pull: 1,    slow: 1,    root: 1 },
  elite:    { interrupt: 0.35, silence: 0.35, pull: 0.35, slow: 0.6,  root: 0.35 },
  miniboss: { interrupt: 0,    silence: 0.2,  pull: 0.15, slow: 0.45, root: 0 },
  boss:     { interrupt: 0,    silence: 0.1,  pull: 0.1,  slow: 0.3,  root: 0 },
}

// 亡语感染范围（2026-09-24 用户定稿）：分裂系技能影响半径 = 自身体型半径 × 此系数
export const DEATH_SPELL_INFECTION_RANGE_MUL = 1.5

// ---------- 召唤/繁殖硬上限 ----------
// 到达同屏后代上限时停止产生新个体，计入 deferredSpawns 指标（不静默吞）。
// 2026-09-04 用户定稿：召唤（summoner）与蝌蚪（tadpole）统一「同类型同屏 ≤10」，
// 含 Boss 遭遇战繁殖通路（bossBehavior tadpole 分支）。
export const SUMMON_CHILD_CAP = 10   // 召唤/繁殖共用的同类型同屏存活上限
export const SUMMONER_CHILD_CAP = SUMMON_CHILD_CAP
export const TADPOLE_CHILD_CAP = SUMMON_CHILD_CAP

// ---------- 威胁度排序 ----------
// 供关卡威胁预算与先锋僚机狙“锁威胁最大”索敌共用。
// Phase 6A 实测校正（SIM_RUNS=6~10 全段扫描的死亡归因/承伤贡献）：
// track/ghost/fan 为实测前三大杀手，原排序偏低；slow 是死亡放大器（减速后他人命中）；
// charger 有明确侧移反制、spore 云已削弱，frost 实测零死亡归因，相应下调。
export const THREAT_RANK: Record<VirusType, number> = {
  summoner: 10, track: 9, healer: 9, devourer: 9,
  shield: 8, ghost: 8,
  charger: 7, explode: 7,
  fan: 6, vampire: 6, berserk: 6, spore: 6,
  magnet: 5, reflector: 5, frost: 5,
  slow: 4, tadpole: 4,
  split: 3,
  mid: 2, fast: 2,
  normal: 1,
}

// ---------- 玩家属性 ----------
// 提交 B（APK 数值照搬）：主武器三围与升级费用直接查 dbButtle 2700 行升级轨
// （apkData.ts MAIN_CURVE），主武器不再有 1.2^lv 指数火力与软乘区——软乘区公式
// 仅保留给副武器侧（wingmen.ts，提交 C 再按 APK 档位拟合）。
// 表语义：行号 = 当前等级（1..2700）；越界按末行续算——消费永远合法、数值封顶。
export const GROWTH_HARD_CAP = 100   // 副武器侧分段语义沿用（见 wingmen.ts）
export const GROWTH_LEVEL_MAX = 2700 // = UPGRADE_ROWS（power 轨上限）
// 射速轨「满级」= 原版 lCountMax = 360（用户口径 2026-09-04 确定，0bb96be 后维持）：
// 玩家可升到 360 级（UI 满级禁购）；弹道/射速按表逐级上涨持续到 360（弹量 →378、
// 射速 →30/s，弹幕持续变密），DPS 由饱和公式恒等——弹量 ≥100（表 82 行起）后
// f(b) 锁 75，输出不再增长但弹幕形态照原版继续变化。幂等安全：360 后的表数据
// （482 行弹道 500 / 射速 30）= 原版"买不到的等级"，无需模型折算。
export const RATE_FULL_LEVEL = 360

// 数学收益终点（原版饱和分界）：弹量 ≥100 → 每秒输出锁 75。
// 经济模型/升级策略只把金币投到 RATE_SAT_LEVEL 为止（82 级后每秒伤害不变）；
// 「82→360」段的弹幕变密/变快是实数命中率收益，纯公式算不出，留给实机验证
// （UI/存档/战斗仍走 RATE_FULL_LEVEL=360，完全还原原版可购买范围）。
export const RATE_SAT_LEVEL = 1 + MAIN_CURVE.bulletCount.findIndex(v => v >= 100)
export const UPGRADE_MAX = { power: GROWTH_LEVEL_MAX, rate: RATE_FULL_LEVEL, life: 3 }
export function softGrowthLevel(lv: number): number {
  return Math.max(0, Math.min(GROWTH_LEVEL_MAX, Math.round(Number.isFinite(lv) ? lv : 1)) - GROWTH_HARD_CAP)
}
export function softDamageMul(lv: number, wing = false): number {
  return 1 + (wing ? 0.18 : 0.22) * Math.log2(1 + softGrowthLevel(lv))
}
export function softRateMul(lv: number, wing = false): number {
  return 1 + (wing ? 0.10 : 0.12) * Math.sqrt(softGrowthLevel(lv))
}

// 主武器轨行号：1..2700，越界夹取（<1 → 1，>2700 → 2700）
function apkMainRow(lv: number): number {
  return Math.max(1, Math.min(UPGRADE_ROWS, Math.round(Number.isFinite(lv) ? lv : 1)))
}

// 射速阶梯（保留导出）：副武器侧默认火力用（wingmen.ts）；主武器不再消费
// （playerStats 直接用 fireRateMax 轨）。
export function rateStats(rateLv: number): { bullets: number; interval: number } {
  const L = Math.max(1, Math.min(GROWTH_HARD_CAP, Math.round(rateLv)))
  const band = Math.floor((L - 1) / 4)
  const pos = (L - 1) % 4
  const classic = 260 * Math.pow(0.817, band) * Math.pow(0.88, pos)
  const late = L >= 38 ? Math.max(45, 60 - Math.floor((L - 38) / 4)) : classic
  return {
    bullets: Math.min(10, 1 + band),
    interval: Math.max(45, Math.round(late)),
  }
}

// 主武器发射间隔地板（sanity 下界；APK 射速封顶 30 发/s = 33.3ms，到不了 4ms；
// 亚帧间隔由 world.ts 的余量结转 + 同帧补射结算）
export const MIN_FIRE_INTERVAL_MS = 4

// 主炮行号「超车钳制」（2026-09-04 用户实测：挂机刷钱后等级远超关卡进度，
// 伤害表逐行 ≈×1.09~1.2 复利 → 超 63 行 ≈×238 → 普通怪 0.01s 瞬秒，仅 Boss
// 限伤撑住）。口径：战斗内 damage/bullet/rate 行号取 min(玩家等级, 已解锁
// 最高关 + OVERDRIVE_ROWS)，超出部分不折算——正常推进（等级≈关卡进度）无感；
// 挂机超前被压缩在 ×1.09^15≈3.4 倍内，普通怪 TTK ≈0.7~1s 保留战斗感。
export const OVERDRIVE_ROWS = 15

// ── 主炮发射形态（2026-09-04 照抄原版 APK 主 JS 逻辑）──────────────
// 原版（assets/scripts index.js 反查，Cfg.updateZhu）：
//   bCount   = dbButtle[行].弹道数    = 每秒总弹量（L1=10 → L360=378 → 表尾 500）
//   bSendMax = dbButtle[行].射速      = 每秒齐射次数（L1=10 → L360=29 → 表尾 30）
//   bDelay    = 1/bSendMax；bPreCount = bCount/bSendMax（每次齐射的子弹数）
// 每秒输出 bDamagePreS = bDamage × f(bCount)，f 为饱和函数（mainFireSaturation）：
//   弹道 ≤50 线性、51..100 半折、>100 恒 75——弹道多对输出不指数，正是原版平衡核心。
export function mainFireSaturation(bCount: number): number {
  if (bCount <= 50) return Math.max(1, Math.round(bCount))
  if (bCount <= 100) return 50 + Math.round((bCount - 50) * 0.5)
  return 75
}

// 主炮无钳制纯 DPS 函数（2026-09-15 策略 B「主炮相对曲线」的数值事实源）：
// 任意等级组合的每秒输出 = 单发面板伤害 × 饱和函数(每秒弹道)。行号夹取
// （伤害 1..2700、弹道 1..360 = RATE_FULL_LEVEL），不掺 OVERDRIVE_ROWS 战斗钳制
// ——钳制是「当前关推进」的行内语义，数值定义本身不随关卡变化。
// 用途：副武成长曲线 mainRelCurve（wingmen.ts）、档位锚/同预算对照（tools/*）。
// 主炮伤害倍率（2026-09-16 用户定稿：全主武打成，主炮直接 ×2）。
// 独立乘区：mainDpsAt 与 playerStats 两处同源同步（静态锚与运行时同一口径）。
// 副武器面板系数 WING_PANEL_K 同步 ×2（wingmen.ts），主副相对档位不变——
// 静态硬闸门全部是比值/恒等式（档锚、曲线形状、L1 面板），两路 ×2 对消零净变，
// 动态战斗里只有主炮真实伤害翻倍。
export const MAIN_DMG_MUL = 2

export function mainDpsAt(powerLv: number, rateLv: number): number {
  const p = Math.max(1, Math.min(UPGRADE_ROWS, Math.round(Number.isFinite(powerLv) ? powerLv : 1)))
  const r = Math.max(1, Math.min(RATE_FULL_LEVEL, Math.round(Number.isFinite(rateLv) ? rateLv : 1)))
  return MAIN_CURVE.damage[p - 1] * mainFireSaturation(MAIN_CURVE.bulletCount[r - 1]) * MAIN_DMG_MUL
}

// 发射形态照抄原版表：每次齐射 = ceil(每秒总弹量 / 每秒齐射次数)，节拍 = 1/齐射次数
export function releaseProfile(rateLv: number): { bullets: number; ratePerSec: number } {
  const row = apkMainRow(rateLv)
  const ratePerSec = Math.max(1, MAIN_CURVE.fireRateMax[row - 1])
  const totalPerSec = Math.max(1, MAIN_CURVE.bulletCount[row - 1])
  return { bullets: Math.max(1, Math.round(totalPerSec / ratePerSec)), ratePerSec }
}

// 钳制后的实际表行号：min(玩家等级, 已解锁最高关 + OVERDRIVE_ROWS)。
// hangar 不传时取 save.level；没有 level 的调用（纯计算/测试）视作无钳（Infinity）。
// 导出（2026-09-21）：wing 战斗侧曲线索引行 = battleRow(save.power, …) 同口径，
// 副武跟随主炮当前实际行（wingmen.resolveWingman curIndexLv）。
export function battleRow(lv: number, hangLevel?: number, saveLevel?: number): number {
  const anchor = hangLevel !== undefined && Number.isFinite(hangLevel)
    ? hangLevel
    : saveLevel !== undefined && Number.isFinite(saveLevel) ? saveLevel : Infinity
  return apkMainRow(Math.min(Number.isFinite(lv) ? lv : 1, anchor + OVERDRIVE_ROWS))
}

export function playerStats(save: SaveData, hangLevel?: number): { damage: number; interval: number; bullets: number; lives: number } {
  // 行号钳制：正常打本关（power≈level）无影响；超前行数从武器表行被拉回，
  // 防刷钱叠出来的指数伤害（OVERDRIVE_ROWS 见上）。
  const powRow = battleRow(save.power, hangLevel, save.level)
  // rate 轨按原版 lCountMax=360 封顶：360+ 表数据（弹道 378→500、射速 29→30）
  // 在原版是不可到达的等级区间，这里夹回 360 行使"满级冻结"（UI 已满级禁购）。
  const cappedRate = Number.isFinite(save.rate) ? Math.min(save.rate, RATE_FULL_LEVEL) : 1
  const rateRow = battleRow(cappedRate, hangLevel, save.level)
  // 原版输出恒等（事实源）：每秒输出 = 单颗面板伤害 × 饱和函数(每秒弹量)
  // 主炮 ×2（MAIN_DMG_MUL）：每秒输出恒等式整体乘入，单发伤害随反算自动翻倍
  const bDamage = MAIN_CURVE.damage[powRow - 1]
  const bCount = MAIN_CURVE.bulletCount[rateRow - 1]
  const apkDPS = bDamage * mainFireSaturation(bCount) * MAIN_DMG_MUL
  const { bullets, ratePerSec } = releaseProfile(rateRow)
  const interval = Math.max(MIN_FIRE_INTERVAL_MS, 1000 / ratePerSec)
  return {
    // 单发伤害由恒等式反算：引擎总 DPS == 原版每秒输出（任意等级 <1e-9 偏差）
    damage: Math.max(1, apkDPS / (bullets * ratePerSec)),
    interval,
    bullets,
    lives: Math.min(UPGRADE_MAX.life, Math.max(1, save.life)),
  }
}

export function legacyUpgradeCost(kind: 'power' | 'rate', lv: number): number {
  const base = kind === 'power' ? 50 : 60
  return Math.round(base * Math.pow(1.12, lv - 1))
}

// 升级成本（提交 B）：直接查 dbButtle 表——
// power → main_damage_cost 轨（r1=221 → r2700=7.65e7，早期陡增、约 400 级后近似线性），
// rate → bullet_count_cost 轨（r1=74 → 同阶）。
// 语义 =「当前 lv 升到 lv+1」的费用；2700 行后按末值续算（消费合法、数值封顶，
// 挂满后继续消费不再有收益——"满级后禁止消费"口径依旧作废）。
export function upgradeCost(kind: 'power' | 'rate', lv: number): number {
  const row = apkMainRow(lv)
  return kind === 'power' ? MAIN_CURVE.damageCost[row - 1] : MAIN_CURVE.bulletCost[row - 1]
}

export function lifeCost(currentLives: number): number {
  return currentLives === 1 ? 500 : 2000
}

// ---------- 副武器 ----------
// 定义见 wingmen.ts（18 种，数据驱动 + 多指标缩放）；
// 升级体系（v14+，落地 6）：**全库一条共享双线**——wingPower（伤害线）与
// wingRate（强度线/机制参数）对全部 18 把副武器统一生效，升 1 级 = 全库同时 +1。
// v12 的"每把独立双线"（wingTracks[id]）废除（2026-09-04 定稿：直接乘数量一起升）。
// 价格照搬原版：13 把映射武器的升级成本曲线完全相同（APK_WING_SAMPLES 各 fu 的
// cost 档 [46.4, 250.5, 3200, 255800] 与 numCost 档 [2500, 109400, 7800000] 逐档一致，
// 即原版"每把独立升"本就是同一条价目），因此"一条线全库一起升" = 原版单把曲线
// × WING_SHARE_COST_MUL（提交 B 起可配置；默认 17 = 全库把数，总价 = 原版 17 条
// 独立线之和，见 tools/wingShareCost.ts 三档对比）。
// Phase 7（V4FLASH）：上限 100 → 2700（与主武器同套软增长，见文件上方"属性"节）。
// 2026-09-04 用户定稿（强度线直接对齐原版）：副武器伤害线（wingPower）保持
// APK damage_cost 轨 2700 软增长；**强度线（wingRate）以原版 fu_num 数据最后一行为
// 满级 = 36**（dbButtle 各 fu*_num / fu*_num_cost 在 L37 起为 "-"，即原版强度参数
// 只到 L36，历史 Phase 7 给强度线的软段随之作废）。UI 显示「已满级」并禁止继续升级。
export const WING_TRACK_MAX = GROWTH_LEVEL_MAX
export const WING_RATE_FULL = 36

// 共享线定价系数（默认 = 全库把数 18：升级一次 = 全库 +1，价格 = 原版单把曲线 × 18
// = 原版 18 条独立线总价）。2026-09-24 曾短暂改为 6（编队席位口径）被用户否决：
// 编队 1~10 可变、绑 6 无依据，共享线升的是全库 18 把 → 基准 = 18。
export const WING_SHARE_COST_MUL = 18

// 双联增幅线灼烧分摊比例（2026-09-05 用户实测「灼烧伤害离谱」后收敛）：
// 线体每秒总火力预算 = lineDps × BOOSTLINE_BURN_SHARE，按同帧接触只数均摊；
// 旧实现每目标每秒吃全额 lineDps × 密度增益 × 类型倍率（healer/summoner/devourer
// ×2.5），多目标互不摊薄只滚雪球。0.25 使 L1 单线 ≈ 128k/s（L1 普通病毒 41 HP
// 仍是一击线），但总输出不再随接触数膨胀——群聚波由「整片蒸发」降为抑制性灼烧，
// 线与主武器子弹穿线增伤（强项）解耦，灼烧只作补刀；edps 预检同步同源（wingmen.ts）。
export const BOOSTLINE_BURN_SHARE = 0.25

// 读取副武器共享双线等级（v13：所有武器同等级；id 参数仅为兼容调用方保留）。
// 战斗/UI/工具统一经此入口，禁止直接读 save.wingPower/wingRate 裸值。
// 强度线按 WING_RATE_FULL（原版最后数据行）钳制：超限历史等级不退款（与主 rate
// 轨 RATE_FULL 同口径，2026-09-04 用户定稿"直接对齐"）。
export function wingTracksOf(save: SaveData, _id: string): { dmg: number; rate: number } {
  return {
    dmg: Math.max(1, Math.min(WING_TRACK_MAX, Math.round(Number.isFinite(save.wingPower) ? save.wingPower : 1))),
    rate: Math.max(1, Math.min(WING_RATE_FULL, Math.round(Number.isFinite(save.wingRate) ? save.wingRate : 1))),
  }
}

// 强度线成本常量：原版 num_cost 数据块只有 4 行可读（L37+ 为 "-"），
// 采样到 36 终止；L37+ 满级禁购，价格函数不存在也不会被消费。
const WING_STRENGTH_COST = [2500, 109400, 7.8e6, 11.2e6] as const
const WING_STRENGTH_COST_LVS = [1, 5, 25, 36] as const

// 通用对数插值：lvs/vals 同长升序；区间内 log 空间线性，超尾取端值（L1 clamp）。
// 全路径统一 round 成整数价：旧实现同样逐点 round，浮点尾差不得进入定价
// （%共享系数 整除性由整数保证，v14 定价测试锁定）。
export function wingCurveInterp(lvs: readonly number[], vals: readonly number[], lv: number): number {
  const L = Math.max(1, Math.round(lv))
  if (L <= lvs[0]) return Math.round(vals[0])
  const last = lvs.length - 1
  if (L >= lvs[last]) return Math.round(vals[last])
  for (let i = 1; i <= last; i++) {
    if (L <= lvs[i]) {
      const t = (L - lvs[i - 1]) / (lvs[i] - lvs[i - 1] || 1)
      const la = Math.log(vals[i - 1] || 1)
      return Math.round(Math.exp(la + (Math.log(vals[i] || 1) - la) * Math.max(0, Math.min(1, t))))
    }
  }
  return Math.round(vals[last])
}

// 单把伤害线/强度线升级价（不乘共享系数；迁移换算与 ARCHI_DATA 对照用）。
// 2026-09-11：伤害线改查 WING_COST_CURVE 全曲线（34 点对数插值；旧 4 档+
// 指数外推在 L100+ 失真数千倍——L261 外推 3.1e9 vs 原值 1.6M，副武被贵到
// 升不起，实测盘存 wingPower 停在 146——此修复后成本回落真实曲线的线性缓升）。
export function singleWingDmgCost(lv: number): number {
  return wingCurveInterp(WING_CURVE_LVS, WING_COST_CURVE.fu01, lv)
}
export function singleWingStrCost(lv: number): number {
  return wingCurveInterp(WING_STRENGTH_COST_LVS, WING_STRENGTH_COST, lv)
}

// 共享线伤害轨（wingPower）升级价 = 单把伤害成本 × 共享线定价系数
export function wingTrackCost(lv: number): number {
  return singleWingDmgCost(lv) * WING_SHARE_COST_MUL
}

// 共享线强度轨（wingRate）升级价 = 单把强度成本 × 共享线定价系数
export function wingRateTrackCost(lv: number): number {
  return singleWingStrCost(lv) * WING_SHARE_COST_MUL
}

export function legacyWingTrackCost(lv: number): number {
  return Math.round(120 * Math.pow(1.12, lv - 1))
}

// 爽玩钱包（测试用）：四条线买到各自轨道上限 + 生命的总成本 ×10
//（rate 轨 360 满级（原版 lCountMax）、wingPower 2700 软增长、wingRate 36 满级）
export function cheatWalletSize(): number {
  let total = lifeCost(1) + lifeCost(2)
  for (let lv = 1; lv < UPGRADE_MAX.power; lv++) {
    total += upgradeCost('power', lv)
  }
  for (let lv = 1; lv < UPGRADE_MAX.rate; lv++) {
    total += upgradeCost('rate', lv)
  }
  for (let lv = 1; lv < WING_TRACK_MAX; lv++) {
    total += wingTrackCost(lv)
  }
  for (let lv = 1; lv < WING_RATE_FULL; lv++) {
    total += wingRateTrackCost(lv)
  }
  return total * 10
}

// 火焰喷射器范围参数
export const FLAME_RANGE = 170
export const FLAME_WIDTH = 70
// 激光束半宽
export const LASER_HALF_WIDTH = 14

// ---------- 道具 ----------
export type ItemIcon = 'coin' | 'power' | 'rate' | 'bomb'
export const ITEM_DEFS: Record<ItemKind, { name: string; color: string; icon: ItemIcon; duration: number }> = {
  coin:  { name: '金币翻倍', color: '#ffd54a', icon: 'coin', duration: 10000 },
  power: { name: '火力翻倍', color: '#ff6b6b', icon: 'power', duration: 10000 },
  rate:  { name: '射速翻倍', color: '#4dd0e1', icon: 'rate', duration: 10000 },
  bomb:  { name: '清屏炸弹', color: '#eeeeee', icon: 'bomb', duration: 0 },
}

export const ITEM_DROP_RATE = 0.08
// 清屏炸弹：每局最多掉落一次，且只秒杀当前在场病毒（分裂子体不受影响）
export const BOMB_DROP_CHANCE = 0.2
export { VIRUS_ABILITY_PROFILES, abilityProfile, abilitySpeed, initialAbilityState } from './virusAbilities'
