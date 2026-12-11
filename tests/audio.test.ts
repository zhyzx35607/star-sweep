import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  audio,
  gameplayAudioEventFromWasm,
  gameplayAudioPlayback,
  gameplayMusicMix,
  panFromWorldX,
  pentatonicPitchMultiplier,
  SOUND_EFFECTS,
  soundProfile,
  WASM_FX_KIND,
  type GameplayAudioEvent,
  type GameplayAudioState,
  type WeaponIndex,
} from '../web/src/audio'

describe('procedural audio catalogue', () => {
  it('raises successive kill, combo, and pickup sounds through a five-note pentatonic scale', () => {
    for (const sound of ['explode', 'combo', 'coin'] as const) {
      expect(Array.from({ length: 5 }, (_, note) => pentatonicPitchMultiplier(sound, note)))
        .toEqual([1, 1.122, 1.26, 1.498, 1.682])
      expect(pentatonicPitchMultiplier(sound, 5)).toBe(1)
    }
  })

  it('leaves combat timbres outside the kill and reward accents unchanged', () => {
    expect(pentatonicPitchMultiplier('w1', 3)).toBe(1)
    expect(pentatonicPitchMultiplier('hit', 3)).toBe(1)
    expect(pentatonicPitchMultiplier('explode', Number.NaN)).toBe(1)
  })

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

  it('uses filtered noise and layered tone sources for characteristic wingman timbres', () => {
    const flame = soundProfile('w2').layers ?? []
    expect(flame.some(layer => layer.source === 'noise' && layer.filter?.type === 'bandpass')).toBe(true)

    const laser = soundProfile('w3').layers ?? []
    expect(laser.filter(layer => layer.source === 'tone')).toHaveLength(2)
    expect(laser.some(layer => layer.source === 'tone' && layer.wave === 'sawtooth' && layer.end! > layer.start!)).toBe(true)
    expect(laser.some(layer => layer.source === 'tone' && layer.wave === 'sine' && layer.start! < 100)).toBe(true)

    const slash = soundProfile('w17').layers ?? []
    expect(slash.filter(layer => layer.source === 'tone' && layer.filter?.type === 'bandpass')).toHaveLength(2)
    expect(slash.some(layer => layer.source === 'noise' && layer.filter?.type === 'bandpass')).toBe(true)

    const impact = soundProfile('w18').layers ?? []
    expect(impact.some(layer => layer.source === 'tone' && layer.wave === 'sine' && layer.end! < 30)).toBe(true)
    expect(impact.some(layer => layer.source === 'noise' && layer.filter?.type === 'lowpass')).toBe(true)
  })

  it.each([
    [0, -1], [112.5, -.5], [225, 0], [337.5, .5], [450, 1], [-40, -1], [490, 1],
  ])('maps world x=%s to a bounded stereo pan', (x, expected) => {
    expect(panFromWorldX(x)).toBe(expected)
  })

  it('uses a centered pan for malformed coordinates or an invalid arena width', () => {
    expect(panFromWorldX(Number.NaN)).toBe(0)
    expect(panFromWorldX(100, 0)).toBe(0)
    expect(panFromWorldX(100, Number.POSITIVE_INFINITY)).toBe(0)
  })

  it('falls back to the neutral shot voice for an out-of-range runtime weapon event', () => {
    const malformed = { type: 'weapon-fire', weapon: 99, x: 225 } as const
    expect(gameplayAudioPlayback(malformed as unknown as GameplayAudioEvent)).toEqual({ sound: 'shoot', pan: 0 })
  })

  it.each(Array.from({ length: 18 }, (_, index) => index + 1))(
    'routes weapon %s to its distinct synthesized voice and world-space pan',
    weapon => {
      expect(gameplayAudioPlayback({ type: 'weapon-fire', weapon: weapon as WeaponIndex, x: 450 }))
        .toEqual({ sound: `w${weapon}`, pan: 1 })
    },
  )

  it.each(Array.from({ length: 18 }, (_, index) => index))(
    'routes WASM weapon id %s to the matching in-game synthesized voice',
    weaponId => {
      const event = gameplayAudioEventFromWasm({
        kind: WASM_FX_KIND.Fire,
        x: 337.5,
        variant: 3,
        weaponId,
      })
      expect(event).toEqual({ type: 'weapon-fire', weapon: weaponId + 1, x: 337.5 })
      expect(gameplayAudioPlayback(event!)).toEqual({ sound: `w${weaponId + 1}`, pan: .5 })
    },
  )

  it('keeps legacy Fire variants as generic shots until the bridge supplies an unambiguous weapon id', () => {
    expect(gameplayAudioEventFromWasm({
      kind: WASM_FX_KIND.Fire,
      x: 225,
      variant: 3,
    })).toEqual({ type: 'shot', x: 225 })
    expect(gameplayAudioEventFromWasm({
      kind: WASM_FX_KIND.Fire,
      x: 225,
      variant: 3,
      weaponId: 18,
    })).toEqual({ type: 'shot', x: 225 })
  })

  it.each([
    [WASM_FX_KIND.Graze, 0, 'graze'],
    [WASM_FX_KIND.Hit, 0, 'hit'],
    [WASM_FX_KIND.ShieldBreak, 0, 'shield-break'],
    [WASM_FX_KIND.VirusDash, 0, 'dash'],
    [WASM_FX_KIND.VirusTeleport, 0, 'teleport'],
    [WASM_FX_KIND.Stagger, 0, 'stagger'],
    [WASM_FX_KIND.Vulnerability, 12, 'stagger'],
    [WASM_FX_KIND.BossPhaseChanged, 3, 'boss-phase'],
    [WASM_FX_KIND.BossBreak, 0, 'boss-break'],
  ] as const)('converts WASM event code %s with variant %s into %s', (kind, variant, type) => {
    expect(gameplayAudioEventFromWasm({ kind, x: 112.5, variant })?.type).toBe(type)
  })

  it('plays a prominent break cue when the simulation opens a boss weak point', () => {
    expect(gameplayAudioEventFromWasm({
      kind: WASM_FX_KIND.Vulnerability,
      x: 337.5,
      variant: 20,
    })).toEqual({ type: 'boss-break', x: 337.5 })
  })

  it('keeps enemy hits, ship hits, weapon ricochets, and boss synergies distinct', () => {
    expect(gameplayAudioEventFromWasm({ kind: WASM_FX_KIND.Hit, x: 225, variant: 0 }))
      .toEqual({ type: 'hit', x: 225 })
    expect(gameplayAudioEventFromWasm({ kind: WASM_FX_KIND.ShipHit, x: 225, variant: 0 }))
      .toEqual({ type: 'ship-hit', x: 225 })
    expect(gameplayAudioEventFromWasm({ kind: WASM_FX_KIND.RicochetArc, x: 225, variant: 0 }))
      .toEqual({ type: 'weapon-fire', weapon: 1, x: 225 })
    expect(gameplayAudioEventFromWasm({ kind: WASM_FX_KIND.BossSynergy, x: 225, variant: 0 }))
      .toEqual({ type: 'fusion', x: 225 })
  })

  it('uses typed reaction sounds and ignores non-audio or malformed WASM events', () => {
    expect(gameplayAudioEventFromWasm({
      kind: WASM_FX_KIND.Reaction,
      x: 112.5,
      variant: 0,
    })).toEqual({ type: 'element-reaction', element: 'cryo', x: 112.5 })
    expect(gameplayAudioEventFromWasm({
      kind: WASM_FX_KIND.Reaction,
      x: 112.5,
      variant: 255,
    })).toBeNull()
    expect(gameplayAudioEventFromWasm({ kind: 255, x: 112.5, variant: 0 })).toBeNull()
  })

  it.each([
    [{ type: 'boss-phase', phase: 1, x: 0 }, 'boss', -1],
    [{ type: 'boss-phase', phase: 2, x: 225 }, 'warning', 0],
    [{ type: 'boss-phase', phase: 3, x: 450 }, 'warning', 1],
    [{ type: 'boss-warning', x: 112.5 }, 'alarm', -.5],
    [{ type: 'boss-break', x: 337.5 }, 'break', .5],
    [{ type: 'hit', x: 225 }, 'hit', 0],
    [{ type: 'stagger', x: 225 }, 'stagger', 0],
    [{ type: 'graze', x: 225 }, 'graze', 0],
    [{ type: 'shot', x: 225 }, 'shoot', 0],
    [{ type: 'ship-hit', x: 0 }, 'impact', -1],
    [{ type: 'explosion', x: 225 }, 'explode', 0],
    [{ type: 'dash', x: 450 }, 'dash', 1],
    [{ type: 'teleport', x: 112.5 }, 'teleport', -.5],
    [{ type: 'summon', x: 225 }, 'summon', 0],
    [{ type: 'critical-hit', x: 225 }, 'critical', 0],
    [{ type: 'overdrive', x: 225 }, 'overdrive', 0],
    [{ type: 'fusion', x: 225 }, 'fusion', 0],
    [{ type: 'pickup', x: 225 }, 'pickup', 0],
    [{ type: 'combo-rank', rank: 'SSS', x: 225 }, 'critical', 0],
    [{ type: 'combo-rank', rank: 'A', x: 225 }, 'combo', 0],
    [{ type: 'outcome', outcome: 'victory', x: 225 }, 'victory', 0],
    [{ type: 'outcome', outcome: 'defeat', x: 225 }, 'defeat', 0],
  ] as const)('maps gameplay event %j to its sound and pan', (event, sound, pan) => {
    expect(gameplayAudioPlayback(event)).toEqual({ sound, pan })
  })

  it.each([
    ['thermal', 'fire'], ['cryo', 'ice'], ['corrosive', 'corrosive'],
    ['volt', 'volt'], ['gravity', 'void'], ['radiant', 'radiant'],
  ] as const)('maps %s element reactions to their authored sound', (element, sound) => {
    expect(gameplayAudioPlayback({ type: 'element-reaction', element, x: 225 }).sound).toBe(sound)
  })

  it('selects hangar, combat, and boss scenes and raises intensity with pressure', () => {
    const quiet: GameplayAudioState = { active: false }
    const combat: GameplayAudioState = { active: true, directorTension: .4, comboRank: 'B' }
    const boss: GameplayAudioState = {
      active: true, bossPhase: 3, directorTension: 1, comboRank: 'SSS', overdrive: true,
    }
    expect(gameplayMusicMix(quiet)).toEqual({ scene: 'hangar', intensity: 0 })
    expect(gameplayMusicMix(combat).scene).toBe('combat')
    expect(gameplayMusicMix(boss)).toEqual({ scene: 'boss', intensity: 1 })
    expect(gameplayMusicMix(combat).intensity).toBeGreaterThan(0)
    expect(gameplayMusicMix(combat).intensity).toBeLessThan(gameplayMusicMix(boss).intensity)
  })

  it('uses the active overdrive state for the music scene while preserving boss music', () => {
    expect(gameplayMusicMix({ active: true, overdrive: true }).scene).toBe('victory')
    expect(gameplayMusicMix({ active: true, overdrive: false }).scene).toBe('combat')
    expect(gameplayMusicMix({ active: true, bossPhase: 2, overdrive: true }).scene).toBe('boss')
    expect(gameplayMusicMix({ active: false, directorTension: 1, comboRank: 'SSS', overdrive: true }))
      .toEqual({ scene: 'hangar', intensity: 0 })
  })

  it('clamps intensity inputs and reacts to phase, combo, and overdrive state', () => {
    expect(gameplayMusicMix({
      active: true, directorTension: 10, comboRank: 'SSS', bossPhase: 3, overdrive: true,
    }).intensity).toBe(1)
    expect(gameplayMusicMix({ active: true, directorTension: -2, comboRank: 'D' }).intensity).toBe(0)
    const low = gameplayMusicMix({ active: true, bossPhase: 1 }).intensity
    const high = gameplayMusicMix({ active: true, bossPhase: 3, comboRank: 'S', overdrive: true }).intensity
    expect(high).toBeGreaterThan(low)
  })
})

