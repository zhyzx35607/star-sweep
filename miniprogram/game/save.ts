// 本地存档：3 个可选存档位 + 当前槽位指针，金币/进度/升级按槽位隔离
import { wingmanDef, WINGMAN_DEFS, WINGMAN_IDS } from './wingmen'
import { isValidPersonaSetting } from './aiPersonality'
import { SaveData } from './types'
import {
  cheatWalletSize, legacyUpgradeCost, lifeCost, upgradeCost, UPGRADE_MAX, WING_RATE_FULL, WING_TRACK_MAX,
  wingRateTrackCost, wingTrackCost,
} from './config'

const SAVE_PREFIX = 'star_sweep_save_'
const SLOT_KEY = 'star_sweep_slot'
const LEGACY_KEY = 'virus_hunter_save_1'   // 兼容旧存档 key 自动迁移到槽位1
export const SLOT_COUNT = 3
export const SAVE_VERSION = 16

function storageGet(key: string): unknown {
  if (typeof wx !== 'undefined' && typeof wx.getStorageSync === 'function') {
    return wx.getStorageSync(key)
  }
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis) {
    try {
      const ls = (globalThis as unknown as { localStorage: Storage }).localStorage
      const raw = ls.getItem(key)
      if (raw === null) return ''
      try {
        return JSON.parse(raw)
      } catch {
        return raw
      }
    } catch {
      return ''
    }
  }
  return ''
}

function storageSet(key: string, val: unknown): void {
  if (typeof wx !== 'undefined' && typeof wx.setStorageSync === 'function') {
    wx.setStorageSync(key, val)
    return
  }
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis) {
    try {
      const ls = (globalThis as unknown as { localStorage: Storage }).localStorage
      ls.setItem(key, JSON.stringify(val))
    } catch {
      // ignore quota / sandbox errors
    }
  }
}

function storageRemove(key: string): void {
  if (typeof wx !== 'undefined' && typeof wx.removeStorageSync === 'function') {
    wx.removeStorageSync(key)
    return
  }
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis) {
    try {
      const ls = (globalThis as unknown as { localStorage: Storage }).localStorage
      ls.removeItem(key)
    } catch {
      // ignore
    }
  }
}

export interface SlotInfo {
  slot: number
  empty: boolean
  level: number
  coins: number
}

export function defaultSave(): SaveData {
  const wingUnlocked = {} as SaveData['wingUnlocked']
  for (const id of WINGMAN_IDS) {
    wingUnlocked[id] = false
  }
  return {
    saveVersion: SAVE_VERSION,
    coins: 0,
    cheatCoins: 0,
    level: 1,
    power: 1,
    rate: 1,
    life: 1,
    cheat: false,
    autopilot: false,
    autoNext: false,
    autoRestart: false,
    wingPower: 1,
    wingRate: 1,
    wingUnlocked,
    wingSelected: 'w1',
    muted: false,
    coop: false,
    wingPartner: 'w2',
    squadSize: 2,
    squadRoster: ['w1', 'w2'],
    squadPersonas: {},
    rampBonusPaid: false,
  }
}

export function getCurrentSlot(): number {
  try {
    const s = Number(storageGet(SLOT_KEY))
    if (s >= 1 && s <= SLOT_COUNT) return s
  } catch (e) {
    console.warn('读取槽位失败', e)
  }
  return 1
}

export function setCurrentSlot(slot: number): void {
  try {
    storageSet(SLOT_KEY, slot)
  } catch (e) {
    console.warn('写入槽位失败', e)
  }
}

// 旧版本（v13 之前）存档结构
interface LegacySave extends Partial<SaveData> {
  wingmen?: Record<string, { unlocked: boolean; power: number; rate: number }>
  wingPower?: number // v13 及更早：共享副武双线（伤害线）
  wingRate?: number  // v13 及更早：共享副武双线（强度线）
  wingTracks?: Record<string, { dmg: number; rate: number }> // 仅 v12：每把独立（12→13 合并）
}

