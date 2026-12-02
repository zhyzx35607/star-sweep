// 提交 B（B5）：dbBug 18 权重槽位 → 本项目 21 机制类型的显式映射。
//
// 依据（可复核）：dbBug 权重列首现关为 w1=L1、w2=L3、w3=L6、w4=L11……w18=L81
// （每 5 关新增一型，与 VIRUS_UNLOCK_ORDER 的每 5 关解锁节奏同构），
// 因此按“同期同型”把 APK 槽位顺排映射到本项目的渐进解锁序。
// 本表是语义猜测（APK 类型名未见报文），为显式兜底：每槽必有合法类型、
// 每型不重复；APK 只有 18 槽而本项目 21 型，最后 3 个机制型（charger/reflector/
// berserk，项目 L90/L95/L100 解锁）不进槽位，走 EXTRA_TYPES 兜底补入
// （它们在 dbBug 没有权重列，属本项目独占机制怪，仍按原解锁节奏出场）。
// 后续若有 APK 类型名/图鉴核对依据，只改此表即可。
import { VirusType } from './types'
import { VIRUS_TYPE_WEIGHTS, LEVEL_COUNT } from './balanceCurve'

/** 槽位序号（1..18）→ 项目病毒类型；索引 0 为 w1（恒出 = 普通病毒）。 */
export const SLOT_TO_TYPE: VirusType[] = [
  'normal',   // w1  L1 起恒出
  'fast',     // w2  L3
  'mid',      // w3  L6
  'split',    // w4  L11
  'track',    // w5  L16
  'slow',     // w6  L21
  'healer',   // w7  L26
  'explode',  // w8  L31
  'shield',   // w9  L36
  'fan',      // w10 L41
  'tadpole',  // w11 L46
  'magnet',   // w12 L51
  'vampire',  // w13 L56
  'devourer', // w14 L61
  'summoner', // w15 L66
  'ghost',    // w16 L71
  'frost',    // w17 L76
  'spore',    // w18 L81
]

/** APK 18 槽未覆盖的本项目机制型（按原解锁顺序兜底补入关卡类型池）。 */
export const EXTRA_TYPES: VirusType[] = ['charger', 'reflector', 'berserk']

/**
 * 由 dbBug 权重表驱动的关卡类型池：非零权重槽位按槽序输出映射类型
 * （最新解锁在队尾，与既有 activeVirusPool 的 FIFO 结构同构），再按
 * VIRUS_UNLOCK_ORDER 补入 EXTRA_TYPES 中已解锁的兜底机制型。
 * 等级超过 2800 行时沿用最后一行权重。
 */
export function poolKindsForLevel(level: number, unlocked: readonly VirusType[]): VirusType[] {
  const idx = Math.max(1, Math.min(LEVEL_COUNT, Math.round(level))) - 1
  const weights = VIRUS_TYPE_WEIGHTS[idx]
  const ranked: VirusType[] = []
  for (let c = 0; c < SLOT_TO_TYPE.length; c++) {
    if (weights[c] > 0) {
      const t = SLOT_TO_TYPE[c]
      if (!ranked.includes(t)) ranked.push(t)
    }
  }
  for (const t of EXTRA_TYPES) {
    if (unlocked.indexOf(t) >= 0 && !ranked.includes(t)) ranked.push(t)
  }
  return ranked
}