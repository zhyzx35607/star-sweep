// 跨机协同层（2026-09-11）：目标占位 + 站位分带 + 救援分工
//
// 单人模式下不产生任何协同（aiMove 在 ships < 2 时跳过，行为与旧版一致）。
// 编队模式下，每帧在做各机独立决策前先跑一遍本模块：
//   1. 目标占位（distributeClaims）：贪心按「原型偏好 + 距离 + 粘性」给每台机分配
//      不同目标——同武器 10 台也不会全部盯上同一个病毒（目标不足时允许双人集火）。
//   2. 站位分带（laneForPosition）：纵向前/中/后 + 横向左/中/右确定性轮转，
//      让同武器的拦截点 / 待机点天然错开，而不是都叠在目标正下方。
//   3. 救援分工的「热忱 tie-break」在 autopilot.assignRescuers 内（devotionOf 参数）。
// 所有评分都是纯函数、确定性：相同输入 → 相同输出，固定种子可复现。

import { AutoPilotThreat, TYPE_PRIORITY } from './autopilot'
import { AILane, AIPersonality } from './aiPersonality'

// 需要占位的机信息（decision 层关注的同一帧快照内自洽）
export interface CoordShipInfo {
  index: number
  x: number
  y: number
  persona: AIPersonality
  storedTargetId: number // 本机当前已锁定目标（粘性优先）
}

export interface CoordResult {
  // shipIndex → 已分配目标 id（键均属于传入的 ships）
  claims: Map<number, number>
  // 本帧被占用的不同目标数（指标：目标去重率的分母/分子）
  distinctTargets: number
}

// 席位分带（position = 机位下标 - 1，可为负——自动作战模式下 0 号机也进 AI 队列）：
// 纵向前/中/后 × 横向左/中/右 3×3 轮转（先模 9 归正再取格）。
export function laneForPosition(position: number): AILane {
  const p = ((position % 9) + 9) % 9
  const ySeq: Array<AILane['yZone']> = [0, -1, 1]
  const xSeq: Array<AILane['xZone']> = [0, 1, -1]
  return { yZone: ySeq[((p % 3) + 3) % 3], xZone: xSeq[Math.floor(p / 3)] }
}

function eligible(t: AutoPilotThreat): boolean {
  return t.type !== 'orb' && !t.priming && !t.phased && !t.shielded
}

// 与 autopilot.pickTarget 同一口径的目标打分 + 原型偏好倍率 + 占用惩罚 + 粘性加分。
// 注意：不用「distance」热权重，保留与决策层一致的"对齐/接近"惩罚，避免两处打架。
function targetScore(t: AutoPilotThreat, ship: CoordShipInfo, occupancy: number, persona: AIPersonality): number {
  if (t.type === 'orb') return -Infinity // eligible() 已滤除，此处仅做类型窄化兜底
  const tilt = persona.targetTilt[t.type] ?? 1
  const type = (TYPE_PRIORITY[t.type] || 0) * tilt + (tilt - 1) * 0.15 // tilt>1 也给类型加分（TYPE_PRIORITY 表外的类型可被点名）
  const rank = t.rank === 'boss' ? 0.35 : t.rank === 'miniboss' ? 0.25 : t.rank === 'elite' ? 0.1 : 0
  const approach = Math.max(0, t.y / 700) * 0.4
  const align = Math.abs(t.x - ship.x) / 375
  const crowd = Math.min(0.4, (t.crowdingScore || 0) * 0.08)
  const sticky = t.id === ship.storedTargetId ? 2.2 : 0
  return type + rank + approach + crowd + sticky - align * 0.18 - (t.hpRatio || 0) * 0.04 - occupancy * 1.2
}

// 目标占位：按机位顺序贪心（确定性）；每目标最多 cap 人占用。
// cap：目标数 ≥ 舰数 → 每人独享；目标数 < 舰数 → 放行 2 人（分裂树巨量目标时反而不挤）
export function distributeClaims(ships: CoordShipInfo[], threats: AutoPilotThreat[]): CoordResult {
  const claims = new Map<number, number>()
  const pool = threats.filter(eligible)
  const n = ships.length
  const cap = pool.length >= n ? 1 : pool.length >= Math.ceil(n * 0.6) ? 2 : 3
  const occ = new Map<number, number>()
  for (const ship of ships) {
    let best = -1
    let bestScore = -Infinity
    for (const t of pool) {
      const used = occ.get(t.id) || 0
      if (used >= cap) continue
      const score = targetScore(t, ship, used, ship.persona)
      if (score > bestScore) {
        bestScore = score
        best = t.id
      }
    }
    if (best >= 0) {
      claims.set(ship.index, best)
      occ.set(best, (occ.get(best) || 0) + 1)
    }
  }
  return { claims, distinctTargets: occ.size }
}