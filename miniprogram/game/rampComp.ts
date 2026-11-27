// 经济乘区 v1→v2 补偿（2026-09-17，用户「L130 卡了很久」修复配套）：
// 乘区 v2 把 ×3 锚点从 L200 提前到 L150（101-150 段 1→3 变快），玩家在 101~199 段
// 历次通关按旧乘区结算少了收入。本模块按「每关至少通关一次」补足差额：
//   差额(L) = (击杀数 + 命中节流 900) × coin_value(L) × (v2ramp − v1ramp) × (1+1.5)
// 口径与 tools/econModel.ts levelIncome 完全同源（击杀 + 命中节流 + 通关 ×1.5），
// 运行时补偿与测试共用本文件作为单一事实来源（tools/tests 直接 import 它）。
import { MAIN_CURVE } from './balanceCurve'
import { genLevel } from './levels'

// 与原版一致的命中节流次数：90s 关长锚 × 90% 有效射击忙时 ÷ 0.09s 全局节流
export const RAMP_HIT_TICKS = Math.floor((90 * 1000 * 0.9) / 90)

// v1 乘区（2026-09-11 落地 8 旧口径，已退役，仅补偿计算用）
//   M(L) = 1                          L≤100
//        = 1 + 2·(L−100)/100    101≤L≤200
//        = 3                          L≥201
export function v1RampAt(level: number): number {
  const L = Math.max(1, Math.round(Number.isFinite(level) ? level : 1))
  if (L <= 100) return 1
  if (L <= 200) return 1 + (2 * (L - 100)) / 100
  return 3
}

// 本关全波次出怪只数（生成器预算守恒口径，与 tools/econModel.levelKillCount 同源）
export function rampKillCount(level: number): number {
  const cfg = genLevel(level, 7)
  return cfg.waves.reduce((a, w) => a + w.spawns.reduce((b, s) => b + Math.max(1, s.count), 0), 0)
}

// 单关单次通关收入（击杀 + 命中节流 + 通关奖励 ×1.5），乘区可注入
export function rampIncomeOn(level: number, ramp: number): number {
  const cv = Math.max(1, Math.round(MAIN_CURVE.coinValue[Math.min(2699, Math.max(0, level - 1))] * ramp))
  const income = rampKillCount(level) * cv + RAMP_HIT_TICKS * cv
  return income + Math.max(0, Math.round(income * 1.5))
}

// 单关差额：v2（现行乘区）收入 − v1 收入
export function vGapAt(level: number): number {
  const L = Math.max(1, Math.round(Number.isFinite(level) ? level : 1))
  // v2 乘区 = coinSpendRamp；这里显式线性（101-150 段 1 + 2·(L−100)/50，151+ 恒 3，
  // 100 前恒 1），避免与 config.coinSpendRamp 循环依赖（config 不 import 本模块）。
  const rampV2 = L <= 100 ? 1 : L <= 150 ? 1 + (2 * (L - 100)) / 50 : 3
  return rampIncomeOn(L, rampV2) - rampIncomeOn(L, v1RampAt(L))
}

// 补偿总额：从 L101 到当前已通关关卡（level−1）的单程差额累加。
// level ≤ 101 无补偿（101 关需首次通关后才有差额）；已通关关卡 = level−1。
// 口径说明：存档没有重刷场次计数，补偿取「每关至少通关一次」的可验证下限；
// 卡关重刷期的额外损失按该关单场差额另行描述（报告 §6 说明，如需按重刷场次
// 放大可由用户反馈后调整）。
export function rampCompensation(level: number): number {
  const cur = Math.max(1, Math.round(Number.isFinite(level) ? level : 1))
  if (cur <= 101) return 0
  const hi = Math.min(cur - 1, 250) // 250+ 段 v1/v2 均为 ×3，差额恒 0
  let total = 0
  for (let L = 101; L <= hi; L++) total += vGapAt(L)
  return Math.max(0, Math.round(total))
}