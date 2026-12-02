export type DamageSource =
  | 'main'
  | 'energy'     // 能量炮
  | 'flame'      // 火焰喷射器
  | 'laser'      // 激光炮
  | 'missile'    // 跟踪导弹
  | 'floater'    // 浮游炮
  | 'seeker'     // 先锋僚机狙
  | 'boostline'  // 双联增幅线
  | 'saw'        // 电锯切割器
  | 'acid'       // 酸液喷射器
  | 'field'      // 时间缓滞场
  | 'bubble'     // 泡泡机
  | 'swarm'      // 蜂群导弹
  | 'blackhole'  // 黑洞发生器
  | 'sanctuary'  // 圣光庇护
  | 'chain'      // 连锁闪电
  | 'blade'      // 激光利刃
  | 'nuke'       // 核弹发射器
  | 'tower'      // 地狱塔（锁定单体灼烧，伤害随时间无上限叠加）
  | 'dot'
  | 'bomb'
  | 'enemyBlast' // 敌方爆炸伤害（Phase 5 爆炸 Boss 殉爆领域）：经 damageVirus 统一结算的病毒侧伤害

export interface SourceMetrics {
  attempts: number
  hits: number
  damage: number
  overkill: number
  kills: number
  blocked: number
  controlSeconds: number
}

export interface CombatMetrics {
  bySource: Partial<Record<DamageSource, SourceMetrics>>
  damageTaken: number
  shieldBlocks: number
  coinsEarned: number
  coinsAutoCollected: number
  deferredSpawns: number
  deathReason: string
  aiState: string
  aiTarget: number
  aiReason: string
  aiMinClearance: number
  aiDodges: number
  aiRescueFrames: number
  aiSpreadSum: number     // 2026-09-11 编队协同：累计占用目标去重数（除以 aiSpreadFrames = 平均分工度）
  aiSpreadFrames: number  // 编队协同生效的决策帧数（单人模式恒 0，sim 端据此跳过输出）
  boostlineTriggers: number
  boostedBullets: number
  boostlineExtraDamage: number
  boostlineCoverageSeconds: number
  boostlineTargetHits: number
  boostlineLinkValue: number
  overkillDamage: number
  controlSeconds: number
  peakAlive: number        // 同时在场病毒峰值（用于观测波次刷怪软上限）
  revives: number              // 双人协作：倒地机被搭档触碰复活次数（2026-09-10 救援第一优先级）
  deathsByReason: Record<string, number>
  abilityReleases: Record<string, number>
  abilityTelegraphs: Record<string, number>
  abilityActiveSeconds: Record<string, number>
  // Phase 5 Boss 战口径：衔级单次限伤截断次数（DAMAGE_CAP_RATIO）
  damageCapHits: number
  // Phase 5 Boss 战口径：Boss 秒级承伤闸（BOSS_DPS_CAP_RATIO 令牌桶）拦截/截断次数
  bossDpsCapHits: number
  // Phase 5 Boss 战口径：Boss 技能进入预警次数 / 因世界级调度（canStartBossSkill）顺延次数
  bossSkillStarts: number
  bossSkillDefers: number
}

export function createCombatMetrics(): CombatMetrics {
  return {
    bySource: {},
    damageTaken: 0,
    shieldBlocks: 0,
    coinsEarned: 0,
    coinsAutoCollected: 0,
    deferredSpawns: 0,
    deathReason: '',
    aiState: '',
    aiTarget: 0,
    aiReason: '',
    aiMinClearance: Infinity,
    aiDodges: 0,
    aiRescueFrames: 0,
    aiSpreadSum: 0,
    aiSpreadFrames: 0,
    boostlineTriggers: 0,
    boostedBullets: 0,
    boostlineExtraDamage: 0,
    boostlineCoverageSeconds: 0,
    boostlineTargetHits: 0,
    boostlineLinkValue: 0,
    overkillDamage: 0,
    controlSeconds: 0,
    peakAlive: 0,
    revives: 0,
    deathsByReason: {},
    abilityReleases: {},
    abilityTelegraphs: {},
    abilityActiveSeconds: {},
    damageCapHits: 0,
    bossDpsCapHits: 0,
    bossSkillStarts: 0,
    bossSkillDefers: 0,
  }
}

export function sourceMetrics(metrics: CombatMetrics, source: DamageSource): SourceMetrics {
  let value = metrics.bySource[source]
  if (!value) {
    value = { attempts: 0, hits: 0, damage: 0, overkill: 0, kills: 0, blocked: 0, controlSeconds: 0 }
    metrics.bySource[source] = value
  }
  return value
}