// 旧 v1 结构（rom 前身）→ 新结构：旧「独立 weapon 升级」逐把保留为 wingTracks，
// 由 toSharedWing 在最终归一化时并入 v13 共享双线；未录入的 {1,1} 起步
function migrateLegacy(raw: LegacySave): SaveData {
  const def = defaultSave()
  const wingUnlocked = { ...def.wingUnlocked }
  const wingTracks = {} as Record<string, { dmg: number; rate: number }>
  if (raw.wingmen) {
    for (const id of WINGMAN_IDS) {
      const w = raw.wingmen[id]
      if (w) wingUnlocked[id] = !!w.unlocked
      wingTracks[id] = {
        dmg: clampLevel(w?.power ?? 1, WING_TRACK_MAX),
        rate: clampLevel(w?.rate ?? 1, WING_RATE_FULL),
      }
    }
  }
  return migrateVersion({
    ...def,
    saveVersion: 1,
    coins: raw.coins ?? 0,
    level: raw.level ?? 1,
    power: raw.power ?? 1,
    rate: raw.rate ?? 1,
    life: raw.life ?? 1,
    cheat: !!raw.cheat,
    autopilot: !!raw.autopilot,
    wingTracks,
    wingUnlocked,
  }, raw.cheatCoins === undefined)
}

function cumulativeCost(level: number, cost: (lv: number) => number): number {
  let total = 0
  for (let lv = 1; lv < Math.max(1, Math.round(level)); lv++) total += cost(lv)
  return total
}

function convertTrack(level: number, oldCost: (lv: number) => number, nextCost: (lv: number) => number): { level: number; remainder: number } {
  let budget = cumulativeCost(level, oldCost)
  let converted = 1
  while (converted < UPGRADE_MAX.power) {
    const cost = nextCost(converted)
    if (budget < cost) break
    budget -= cost
    converted += 1
  }
  return { level: converted, remainder: budget }
}

function migratedCheatCoins(data: LegacySave, missing: boolean): number {
  if (data.cheat && missing) return cheatWalletSize()
  return Math.max(0, data.cheatCoins || 0)
}

function clampLevel(value: number, max: number): number {
  return Math.max(1, Math.min(max, Math.round(Number.isFinite(value) ? value : 1)))
}

// v13（落地 5）：每把独立双轨（wingTracks, v12 过渡）→ 全库一条共享双线（wingPower/wingRate）。
// 合并口径（不缩水）：共享等级 = max(旧共享线等级, 已解锁武器的独立线等级)。
// v1-v11 共享线玩家等级原样保留；v12 独立线玩家把每把最高投入并到共享线，
// 之后升级一次 = 全库 18 把同时 +1（WING_SHARE_COST_MUL 定价，见 config.ts）。
// 2026-09-04 用户定稿：强度线直接对齐原版 → 满级 36（WING_RATE_FULL，
// 原版 fu_num 数据最后一行），历史超限等级按 36 夹取（不退款，与主 rate 轨同口径）。
function toSharedWing(data: LegacySave): SaveData {
  const { wingTracks, wingPower, wingRate, ...rest } = data
  let p = clampLevel(wingPower ?? 1, WING_TRACK_MAX)
  let r = clampLevel(wingRate ?? 1, WING_RATE_FULL)
  if (wingTracks) {
    for (const def of WINGMAN_DEFS) {
      const t = wingTracks[def.id]
      if (t && Number.isFinite(t.dmg)) p = Math.max(p, clampLevel(t.dmg, WING_TRACK_MAX))
      if (t && Number.isFinite(t.rate)) r = Math.max(r, clampLevel(t.rate, WING_RATE_FULL))
    }
  }
  // rest 是 Partial<SaveData>（迁移路径上字段可能缺失/多余），归一化后必填字段
  // 由调用方 normalizeProgress 兜底；类型断言仅在迁移边界内。
  return { ...rest, wingPower: p, wingRate: r } as unknown as SaveData
}

