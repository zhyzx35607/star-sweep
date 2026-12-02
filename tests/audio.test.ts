import { describe, expect, it } from 'vitest'
import { SOUND_EFFECTS, soundProfile } from '../web/src/audio'

describe('procedural audio catalogue', () => {
  it('contains distinct synthesis profiles for every effect and all 18 wingmen', () => {
    expect(SOUND_EFFECTS.length).toBeGreaterThanOrEqual(45)
    expect(new Set(SOUND_EFFECTS).size).toBe(SOUND_EFFECTS.length)
    for (let weapon = 1; weapon <= 18; weapon++) {
      expect(SOUND_EFFECTS).toContain(`w${weapon}`)
    }
    const profiles = SOUND_EFFECTS.map(sound => soundProfile(sound))
    expect(new Set(profiles.map(profile => `${profile.start}:${profile.end}:${profile.wave}:${profile.duration}:${profile.level}`)).size).toBe(SOUND_EFFECTS.length)
  })
})
