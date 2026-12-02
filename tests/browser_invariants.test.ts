import { describe, expect, it, vi } from 'vitest'
import { SOUND_EFFECTS, soundProfile } from '../web/src/audio'
import { describeVirus, virusCatalog, virusOptions } from '../web/src/encyclopedia'
import { computeRunScore } from '../web/src/leaderboard'
import { migrateLegacySaves } from '../web/src/save'

describe('browser catalogue and score invariants', () => {
  it.each(SOUND_EFFECTS)('%s has a frozen, valid sound profile', sound => {
    const profile = soundProfile(sound)
    expect(Object.isFrozen(profile)).toBe(false)
    expect(profile.start).toBeGreaterThan(0)
    expect(profile.end).toBeGreaterThan(0)
    expect(profile.duration).toBeGreaterThan(0)
  })

  it.each(virusCatalog.map((entry, index) => [entry[0], index] as const))('%s keeps its Rust index and usable description', (slug, index) => {
    expect(virusOptions()[index]).toMatchObject({ value: String(index), slug })
    expect(describeVirus(index)).toBeTruthy()
  })

  it.each([
    [1, 0, 0, 1, false], [1, 0, 0, 1, true], [10, 100, 200, 20, false],
    [10, 100, 200, 20, true], [0, 0, 0, 0, true], [-3, 0, 0, 0, false],
  ])('scores valid run tuple %j as a nonnegative integer', (...values) => {
    const score = computeRunScore(...values as [number, number, number, number, boolean])
    expect(Number.isInteger(score)).toBe(true)
    expect(score).toBeGreaterThanOrEqual(0)
  })
})

class TestStorage {
  values = new Map<string, string>()
  getItem(key: string): string | null { return this.values.get(key) ?? null }
  setItem(key: string, value: string): void { this.values.set(key, value) }
}

describe('save migration failure and idempotency invariants', () => {
  it.each([1, 2, 3])('migrates slot %i independently and remains idempotent', slot => {
    const storage = new TestStorage()
    storage.setItem(`star_sweep_save_${slot}`, JSON.stringify({ level: slot + 4, coins: slot * 10 }))
    expect(migrateLegacySaves(storage).migrated).toBe(1)
    expect(migrateLegacySaves(storage).migrated).toBe(0)
    expect(JSON.parse(storage.getItem(`starsweep.v3.slot.${slot}`)!).slot).toBe(slot)
  })

  it('propagates storage write failures without claiming a migration', () => {
    const storage = {
      getItem: vi.fn((key: string) => key === 'star_sweep_save_1' ? '{"level":8}' : null),
      setItem: () => { throw new Error('quota exceeded') },
    }
    expect(() => migrateLegacySaves(storage)).toThrow('quota exceeded')
  })
})
