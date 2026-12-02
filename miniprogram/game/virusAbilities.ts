import { FIRST_ACTIVE_RELEASE_CD, MAGNET_RANGE_BY_RANK, SLOW_CD_BY_RANK, SLOW_RANGE_BY_RANK } from './config'
import { VirusType, VirusRank } from './types'

export type AbilityTrigger = 'passive' | 'conditional' | 'periodic' | 'threshold' | 'onDeath'
export type AbilityPhase = 'ready' | 'telegraph' | 'active' | 'recovery'

export interface VirusAbilityProfile {
  trigger: AbilityTrigger
  baseSpeed: number
  skillSpeed: number
  telegraph: number
  duration: number
  cooldown: number
  recovery: number
  range: number
  threatCost: number
  warningRadius: number
}

export interface VirusAbilityState {
  phase: AbilityPhase
  targetId: number
  startedAt: number
  endsAt: number
  releases: number
}

const p = (trigger: AbilityTrigger, baseSpeed: number, skillSpeed: number, telegraph: number, duration: number, cooldown: number, range: number, threatCost: number, recovery = 0.35): VirusAbilityProfile => ({
  trigger, baseSpeed, skillSpeed, telegraph, duration, cooldown, recovery, range, threatCost, warningRadius: range,
})

// 2026-09-04 用户重规整：技能冷却/射程按衔级分化（普通档即 profile 自身值，
// 此处只覆盖高衔档或整体改值，mechanicBalanceSpec 同步测试仍以普通档锚定）。
type RankCds = Record<VirusRank, number>
export const RANK_CD_BY_RANK: Partial<Record<VirusType, RankCds>> = {
  // mid：普通 3s（原 4.5），精英+ 2s；射程 210→240（“考虑增加射程”落地）
  mid: { normal: 3, elite: 2, miniboss: 2, boss: 2 },
  // slow：脉冲冷却按衔级（normal 3 / elite 2.5 / miniboss 2 / boss 2，与 SLOW_CD_BY_RANK 同源）
  slow: SLOW_CD_BY_RANK,
  // shield：普通 6.5 保持；elite 6 / miniboss 5.5 / boss 5（高衔盾更频繁）
  shield: { normal: 6.5, elite: 6, miniboss: 5.5, boss: 5 },
  // tadpole：普通 2s 一窝 1 只；精英 7s / 小Boss 8s / Boss 9s（2026-09-16 用户定稿：
  // 精英+2 / 小Boss+3 / Boss+4 秒）
  tadpole: { normal: 2, elite: 7, miniboss: 8, boss: 9 },
  // charger：普通/精英 5s；小Boss/Boss 8s（2026-09-07 用户定稿；冲刺 3s/5s 见 profile/CHARGER_BOSS_DASH_MS）
  charger: { normal: 5, elite: 5, miniboss: 8, boss: 8 },
  // vampire：吸血节拍 0.5s（2026-09-15 批 C：profile 全周期 = telegraph 0.1 + duration 0.1
  // + recovery 0.05 + cd 0.25 = 0.5s，这正是「每 0.5s 一个节拍」的完整周期）
  vampire: { normal: 0.25, elite: 0.25, miniboss: 0.25, boss: 0.25 },
  // ghost：cd 7→5
  ghost: { normal: 5, elite: 5, miniboss: 5, boss: 5 },
  // frost：FROST_CD=3 全衔级
  frost: { normal: 3, elite: 3, miniboss: 3, boss: 3 },
  // berserk 主动爆发（跌破 50% 后周期性发动）：cd 4 / duration 1.5（speed 走 BERSERK_ACTIVE_SPEED）
  berserk: { normal: 4, elite: 4, miniboss: 4, boss: 4 },
  // spore 主动释放（2026-09-16 重定稿：由「死亡孢云」升级为主动技能——普通 8s / 精英 7s
  // / 小Boss 6s / Boss 5s 一次；死亡云保留在 killVirus 路径，二者并存）
  spore: { normal: 8, elite: 7, miniboss: 6, boss: 5 },
  // split 亡语感染（2026-09-24）：全衔级统一 6s（全个体都有技能，含普通档）
  split: { normal: 6, elite: 6, miniboss: 6, boss: 6 },
}

