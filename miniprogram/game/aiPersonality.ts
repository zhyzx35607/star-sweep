// AI 个体身份模型（2026-09-11）
//
// 目标：多人编队里每台 AI 机有自己的「想法」——六种战术原型 × 每机确定性微扰，
// 配合 aiCoordination.ts 的目标占位 / 站位分带，10 台同副武器机也不叠点、不抢
// 同一个目标。玩家可在主页编队界面为每个席位选性格（存档 squadPersonas 覆盖）；
// 未配置时按机位确定性轮转分配（1..6 槽六原型齐出、同一种子可复现）。
//
// 公平性约束：persona 只影响「AI 每帧输出到 tx/ty 的目标坐标怎么选」——
// 不瞬移、不加免疫、不取消伤害、不花钱、不换武器，与玩家触控同规则。
// 单人模式（无编队）与 0 号玩家机默认 NEUTRAL——所有轴 = 1，行为与现网完全一致。

import { SaveData, VirusType } from './types'

// 六种战术原型（存档里可写的名字）
export type AIPersona = 'vanguard' | 'gunship' | 'sniper' | 'flanker' | 'guardian' | 'tactician'

// 存档里可出现的"自动分配"标签（不是原型，见 personaFor）
export const RANDOM_PERSONA_TAG = 'random'

// 纵向/横向站位偏好：yZone -1=贴住一下（更靠近病毒流）、0=标准位、+1=殿后拉距；
// xZone -1=偏左轨 +1=偏右轨（决定「目标预测线」的横向偏移量）。
export interface AILane {
  xZone: -1 | 0 | 1
  yZone: -1 | 0 | 1
}

export const NEUTRAL_LANE: AILane = { xZone: 0, yZone: 0 }

// 单机/玩家机身份的默认值：全部 = 1（乘法中性）或空表 —— 与历史行为逐字节等价
export interface AIPersonality {
  name: string            // 原型 id（'neutral' = 中性；无实际语义仅作标记）
  displayName: string     // 中文名（主页编队面板展示）
  motto: string           // 一句「想法」（战前/报告展示）
  aggression: number      // 输出贴脸度：放大/缩小 desiredY 前压量与低危判定
  riskAware: number       // 风险敏感度：紧急判定阈值与低危净距要求乘数（>1 更保守）
  packInstinct: number    // 集群感：编队让位半径/权重乘数（>1 爱聚堆让位）＝
  rescueDevotion: number  // 救援热忱（1 = 基线）：直扑阈值乘数 + 分工 tie-break
  response: number        // 反应速度：决策节流间隔乘数（<1 快、>1 慢）
  targetTilt: Partial<Record<VirusType, number>> // 目标类型偏好倍率（1 = 无偏）
}

export const NEUTRAL_PERSONA: AIPersonality = {
  name: 'neutral', displayName: '标准', motto: '按既定战术行动',
  aggression: 1, riskAware: 1, response: 1,
  rescueDevotion: 1, packInstinct: 1, targetTilt: {},
}

// ---------- 六原型参数基线 ----------

interface PersonaBase {
  aggression: number
  riskAware: number
  response: number
  rescueDevotion: number
  packInstinct: number
  targetTilt: Partial<Record<VirusType, number>>
}

const PERSONA_BASES: Record<AIPersona, PersonaBase> = {
  // 先锋：贴脸输出，第一个目标优先
  vanguard: {
    aggression: 1.3, riskAware: 0.86, response: 1.15, rescueDevotion: 1.0, packInstinct: 0.7,
    targetTilt: { fast: 1.15, normal: 1.2, split: 1.25 },
  },
  // 火力舰：点名治疗/召唤，断掉续航与援兵
  gunship: {
    aggression: 1.15, riskAware: 1.0, response: 1.0, rescueDevotion: 1.0, packInstinct: 1.1,
    targetTilt: { healer: 1.45, summoner: 1.35, tadpole: 1.3, spore: 1.25 },
  },
  // 狙击：殿后远点，先点掉上方最麻烦的机制单位
  sniper: {
    aggression: 0.84, riskAware: 0.94, response: 1.4, rescueDevotion: 0.8, packInstinct: 0.55,
    targetTilt: { healer: 1.6, summoner: 1.5, tadpole: 1.4, reflector: 1.35 },
  },
  // 侧翼：机动清扫，追突进病毒，从两翼展开
  flanker: {
    aggression: 1.14, riskAware: 1.1, response: 1.2, rescueDevotion: 0.9, packInstinct: 0.6,
    targetTilt: { fast: 1.5, track: 1.35, charger: 1.3, fan: 1.25 },
  },
  // 守护：殿后+救场，队友优先，容忍叠堆
  guardian: {
    aggression: 0.92, riskAware: 1.28, response: 1.0, rescueDevotion: 1.65, packInstinct: 1.5,
    targetTilt: { normal: 1.05 },
  },
  // 战术：全局控场，偏慢但按威胁表逐个处理
  tactician: {
    aggression: 1.0, riskAware: 0.95, response: 0.8, rescueDevotion: 1.2, packInstinct: 1.3,
    targetTilt: { shield: 1.5, ghost: 1.4, mid: 1.2, berserk: 1.3 },
  },
}

