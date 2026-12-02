// 游戏实体与配置类型定义

export type VirusType =
  | 'normal'   // 普通病毒
  | 'mid'      // 中型病毒
  | 'fast'     // 快速病毒
  | 'split'    // 分裂病毒（死亡分裂为3个子体，其余病毒为2个）
  | 'track'    // 追踪病毒（靠近玩家时加速追击）
  | 'healer'   // 治疗病毒（周期性为周围病毒回血）
  | 'explode'  // 爆炸病毒（死亡时自爆，近身击杀危险）
  | 'shield'   // 护盾病毒（周期性无敌）
  | 'fan'      // 风扇病毒（周期性加速旋转突进）
  | 'tadpole'  // 蝌蚪病毒（周期性繁殖小病毒）
  | 'slow'     // 减速病毒（碰撞后令玩家移动迟缓）
  | 'magnet'   // 吸附病毒（持续拉扯玩家飞机）
  | 'vampire'  // 吸血病毒（撞击玩家时回复自身血量）
  | 'devourer' // 吞噬病毒（把附近比它小的病毒转化为同类：只换身份与体型，血量完全不变）
  | 'summoner' // 召唤病毒（周期性召唤同体型低血量复制体）
  | 'ghost'    // 幽灵病毒（周期性进入相位状态，免疫一切）
  | 'frost'    // 寒霜病毒（玩家靠近时释放寒霜新星，减速玩家）
  | 'spore'    // 孢子病毒（死亡留下孢子云，吞噬穿过的子弹）
  | 'charger'  // 冲锋病毒（预警后朝玩家高速冲锋）
  | 'reflector'// 偏转病毒（概率弹开子弹不受伤害）
  | 'berserk'  // 狂暴病毒（残血后提速狂暴）

// 病毒衔级：可附加在任何种类上，改变血量、分裂深度与遭遇强度。
export type VirusRank = 'normal' | 'elite' | 'miniboss' | 'boss'

export type ItemKind = 'coin' | 'power' | 'rate' | 'bomb'

export type WingmanId = string

export interface VirusDef {
  type: VirusType
  name: string
  color: string
  hpMul: number      // 相对关卡基础血量的倍率
  speed: number      // px/s
  splitCount: number // 每次分裂产生的子体数量
}

// 关卡节奏段：铺垫 → 加压 → 喘息 → 峰值
export type SpawnPhase = 'buildup' | 'press' | 'breather' | 'peak'

// 编队名：formations.ts FORMATION_MATRIX（30 基础形状 × 宽/层/朝向 → 300+ 命名矩阵）成员。
// 旧五名（line/vee/cross/ring/stream）仍是合法成员，其布点与 v2 逐位一致；放开为 string
// 使生成器可以取任意矩阵成员名。
export type FormationKind = string

// ---------- 飞行路径 / 入场方式（2026-09-26 脚本化相位图：从 spawnDirective 下沉） ----------
// 下沉原因：这两个类型要被 types.ts（SpawnEntry）、spawning.ts、worldTypes.ts（Virus）
// 共同引用；留在 spawnDirective 会形成 spawnDirective → types 的反向依赖环。
export type MotionPath =
  | { kind: 'straight' }
  /** 正弦横摆：amplitude px 横向振幅、periodMs 一个完整周期 */
  | { kind: 'drift'; amplitude: number; periodMs: number }
  /** 俯冲：下降到 triggerYRatio（0..1 屏高）后速度 ×mul 直冲 */
  | { kind: 'dive'; triggerYRatio: number; mul: number }
  /** 悬停：入场后到 holdYRatio 停住 holdMs 再继续下落 */
  | { kind: 'hover'; holdYRatio: number; holdMs: number }
  /** 回旋：下潜到 triggerYRatio 后转横向穿越 */
  | { kind: 'weave'; triggerYRatio: number; lateralSpeed: number }
  /** 渐加速：每秒速度 ×accelPerSec，上限 cap 倍 */
  | { kind: 'ramp'; accelPerSec: number; cap: number }
  /** 绕行：以给定半径做圆周运动，同时缓慢下沉避免原地打转 */
  | { kind: 'orbit'; radius: number; dir: 1 | -1 }

export type EntryMode =
  | 'top'       // 顶部直落（默认）
  | 'left'      // 左侧横穿
  | 'right'     // 右侧横穿
  | 'corner'    // 左上/右上顶角斜插
  | 'alternate' // 左右交替（按组内序号奇偶）
  | 'surround'  // 合围：顶部 + 双侧三分（绝不从下方/背后入场）

