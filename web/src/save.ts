export type StoragePort = Pick<Storage, 'getItem' | 'setItem'>

export interface PlayerSaveV3 {
  schema: 3
  slot: number
  level: number
  credits: number
  progression: {
    mainPower: number
    mainRate: number
    wingPower: number
    wingRate: number
  }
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

function migrateRecord(slot: number, legacy: Record<string, unknown>): PlayerSaveV3 {
  const progression = legacy.progression !== null && typeof legacy.progression === 'object'
    ? legacy.progression as Record<string, unknown>
    : legacy
  return {
    schema: 3,
    slot,
    level: positiveInt(legacy.level, 1),
    credits: nonnegativeInt(legacy.coins),
    progression: {
      mainPower: positiveInt(progression.power, 1),
      mainRate: positiveInt(progression.rate, 1),
      wingPower: positiveInt(progression.wingPower, 1),
      wingRate: positiveInt(progression.wingRate, 1),
    },
    // Preserve the complete source object, including fields unknown to this client.
    legacy: { ...legacy },
  }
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
