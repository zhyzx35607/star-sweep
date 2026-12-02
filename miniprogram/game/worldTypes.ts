// 战斗世界共享类型与纯函数：实体接口、副武器运行时状态、回调与常量。
// 从 world.ts 拆出（纯结构重构，无行为变化）；本模块不依赖 world.ts，可被任何战斗模块安全引用。
import { EXPLODE_BOSS_ZONE_MAX_R, EXPLODE_BOSS_ZONE_R_MUL, EXPLODE_RANK_R_MUL, PLAYER_RADIUS, SPORE_CLOUD_R } from './config'
import { AutoPilotBrain } from './autopilot'
import { CombatMetrics, DamageSource } from './combat'
import { ItemKind, MotionPath, VirusRank, VirusType } from './types'
import { Params } from './wingmen'
import type { AIPersonality } from './aiPersonality'

export interface Bullet {
  x: number; y: number; vx: number; vy: number
  r: number; dmg: number; homing: boolean; aoe: number
  splashPct?: number
  bounce?: boolean       // 能量炮：触及屏幕边缘反弹（炮弹不再消失：场内留存，生命周期由发射端 maxAlive FIFO 接管）
  decay?: number         // 能量炮：每次触边反弹的单次伤害乘区（<1；与留存上限一起把增长驯服为饱和曲线）
  hitFloor?: number      // 能量炮：单次命中伤害地板（= 出膛伤害 × hitFloorPct），衰减不低于此值
  targetId?: number      // 追踪弹：锁定目标（丢失后按 lockMode 重选）
  turn?: number          // 追踪弹：转向速率 rad/s（惯性）
  lockMode?: 'nearest' | 'maxHp'
  swarm?: boolean        // 蜂群导弹：无目标时原地盘旋
  hitAt?: Record<number, number>  // 反弹弹：各目标上次命中时刻（防同帧连击）
  ownerShip?: number              // 能量炮：发射机 index——同屏 maxAlive 按机隔离，多机不共享上限
  color?: string
  pierce?: number          // 剩余穿透次数（>0 时命中不消失）
  hitIds?: number[]        // 穿透弹已命中的病毒，防止重复结算
  curve?: boolean          // 引力弹弓：弱追踪
  boomerang?: number       // 回旋镖：0 去程 1 回程
  age?: number             // 已飞行时间 s
  split?: boolean          // 分裂弹：到点一分为二
  slowPct?: number         // 命中减速
  slowTtl?: number
  dotDps?: number          // 命中中毒
  dotTtl?: number
  source: DamageSource
  boostDmg?: number
  boosted?: boolean
  boostColor?: string
  boostGlowUntil?: number
  baseDmg?: number
}

// Boss 弹幕反击弹
export interface EnemyOrb { x: number; y: number; vx: number; vy: number; r: number; reason: string }

// 部署物
// 黑洞区域：dir 决定绕行方向（顺/逆时针，成型时随机定一处）
export interface Hole { x: number; y: number; until: number; radius: number; pull: number; dps: number; source: DamageSource; dir: number }
// 黑洞发生器：弹射核心（两颗相遇湮灭成型）；age 用于武装延迟
export interface BlackholeCore { x: number; y: number; vx: number; vy: number; r: number; dmg: number; hitCd: number; source: DamageSource; age?: number }
// 连锁闪电：主目标身上的闪电球标记（死亡时引爆 + 持续灼烧主机）
// 2026-09-23 轮 9：新增 burn = 持续灼烧主机（最大体型目标）的每秒伤害率。
// 灼烧强度按「孤立度」缩放 burnScale = 1 - 已传导跳数/总跳数——Boss 无更小目标可传导
// （usedJumps=0 → burnScale=1，雷球全力灼烧主机）时拉满；群战链满（burnScale→0）时归零，
// 不干扰既有的「对群溢出」口径。弥补 w16「本质单体」的结构性弱点（见 reports）。
export interface ChainMark { until: number; dmg: number; radius: number; source: DamageSource; burn: number }
export interface SlowField { x: number; y: number; until: number; radius: number; slowPct: number; dps: number; source: DamageSource }
// 泡泡机：缓升泡泡，caught 记录被粘连病毒的 id
export interface Bubble { x: number; y: number; r: number; speed: number; caught: Array<{ id: number; at: number }>; dmg: number; aoe: number; maxCatch: number; source: DamageSource }
export interface BoostLine { y: number; x1: number; x2: number; until: number; boostPct: number; lineDps: number; source: DamageSource }
export interface Lightning { pts: number[]; ttl: number; color: string }
export interface Drone { x: number; y: number; state: 'hunt' | 'return'; energy: number; fireTimer: number; rechargeUntil: number; targetId: number }

