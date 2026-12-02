// 策略 B 静态对照闸门（2026-09-15）：副武器按「主炮相对曲线 + 档位目标」校准
//
// 断言一（全 18 把成长形状）：resolveWingman(def, L, L) → def.edps 相对 L1 的
//   曲线形状 == 主炮相对曲线 mainRelCurve(L)，采样 L25/L100，容差 ±1%。
//   策略 B 结构（curveAt = K×mainRelCurve/legacyRel）数学上零残差；±1% 只容
//   floor/ceil 非线性与浮点舍入（真机/精度误差异）。
// 断言二（L1 面板绝对锚）：13 把映射武器的首伤害键 == 面板基值 × WING_PANEL_K
//   （±0.1%）。面板基值 = APK_WING_SAMPLES[fu][0].damage，w12 例外登记为重锚 58000
//   （BUBBLE_EXPLOSION_20260907：APK 24.8M 相对引擎关卡血量=一炮全灭，重锚 ÷428）。
//   旧「面板 == APK」绝对锚于 2026-09-15 放开（否则主炮 L1 仅 10 DPS，180% 目标
//   无法在 AP 原值量级即位，见 reports/WEAPON_AUDIT_20260915.md）。
//
// 硬段（1~100）曲线由 wingmen.ts 逐级解析式承担；101+ 由主炮表 1..2700 全量延续，
// 无 AP 副武表截档问题。
//
// 用法：node .sim/tools/weaponMapCheck.js（被 npm run check:balance 调用，退出码硬断言）

import { WINGMAN_DEFS, resolveWingman, WING_MAP, WING_PANEL_K, mainRelCurve } from '../miniprogram/game/wingmen'
import { WING_CURVE } from '../miniprogram/game/balanceCurve'

declare const process: { argv: string[]; exitCode?: number }
declare const require: { main: unknown }
declare const module: unknown

const TOL_SHAPE = 0.01   // 曲线形状容差（±1%）
const TOL_PANEL = 0.001  // L1 面板容差（±0.1%）
// 面板基值例外登记：APK 面板原值之外的重锚基值。
// w12：泡泡机一炮全灭重锚 58000（BUBBLE_EXPLOSION_20260907）。
// 2026-09-17 单体组：w4/w5/w6/w17 base 重定（单发提速/抬伤，K×e1 守恒曲线不动）
// → 面板基值同步登记为新 base（L1 面板 = base×K 恒等式仍成立，断言二覆盖）。
// 2026-09-17 群体组：w16 主伤害键 6300→8800（连锁闪电传导提速，jumps 3→4 + range 200→230）。
// 2026-09-24 实战标定轮：w4 回退早间提速 buff（3494/1.45 → 5300/2.2，dmg/interval 守恒），
// 面板基值同步回 5300（L1 面板 = base×K 恒等式仍成立）。
const PANEL_BASE_EX: Record<string, number> = { w12: 58000, w4: 5300, w5: 610, w6: 1100, w17: 340000, w16: 8800 }

function edpsAt(id: string, lv: number): number {
  const def = WINGMAN_DEFS.find(d => d.id === id)!
  const v = def.edps(resolveWingman(def, lv, lv))
  return isFinite(v) && v >= 0 ? v : Number.NaN
}

export function runWeaponMapCheck(): string[] {
  const hard: string[] = []

  // ---- 断言一：全 18 把成长形状 == 主炮相对曲线（±1%）----
  // 策略 B 后映射 APK 副武表 / 原创孪生不再区分曲线——18 把全部命中 mainRelCurve。
  for (const id of WINGMAN_DEFS.map(d => d.id)) {
    const e1 = edpsAt(id, 1)
    for (const L of [25, 100]) {
      const relEngine = edpsAt(id, L) / e1
      const m = mainRelCurve(L)
      const d = (relEngine / m - 1) * 100
      const ok = Math.abs(d) <= TOL_SHAPE * 100
      console.log(`  ${id.padEnd(5)} L${L} 引擎形状=${relEngine.toFixed(4)}x 主炮=${m.toFixed(4)}x  Δ${d >= 0 ? '+' : ''}${d.toFixed(3)}%  ${ok ? 'OK' : 'FAIL'}`)
      if (!ok) hard.push(`${id}: 曲线形状 L${L} 相对主炮偏差 ${d.toFixed(3)}% 超 ±${TOL_SHAPE * 100}%`)
    }
  }

  // ---- 断言二：L1 面板 == 面板基值 × K（±0.1%，13 把映射）----
  const APK_PRIMARY_KEY: Record<string, string> = { w1: 'dmg', w2: 'dmg', w3: 'dmg', w4: 'dmg', w5: 'dmg', w6: 'dmg', w7: 'lineDps', w8: 'dps', w12: 'dmg', w14: 'coreDmg', w15: 'dmg', w16: 'dmg', w17: 'dmg' }
  for (const [id, fu] of Object.entries(WING_MAP)) {
    const def = WINGMAN_DEFS.find(d => d.id === id)!
    const key = APK_PRIMARY_KEY[id]
    if (!key) continue // 无主伤害键的武器在断言一已覆盖形状
    const panelBase = PANEL_BASE_EX[id] !== undefined ? PANEL_BASE_EX[id] : WING_CURVE[fu][0]
    const k = WING_PANEL_K[id]
    const expect = panelBase * k
    const eng = resolveWingman(def, 1, 1)[key]
    const rel = eng / expect
    const ok = Math.abs(rel - 1) <= TOL_PANEL
    const note = PANEL_BASE_EX[id] !== undefined ? ' [重锚面板]' : ''
    console.log(`  ${id.padEnd(5)}→${fu.padEnd(5)} L1 ${key}=${eng.toFixed(6)}  面板×K=${expect.toFixed(6)}  ${ok ? 'OK' : 'FAIL'}${note}`)
    if (!ok) hard.push(`${id}: L1 ${key}=${eng.toFixed(6)} ≠ 面板×K ${expect.toFixed(6)}（Δ${((rel - 1) * 100).toFixed(4)}%）`)
  }
  return hard
}

function main(): void {
  console.log('武器静态对照（weaponMapCheck · 18 把曲线 == 主炮相对 ±1% / 13 把面板 = 基值×K ±0.1%）')
  const hard = runWeaponMapCheck()
  if (hard.length) {
    for (const h of hard) console.error(`  - ${h}`)
    console.error(`\n静态对照未通过（${hard.length} 项）——参数或 K 表需按 tools/weaponDiag.ts 输出核对（禁止改回旧锚表）`)
    process.exitCode = 1
  } else {
    console.log('\n静态对照通过：18 把成长形状 == 主炮相对曲线（±1%），13 把面板 == 基值×K（±0.1%）')
  }
}

if (require.main === module) main()