export interface SpawnEntry {
  type: VirusType
  count: number
  gap: number      // 同组内每只间隔 ms
  rank?: VirusRank // 缺省为普通
  hp?: number      // 覆盖单只出场血量（Boss 关按预算分配）
  size?: number    // 体型倍率（相对衔级基准半径，缺省 1）；加压/峰值重型病毒用
  sizeTier?: number // 体型层级 1~6（与衔级正交，config.ts SIZE_TIER_SCALE）；缺省按衔级下限/类型默认推导
  split?: number   // 固定流程可覆盖分裂深度；普通关卡留空使用衔级规则
  phase?: SpawnPhase     // 节奏段标注；四段（count>=2）均可编队（2026-09-15，旧「铺垫/喘息散点」撤销）
  formation?: FormationKind // 编队矩阵名；除 stream 族外成员同帧入场
  /** 侧翼入场（2026-09-21 出怪复杂化）：从屏幕左/右侧场外横穿进场，初速度横向（spawnVirus
   *  按此定 vx 方向）。仅散点布局用（与 formation 互斥，生成器不组合，startWave 兜底忽略）；
   *  入场期与顶部入口一致（unfoldMs 0.6~1.0s），只是方向不同。 */
  flank?: 'left' | 'right'
  /** 连续时间线入场延迟（2026-09-23 漏怪重构）：本 entry 相对上一条 entry 起始的延迟 ms。
   *  覆盖 startWave 旧固定 380ms 等距节奏；缺省走旧节奏（战中增援 c1&gap>=2000 沿用 gap，
   *  其余 380ms）。连续漏怪 = 不规则 lead（短稳漏 / 偶发 burst / 偶发 void）。 */
  lead?: number
  /** 额外上半屏入场方向（2026-09-23）：'corner' = 左上/右上顶角斜插入场（仅上半屏，
   *  绝不从背后或下方——用户定稿「从背后纯扯淡」）。与 flank（左/右侧翼）互斥使用；
   *  默认（无 flank 无 corner）= 顶部直落。
   *  2026-09-26 扩为 EntryMode：新增 'surround'（顶/左/右三分合围，仍绝不从下方入场）；
   *  'corner' 仍是合法字面量，向后兼容。 */
  entry?: EntryMode
  // ---------- 2026-09-26 脚本化相位图新增四维 ----------
  // 这四个维度在 spawnDirective.compilePlan 里原本被丢弃（SpawnEntry 无对应字段），
  // 现补上承载位，消费点见 spawning.spawnVirus / world.damageVirus / world.updateViruses。
  /** 移速乘区（真实属性，不入血量预算） */
  speedMul?: number
  /** 受击减伤系数：0.2 = 受伤 ×0.8。必须在限伤钳之前生效才有效 */
  drMul?: number
  /** 分裂子体数量覆盖（缺省走 splitCountOf(type, rank)） */
  splitCount?: number
  /** 威胁权重乘区（仅参与威胁预算校验，不入实体） */
  threatMul?: number
  /** 飞行路径（7 种，由 world.updateViruses 在位移前求值） */
  path?: MotionPath
  /** 整百终局 Boss 角色（dps/control/heal/tank）：仅作编排元数据，驱动入场错峰，
   *  不进入血量预算；world/spawning 当前不消费此字段（保持难度不变）。 */
  role?: BossRole
}

/** 整百终局 Boss 角色分类（2026-09-26 出怪复杂化 P7）：把 20 种 Boss 按战斗定位归为四类，
 *  用于骨架保持式错峰——tank 先入场承伤、dps 紧随倾泻、control 干扰、heal 最后进场续航。 */
export type BossRole = 'dps' | 'control' | 'heal' | 'tank'

export interface LevelBudgetProfile {
  hpBudget: number
  threatBudget: number
  categoryBudget: number
  spawnInterval: number
  concurrency: number
  entityPeak: number
}

export interface ActiveVirusPool {
  debutOrder: VirusType[]
  fifo: VirusType[]
  capacity: number
  active: VirusType[]
}

export interface WaveConfig {
  spawns: SpawnEntry[]
}

// ---------- 脚本化相位图（2026-09-26 出怪重构） ----------
// 类型放这里、逻辑放 spawnScript.ts，避免 types ↔ spawnScript 循环依赖
// （spawnScript 需要 import 本文件的 VirusType/SpawnEntry/LevelConfig）。

/** 相位激活条件。触发只「门控时间」，永不「门控预算」——见 TriggerSet.deadlineMs。 */
export type ScriptTrigger =
  /** 脚本逻辑时钟到达 atMs */
  | { kind: 'onTimer'; atMs: number }
  /** 前驱相位已全部入场，且残余存活数 ≤ residualMax */
  | { kind: 'onPrevComplete'; residualMax?: number }
  /** 场上非 Boss 存活数 ≤ n */
  | { kind: 'onAliveBelow'; n: number }
  /** 场上 Boss 存活数 ≤ n（平衡同屏 Boss 数，300+ 关键） */
  | { kind: 'onBossAliveBelow'; n: number }
  /** Boss 血量比例 ≤ ratio（any = 任一 / all = 全部） */
  | { kind: 'onBossHpBelow'; ratio: number; mode: 'any' | 'all' }
  /** 本相位激活后已过 ms（相位内错峰） */
  | { kind: 'onPhaseElapsed'; ms: number }

export interface ScriptTriggerSet {
  /** 任一满足即激活 */
  any: readonly ScriptTrigger[]
  /**
   * 兜底死线 ms：任何含非 onTimer 触发的相位**必须**携带。
   * 实际触发 = any 任一满足 OR (clock ≥ entryAt + deadlineMs)。
   * 这保证相位一定会跑 → 关卡总预算 100% 落地 → 守恒由构造保证而非事后修正。
   */
  deadlineMs: number
}

