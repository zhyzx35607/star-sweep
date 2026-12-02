// 机制效果统一入口：控制/打断/牵引/沉默按衔级抗性衰减。
// 所有武器与病毒对敌方施加的机制效果必须经过这里，禁止直接写裸值。
import { MechanicKind, MECHANIC_RESIST } from './config'
import { VirusRank } from './types'

// 返回衰减后的效果量（时长/强度/位移等，按调用方语义）。
export function applyMechanic(rank: VirusRank, kind: MechanicKind, value: number): number {
  return value * MECHANIC_RESIST[rank][kind]
}

// 打断类效果：抗性为 0 即免疫（Boss 级技能不可被打断）。
export function canInterrupt(rank: VirusRank): boolean {
  return MECHANIC_RESIST[rank].interrupt > 0
}

// 机制是否完全免疫（抗性为 0），供调用方跳过动画/飘字等后续逻辑。
export function isMechanicImmune(rank: VirusRank, kind: MechanicKind): boolean {
  return MECHANIC_RESIST[rank][kind] <= 0
}

// Phase 4 机制平衡规格表（MechanicBalanceSpec）经本入口侧统一导出：
// 预警/生效/冷却/反制/威胁权重/同屏并发/Boss 抗性的事实源（Phase 5 起消费）。
export { MECHANIC_BALANCE_SPECS, UNDODGEABLE_MECHANICS } from './mechanicBalanceSpec'
export type { MechanicBalanceSpec } from './mechanicBalanceSpec'