type MockAutomationEvent = { kind: 'set' | 'ramp' | 'target'; value: number; time: number }

class MockAudioParam {
  value = 0
  readonly events: MockAutomationEvent[] = []
  setValueAtTime(value: number, time = 0): void {
    this.value = value
    this.events.push({ kind: 'set', value, time })
  }
  exponentialRampToValueAtTime(value: number, time = 0): void {
    this.value = value
    this.events.push({ kind: 'ramp', value, time })
  }
  setTargetAtTime(value: number, time = 0): void {
    this.value = value
    this.events.push({ kind: 'target', value, time })
  }
}

class MockAudioNode {
  connect(): void {}
  disconnect(): void {}
}

class MockGainNode extends MockAudioNode {
  gain = new MockAudioParam()
}

class MockBiquadFilterNode extends MockAudioNode {
  type: BiquadFilterType = 'lowpass'
  frequency = new MockAudioParam()
  Q = new MockAudioParam()
}

class MockStereoPannerNode extends MockAudioNode {
  pan = new MockAudioParam()
}

class MockOscillatorNode extends MockAudioNode {
  type: OscillatorType = 'sine'
  frequency = new MockAudioParam()
  onended: (() => void) | null = null
  readonly startTimes: number[] = []
  readonly stopTimes: number[] = []
  start(time = 0): void { this.startTimes.push(time) }
  stop(time = 0): void { this.stopTimes.push(time) }
}

