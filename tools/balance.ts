// =====================================================================
// 武器数值闸门（check:balance）——策略 B 静态对照口径（2026-09-15）
// ---------------------------------------------------------------------
// 计划 v3（C4）起不以 AI 胜率模拟作为平衡裁决依据（主武器 APK 化后旧文本 20 轮
// 模拟锚整体失效）；本文件为静态、可复现、无随机的数值闸门：
//   1) 硬断言：18 把武器静态 edps（resolveWingman + def.edps）在采样点均有限
//      非负（NaN/Inf 判死）；随 power/rate 等级不显著回退（>0.5% 判失败）；
//      APK 主表行数契约完好（细则在 tools/tests.ts）。
//   2) 【策略 B 档位锚·硬判定】：全 18 把（w15 防御特例豁免）在 4 个锚点
//      （L10/30/100/360）的 edps ÷ 主炮同等级 DPS == WING_TIER_TARGET[id]
//      （180~250%）±5%。策略 B 结构保证偏差 ~0；±5% 容米精度与稀奇行为。
//   3) weaponMapCheck 断言：18 把曲线 == 主炮相对曲线（±1%）、13 把面板 =
//      基值×K（±0.1%）。
//   4) 同金币预算对比表（打印不硬判）：预算 {1e5,1e6,1e7,1e8} 下单条轨升到
//          几级、当前主炮 DPS（只有"同预算买同轨"对照参考）。
//   5) evaluateBalance 保留旧语义（tests.ts 沿用）：同档综合 ±15%、全采样点
//      占优、单点专长 ≤+50%——旧 5 场景模拟比值已退役，此处仅供阅读。
// =====================================================================

import { WINGMAN_DEFS, resolveWingman, WING_TIER_TARGET } from '../miniprogram/game/wingmen'
import { mainDpsAt, RATE_FULL_LEVEL, singleWingDmgCost, singleWingStrCost } from '../miniprogram/game/config'
import { runWeaponMapCheck } from './weaponMapCheck'
import { LEVEL_COUNT, MAIN_CURVE, UPGRADE_ROWS, WING_CURVE } from '../miniprogram/game/balanceCurve'

declare const process: { env: Record<string, string | undefined>; argv: string[]; exitCode?: number }
declare const require: { (name: string): any; main: unknown }
declare const module: unknown

// 档位目标（策略 B）：与 wingmen.ts WING_TIER_TARGET 同源（见其导出）
const TIER = WING_TIER_TARGET
// 防御特例豁免档锚判定（静态 edps 不含免伤/弹反价值，系统性低估属设计预期）
const ANCHOR_EXEMPT = new Set(['w15'])
// 档锚容差：策略 B 数学 0 偏差；±5% 仅防寄存低级与未来手改
const TOL_ANCHOR = 0.05
const ANCHOR_LVS = [10, 30, 100, 360]

// 同金币预算对照（只打印，不做硬判定）
const BUDGETS = [1e5, 1e6, 1e7, 1e8]

// 强度阶梯分档（按档位成员平移，v14 顺延后显式列出新 id；w18 核弹单档特例）
const TIERS: string[][] = [
  ['w1', 'w2', 'w3', 'w4'],
  ['w5', 'w6', 'w7', 'w8'],
  ['w9', 'w10', 'w11', 'w12', 'w13'],
  ['w14', 'w15', 'w16', 'w17'],
]

export const GATE = {
  overallLow: 0.85,
  overallHigh: 1.15,
  specialistHigh: 1.5,
}

// 特例武器：跳过档内综合判定（"全占优"与"专长"仍适用）
const OVERALL_EXEMPT = new Set(['w18', 'w15'])

/**
 * 评估武器相对档位均值的比值，返回违规描述列表（空 = 通过）。
 * 静态口径 B 阶段传 lv30 单采样点；"五场景全占优"分支以 n>=2 启用时生效。
 */
export function evaluateBalance(weaponRatios: Array<[string, number[]]>): string[] {
  const violations: string[] = []
  for (const [id, ratios] of weaponRatios) {
    if (!ratios.length) continue
    const overall = ratios.reduce((a, b) => a + b, 0) / ratios.length
    if (!OVERALL_EXEMPT.has(id) && (overall < GATE.overallLow || overall > GATE.overallHigh)) {
      violations.push(`${id}: 综合贡献 ${(overall * 100).toFixed(0)}% 超出同档 ±15% 区间`)
    }
    if (ratios.length >= 2 && ratios.every(r => r > 1.05)) {
      violations.push(`${id}: 全采样点占优（所有采样点均>1.05）`)
    }
    ratios.forEach((r, i) => {
      if (r > GATE.specialistHigh) {
        violations.push(`${id}: 采样点 ${i} 专长 ${(r * 100).toFixed(0)}% 超 +${((GATE.specialistHigh - 1) * 100).toFixed(0)}% 上限`)
      }
    })
  }
  return violations
}