// v9（Phase 7 V4FLASH，spec §1.1 第 6 条）：四条成长线由 100 级硬封顶改为 近似无限成长
// （软增长段 101~2700，config.ts GROWTH_HARD_CAP/GROWTH_LEVEL_MAX）。旧体系 ≤100 的等级
// 逐值无损（硬段公式未变）；"超限退款"规则作废——v7 及更早存档中超过 100 的历史等级
// 在新曲线下是合法软增长等级，直接保留，只按新上限 2700 夹取（不退款、不截断到 100）。
function normalizeProgress(data: LegacySave): SaveData {
  const normalized = toSharedWing(data)
  return {
    ...normalized,
    coins: Math.max(0, normalized.coins || 0),
    power: clampLevel(normalized.power || 1, UPGRADE_MAX.power),
    rate: clampLevel(normalized.rate || 1, UPGRADE_MAX.rate),
    level: clampLevel(normalized.level || 1, 99999),
    life: Math.max(1, Math.min(UPGRADE_MAX.life, Math.round(normalized.life || 1))),
  }
}

// v7：新增双人协作字段（coop/wingPartner），纯增量默认 false/'w2'；
// v10：新增 squadSize（编队规模 2~5，纯增量默认 2）；
// v11：新增 squadRoster（编队全员副武器配置，v11 起允许重复选举，规模上限 10）。
// 编制规则：roster[0] = 玩家机（等于 wingSelected），roster[1..] = AI 搭档机；
// 配置非法的槽位回退到已解锁武器；长度按 squadSize 补齐/截断。
// w18 核弹多人限制（2026-09-08 用户定稿）：同一局至多 1 台机器带核弹。
export const WING_NUKE_ID = 'w18'

// 核弹限位：roster 里第二个及以后的 w18 换成池内其他武器（确定性轮转）。
// pool 为「可出战武器池」；若池里只有核弹（极端异常档）则无法替代，直接保留。
export function nukeLimitedRoster(roster: string[], pool: string[]): string[] {
  const count = roster.filter(id => id === WING_NUKE_ID).length
  if (count <= 1) return roster
  const opts = pool.filter(id => id !== WING_NUKE_ID)
  const fallback = opts.length ? opts : pool
  let kept = false
  return roster.map((id, i) => {
    if (id !== WING_NUKE_ID) return id
    if (!kept) { kept = true; return id }
    return fallback.length ? fallback[i % fallback.length] : id
  })
}

function normalizeCoop(data: SaveData): SaveData {
  const coop = data.coop === true
  const squadSize = Math.max(2, Math.min(10, Math.round(data.squadSize || 2)))
  // 可合法出战的武器池：已解锁；一条未解锁时兜底全库（与新存档一致，墙面解锁）
  const unlockedIds = WINGMAN_IDS.filter(id => data.wingUnlocked[id])
  const pool = unlockedIds.length ? unlockedIds : WINGMAN_IDS
  const leader = pool.indexOf(data.wingSelected) >= 0 ? data.wingSelected : pool[0]
  const pick = (id: string, offset: number): string => {
    if (pool.indexOf(id) >= 0) return id
    return pool[offset % pool.length]
  }
  let roster: string[]
  if (Array.isArray(data.squadRoster) && data.squadRoster.length > 0) {
    // 已有编队：0 号强制同步玩家机武器，其余槽位非法则回退；不足 squadSize 按池轮转补齐
    roster = data.squadRoster.slice(0, squadSize).map((id, i) => (i === 0 ? leader : pick(id, i)))
    while (roster.length < squadSize) roster.push(pool[roster.length % pool.length])
  } else {
    // 老存档无 roster：0 号 = wingSelected，1 号 = wingPartner，其余按池轮转补齐
    roster = [leader]
    roster.push(pick(data.wingPartner, 1))
    while (roster.length < squadSize) roster.push(pool[roster.length % pool.length])
  }
  return {
    ...data, coop, wingSelected: leader, squadSize, squadRoster: nukeLimitedRoster(roster, unlockedIds),
    // v15：席位性格覆盖清洗——只保留 0~9 机位且值合法的项（原型名或 'random'），
    // 其余丢弃走"固定身份"默认线；新档/旧档迁移后自动得到空表，行为等同未配置。
    squadPersonas: sanitizeSquadPersonas(data.squadPersonas),
  }
}