export interface Virus {
  id: number
  type: VirusType
  rank: VirusRank
  sizeTier: number  // 体型层级 1~6（config.ts SIZE_TIER_SCALE）：生成期定半径的公开层级，与衔级正交
  x: number; y: number; vx: number; vy: number
  r: number; baseRadius: number; sizeScale: number; hp: number; maxHp: number
  splitLevel: number; splitCount: number; speed: number
  // 2026-09-26 脚本化相位图新增：
  /** 受击减伤系数（1 = 无减伤）。必须在限伤钳之前生效，否则被钳吃掉 */
  drMul: number
  /** 飞行路径（7 种，world.updateViruses 位移前求值） */
  path?: MotionPath
  /** 路径求值器的每实体状态（相位累加器 p / 已俯冲标记 dived / 悬停计时 hold…）。
   *  懒创建：只有非 straight 路径才分配，直落路径零开销。 */
  pathState?: Record<string, number>
  // 亡语感染（2026-09-24 三次定稿）：只影响被感染个体「这一代」的分裂**数量**，
  // 不改变分裂级数链（照旧逐代 −1）；份数 = 施放者衔级口径（normal 3/elite 4/
  // miniboss 5/boss 6，splitCountOf('split', rank)）、血池按 split 型 ×1.5 均分。
  // 唯一例外：完全不能分裂的个体（splitLevel 0）被强制赋予一次分裂，其子代若未被
  // 再次感染则彻底不能分裂。子代类型不变、不继承感染；低衔技能不替换高衔。
  deathSpell?: { count: number; rank: VirusRank }
  // 分裂代际：0 = 波次原生（含 Boss 本体），分裂子体逐代 +1（与 sizeTier 代际 -1 同源的
  // 显式代际状态）。横扫类机制按代际衰减（FAN_SWEEP_INHERIT_GEN，Phase 4）。
  generation: number
  lineageId: number; coinBudget: number
  bossSkillPending: boolean; bossWarningUntil: number; bossRecoverUntil: number
  bossSkillWaiting: boolean // 技能请求被世界级调度顺延中（保留不取消；错峰口径记账标记，Phase 5）
  bossPhaseTwo: boolean; bossChargeDamage: number
  dead: boolean       // 已结算死亡（killVirus 幂等守卫，尸体不再吃伤害/碰撞）
  shieldOn: boolean
  shieldUntil: number // 护盾 Boss：execute 后盾持续截止时刻（2026-09-04 盾窗口延长口径；0 = 无）
  enteringUntil: number // 场外入场的"无敌入场期"截止时间戳：此期间不碰撞、不被索敌（0 = 已入场）
  phaseTimer: number   // 护盾/风扇周期
  actionTimer: number  // 治疗/繁殖
  skillTimer: number   // 召唤
  auraTimer: number    // Boss 群体回血
  shotTimer: number    // Boss 弹幕反击
  alerted: boolean     // 追踪提示已触发
  priming: boolean     // 爆炸病毒：蓄力中（即将自爆）
  primeTimer: number
  dashUntil: number    // 冲锋病毒：冲锋状态截止时间
  sterile: boolean     // 召唤/繁殖产生的复制体，不再继续召唤
  summonerId: number | undefined  // 召唤它的召唤者病毒 id（2026-09-16：召唤者个体独立的同屏上限计数用）
  homing: boolean       // 蝌蚪繁殖子代专属：全屏智能追踪最近玩家（普通病毒速度，似跟踪导弹）
  summonerDepth: number // 召唤者自我复制链的代际深度（0=原生召唤者；>=MAX_SUMMON_CHAIN_DEPTH 转为 sterile 终止链）
  slowUntil: number    // 被减速（冰冻射线等）
  slowPct: number
  dotDps: number       // 中毒（酸液等）
  dotUntil: number
  dotSource: DamageSource
  shredPct: number     // 酸蚀减防：期间受到的所有来源伤害放大（非控制类，不走机制抗性）
  shredUntil: number
  orbCd: number        // 环绕体命中冷却
  rootedUntil: number  // 光束牢笼定身
  knockUntil: number   // 圣光庇护：弹飞状态截止（向上飞行，撞击传递）
  silenceUntil: number // 核弹发射器：沉默截止（期间不能释放技能）
  // 2026-09-10 用户定稿：撤销 noDeathSpell——核弹击杀不再抑制亡语（分裂/自爆/孢子云照常触发）
  continuousAccum: Map<DamageSource, number> | null  // 持续伤害 tick 缓冲（按来源）
  continuousTickAt: number  // 下一次持续伤害结算时刻 ms（0 = 未调度）
  capNoticeAt: number  // “限伤”飘字节流
  capWindowAt: number  // Boss 令牌桶：上次结算时刻 ms
  capWindowSum: number // Boss 令牌桶：当前桶内可承伤额度（<0 = 惰性满桶初始化）
  healWindowAt: number  // 治疗接收令牌桶：上次结算时刻 ms（Phase 4 同屏治疗总量闸）
  healWindowSum: number // 治疗接收令牌桶：当前桶内可接收治疗额度（<0 = 惰性满桶初始化）
  guardUntil: number   // 护盾光环减伤截止（附近护盾病毒 shieldOn 期间逐帧刷新，Phase 4）
  abilityTargetX: number
  abilityTargetY: number
  // 风扇弧线横扫：锁定角（面向玩家当前位置的方位角）、段切换时刻（ms）、段标记
  fanLockAngle: number
  fanSweepAt: number   // 0 = 未开始；>0 = 当前段开始时刻；-1 = 二段已结束
}

