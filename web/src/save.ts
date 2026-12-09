export type StoragePort = Pick<Storage, 'getItem' | 'setItem'>

export interface PlayerSaveV3 {
  schema: 3
  slot: number
  level: number
  credits: number
  creditsExact: string
  progression: {
    mainPower: number
    mainRate: number
    wingPower: number
    wingRate: number
  }
  techMask: number
  prestige: number
  starCoreShards: string
  campaignCompleted: boolean
  achievements: string
  encyclopedia: string
  legacy: Record<string, unknown>
}

const TARGET_PREFIX = 'starsweep.v3.slot.'
const LEGACY_SLOT_PREFIX = 'star_sweep_save_'
const LEGACY_SINGLE_KEY = 'virus_hunter_save_1'
const SLOT_POINTER = 'star_sweep_slot'

function parseRecord(raw: string | null): Record<string, unknown> | null {
  if (raw === null) return null
  try {
    const value: unknown = JSON.parse(raw)
    return value !== null && typeof value === 'object' && !Array.isArray(value)
      ? value as Record<string, unknown>
      : null
  } catch {
    return null
  }
}

function positiveInt(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.max(1, Math.floor(value)) : fallback
}

function nonnegativeInt(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.max(0, Math.floor(value)) : 0
}

function boundedInt(value: unknown, fallback: number, maximum: number): number {
  return Math.min(maximum, positiveInt(value, fallback))
}

function boundedNonnegativeInt(value: unknown, maximum: number): number {
  return Math.min(maximum, nonnegativeInt(value))
}

function decimalInt(value: unknown, fallback: string): string {
  const maximum = 18_446_744_073_709_551_615n
  if (typeof value === 'string' && /^\d+$/.test(value)) return (BigInt(value) > maximum ? maximum : BigInt(value)).toString()
  if (typeof value === 'number' && Number.isSafeInteger(value) && value >= 0) return String(value)
  return fallback
}

function progressionRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {}
}

function migrateRecord(slot: number, legacy: Record<string, unknown>): PlayerSaveV3 {
  const progression = legacy.progression !== null && typeof legacy.progression === 'object'
    ? legacy.progression as Record<string, unknown>
    : legacy
  const credits = nonnegativeInt(legacy.credits ?? legacy.coins)
  return {
    schema: 3,
    slot,
    level: boundedInt(legacy.level, 1, 300),
    credits,
    creditsExact: decimalInt(legacy.creditsExact, String(credits)),
    progression: {
      mainPower: boundedInt(progression.mainPower ?? progression.power, 1, 2_700),
      mainRate: boundedInt(progression.mainRate ?? progression.rate, 1, 120),
      wingPower: boundedInt(progression.wingPower, 1, 2_700),
      wingRate: boundedInt(progression.wingRate, 1, 36),
    },
    techMask: boundedNonnegativeInt(legacy.techMask, 0x00ff_ffff),
    prestige: nonnegativeInt(legacy.prestige) > 20 ? 20 : nonnegativeInt(legacy.prestige),
    starCoreShards: decimalInt(legacy.starCoreShards, '0'),
    campaignCompleted: legacy.campaignCompleted === true,
    achievements: decimalInt(legacy.achievements, '0'),
    encyclopedia: decimalInt(legacy.encyclopedia, '0'),
    // Preserve the complete source object, including fields unknown to this client.
    legacy: { ...legacy },
  }
}

function normalizeSave(slot: number, record: Record<string, unknown>): PlayerSaveV3 {
  const migrated = migrateRecord(slot, record)
  const progression = progressionRecord(record.progression)
  const credits = nonnegativeInt(record.credits)
  return {
    ...migrated,
    credits,
    creditsExact: decimalInt(record.creditsExact, String(credits)),
    progression: {
      mainPower: boundedInt(progression.mainPower, migrated.progression.mainPower, 2_700),
      mainRate: boundedInt(progression.mainRate, migrated.progression.mainRate, 120),
      wingPower: boundedInt(progression.wingPower, migrated.progression.wingPower, 2_700),
      wingRate: boundedInt(progression.wingRate, migrated.progression.wingRate, 36),
    },
    techMask: Math.max(0, Math.min(0x00ff_ffff, nonnegativeInt(record.techMask))),
    prestige: Math.min(20, nonnegativeInt(record.prestige)),
    starCoreShards: decimalInt(record.starCoreShards, '0'),
    campaignCompleted: record.campaignCompleted === true,
    achievements: decimalInt(record.achievements, '0'),
    encyclopedia: decimalInt(record.encyclopedia, '0'),
    legacy: progressionRecord(record.legacy),
  }
}

export function defaultPlayerSave(slot = 1): PlayerSaveV3 {
  return normalizeSave(slot, {
    schema: 3,
    slot,
    level: 1,
    credits: 0,
    progression: { mainPower: 1, mainRate: 8, wingPower: 1, wingRate: 1 },
  })
}

export function loadPlayerSave(storage: StoragePort, slot: number): PlayerSaveV3 {
  if (!Number.isInteger(slot) || slot < 1 || slot > 3) return defaultPlayerSave()
  const record = parseRecord(storage.getItem(`${TARGET_PREFIX}${slot}`))
  if (!record || record.schema !== 3) return defaultPlayerSave(slot)
  return normalizeSave(slot, record)
}

export function savePlayerSave(storage: StoragePort, value: PlayerSaveV3): PlayerSaveV3 {
  if (!Number.isInteger(value.slot) || value.slot < 1 || value.slot > 3) {
    throw new RangeError('Save slot must be between 1 and 3')
  }
  const save = normalizeSave(value.slot, value as unknown as Record<string, unknown>)
  storage.setItem(`${TARGET_PREFIX}${save.slot}`, JSON.stringify(save))
  storage.setItem(SLOT_POINTER, String(save.slot))
  return save
}

/** Idempotently copies v1/v2 local saves into the v3 namespace without discarding source data. */
export function migrateLegacySaves(storage: StoragePort): { migrated: number; activeSlot: number } {
  const pointer = Number(storage.getItem(SLOT_POINTER))
  const activeSlot = Number.isInteger(pointer) && pointer >= 1 && pointer <= 3 ? pointer : 1
  const single = parseRecord(storage.getItem(LEGACY_SINGLE_KEY))
  let migrated = 0

  for (let slot = 1; slot <= 3; slot++) {
    const targetKey = `${TARGET_PREFIX}${slot}`
    if (storage.getItem(targetKey) !== null) continue
    const source = parseRecord(storage.getItem(`${LEGACY_SLOT_PREFIX}${slot}`)) ?? (slot === 1 ? single : null)
    if (!source) continue
    storage.setItem(targetKey, JSON.stringify(migrateRecord(slot, source)))
    migrated++
  }

  return { migrated, activeSlot }
}