// v15：编队席位性格覆盖的合法化（纯函数，幂等，无迁移开销）。
export function sanitizeSquadPersonas(raw: unknown): Record<number, string> {
  const out: Record<number, string> = {}
  if (!raw || typeof raw !== 'object') return out
  for (const key of Object.keys(raw)) {
    const idx = Number(key)
    const value = (raw as Record<string, unknown>)[key]
    if (!Number.isInteger(idx) || idx < 0 || idx > 9) continue
    if (typeof value === 'string' && isValidPersonaSetting(value)) out[idx] = value
  }
  return out
}

function migrateVersion(data: LegacySave, cheatCoinsMissing = false): SaveData {
  const version = data.saveVersion || 1
  const cheatCoins = migratedCheatCoins(data, cheatCoinsMissing)
  if (version >= SAVE_VERSION) return normalizeCoop(normalizeProgress({ ...data, saveVersion: SAVE_VERSION, cheatCoins }))
  if (version === 13) {
    // v13 → v14（2026-09-08）：副武器库 17→18，新武器「地狱塔」占 w11 位（L110 解锁），
    // 原 w11 泡泡机及后续全部顺延 +10（w11→w12…w17→w18）。存档里与武器 id 挂钩的键
    // （wingUnlocked/wingSelected/wingPartner/squadRoster）按位平移；新 w11 与原 w11
    // 同为 110 位，解锁态直接继承，老玩家无需重新解锁、也不多花费（见
    // reports/HELLTOWER_20260908.md §迁移）。v4..v12 走 migrateWingmen 全表重算，
    // 天然落成新表语义，无需此分支。
    return normalizeCoop(normalizeProgress(migrateWingShift({ ...data, saveVersion: SAVE_VERSION, cheatCoins })))
  }
  if (version >= 4) {
    // v4 → v5：新增 muted 字段；v5 → v6：副武器库重做，解锁表按新定义重算
    return normalizeCoop(normalizeProgress(migrateWingmen({ ...data, saveVersion: SAVE_VERSION, cheatCoins, muted: data.muted ?? false })))
  }
if (version === 3) {
    // 旧 v3 补偿仅剩主武器两轨（副武共享线等级直接保留，不重复现金补偿；
    // v13 起由 toSharedWing 统一合并进共享双线）。
    const compensation = upgradeCost('power', data.power ?? 0) + upgradeCost('rate', data.rate ?? 0)
    return normalizeCoop(normalizeProgress(migrateWingmen({
      ...data,
      saveVersion: SAVE_VERSION,
      cheatCoins,
      coins: Math.max(0, data.coins || 0) + compensation,
    })))
  }
  if (version === 2) {
    return normalizeCoop(normalizeProgress({ ...data, saveVersion: SAVE_VERSION, cheatCoins }))
  }
  const power = convertTrack(data.power ?? 0, lv => legacyUpgradeCost('power', lv), lv => upgradeCost('power', lv))
  const rate = convertTrack(data.rate ?? 0, lv => legacyUpgradeCost('rate', lv), lv => upgradeCost('rate', lv))
  // v13（落地 5）起副武为共享线且价格按全库 18 把合计（原版总价）；老档共享线等级
  // 直保留（Phase 7 口径：历史等级不缩水、不折算、不退款），伤害线只夹 2700、
  // 强度线 2026-09-04 起按 WING_RATE_FULL=36 夹取（直接对齐原版 fu_num 最后数据行），
  // 不用 ×17 新曲线折算（否则按"买得起几级"回算会让老档缩水 17 倍）。
  const wingPower = Math.max(1, Math.round(Number.isFinite(data.wingPower) ? data.wingPower! : 1))
  const wingRate = Math.max(1, Math.min(WING_RATE_FULL, Math.round(Number.isFinite(data.wingRate) ? data.wingRate! : 1)))
  const grant = upgradeCost('power', power.level) + upgradeCost('rate', rate.level)
  return normalizeCoop(normalizeProgress(migrateWingmen({
    ...data,
    saveVersion: SAVE_VERSION,
    cheatCoins,
    coins: Math.max(0, data.coins ?? 0) + power.remainder + rate.remainder + grant,
    power: power.level,
    rate: rate.level,
    wingPower,
    wingRate,
  })))
}

