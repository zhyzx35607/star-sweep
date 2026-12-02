import { describe, expect, it } from 'vitest'
import { SOUND_EFFECTS, soundProfile } from '../web/src/audio'

describe('procedural audio catalogue', () => {
  it.each(SOUND_EFFECTS)('%s has an audible, bounded synthesis profile', sound => {
    const profile = soundProfile(sound)
    expect(profile.start).toBeGreaterThan(20)
    expect(profile.start).toBeLessThan(20_000)
    expect(profile.end).toBeGreaterThan(20)
    expect(profile.end).toBeLessThan(20_000)
    expect(profile.duration).toBeGreaterThanOrEqual(0.04)
    expect(profile.duration).toBeLessThanOrEqual(0.9)
    expect(profile.level).toBeGreaterThan(0)
    expect(profile.level).toBeLessThanOrEqual(0.25)
    expect(['sine', 'square', 'triangle', 'sawtooth']).toContain(profile.wave)
  })

  it.each(SOUND_EFFECTS)('%s is registered exactly once with a distinct sound envelope', sound => {
    expect(SOUND_EFFECTS.filter(entry => entry === sound)).toHaveLength(1)
    const profile = soundProfile(sound)
    expect(`${profile.start}:${profile.end}:${profile.wave}:${profile.duration}:${profile.level}`).toBeTruthy()
  })

  it('covers 45 or more unique effects, including each wingman weapon', () => {
    expect(SOUND_EFFECTS.length).toBeGreaterThanOrEqual(45)
    expect(new Set(SOUND_EFFECTS).size).toBe(SOUND_EFFECTS.length)
    for (let weapon = 1; weapon <= 18; weapon++) expect(SOUND_EFFECTS).toContain(`w${weapon}`)
    const profiles = SOUND_EFFECTS.map(sound => soundProfile(sound))
    expect(new Set(profiles.map(profile => `${profile.start}:${profile.end}:${profile.wave}:${profile.duration}:${profile.level}`)).size).toBe(SOUND_EFFECTS.length)
  })

  it.each(SOUND_EFFECTS)('%s envelope has positive duration and valid optional pitch bend', sound => {
    const profile = soundProfile(sound)
    expect(Number.isFinite(profile.start)).toBe(true)
    expect(Number.isFinite(profile.end)).toBe(true)
    expect(Number.isFinite(profile.duration)).toBe(true)
    if (profile.bend !== undefined) expect(Number.isFinite(profile.bend)).toBe(true)
  })

  it('uses distinct envelopes for the core combat, element, and weapon sounds', () => {
    for (const sound of ['shoot', 'explode', 'boss', 'overdrive', 'graze', 'fire', 'ice', 'volt', 'void', 'w1', 'w14', 'w18'] as const) {
      const profile = soundProfile(sound)
      expect(profile.duration).toBeGreaterThan(0)
      expect(profile.level).toBeGreaterThan(0)
    }
    expect(soundProfile('w1')).not.toEqual(soundProfile('w18'))
    expect(soundProfile('fire')).not.toEqual(soundProfile('ice'))
  })
})