// 孢子云：吞噬穿过的玩家子弹
export interface Cloud { x: number; y: number; r: number; until: number }

// 爆炸冲击环等扩散圈特效
export interface Ring { x: number; y: number; r: number; maxR: number; ttl: number; maxTtl: number; color: string }

export interface CoinDrop { x: number; y: number; vy: number; value: number }
export interface ItemDrop { x: number; y: number; kind: ItemKind }
export interface FloatText { x: number; y: number; text: string; color: string; ttl: number }
export interface Particle { x: number; y: number; vx: number; vy: number; r: number; color: string; ttl: number }
export interface Star { x: number; y: number; s: number }
export interface Beam { x: number; ttl: number; w: number; color: string; y?: number }
export interface SpawnTask {
  type: VirusType; rank: VirusRank; at: number
  hp: number | undefined; split: number | undefined; size: number | undefined
  sizeTier: number | undefined; x: number | undefined; y: number | undefined
  flank?: 'left' | 'right'; unfoldMs?: number
  // 2026-09-26 脚本化相位图新增四维（与 SpawnEntry 同名同义）
  speedMul?: number
  drMul?: number
  splitCount?: number
  path?: MotionPath
}
export interface DeferredSpawn {
  type: VirusType
  rank: VirusRank
  opts: { x?: number; y?: number; hp?: number; r?: number; split?: number; sterile?: boolean; lineageId?: number; summonerId?: number; coinBudget?: number; sizeTier?: number; generation?: number; unfoldMs?: number; flank?: 'left' | 'right'; homing?: boolean; summonerDepth?: number; speedMul?: number; drMul?: number; splitCount?: number; path?: MotionPath }
}

// 副武器运行时状态：双人协作时每机一份（部署物、计时器、充能完全独立）
export interface WingState {
  timer: number
  alt: boolean
  orbitAngle: number
  drones: Drone[]
  saws: { until: number; radius: number; dps: number; count: number; source: DamageSource } | null
  holes: Hole[]
  bhCores: BlackholeCore[]
  sanctuaryReady: boolean
  sanctuaryRechargeAt: number
  sanctuaryP: Params | null
  sanctuarySource: DamageSource
  chainMarks: Map<number, ChainMark>
  bladeCharge: number
  bladeStillFor: number
  bladePrevX: number
  bladePrevY: number
  bladeActive: boolean
  bladeP: Params | null
  nukeWaves: Array<{ at: number; wavesLeft: number; dmg: number; source: DamageSource }>
  fieldsA: SlowField[]
  bubbles: Bubble[]
  boostLine: BoostLine | null
  // 地狱塔：粘性锁定目标 id（0=无）+ 目标连续灼烧秒数（换目标归 0 重蓄）
  towerTargetId: number
  towerSec: number
  beamCharges: Array<{
    x: number; fireAt: number; width: number; ticksLeft: number; tickDmg: number; color: string; source: DamageSource
  }>
  flameUntil: number
  flameLen: number
  flameHalfW: number
  flameColor: string
}

export function createWingState(): WingState {
  return {
    timer: 0,
    alt: false,
    orbitAngle: 0,
    drones: [],
    saws: null,
    holes: [],
    bhCores: [],
    sanctuaryReady: true,
    sanctuaryRechargeAt: 0,
    sanctuaryP: null,
    sanctuarySource: 'sanctuary',
    chainMarks: new Map<number, ChainMark>(),
    bladeCharge: 0,
    bladeStillFor: 0,
    bladePrevX: -1,
    bladePrevY: -1,
    bladeActive: false,
    bladeP: null,
    nukeWaves: [],
    fieldsA: [],
    bubbles: [],
    boostLine: null,
    towerTargetId: 0,
    towerSec: 0,
    beamCharges: [],
    flameUntil: 0,
    flameLen: 170,
    flameHalfW: 70,
    flameColor: '#ff9248',
  }
}

