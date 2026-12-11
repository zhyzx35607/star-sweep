import { describe, expect, it } from 'vitest'
import { migrateLegacySaves } from '../web/src/save'

class MemoryStorage {
  private values = new Map<string, string>()
  getItem(key: string): string | null { return this.values.get(key) ?? null }
  setItem(key: string, value: string): void { this.values.set(key, value) }
}

describe('local save migration', () => {
  it('copies old saves into the v3 schema while preserving every source field', () => {
    const storage = new MemoryStorage()
    const legacy = { saveVersion: 16, level: 42, coins: 900, power: 12, rate: 8, wingPower: 5, wingRate: 17, wingUnlocked: { w1: true }, custom: { flag: 'kept' } }
    storage.setItem('star_sweep_slot', '2')
    storage.setItem('star_sweep_save_2', JSON.stringify(legacy))

    expect(migrateLegacySaves(storage)).toEqual({ migrated: 1, activeSlot: 2 })
    const migrated = JSON.parse(storage.getItem('starsweep.v3.slot.2')!)
    expect(migrated).toMatchObject({
      schema: 3, slot: 2, level: 42, credits: 900,
      progression: { mainPower: 12, mainRate: 8, wingPower: 5, wingRate: 17 },
      legacy,
    })
    expect(storage.getItem('star_sweep_save_2')).toBe(JSON.stringify(legacy))
  })

  it('migrates the first virus-hunter slot once and ignores malformed records', () => {
    const storage = new MemoryStorage()
    storage.setItem('virus_hunter_save_1', JSON.stringify({ level: 9, coins: 20 }))
    storage.setItem('star_sweep_save_2', '{invalid')
    expect(migrateLegacySaves(storage).migrated).toBe(1)
    expect(migrateLegacySaves(storage).migrated).toBe(0)
    expect(JSON.parse(storage.getItem('starsweep.v3.slot.1')!).level).toBe(9)
  })

  it('migrates numbered virus-hunter saves into their matching slots', () => {
    const storage = new MemoryStorage()
    storage.setItem('virus_hunter_save_2', JSON.stringify({ level: 12, coins: 240 }))
    storage.setItem('virus_hunter_save_3', JSON.stringify({ level: 19, coins: 760 }))

    expect(migrateLegacySaves(storage)).toEqual({ migrated: 2, activeSlot: 1 })
    expect(JSON.parse(storage.getItem('starsweep.v3.slot.2')!)).toMatchObject({ slot: 2, level: 12, credits: 240 })
    expect(JSON.parse(storage.getItem('starsweep.v3.slot.3')!)).toMatchObject({ slot: 3, level: 19, credits: 760 })
  })

  it.each(['0', '-2', '4', '1.5', 'nope', ''])('falls back to slot 1 for invalid active slot pointer %j', pointer => {
    const storage = new MemoryStorage()
    storage.setItem('star_sweep_slot', pointer)
    expect(migrateLegacySaves(storage).activeSlot).toBe(1)
  })

  it('accepts the full active slot range and migrates all legacy slots independently', () => {
    const storage = new MemoryStorage()
    storage.setItem('star_sweep_slot', '3')
    for (let slot = 1; slot <= 3; slot++) storage.setItem(`star_sweep_save_${slot}`, JSON.stringify({ level: slot }))
    expect(migrateLegacySaves(storage)).toEqual({ migrated: 3, activeSlot: 3 })
    for (let slot = 1; slot <= 3; slot++) {
      expect(JSON.parse(storage.getItem(`starsweep.v3.slot.${slot}`)!).slot).toBe(slot)
    }
  })

  it('does not overwrite an existing v3 slot and prefers a valid numbered legacy save', () => {
    const storage = new MemoryStorage()
    storage.setItem('starsweep.v3.slot.1', '{already migrated}')
    storage.setItem('virus_hunter_save_1', JSON.stringify({ level: 7 }))
    storage.setItem('star_sweep_save_1', JSON.stringify({ level: 12 }))
    expect(migrateLegacySaves(storage).migrated).toBe(0)
    expect(storage.getItem('starsweep.v3.slot.1')).toBe('{already migrated}')
    storage.setItem('star_sweep_save_1', JSON.stringify({ level: 12 }))
    expect(migrateLegacySaves(storage).migrated).toBe(0)
  })

  it('uses the single-save fallback when a numbered save is malformed', () => {
    const storage = new MemoryStorage()
    storage.setItem('star_sweep_save_1', '[]')
    storage.setItem('virus_hunter_save_1', JSON.stringify({ level: 22 }))
    expect(migrateLegacySaves(storage).migrated).toBe(1)
    expect(JSON.parse(storage.getItem('starsweep.v3.slot.1')!).level).toBe(22)
  })

  it('normalizes invalid progression values and handles nested progression', () => {
    const storage = new MemoryStorage()
    storage.setItem('star_sweep_save_1', JSON.stringify({ level: -4, coins: 2.9, power: 99, progression: { power: 3.8, rate: 0, wingPower: -2, wingRate: 'fast' } }))
    migrateLegacySaves(storage)
    expect(JSON.parse(storage.getItem('starsweep.v3.slot.1')!)).toMatchObject({
      level: 1, credits: 2, progression: { mainPower: 3, mainRate: 1, wingPower: 1, wingRate: 1 },
    })
  })

  it.each(['null', '[]', '"save"', '5', '{broken'])('ignores non-record legacy payload %s', raw => {
    const storage = new MemoryStorage()
    storage.setItem('star_sweep_save_1', raw)
    expect(migrateLegacySaves(storage).migrated).toBe(0)
    expect(storage.getItem('starsweep.v3.slot.1')).toBeNull()
  })
})