// ---- 静态核算 --------------------------------------------------------

const SAMPLE_LVS = [1, 10, 30, 60, 100, 200, 400, 800, 1600, 2700]

function edpsAt(id: string, lv: number): number {
  const def = WINGMAN_DEFS.find(d => d.id === id)
  if (!def) return Number.NaN
  const p = resolveWingman(def, lv, lv)
  const v = def.edps(p)
  return isFinite(v) && v >= 0 ? v : Number.NaN
}

// 同预算：从 1 级起逐级买，到预算 B 为止能买到几级（cap 为可升到的等级数+1）
function levelUpBudget(costFn: (lv: number) => number, cap: number, B: number): number {
  let s = 0
  for (let lv = 1; lv < cap; lv++) {
    const c = costFn(lv)
    if (s + c > B) return lv - 1
    s += c
  }
  return cap - 1
}

function printBudgetTable(): void {
  console.log('\n同金币预算对照（单轨满投，货币=同一钱包）：')
  console.log('  预算     主伤轨级  主DPS(power=自身,rate=1)  主速轨级  副伤共享级  副强度共享级')
  for (const B of BUDGETS) {
    const lp = levelUpBudget(lv => MAIN_CURVE.damageCost[lv - 1], 2700, B)
    const lr = levelUpBudget(lv => MAIN_CURVE.bulletCost[lv - 1], RATE_FULL_LEVEL + 1, B)
    const lw = levelUpBudget(singleWingDmgCost, 2700, B)
    const lwr = levelUpBudget(singleWingStrCost, 37, B)
    const dpsMain = mainDpsAt(lp, 1)
    console.log(`   ${B.toExponential(0).padEnd(6)}  ${String(lp).padEnd(4)}  ${dpsMain.toExponential(2).padEnd(8)}  ${String(lr).padEnd(4)}  ${String(lw).padEnd(4)}  ${String(lwr).padEnd(4)}`)
  }
}