export const RANK_RANGE_BY_RANK: Partial<Record<VirusType, RankCds>> = {
  // mid：210→240（2026-09-04 用户：考虑增加射程）
  mid: { normal: 240, elite: 240, miniboss: 240, boss: 240 },
  // slow：范围按衔级（normal 210 / elite 240 / miniboss 280 / boss 340，2026-09-16 提升）
  slow: SLOW_RANGE_BY_RANK,
  // magnet：范围按衔级 250/280/330/390（2026-09-16 全面强化，与 config 单源）
  magnet: MAGNET_RANGE_BY_RANK,
  // frost：保持 175（行为层另加 aura 范围 FROST_AURA_RANGE）
  frost: { normal: 175, elite: 175, miniboss: 175, boss: 175 },
}

export const VIRUS_ABILITY_PROFILES: Record<VirusType, VirusAbilityProfile> = {
  normal: p('passive', 1, 1, 0, 0, 0, 0, 0),
  fast: p('passive', 1.55, 1.55, 0, 0, 0, 0, 0),
  // 2026-09-04 用户重规整：cd 4.5→3（普通；精英+ 2 见 RANK_CD_BY_RANK）、射程 210→240
  mid: p('periodic', 0.85, 1.0, 0.5, 0.35, 3.0, 240, 1.2),
  // split 亡语感染（2026-09-24 用户定稿）：**全衔级**拥有主动技能（含普通个体）——
  // 释放后永久改变范围（自身体型半径 ×1.5）内其他类型病毒的本代分裂份数与血池口径
  //（deathSpell，见 world.killVirus；数量非级数，splitLevel 0 强制赋予一次分裂）。
  // Boss/小Boss 走 BOSS_ENCOUNTERS 遭遇战路径（executeBossSkill split 分支附加同款
  // 感染），普通/精英走本常规路径。
  split: p('periodic', 0.82, 0.82, 0.5, 0.1, 6.0, 0, 2.2),
  track: p('passive', 0.92, 1.0, 0, 0, 0, 160, 1.0),
  // 2026-09-04 用户定稿：贴身光环移除（防“无预警减速尿液”），脉冲 cd 3（普通）、
  // 命中减速 2s ×0.4；范围/冷却按衔级分化（SLOW_RANGE_BY_RANK/SLOW_CD_BY_RANK）
  slow: p('periodic', 0.78, 0.78, 0.6, 0.3, 3.0, 170, 0.8),
  // A 需求：主动治疗技能 → 常驻被动光环（trigger='passive'，不进状态机）；
  // 每秒回血 HEAL_AURA_RANK_PCT[自身衔级]、范围随体型（AURA_SMALL_RANGE_BY_RANK），
  // 单只回血上限比限伤低 2%（HEAL_AURA_CAP_PCT），行为层常驻循环。
  healer: p('passive', 0.72, 0.72, 0, 0, 0, 180, 2.0),
  explode: p('onDeath', 0.82, 0.82, 0.8, 0.8, 0, 110, 2.0),
  // 2026-09-04 用户定稿（护盾太弱）：duration 统一 2.5s（免疫占比显著提升），光环移除
  // （SHIELD 0AURA 作废），cooldown 按衔级 RANK_CD（elite 6 / miniboss 5.5 / boss 5）
  shield: p('periodic', 0.76, 0.76, 0.65, 2.5, 6.5, 0, 2.5),
  // 2026-09-04：fan 横扫代际限制移除（config FAN_SWEEP_INHERIT_GEN=∞），分裂体全员可扫
  fan: p('periodic', 0.95, 2.1, 0.9, 1.0, 4.2, 260, 1.7),
  // 普通 2s 一窝吐 1 只（子体 hp 20%），精英+ 5s 一窝出 3/4/5 只（TADPOLE_RANK_CHILDREN）
  tadpole: p('periodic', 0.65, 0.65, 0.55, 0.3, 2.0, 140, 1.4),
  // 被动牵引（MAGNET_PULL_BY_RANK）+ 主动脉冲（cd 5s 预警 0.5 强拉 100px）
  magnet: p('periodic', 0.6, 0.6, 0.5, 0.3, 5.0, 220, 1.6),
  // 吸血节拍 0.5s/5% 自身 maxHp（DRAIN_PCT），供体 1 血下限；Boss 连线仍 12%。
  // 2026-09-15 批 C：实测节拍 1.15s（telegraph 0.15 + duration 0.15 + recovery 0.35
  // 默认 + cd 0.5）→ 重排为 0.1 + 0.1 + 0.05 + 0.25 = **0.5s 整**，对齐「每 0.5s
  // 一个节拍」规格（RANK_CD_BY_RANK.vampire 同步 0.25）。
  vampire: p('periodic', 0.86, 0.86, 0.1, 0.1, 0.25, 170, 1.8, 0.05),
  // 喂食不吃体积（只吃体型/分裂深度 ≤ 自己者）；主动（精英+）每 2s 体型 ×1.05，
  // 达阈值进化衔级；Boss 只扩张到 1.75 上限
  // 2026-09-06 用户定稿（恢复转化语义）：主动每 2s 尝试转化自身半径+100px 内目标；
  // 转化不设预警（telegraph 0，释放瞬间生效）；周期 = duration 0.25 + recovery 0.35 +
  // cd 1.4 = 2s。精英+ 生长/进化同节拍由行为层执行（virusBehavior devourer 分支）
  devourer: p('conditional', 0.55, 0.55, 0, 0.25, 1.4, 130, 3.2),
  // 召唤随机新代复制体（同 body/rank/splitLevel），子代 50% 血量；节奏 = 首召 2s
  // （SUMMONER_FIRST_CD，releases===0 特判，见 shouldReleaseAbility）+ 之后固定 profile
  // cd 10s（2026-09-16 重定稿：个体同屏上限 SUMMONER_ALIVE_CAP_BY_RANK 管制，无生命周期次数限制）
  summoner: p('periodic', 0.5, 0.5, 0.5, 0.4, 10.0, 180, 2.6),
  ghost: p('periodic', 0.72, 0.72, 0.7, 1.1, 5.0, 180, 2.4),
  // 冻住（root）2.2s；aura 霜冻领域（精英+）防走位
  frost: p('conditional', 0.6, 0.6, 0.75, 0.45, 3.0, 175, 1.8),
  // 孢子（2026-09-16 重定稿：由死亡触发升级为主动技能）：telegraph 0.6s 预警圈 →
  // 主动放出一朵与本体同半径的孢子云（r = v.r，位置 = 本体中心，见病毒行为层）；
  // 死亡孢云（本体 ×2/×2.6 范围）保留在 killVirus 结算，主动云与死亡云并存。
  // range 0 = 云以自身为中心、无射程概念。
  spore: p('periodic', 0.62, 0.62, 0.6, 0.8, 8.0, 0, 1.3),
  // 无瞄准：冲锋方向完全随机（2026-09-04 用户：不可能被预判）。2026-09-07 用户定稿：
  // 普通档 CD 5s 冲 3s（duration 1.0→3.0）；冲刺速度不走 skillSpeed（行为层绝对速度
  // CHARGER_DASH_SPEED = 同衔级狂暴×0.8），此处 2.05 仅供展示/未消费字段
  charger: p('conditional', 0.78, 2.05, 0.6, 3.0, 5.0, 320, 2.0),
  reflector: p('passive', 0.56, 0.56, 0, 0, 0, 0, 1.4),
  // 狂怒：跌破 50% 常驻固定 160px/s；精英+ 另有主动爆发（BERSERK_ACTIVE_SPEED）
  berserk: p('threshold', 0.7, 1.95, 0.35, 1.5, 0, 0, 2.0),
}