export const PERSONA_IDS: AIPersona[] = ['vanguard', 'gunship', 'sniper', 'flanker', 'guardian', 'tactician']

export const PERSONA_DISPLAY: Record<AIPersona, { displayName: string; motto: string }> = {
  vanguard: { displayName: '先锋', motto: '贴上去，先把最近的打掉。' },
  gunship: { displayName: '火力', motto: '先点奶和召唤，断了它们的续航。' },
  sniper: { displayName: '狙击', motto: '坐镇后方，把上方最麻烦的一个个点名。' },
  flanker: { displayName: '侧翼', motto: '绕到侧面，截住冲进来的。' },
  guardian: { displayName: '守护', motto: '有人倒了我来拉，火力别停。' },
  tactician: { displayName: '战术', motto: '按威胁表打：最疼的优先。' },
}

// 档案里可保存的合法值：6 原型 + 'random'（掷骰）。null/非法值 = 走「固定身份」默认线。
export function isValidPersonaSetting(name: string | undefined | null): boolean {
  if (!name) return false
  if (name === RANDOM_PERSONA_TAG) return true
  return PERSONA_IDS.indexOf(name as AIPersona) >= 0
}

// ---------- 确定性散列（纯函数，无状态，任何线程可复现） ----------
function hash32(a: number, b: number): number {
  let h = (a | 0) ^ Math.imul(0x9e3779b9, b | 0)
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b)
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35)
  return (h ^ (h >>> 16)) >>> 0
}

// 0..1 的确定性小噪声（同一 (a,b) 恒定）
function jitter01(a: number, b: number): number {
  return (hash32(a, b) % 10000) / 10000
}

// 在 [min, max] 内围着 base 抖动 ±8%（确定性）
function around(base: number, a: number, b: number, amp = 0.08): number {
  const n = jitter01(a, b) * 2 - 1 // [-1, 1)
  const v = base * (1 + n * amp)
  return Math.max(0.6, Math.min(1.6, v))
}

// 单台机的最终身份参数：原型基线 × 每机确定性微扰。
// 微扰只依赖机位 index（固定身份：同一席位每次进战行为不变）；
// 'random' 标签的原型选择在 personaFor 里用种子决定，到这里参数依然稳定。
function buildPersona(name: AIPersona, index: number): AIPersonality {
  const base = PERSONA_BASES[name]
  const s1 = index * 2654435761 + 0x51ed270b
  const label = PERSONA_DISPLAY[name]
  return {
    name,
    displayName: label.displayName,
    motto: label.motto,
    aggression: around(base.aggression, s1, 1),
    riskAware: around(base.riskAware, s1, 2),
    response: around(base.response, s1, 3),
    rescueDevotion: around(base.rescueDevotion, s1, 4),
    packInstinct: around(base.packInstinct, s1, 5),
    targetTilt: base.targetTilt, // 原型级偏好不逐机抖动（抖动轴已够拉开）
  }
}

// 编队默认身份：机位轮转 + 种子偏移（确定性）。
// 同一 seed 下 1..6 号 AI 槽依次拿到 6 个不同原型（固定顺序按种子整体平移），
// 7..10 号循环回到开头——重复位靠 buildPersona 的机位 jitter 拉开，不会两台完全同质。
// 单人（无编队）/ 0 号玩家机未配置时保持 NEUTRAL（手动操控身份无意义；自动挂机也保持基线回归）。
function defaultPersonaName(index: number, seed: number): AIPersona {
  const shift = hash32(seed >>> 0, 0x7f4a7c15) % PERSONA_IDS.length
  return PERSONA_IDS[((index - 1 + shift + PERSONA_IDS.length) % PERSONA_IDS.length) % PERSONA_IDS.length]
}

export function personaFor(save: SaveData, index: number, seed = 1): AIPersonality {
  // 0 号玩家机恒 NEUTRAL（AGENTS 公平性红线）：先于任何存档读取判定——手改存储/
  // 历史脏档写入的 squadPersonas[0] 不得越权（2026-09-28 修复）。
  if (index <= 0) return NEUTRAL_PERSONA
  const raw = save.squadPersonas && save.squadPersonas[index]
  if (raw === RANDOM_PERSONA_TAG) {
    const picked = PERSONA_IDS[hash32((seed + index * 7919) >>> 0, 0x5f356495) % PERSONA_IDS.length]
    return buildPersona(picked, index)
  }
  if (isValidPersonaSetting(raw)) return buildPersona(raw as AIPersona, index)
  return buildPersona(defaultPersonaName(index, seed), index)
}

// 编队席位的「自动分配结果预览」（主页面板显示当前席位的原型名，未配置时显示该席位自动分配的原型）
export function personaPreview(save: SaveData, index: number): string {
  const raw = save.squadPersonas && save.squadPersonas[index]
  if (typeof raw === 'string' && isValidPersonaSetting(raw)) {
    if (raw === RANDOM_PERSONA_TAG) return '随机'
    return PERSONA_DISPLAY[raw as AIPersona].displayName
  }
  if (index === 0) return '标准'
  return PERSONA_DISPLAY[defaultPersonaName(index, 1)].displayName
}