// 机体：0 号玩家机（触控/按存档 autopilot），1 号 AI 搭档机（永远 TAS 自动作战）。
// 两机共用同一套移动/碰撞/受伤/无敌规则；搭档只通过每帧目标坐标（tx/ty）行动。
export interface Ship {
  index: number
  x: number; y: number
  tx: number; ty: number       // 本帧目标坐标（触控或 AI 决策写入）
  lives: number
  maxLives: number
  invincibleUntil: number
  slowUntil: number
  slowPct: number          // 当前减速比例（1 = 全速；SLOW_FACTOR 等写入）
  frozenUntil: number      // 寒霜“冻住”：期间不能移动（不可闪避：frost 技能触发）
  slowAppliedAt?: number   // 最近一次减速施加时刻（HUD 负面条按「剩余/本次施加时长」算百分比）
  frozenAppliedAt?: number // 最近一次冻结施加时刻（同上）
  pulledUntil?: number     // 磁吸牵引接触标记（magnet 拽人期间刷新；HUD 显示吸附条，2026-09-24）
  fireTimer: number
  wingId: string               // 本机副武器（双人时必须不同）
  downed: boolean              // 待救援：倒地不动、不参与碰撞
  dead: boolean                // 待救超时后永久阵亡
  rescueUntil: number          // 待救截止时间 ms
  brain: AutoPilotBrain | null // AI 控制时每机独立实例
  persona: AIPersonality       // 2026-09-11 个体身份（makeShip 时由 personaFor 确定，纯函数）
  lastAiState: string | null
  wing: WingState
}

// 双人协作：救援半径与待救窗口
export const COOP_REVIVE_RANGE = 60
export const COOP_REVIVE_WINDOW = 5000

export interface BuffInfo {
  name: string
  color: string
  percent: number   // 剩余时间百分比 0-100
}

export interface EndResult {
  win: boolean
  coins: number   // 击杀获得
  bonus: number   // 通关奖励
  metrics: CombatMetrics
  seed: number
}

export interface WorldCallbacks {
  onEnd: (result: EndResult) => void
  onPauseRequest: () => void   // 用户点了画布上的暂停按钮
}

export const PLAYER_R = PLAYER_RADIUS
export const EXPLODE_PRIME = 0.8 // 爆炸蓄力时间 s（预警圈提示）
export const BLACKHOLE_CORE_SPEED = 300 // 黑洞核心飞行速度 px/s（轮 8：240→300，成型更快）
export const BLACKHOLE_CORE_ATTRACT = 1100 // 黑洞双核心互相引导加速度 px/s²（保证有限时间相遇成型）
export const BLACKHOLE_CORE_ARM = 0.6 // 黑洞核心武装延迟 s：起飞阶段不吸引/不相遇，避免刚离机就在玩家头顶成型（轮 8：0.9→0.6）
export const NUKE_SMALL_WAVE_CAP = 0.18 // 核弹固定段对普通/精英的 maxHp 截断比例（见 nukeFixedWave）
export const KNOCK_DURATION = 1.0      // 圣光庇护：弹飞状态持续时间 s
export const KNOCK_TRANSFER_MIN = 80   // 弹飞传递速度阈值 px/s（低于则停止传递）

// 爆炸半径（B 需求 2026-09-3x）：与孢子同属超大档，但爆炸明显更宽——本体半径 ×
// EXPLODE_RANK_R_MUL（普通 ×2.6 / 精英+ ×3.2~3.6），地板 SPORE_CLOUD_R 54px。
// 比孢子死亡云（×2.6 封顶）更大，与其他小档技能（≤240）拉开差距，伤害分担
// 交给限伤与秒级闸。
export function explodeRange(r: number, rank: VirusRank = 'normal'): number {
  return Math.max(SPORE_CLOUD_R, Math.round(r * EXPLODE_RANK_R_MUL[rank]))
}

// Phase 5 爆炸 Boss「殉爆领域」半径：与实际碰撞半径同步放大（巨体巨域），上限封顶
export function explodeBossZoneRadius(r: number): number {
  return Math.min(EXPLODE_BOSS_ZONE_MAX_R, Math.round(r * EXPLODE_BOSS_ZONE_R_MUL))
}

export function childRank(rank: VirusRank): VirusRank {
  if (rank === 'boss') return 'miniboss'
  if (rank === 'miniboss') return 'elite'
  return 'normal'
}