// v6：副武器库整体重做。旧 id 体系作废，解锁状态按当前关卡与新解锁表重算；
// 双线等级迁移由 toSharedWing 在最终归一化时并入共享双线（v13）。
function migrateWingmen(data: LegacySave): SaveData {
  const wingUnlocked = {} as SaveData['wingUnlocked']
  for (const def of WINGMAN_DEFS) {
    wingUnlocked[def.id] = (data.level ?? 1) >= def.unlockLevel
  }
  const selected = data.wingSelected && WINGMAN_IDS.indexOf(data.wingSelected) >= 0 ? data.wingSelected : 'w1'
  return { ...data, wingUnlocked, wingSelected: wingUnlocked[selected] ? selected : 'w1' } as unknown as SaveData
}

// v14（2026-09-08）：副武器库 17→18，武器 id 位平移（w11 泡泡机 → w12 等顺延 +10，
// 新 w11 地狱塔占 110 位）。解锁态按位继承：旧 wN 已解锁 ⇒ 新位已解锁；新 w11 与原
// w11 同为 110 位，解锁态直接继承（老玩家不重复解锁、不扣币）。选中/搭档/编队里的
// id 逐项平移，平移后若选中武器未解锁则回退 w1（与 migrateWingmen 同一口径）。
// 2026-09-08 全解锁修复：旧解锁态仅当「玩家 level 已达到该旧位当期解锁等级」才继承
// （合法旧档必然满足：旧 w11 需 L110、旧 w12 需 L120…旧 w17 需 L170）。若旧档解锁表
// 异常膨胀（历史坏档/测试写档把 18 把全点亮），平移后按新表等级重新核验裁剪，杜绝
// 「L110 存档却 18 把全解锁」；低关玩家武器不凭空赠送，进度到了自然点亮。
const WING_ID_SHIFT: Record<string, string> = {
  w11: 'w12', w12: 'w13', w13: 'w14', w14: 'w15', w15: 'w16', w16: 'w17', w17: 'w18',
}
// 平移反查表：新 wN+1 的来源旧位 = wN（w1..w10/w11 旧位不变）
const WING_ID_UNSHIFT: Record<string, string> = {
  w12: 'w11', w13: 'w12', w14: 'w13', w15: 'w14', w16: 'w15', w17: 'w16', w18: 'w17',
}

function shiftWingId(id: string | undefined | null): string | undefined {
  if (!id) return id ?? undefined
  return WING_ID_SHIFT[id] || id
}

function migrateWingShift(data: LegacySave): SaveData {
  const level = data.level ?? 1
  const old = (data.wingUnlocked || {}) as Record<string, boolean>
  const wingUnlocked = {} as SaveData['wingUnlocked']
  for (const def of WINGMAN_DEFS) {
    // 平移位校验：新 w12..w18 的来源旧位 = 旧 w11..w17（其旧解锁等级 = 110/120…170），
    // 新 w1..w10/w11 位级不变。旧解锁态只有 level 已越过该位旧解锁等级才算合法继承，
    // 否则按未解锁处理（进度到了由页面「按进度自动解锁」重新点亮，不缩水也不白给）。
    const from = WING_ID_UNSHIFT[def.id] ?? def.id
    const slotLevel = from === def.id ? def.unlockLevel : wingmanDef(from).unlockLevel
    wingUnlocked[def.id] = !!old[from] && level >= slotLevel
  }
  const selected = shiftWingId(data.wingSelected) || 'w1'
  const wingPartner = shiftWingId(data.wingPartner)
  const squadRoster = Array.isArray(data.squadRoster)
    ? data.squadRoster.map(id => shiftWingId(id) || 'w1')
    : data.squadRoster
  return {
    ...data,
    wingUnlocked,
    wingSelected: wingUnlocked[selected] ? selected : 'w1',
    wingPartner,
    squadRoster,
  } as SaveData
}