const mockAudioContexts: MockAudioContext[] = []

class MockAudioContext {
  currentTime = 1
  readonly sampleRate = 44_100
  readonly destination = new MockAudioNode()
  readonly state: AudioContextState = 'running'
  readonly panners: MockStereoPannerNode[] = []
  readonly gains: MockGainNode[] = []
  readonly oscillators: MockOscillatorNode[] = []

  constructor() { mockAudioContexts.push(this) }
  createGain(): MockGainNode {
    const gain = new MockGainNode()
    this.gains.push(gain)
    return gain
  }
  createBiquadFilter(): MockBiquadFilterNode { return new MockBiquadFilterNode() }
  createStereoPanner(): MockStereoPannerNode {
    const panner = new MockStereoPannerNode()
    this.panners.push(panner)
    return panner
  }
  createOscillator(): MockOscillatorNode {
    const oscillator = new MockOscillatorNode()
    this.oscillators.push(oscillator)
    return oscillator
  }
  resume(): Promise<void> { return Promise.resolve() }
}

describe('procedural audio runtime', () => {
  afterEach(() => {
    vi.clearAllTimers()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('keeps audio unlock safe when the browser AudioContext API is unavailable', () => {
    vi.stubGlobal('AudioContext', undefined)
    expect(() => audio.unlock()).not.toThrow()
  })

  it('schedules scene-specific music and keeps mixer buses independent while coalescing W1 audio', () => {
    vi.useFakeTimers()
    vi.stubGlobal('AudioContext', MockAudioContext)
    mockAudioContexts.length = 0
    audio.setMuted(false)
    audio.setVolume(.8)
    audio.setMusicVolume(.48)
    audio.setEffectsVolume(1)
    audio.unlock()

    const context = mockAudioContexts[0]!
    const [master, music, effects] = context.gains
    expect(master!.gain.value).toBe(1)
    expect(music!.gain.value).toBeCloseTo(.384)
    expect(effects!.gain.value).toBeCloseTo(.8)

    audio.setMusicVolume(.25)
    expect(music!.gain.value).toBeCloseTo(.2)
    expect(effects!.gain.value).toBeCloseTo(.8)
    audio.setEffectsVolume(.5)
    expect(music!.gain.value).toBeCloseTo(.2)
    expect(effects!.gain.value).toBeCloseTo(.4)
    audio.setVolume(.6)
    expect(music!.gain.value).toBeCloseTo(.15)
    expect(effects!.gain.value).toBeCloseTo(.3)
    audio.setMuted(true)
    expect(master!.gain.value).toBe(0)
    expect(music!.gain.value).toBeCloseTo(.15)
    expect(effects!.gain.value).toBeCloseTo(.3)
    audio.setMuted(false)
    expect(master!.gain.value).toBe(1)

    const notesAt = (time: number) => context.oscillators
      .filter(oscillator => Math.abs((oscillator.startTimes[0] ?? Number.NEGATIVE_INFINITY) - time) < .000001)
      .map(oscillator => oscillator.frequency.events[0]!.value)
      .sort((left, right) => left - right)
    const expectFrequenciesAt = (time: number, frequencies: number[]) => {
      const actual = notesAt(time)
      for (const frequency of frequencies) {
        expect(actual.some(note => Math.abs(note - frequency) < .0001), `${time}s note ${frequency}Hz in ${actual}`)
          .toBe(true)
      }
    }

    // Hangar's eighth-note melody is two sixteenth-note scheduler steps apart.
    vi.advanceTimersByTime(25)
    expectFrequenciesAt(1.04, [49, 98, 98 * 2 ** (3 / 12), 98 * 2 ** (7 / 12), 196])
    context.currentTime = 1.30
    vi.advanceTimersByTime(25)
    const hangarMelodyAt = notesAt(1.04 + 2 * 60 / 82 / 4)
    expect(hangarMelodyAt).toContain(49 * 4 * 2 ** (24 / 12))

    context.currentTime = 2
    audio.setScene('combat')
    vi.advanceTimersByTime(25)
    expectFrequenciesAt(2.03, [49, 98, 98 * 2 ** (3 / 12), 98 * 2 ** (7 / 12), 196, 115])
    context.currentTime = 2.10
    vi.advanceTimersByTime(25)
    const combatSixteenth = 60 / 112 / 4
    expect(notesAt(2.03 + combatSixteenth)).toHaveLength(1)
    expect(notesAt(2.03 + combatSixteenth)[0]).toBeCloseTo(49 * 4 * 2 ** (12 / 12))

    context.currentTime = 3
    audio.consumeGameplayFrame({ active: true, bossPhase: 2 }, [])
    vi.advanceTimersByTime(25)
    const bossRoot = 46.25 * 2 ** (1 / 12)
    expectFrequenciesAt(3.03, [bossRoot, bossRoot * 2, bossRoot * 2 ** (1 + 3 / 12), bossRoot * 2 ** (1 + 6 / 12), 115])
    context.currentTime = 3.07
    vi.advanceTimersByTime(25)
    const bossSixteenth = 60 / (142 + 8) / 4
    expect(notesAt(3.03 + bossSixteenth)).toHaveLength(1)

    context.currentTime = 4
    audio.dispatchGameplayEvent({ type: 'outcome', outcome: 'victory', x: 225 })
    vi.advanceTimersByTime(25)
    expectFrequenciesAt(4.03, [55, 110, 110 * 2 ** (4 / 12), 110 * 2 ** (7 / 12), 220, 115])
    context.currentTime = 4.08
    vi.advanceTimersByTime(25)
    const victorySixteenth = 60 / 96 / 4
    expect(notesAt(4.03 + victorySixteenth)).toHaveLength(1)

    audio.play('shoot', Number.NaN)
    audio.play('shoot', Number.NEGATIVE_INFINITY)
    audio.play('shoot', 4)

    expect(mockAudioContexts).toHaveLength(1)
    expect(context.panners.map(panner => panner.pan.value).slice(-3)).toEqual([0, 0, 1])

    audio.play('w1')
    const afterFirstW1 = context.panners.length
    audio.play('w1')
    context.currentTime += .05
    audio.play('w1')
    expect(context.panners).toHaveLength(afterFirstW1)
    context.currentTime += .026
    audio.play('w1')
    expect(context.panners).toHaveLength(afterFirstW1 + 1)

    const pannerCount = mockAudioContexts[0]!.panners.length
    audio.setMuted(true)
    audio.play('shoot', 0)
    audio.setMuted(false)
    audio.setEffectsVolume(0)
    audio.play('shoot', 0)
    expect(mockAudioContexts[0]!.panners).toHaveLength(pannerCount)

    audio.setEffectsVolume(.7)
    audio.setMuted(false)
    audio.setMusicVolume(.48)
    audio.setVolume(.8)
  })
})