/** 出怪组：真正产出 SpawnEntry 的叶子节点 */
export interface ScriptGroup {
  id: string
  /** 组内相对相位起点的起始延迟 ms */
  leadMs: number
  /** 组内逐只间隔 ms */
  gapMs: number
  /** 逐只额外错峰：第 k 只 +k*staggerMs（Boss 错峰登场用） */
  staggerMs?: number
  /** 组内预算权重（不是 HP，HP 由 assignBudget 从池子推导） */
  share: number
  count: number
  type: VirusType
  rank?: VirusRank
  sizeTier?: number
  split?: number
  formation?: FormationKind
  /** 侧翼入场（与 formation 互斥；2026-09-26 脚本侧补上，否则相位图路径无侧翼） */
  flank?: 'left' | 'right'
  entry?: EntryMode
  path?: MotionPath
  speedMul?: number
  drMul?: number
  splitCount?: number
  threatMul?: number
  affixes?: readonly string[]
  /** 兼容标签：1-99 打 buildup/press/breather/peak，让四段份额测试继续成立 */
  legacyPhase?: SpawnPhase
}

/** 分支：相位内并行的一路 */
export interface ScriptBranch {
  id: string
  /** 分支预算权重（分支间归一化后才是真实份额） */
  share: number
  groups: readonly ScriptGroup[]
  /** 分支自身延迟激活 ms（并行分支错峰） */
  delayMs?: number
}

/** 相位：图中的一个节点 */
export interface ScriptPhase {
  id: string
  /** 相位占关卡总预算的权重（脚本内归一化） */
  share: number
  /** 前驱相位 id；空 = 根相位 */
  after: readonly string[]
  trigger: ScriptTriggerSet
  branches: readonly ScriptBranch[]
  /** 有限重复：times 必须在生成期定死，禁止 Infinity */
  repeat?: { times: number; gapMs: number }
  /** 同屏压力护栏：超了暂不激活，等 deadline 兜底 */
  maxAlive?: number
  invariants?: { bossLast?: boolean; bossOnly?: boolean; noFlank?: boolean }
}

export interface SpawnScript {
  level: number
  seed: number
  /** 与 levelBudget(L).hpBudget 同源（含 squadHpMul） */
  hpBudget: number
  phases: readonly ScriptPhase[]
  /** 生成期预算分配结果（整数）；key = `${phaseId}/${branchId}/${groupId}` */
  budgetTable: Readonly<Record<string, number>>
  /** 命中「花样词条」的组数（2026-09-26：入场/路径/移速/威胁四维，不进血量预算） */
  flavorCount?: number
  /** 承载不规则漏怪 lead 的组数（2026-09-23 漏怪重构的脚本侧落地） */
  leadCount?: number
  invariants: {
    /** 普通 Boss 关：含 Boss 的相位在拓扑序上不早于任何含非 Boss 的相位 */
    bossLast: boolean
    /** 该关卡起全 Boss（250+ / 整百） */
    bossOnlyFrom?: number
    maxPhases: number
  }
}

export interface LevelConfig {
  level: number
  waves: WaveConfig[]
  /**
   * 脚本化相位图（2026-09-26 起）。waves 是它的「静态投影」：
   * 仍保留以保证既有测试与执行层（spawnQueue 绝对时间戳）不变；
   * 当 script 存在时由 SpawnDirector 在运行时按触发条件驱动出怪。
   */
  script?: SpawnScript
}

export interface SaveData {
  saveVersion: number
  coins: number
  cheatCoins: number
  level: number    // 当前可挑战关卡（1 起）
  power: number    // 主武器火力等级
  rate: number     // 主武器射速等级
  life: number     // 生命条数 1-3
  cheat: boolean   // 爽玩模式（使用独立爽玩钱包）
  autopilot: boolean // 自动作战（测试用：自动瞄准/拾取/闪避）
  autoNext: boolean // 自动下一关（通关后无需确认直接连打）
  autoRestart?: boolean // 自动重开（战败后无需确认直接重打本关）
  wingPower: number // v14：副武器共享双线（全库 18 把同一等级）——伤害线
  wingRate: number  // v14：副武器共享双线（全库 18 把同一等级）——强度线
  wingUnlocked: Record<string, boolean>
  wingSelected: string  // 出战副武器（一局只带一个）
  muted: boolean     // 静音开关（音效总开关）
  coop: boolean      // 多人协作：玩家机 + N-1 台 TAS AI 搭档机并肩出战
  wingPartner: string // 首选搭档机副武器（v10 遗留字段，v11 起由 squadRoster[1] 主导）
  squadSize?: number  // v10：编队规模 2~10（coop=true 时生效，缺省 2）
  squadRoster?: string[] // v11：编队全员副武器配置（0 号=玩家机，允许重复；长度 = squadSize）
  squadPersonas?: Record<number, string> // v15：编队席位性格覆盖（机位 → 原型名或 'random'；缺省走固定身份）
  rampBonusPaid?: boolean // v16：经济乘区补偿已发放标记（101+ 段差额补发，幂等）
}
