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

  it('migrates the v1 single-save key once and ignores malformed records', () => {
    const storage = new MemoryStorage()
    storage.setItem('virus_hunter_save_1', JSON.stringify({ level: 9, coins: 20 }))
    storage.setItem('star_sweep_save_2', '{invalid')
    expect(migrateLegacySaves(storage).migrated).toBe(1)
    expect(migrateLegacySaves(storage).migrated).toBe(0)
    expect(JSON.parse(storage.getItem('starsweep.v3.slot.1')!).level).toBe(9)
  })
})