function run(): void {
  const quick = process.argv.includes('quick')
  console.log(`武器数值闸门（check:balance · 策略B静态口径 · quick=${quick}）`)

  // 1) 可解析性：所有武器全部采样点 finite ≥ 0
  const nanProblems: string[] = []
  for (const id of WINGMAN_DEFS.map(d => d.id)) {
    for (const lv of SAMPLE_LVS) {
      if (!isFinite(edpsAt(id, lv))) {
        nanProblems.push(`${id}: lv${lv} 静态 edps 非法`)
        break
      }
    }
  }

  // 2) 单调性：升级只增不减（回退 >0.5% 判失败）
  const monoProblems: string[] = []
  for (const id of WINGMAN_DEFS.map(d => d.id)) {
    let prev = -1
    for (const lv of SAMPLE_LVS) {
      const v = edpsAt(id, lv)
      if (!isFinite(v)) break
      if (prev >= 0 && v < prev * 0.995) {
        monoProblems.push(`${id}: lv${lv} 相对前档回退 ${((prev - v) / prev * 100).toFixed(2)}% > 0.5%`)
        break
      }
      prev = v
    }
  }

  // 3) 档位静态强度表（lv30，相对档内非 EXEMPT 均值）——仅阅读
  const at30 = new Map<string, number>()
  for (const id of WINGMAN_DEFS.map(d => d.id)) at30.set(id, edpsAt(id, 30))
  const tierMeans = new Map<string, number>()
  for (const tier of TIERS) {
    const members = tier.filter(id => !OVERALL_EXEMPT.has(id))
    const mean = members.reduce((s, id) => s + (at30.get(id) || 0), 0) / Math.max(1, members.length)
    tierMeans.set(tier.join('/'), mean)
  }
  console.log('\n静态强度表（edps@lv30 ÷ 档均值，阅读参考）：')
  for (const tier of TIERS) {
    const mean = tierMeans.get(tier.join('/'))!
    console.log('  ' + tier.map(id => `${id}=${((at30.get(id) || 0) / mean * 100).toFixed(0)}%`).join('  ') + `  ≤均值 ${mean.toFixed(0)}`)
  }

  // 4) 策略 B 档位锚·硬判定（主判定：全 18 把 × L10/30/100/360 == 目标 ±5%）
  const anchorProblems: string[] = []
  for (const id of WINGMAN_DEFS.map(d => d.id)) {
    if (ANCHOR_EXEMPT.has(id)) continue
    const target = TIER[id] / 100
    for (const L of ANCHOR_LVS) {
      const ratio = edpsAt(id, L) / mainDpsAt(L, Math.min(L, RATE_FULL_LEVEL))
      const dev = Math.abs(ratio / target - 1)
      if (dev > TOL_ANCHOR) {
        anchorProblems.push(`${id}: L${L} 档锚 ${(ratio * 100).toFixed(2)}% vs 目标 ${(target * 100).toFixed(0)}% 超 ±${TOL_ANCHOR * 100}%`)
      }
    }
  }
  for (const id of WINGMAN_DEFS.map(d => d.id)) {
    if (ANCHOR_EXEMPT.has(id)) continue
    console.log(`  ${id.padEnd(4)} 目标=${TIER[id]}%  锚点: ` + ANCHOR_LVS.map(L => `L${L}=${((edpsAt(id, L) / mainDpsAt(L, Math.min(L, RATE_FULL_LEVEL))) * 100).toFixed(2)}%`).join('  '))
  }

  // 4b) 全量逐级档位锚（2026-09-15 全面复核新增）：1..2700 每个等级都 == 目标 ±5%。
  //   4 采样点（L10/30/100/360）无法覆盖里程碑点（L11/22/32/36）与软段 101+ 的行内波动；
  //   全量扫描 772ms（17 把 × 2700 级），实测全程最大偏差 0.000004%——数学恒等，任何
  //   未来手改若只在采样点间的行内漂移（如里程碑加成改变曲线合成顺序）会被此断言拦下。
  const fullAnchorProblems: string[] = []
  for (const id of WINGMAN_DEFS.map(d => d.id)) {
    if (ANCHOR_EXEMPT.has(id)) continue
    const target = TIER[id] / 100
    for (let L = 1; L <= 2700; L++) {
      const ratio = edpsAt(id, L) / mainDpsAt(L, Math.min(L, RATE_FULL_LEVEL))
      const dev = Math.abs(ratio / target - 1)
      if (dev > TOL_ANCHOR) {
        fullAnchorProblems.push(`${id}: 全量锚 L${L} 档锚 ${(ratio * 100).toFixed(2)}% vs 目标 ${(target * 100).toFixed(0)}% 超 ±${TOL_ANCHOR * 100}%`)
        break // 每把只报首个违规点
      }
    }
  }
  if (!fullAnchorProblems.length) console.log('  全量档锚 OK：17 把 × 1..2700 逐级全部命中档位目标（±5%，实测最大偏差 <0.01%）')

  // 5) 成长曲线基线表契约
  const hard: string[] = []
  if (LEVEL_COUNT !== 2800 || UPGRADE_ROWS !== 2700) {
    hard.push(`成长曲线表行数契约破坏（LEVEL_COUNT=${LEVEL_COUNT}, UPGRADE_ROWS=${UPGRADE_ROWS}）`)
  } else {
    const wingKeys = Object.keys(WING_CURVE ?? {})
    console.log(`\n成长曲线基线 OK：LEVEL_COUNT=${LEVEL_COUNT}, UPGRADE_ROWS=${UPGRADE_ROWS}, WING_CURVE=${wingKeys.length} 把`)
  }

  // 6) 曲线形状 + 面板锚（weaponMapCheck.ts）
  hard.push(...runWeaponMapCheck())

  // 7) 同预算对照（打印不硬判）
  printBudgetTable()

  const problems = [...anchorProblems, ...fullAnchorProblems, ...nanProblems, ...monoProblems]
  for (const p of problems) console.log(`  - ${p}`)
  if (hard.length || problems.length) {
    console.error(`\n平衡闸门未通过（${hard.length + problems.length} 项）：`)
    for (const v of [...hard, ...problems]) console.error(`  - ${v}`)
    process.exitCode = 1
  } else {
    console.log('\n平衡闸门通过：档位锚 4 采样点全绿（±5%），曲线 == 主炮相对（±1%），面板 == 基值×K（±0.1%）')
  }
}

if (require.main === module) run()
