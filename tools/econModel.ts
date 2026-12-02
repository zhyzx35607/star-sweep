// 经济模型（单一事实来源）：击杀收入 + 命中收入 + 通关奖励 → 四条升级线按"最便宜优先"购买，
// 回答"打到第 L 关时玩家大约多少级"。economy.ts / econ_300.ts / sim.ts(SIM_ECON=1) 共用，
// 避免三处各抄一份循环导致口径漂移。
// 落地 4 · 金币还原原版：原版主要金币流是"命中即掉"（Bug.hit → levelMoney.plus(bJiaZhi)，
// 类级静态 hitCoinDelay = 0.09s → 全屏共享 ≈11.1 币/s），击杀另有零头。我们的三条线：
//   ① 命中收入 = 关内有效命中节流数 × coin_value(level)（world.damageVirus 实发同口径）；
//   ② 击杀收入 = 全关击杀只数 × coin_value(level)（world.killVirus 分账同口径）；
//   ③ 通关奖励 = 本关总收入（①+②）×1.5（world.ts finish 结算同口径）。
// 模型对 ① 的近似：APK 总关时长锚 ≈90s（TTK 常数段实证），保守取 90% 有效射击忙时
// → HIT_TICKS_PER_LEVEL = floor(90×0.9 / 0.09) = 900 次节流/关（节流饱和时即 11.1 币/s）。
// 旧口径 "总血量/10 + 固定奖励" 作废（econModel 与 world 结算同源，避免模型与现实漂移）。
// 轨道上限（2026-09-04 用户定稿）：power 轨 APK damage 表全 2700 行软增长；rate 轨
// 满级 360 = 原版 lCountMax（0bb96be，弹量 ≥100 行后 DPS 饱和锁 75，但弹幕形态继续
// 照表变化到 360 级；以用户清单为准）。UI 显示「已满级」即不再消费，模型与 UI 一致。
import { coinValueOf, levelBonus, upgradeCost, wingTrackCost, wingRateTrackCost, UPGRADE_MAX, WING_RATE_FULL, WING_TRACK_MAX, HIT_COIN_THROTTLE_MS } from '../miniprogram/game/config'
import { MAIN_CURVE, UPGRADE_ROWS } from '../miniprogram/game/balanceCurve'
import { genLevel, MAX_LEVEL } from '../miniprogram/game/levels'

export function coinValueWith(level: number, ramp?: (l: number) => number): number {
  if (ramp === undefined) return coinValueOf(level)
  const row = Math.max(1, Math.min(UPGRADE_ROWS, Math.round(Number.isFinite(level) ? level : 1)))
  return Math.max(1, Math.round(MAIN_CURVE.coinValue[row - 1] * ramp(level)))
}

export interface EconBuild { power: number; rate: number; wingPower: number; wingRate: number }
export type TrackKey = keyof EconBuild
export interface EconRow extends EconBuild {
  level: number
  income: number   // 击杀收入（全关击杀只数 × coin_value(level)）
  bonus: number    // 通关奖励 = 本关总收入（击杀+命中）×1.5
  bought: number   // 本关购买次数
  coins: number    // 买完剩余金币
}

// 命中收入（模型口径 = world.damageVirus 的 hitCoin 通道）：
// 关内节流次数（90s 锚 × 90% 忙时 ÷ 0.09s）+ 单笔币值（coin_value，行=关卡）。
// 注意单位：90s = 90000ms，÷90ms = 1000 ticks；×0.9 忙时系数 = 900 ticks/关。
export const HIT_TICKS_PER_LEVEL = Math.floor((90 * 1000 * 0.9) / HIT_COIN_THROTTLE_MS)
export function levelHitCoins(level: number, ramp?: (l: number) => number): number {
  return HIT_TICKS_PER_LEVEL * coinValueWith(level, ramp)
}

// 各轨道自己的上限——与 UI/存档完全一致（还原原版可购买范围）：
//   rate 360 = 原版 lCountMax（RATE_FULL_LEVEL；弹量 ≥100 后每秒输出锁 75、此后
//   每级买的是弹幕形态/命中率，模型无法计价它，但购买行为照原版放行到满级）。
//   wingRate 36 = 原版 fu_num 最后数据行（2026-09-04 用户定稿：强度线直接对齐，
//   不进入软增长段；力量线 wingPower 仍为 2700 软增长）。
export const TRACK_CAPS: Record<TrackKey, number> = {
  power: UPGRADE_MAX.power,
  rate: UPGRADE_MAX.rate,
  wingPower: WING_TRACK_MAX,
  wingRate: WING_RATE_FULL,
}

// 本关全波次出怪只数（生成器预算守恒，不含运行时物化差异）
export function levelKillCount(level: number): number {
  const cfg = genLevel(level, 7)
  return cfg.waves.reduce((a, w) => a + w.spawns.reduce((b, s) => b + Math.max(1, s.count), 0), 0)
}