export function abilityProfile(type: VirusType, rank: VirusRank = 'normal'): VirusAbilityProfile {
  const base = VIRUS_ABILITY_PROFILES[type]
  // 2026-09-04 用户定稿（精英及以上特殊技能整体偏弱，应加强）：衔级技能倍率
  // elite 1.03→1.10 / miniboss 1.06→1.18 / boss 1.12→1.30——技能速度与能力
  // 威胁成本随衔级显著放大（精英不是"大号普通怪"，Boss 技能最强档）。
  const boss = rank === 'boss' ? 1.3 : rank === 'miniboss' ? 1.18 : rank === 'elite' ? 1.1 : 1
  const cd = RANK_CD_BY_RANK[type]?.[rank] ?? base.cooldown
  const range = RANK_RANGE_BY_RANK[type]?.[rank] ?? base.range
  return { ...base, skillSpeed: base.skillSpeed * boss, threatCost: base.threatCost * boss, cooldown: cd, range }
}

export function initialAbilityState(_type: VirusType, seed = 0, now = 0): VirusAbilityState {
  // 2026-09-17 用户定稿（首放统一）：任意主动技能病毒的首次释放间隔统一 2s
  // （FIRST_ACTIVE_RELEASE_CD）——抖动上限随统一首周期缩放（2s × 0.18 = 0.36s），
  // 种子区分度保持（同型病毒不同帧提前/延后终结，消除同帧齐放），旧「随各型
  // profile cd 缩放」的差异化口径退役（召唤师首召 2s 即统一规则的母版）。
  const jitter = FIRST_ACTIVE_RELEASE_CD > 0 ? ((seed % 997) / 997) * Math.min(0.8, FIRST_ACTIVE_RELEASE_CD * 0.18) : 0
  // 2026-09-16 修复：endsAt 必须落在 world 的绝对时间轴上（now + jitter）。旧实现
  // 写相对 jitter（0~0.36s），shouldReleaseAbility 用绝对 now 比较 → 只要病毒出生时
  // 世界时间 > ~2.4s（游戏中几乎恒成立）首周期 cd 即刻过期，召唤师/蝌蚪/鬼等
  // 「首召 2s / 首窝 2s / 首传 5s」全部变成「进场即放」。默认 now=0 保留旧相对
  // 语义（tests 直接调用的旧签名行为不变）。
  return { phase: 'ready', targetId: 0, startedAt: 0, endsAt: now + jitter, releases: 0 }
}

