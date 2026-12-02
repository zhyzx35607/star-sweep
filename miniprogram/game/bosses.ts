import { VirusType } from './types'

export interface BossEncounterProfile {
  core: string
  cooldown: number
  telegraph: number
  recovery: number
  duration: number
  outputWindow: number
  phaseThreshold: number
  phaseLabel: string
  threatCost: number
  activityTopRatio: number
  label: string
}

const profile = (label: string, cooldown = 4, telegraph = 0.8, recovery = 0.9, core = label): BossEncounterProfile => ({
  core, label, cooldown, telegraph, recovery, duration: 0.8, outputWindow: 1.1,
  phaseThreshold: 0.6, phaseLabel: `${label}-phase2`, threatCost: 2, activityTopRatio: 0.45,
})

// 2026-09-24 用户二次定稿：技能频率对齐「普通个体」**只作用于吸血病毒**——
// 吸血连线 4.2s → 0.5s（普通个体节拍口径；实际周期被 telegraph 0.9 + recovery 1
// 抬到 ~2.7s）。其余类型维持原冷却（对齐口径被用户否决，全部还原）。
// 同日配套：预警/收招减速已退役（bossBehavior），只保留提示。
export const BOSS_ENCOUNTERS: Record<VirusType, BossEncounterProfile> = {
  normal: profile('压迫波'),
  fast: profile('连续冲刺', 3.4, 0.75, 1),
  mid: profile('重压冲击', 4.2, 0.9, 1.2),
  split: profile('分裂震荡', 4.5, 0.8, 0.9),
  track: profile('预测锁定', 3.6, 0.8, 0.9),
  slow: profile('迟滞领域', 4.3, 0.9, 1),
  healer: profile('治疗引导', 4.6, 1, 1.2),
  explode: profile('殉爆领域', 4.2, 1, 1),
  shield: profile('护盾换相', 4.4, 0.8, 1.4),
  fan: profile('旋风突进', 3.2, 0.9, 1.1),
  tadpole: profile('繁殖潮', 4.5, 0.9, 1),
  magnet: profile('磁吸脉冲', 4, 0.8, 1),
  vampire: profile('吸血连线', 0.5, 0.9, 1),
  devourer: profile('吞噬膨胀', 4.6, 0.9, 1.2),
  summoner: profile('传送召唤', 4.5, 0.9, 1),
  ghost: profile('残影突袭', 3.8, 0.85, 1),
  frost: profile('寒霜扇区', 4.2, 0.9, 1),
  spore: profile('孢子通道', 4.4, 0.9, 1),
  charger: profile('折返冲锋', 8, 0.75, 1.1),
  reflector: profile('偏转扇区', 4.1, 0.8, 1),
  berserk: profile('狂暴轮转', 3.3, 0.7, 1.3),
}