// 击杀金币（模型口径与 world.ts killVirus 一致：每只一次全额 coin_value；
// split 病毒"父+子"归一仍是单只全额——killVirus 对带子体病毒按 (splitCount+1)
// 分账、子代带等分 childBudget，总量守恒，故按只数计不偏差）。
export function levelKillCoins(level: number, ramp?: (l: number) => number): number {
  return levelKillCount(level) * coinValueWith(level, ramp)
}

// 单关总收益（击杀 + 命中 + 通关奖励 ×1.5）；ramp 注入见 coinValueWith
export function levelIncome(level: number, ramp?: (l: number) => number): number {
  const income = levelKillCoins(level, ramp) + levelHitCoins(level, ramp)
  return income + levelBonus(level, income)
}

// 四条线当前各升一级的价格（按价格升序，最便宜优先）；全部到顶时返回空表。
// trackCap 不传 = 按轨道各自上限（rate 饱和封顶 / 其余 2700）；传单值 = 四线同上限（对照用）
export function nextUpgradeCosts(build: EconBuild, trackCap?: number): Array<{ key: TrackKey; cost: number }> {
  const cap = (k: TrackKey) => trackCap === undefined ? TRACK_CAPS[k] : trackCap
  const choices: Array<{ key: TrackKey; cost: number }> = []
  if (build.power < cap('power')) choices.push({ key: 'power', cost: upgradeCost('power', build.power) })
  if (build.rate < cap('rate')) choices.push({ key: 'rate', cost: upgradeCost('rate', build.rate) })
  if (build.wingPower < cap('wingPower')) choices.push({ key: 'wingPower', cost: wingTrackCost(build.wingPower) })
  if (build.wingRate < cap('wingRate')) choices.push({ key: 'wingRate', cost: wingRateTrackCost(build.wingRate) })
  return choices.sort((a, b) => a.cost - b.cost)
}

// 最便宜优先购买：除 rate 轨 360 满级（原版 lCountMax 禁购）外消费永远合法
// （软增长下收益递减但为正），返回购买数、新等级与剩余金币。
// 返回购买数、新等级与剩余金币。
// 稳定排序下平价的购买顺序为 power → rate → wingPower → wingRate（与旧实现逐字节一致）。
export function buyCheapestFirst(coins: number, build: EconBuild, trackCap?: number): { coins: number; build: EconBuild; bought: number } {
  const next = { ...build }
  let bought = 0
  while (true) {
    const choices = nextUpgradeCosts(next, trackCap)
    if (!choices.length || coins < choices[0].cost) break
    coins -= choices[0].cost
    next[choices[0].key]++
    bought++
  }
  return { coins, build: next, bought }
}

let cache: EconRow[] | null = null

// 从 L1 重放到 maxLevel，返回每关快照（rows[i] 对应第 i+1 关）。
// 模型假设：金币全收集、每关必过、最便宜优先（"照着给的钱全点满"的勤恳玩家上界）。
// ramp 注入：缺省 = 现行乘区（v2）；传 v1RampAt = 历史对照口径（缓存仅默认口径入池）。
export function runEconomy(maxLevel = MAX_LEVEL, trackCap?: number, ramp?: (l: number) => number): EconRow[] {
  const cacheable = (trackCap === undefined || trackCap >= UPGRADE_MAX.power) && ramp === undefined
  if (cacheable && cache && cache.length >= maxLevel) return cache.slice(0, maxLevel)
  let coins = 0
  let build: EconBuild = { power: 1, rate: 1, wingPower: 1, wingRate: 1 }
  const rows: EconRow[] = []
  for (let level = 1; level <= maxLevel; level++) {
    // 必须与 levelIncome 完全同口径（击杀 + 命中节流 + 通关奖励 ×1.5），
    // 否则模型曲线与实际结算漂移（见 economy.ts 的 incomeOn 联动）。
    const hit = levelHitCoins(level, ramp)
    const income = levelKillCoins(level, ramp) + hit
    const bonus = levelBonus(level, income)
    coins += income + bonus
    const spent = buyCheapestFirst(coins, build, trackCap)
    coins = spent.coins
    build = spent.build
    rows.push({ level, income, bonus, bought: spent.bought, coins, ...build })
  }
  if (cacheable && maxLevel === MAX_LEVEL) cache = rows
  return rows
}

// 第 L 关开打前的养成快照（即打完 L-1 关后的状态；L1 开打前全是 1 级）
export function buildAt(level: number): EconBuild {
  const rows = runEconomy()
  const row = rows[Math.max(0, Math.min(rows.length - 1, Math.round(level) - 2))]
  return row ? { power: row.power, rate: row.rate, wingPower: row.wingPower, wingRate: row.wingRate } : { power: 1, rate: 1, wingPower: 1, wingRate: 1 }
}