export function abilitySpeed(type: VirusType, rank: VirusRank, active = false): number {
  const profile = abilityProfile(type, rank)
  return active ? profile.skillSpeed : profile.baseSpeed
}

export function shouldReleaseAbility(type: VirusType, rank: VirusRank, state: VirusAbilityState, now: number, hasTarget = true, healthRatio = 1): boolean {
  const profile = VIRUS_ABILITY_PROFILES[type]
  if (profile.trigger === 'passive' || profile.trigger === 'onDeath') return false
  if (profile.trigger === 'threshold' && healthRatio > 0.5) return false
  if (profile.trigger === 'conditional' && !hasTarget) return false
  if (state.phase !== 'ready') return false
  // 技能批 A（2026-09-15）：冷却改读按衔级档——修复 2026-09-04「cd 按衔级分化」
  // 的死通道：此前恒读基准谱，召唤「首召 2s 快召」实际 12s+、蝌蚪精英+「5s 一窝」
  // 实际 3s 一窝。普通档档值与基准谱同值，行为不变；问题只在高衔档显形。
  // 首次释放统一（2026-09-17 用户定稿）：除 cd 以外的释放条件（conditional 目标 /
  // threshold 血量）均满足时，任意主动技能病毒的首次释放间隔统一 =
  // FIRST_ACTIVE_RELEASE_CD 2s——「登场后可以快速用出一次技能」；releases ≥ 1 后
  // 恢复按衔级 cd 正常计算。召唤师原 SUMMONER_FIRST_CD 特判（首召 2s）即本规则的
  // 母版，语义不变（RANK_CD.summoner 通道与自我沉默哨仍保持删除）。
  const cd = state.releases === 0 ? FIRST_ACTIVE_RELEASE_CD : abilityProfile(type, rank).cooldown
  return now >= state.endsAt + cd
}

export function beginAbility(state: VirusAbilityState, profile: VirusAbilityProfile, now: number, targetId = 0): VirusAbilityState {
  return {
    ...state,
    phase: profile.telegraph > 0 ? 'telegraph' : 'active',
    targetId,
    startedAt: now,
    endsAt: now + profile.telegraph + profile.duration,
    releases: state.releases + 1,
  }
}

export function advanceAbility(state: VirusAbilityState, profile: VirusAbilityProfile, now: number): VirusAbilityState {
  if (state.phase === 'telegraph' && now >= state.startedAt + profile.telegraph) return { ...state, phase: 'active' }
  if (state.phase === 'active' && now >= state.endsAt) return { ...state, phase: profile.recovery > 0 ? 'recovery' : 'ready', endsAt: now + profile.recovery }
  if (state.phase === 'recovery' && now >= state.endsAt) return { ...state, phase: 'ready' }
  return state
}