export function loadSave(slot = getCurrentSlot()): SaveData {
  const def = defaultSave()
  try {
    const raw = storageGet(SAVE_PREFIX + slot)
    if (raw && typeof raw === 'object') {
      const data = raw as LegacySave
      // 槽位内是旧结构：按旧结构迁移
      if (data.wingmen && !data.wingUnlocked) {
        return migrateLegacy(data)
      }
      const wingUnlocked = { ...def.wingUnlocked, ...(data.wingUnlocked || {}) }
      // defaultSave 的 squadRoster 是"新档案编队"，不能混进旧存档迁移：
      // 旧存档没显式存 roster 时，v11 迁移应从 wingSelected/wingPartner 重新生成。
      const merged = { ...def, ...data, wingUnlocked }
      if (!Array.isArray((data as Partial<SaveData>).squadRoster)) delete merged.squadRoster
      const migrated = migrateVersion(merged, data.cheatCoins === undefined)
      if ((data.saveVersion || 1) < SAVE_VERSION) storageSet(SAVE_PREFIX + slot, migrated)
      return migrated
    }
    // 旧版本的独立 key 自动迁移到槽位 1（保留早期进度）
    if (slot === 1) {
      const legacy = storageGet(LEGACY_KEY)
      if (legacy && typeof legacy === 'object') {
        const migrated = migrateLegacy(legacy as LegacySave)
        storageSet(SAVE_PREFIX + 1, migrated)
        storageRemove(LEGACY_KEY)
        return migrated
      }
    }
  } catch (e) {
    console.warn('读取存档失败', e)
  }
  return def
}

export function storeSave(save: SaveData, slot = getCurrentSlot()): void {
  try {
    storageSet(SAVE_PREFIX + slot, save)
  } catch (e) {
    console.warn('写入存档失败', e)
  }
}

export function resetSlot(slot: number): void {
  try {
    storageRemove(SAVE_PREFIX + slot)
  } catch (e) {
    console.warn('删除存档失败', e)
  }
}

// 升级退款（2026-09-09 用户功能「重置金钱」）：把玩家在所有成长线上已投入的金币
// 全额折算回当前钱包（cheat 模式退 cheatCoins，否则退 coins），并重置五条线的
// 等级全归 1。副武器解锁状态属于关卡进度（解锁条件是关卡数），不属于消耗 ——
// 不重置。退款口径与升级账单完全一致：主轨/副轨逐级价格逐级累加
// （upgradeCost / wingTrackCost / wingRateTrackCost），生命线按 lifeCost 累加。
export function refundUpgradeValue(save: SaveData): number {
  return cumulativeCost(save.power, lv => upgradeCost('power', lv))
    + cumulativeCost(save.rate, lv => upgradeCost('rate', lv))
    + cumulativeCost(save.wingPower, lv => wingTrackCost(lv))
    + cumulativeCost(save.wingRate, lv => wingRateTrackCost(lv))
    + cumulativeCost(save.life, lv => lifeCost(lv))
}

export function applyRefundUpgrades(save: SaveData): number {
  const refund = refundUpgradeValue(save)
  if (save.cheat) save.cheatCoins += refund
  else save.coins += refund
  save.power = 1
  save.rate = 1
  save.life = 1
  save.wingPower = 1
  save.wingRate = 1
  return refund
}

export function listSlots(): SlotInfo[] {
  const list: SlotInfo[] = []
  for (let slot = 1; slot <= SLOT_COUNT; slot++) {
    let empty = true
    let level = 1
    let coins = 0
    try {
      const raw = storageGet(SAVE_PREFIX + slot)
      if (raw && typeof raw === 'object') {
        empty = false
        level = (raw as Partial<SaveData>).level || 1
        coins = (raw as Partial<SaveData>).coins || 0
      }
    } catch (e) {
      console.warn('读取存档失败', e)
    }
    list.push({ slot, empty, level, coins })
  }
  return list
}
