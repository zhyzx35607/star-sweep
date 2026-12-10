export const SOUND_EFFECTS = [
  'shoot', 'hit', 'explode', 'boss', 'overdrive', 'graze', 'coin', 'levelUp', 'card', 'warning', 'break', 'victory', 'defeat',
  'w1', 'w2', 'w3', 'w4', 'w5', 'w6', 'w7', 'w8', 'w9', 'w10', 'w11', 'w12', 'w13', 'w14', 'w15', 'w16', 'w17', 'w18',
  'fire', 'ice', 'volt', 'corrosive', 'radiant', 'void', 'fusion', 'shield', 'dash', 'heal', 'pickup', 'combo', 'menu', 'confirm', 'cancel', 'teleport', 'laser', 'impact', 'alarm', 'stagger', 'critical', 'rescue', 'summon', 'parry', 'replay',
] as const

export type Sound = typeof SOUND_EFFECTS[number]
export type MusicScene = 'hangar' | 'combat' | 'boss' | 'victory'
export type WeaponIndex = 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18
export type ElementName = 'thermal' | 'cryo' | 'corrosive' | 'volt' | 'gravity' | 'radiant'
export type ComboRank = 'D' | 'C' | 'B' | 'A' | 'S' | 'SS' | 'SSS'

export interface GameplayAudioState {
  active: boolean
  bossPhase?: 1 | 2 | 3 | null
  comboRank?: ComboRank
  directorTension?: number
  overdrive?: boolean
}

interface PositionedAudioEvent { x: number }

export type GameplayAudioEvent =
  | (PositionedAudioEvent & { type: 'shot' })
  | (PositionedAudioEvent & { type: 'hit' })
  | (PositionedAudioEvent & { type: 'weapon-fire'; weapon: WeaponIndex })
  | (PositionedAudioEvent & { type: 'boss-phase'; phase: 1 | 2 | 3 })
  | (PositionedAudioEvent & { type: 'boss-warning' })
  | (PositionedAudioEvent & { type: 'boss-break' })
  | (PositionedAudioEvent & { type: 'stagger' })
  | (PositionedAudioEvent & { type: 'graze' })
  | (PositionedAudioEvent & { type: 'ship-hit' })
  | (PositionedAudioEvent & { type: 'shield-break' })
  | (PositionedAudioEvent & { type: 'explosion' })
  | (PositionedAudioEvent & { type: 'dash' })
  | (PositionedAudioEvent & { type: 'teleport' })
  | (PositionedAudioEvent & { type: 'summon' })
  | (PositionedAudioEvent & { type: 'overdrive' })
  | (PositionedAudioEvent & { type: 'element-reaction'; element: ElementName })
  | (PositionedAudioEvent & { type: 'fusion' })
  | (PositionedAudioEvent & { type: 'pickup' })
  | (PositionedAudioEvent & { type: 'combo-rank'; rank: Exclude<ComboRank, 'D'> })
  | (PositionedAudioEvent & { type: 'critical-hit' })
  | (PositionedAudioEvent & { type: 'outcome'; outcome: 'victory' | 'defeat' })

export interface AudioPlayback {
  sound: Sound
  pan: number
}

/** Stable numeric values mirrored from starsweep_core::FxKind for WASM events. */
export const WASM_FX_KIND = {
  Fire: 0,
  Hit: 1,
  Critical: 2,
  Destruction: 3,
  Graze: 4,
  Overdrive: 5,
  ShieldBreak: 6,
  ShipHit: 7,
  Stagger: 8,
  Reaction: 9,
  VirusWarning: 10,
  VirusAbility: 11,
  VirusDash: 12,
  VirusTeleport: 13,
  Vulnerability: 14,
  VirusDeath: 15,
  BossIntro: 16,
  BossTelegraph: 17,
  BossCast: 18,
  BossPhaseChanged: 19,
  BossPartBroken: 20,
  BossBreak: 21,
  BossFinisher: 22,
  BossSynergy: 23,
  BossOrbConverted: 24,
  RicochetArc: 25,
} as const

/** Audio-relevant fields from one WASM presentation event. `weaponId` is the
 * zero-based Rust WeaponId when the event was emitted by a weapon. */
export interface WasmAudioEvent {
  kind: number
  x: number
  variant: number
  weaponId?: number | null
}

const ELEMENT_SOUNDS: Record<ElementName, Sound> = {
  thermal: 'fire',
  cryo: 'ice',
  corrosive: 'corrosive',
  volt: 'volt',
  gravity: 'void',
  radiant: 'radiant',
}

const REACTION_ELEMENTS: readonly ElementName[] = [
  'cryo', 'thermal', 'volt', 'corrosive', 'gravity', 'radiant',
]

const COMBO_INTENSITY: Record<ComboRank, number> = {
  D: 0,
  C: .08,
  B: .18,
  A: .32,
  S: .48,
  SS: .68,
  SSS: .9,
}

/** Maps a logical arena x coordinate to a stable stereo pan value in [-1, 1]. */
export function panFromWorldX(x: number, arenaWidth = 450): number {
  if (!Number.isFinite(x) || !Number.isFinite(arenaWidth) || arenaWidth <= 0) return 0
  return Math.max(-1, Math.min(1, (Math.max(0, Math.min(arenaWidth, x)) / arenaWidth) * 2 - 1))
}

/** Converts authoritative simulation events into a sound and stereo position. */
export function gameplayAudioPlayback(event: GameplayAudioEvent, arenaWidth = 450): AudioPlayback {
  let sound: Sound
  switch (event.type) {
    case 'shot': sound = 'shoot'; break
    case 'hit': sound = 'hit'; break
    case 'weapon-fire':
      sound = Number.isInteger(event.weapon) && event.weapon >= 1 && event.weapon <= 18
        ? `w${event.weapon}` as Sound
        : 'shoot'
      break
    case 'boss-phase': sound = event.phase === 1 ? 'boss' : 'warning'; break
    case 'boss-warning': sound = 'alarm'; break
    case 'boss-break': sound = 'break'; break
    case 'stagger': sound = 'stagger'; break
    case 'graze': sound = 'graze'; break
    case 'ship-hit': sound = 'impact'; break
    case 'shield-break': sound = 'shield'; break
    case 'explosion': sound = 'explode'; break
    case 'dash': sound = 'dash'; break
    case 'teleport': sound = 'teleport'; break
    case 'summon': sound = 'summon'; break
    case 'overdrive': sound = 'overdrive'; break
    case 'element-reaction': sound = ELEMENT_SOUNDS[event.element]; break
    case 'fusion': sound = 'fusion'; break
    case 'pickup': sound = 'pickup'; break
    case 'combo-rank': sound = event.rank === 'SSS' ? 'critical' : 'combo'; break
    case 'critical-hit': sound = 'critical'; break
    case 'outcome': sound = event.outcome; break
  }
  return { sound, pan: panFromWorldX(event.x, arenaWidth) }
}

/** Converts a WASM FxEvent into a typed event for the procedural audio engine.
 * A separate `weaponId` is required for weapon-specific Fire sounds because
 * Rust's existing `variant` field is also used for the firing ship slot. */
export function gameplayAudioEventFromWasm(event: WasmAudioEvent): GameplayAudioEvent | null {
  const positioned = { x: event.x }
  switch (event.kind) {
    case WASM_FX_KIND.Fire: {
      const weaponId = event.weaponId
      if (typeof weaponId === 'number' && Number.isInteger(weaponId) && weaponId >= 0 && weaponId < 18) {
        return { type: 'weapon-fire', weapon: (weaponId + 1) as WeaponIndex, ...positioned }
      }
      return { type: 'shot', ...positioned }
    }
    case WASM_FX_KIND.Hit: return { type: 'hit', ...positioned }
    case WASM_FX_KIND.Critical: return { type: 'critical-hit', ...positioned }
    case WASM_FX_KIND.Destruction:
    case WASM_FX_KIND.VirusDeath:
    case WASM_FX_KIND.BossFinisher: return { type: 'explosion', ...positioned }
    case WASM_FX_KIND.Graze: return { type: 'graze', ...positioned }
    case WASM_FX_KIND.Overdrive:
    case WASM_FX_KIND.BossOrbConverted: return { type: 'overdrive', ...positioned }
    case WASM_FX_KIND.ShieldBreak: return { type: 'shield-break', ...positioned }
    case WASM_FX_KIND.ShipHit: return { type: 'ship-hit', ...positioned }
    case WASM_FX_KIND.BossPartBroken:
    case WASM_FX_KIND.BossBreak: return { type: 'boss-break', ...positioned }
    case WASM_FX_KIND.Stagger: return { type: 'stagger', ...positioned }
    case WASM_FX_KIND.Reaction: {
      const element = REACTION_ELEMENTS[event.variant]
      return element ? { type: 'element-reaction', element, ...positioned } : null
    }
    case WASM_FX_KIND.VirusWarning:
    case WASM_FX_KIND.BossTelegraph:
    case WASM_FX_KIND.BossCast: return { type: 'boss-warning', ...positioned }
    case WASM_FX_KIND.Vulnerability:
      // Variant 20 is reserved by the Rust producer for BossEvent::WeakPointOpened.
      return event.variant === 20
        ? { type: 'boss-break', ...positioned }
        : { type: 'stagger', ...positioned }
    case WASM_FX_KIND.VirusAbility:
      return event.variant === 20 ? { type: 'summon', ...positioned } : null
    case WASM_FX_KIND.VirusDash: return { type: 'dash', ...positioned }
    case WASM_FX_KIND.VirusTeleport: return { type: 'teleport', ...positioned }
    case WASM_FX_KIND.BossIntro: return { type: 'boss-phase', phase: 1, ...positioned }
    case WASM_FX_KIND.BossPhaseChanged:
      return event.variant >= 1 && event.variant <= 3
        ? { type: 'boss-phase', phase: event.variant as 1 | 2 | 3, ...positioned }
        : null
    case WASM_FX_KIND.BossSynergy: return { type: 'fusion', ...positioned }
    case WASM_FX_KIND.RicochetArc: return { type: 'weapon-fire', weapon: 1, ...positioned }
    default: return null
  }
}

/** Derives the current music bed and intensity from the authoritative sim snapshot. */
export function gameplayMusicMix(state: GameplayAudioState): { scene: MusicScene; intensity: number } {
  const scene: MusicScene = !state.active ? 'hangar' : state.bossPhase ? 'boss' : state.overdrive ? 'victory' : 'combat'
  if (!state.active) return { scene, intensity: 0 }
  const tension = clamp01(state.directorTension ?? 0)
  const combo = COMBO_INTENSITY[state.comboRank ?? 'D']
  const phase = state.bossPhase === 3 ? .24 : state.bossPhase === 2 ? .16 : state.bossPhase === 1 ? .08 : 0
  const overdrive = state.overdrive ? .18 : 0
  const intensity = clamp01(tension * .5 + combo * .32 + phase + overdrive)
  return { scene, intensity }
}

type VoiceLayer = {
  source: 'tone' | 'noise'
  start?: number
  end?: number
  wave?: OscillatorType
  duration?: number
  level: number
  filter?: { type: BiquadFilterType; start: number; end: number; q?: number }
}

type Voice = {
  start: number
  end: number
  wave: OscillatorType
  duration: number
  level: number
  bend?: number
  layers?: readonly VoiceLayer[]
}

const VOICES: Record<Sound, Voice> = {
  shoot: { start: 740, end: 310, wave: 'square', duration: .045, level: .08 }, hit: { start: 520, end: 180, wave: 'triangle', duration: .075, level: .09 }, explode: { start: 170, end: 48, wave: 'sawtooth', duration: .28, level: .2 },
  boss: { start: 110, end: 74, wave: 'triangle', duration: .65, level: .2 }, overdrive: { start: 240, end: 960, wave: 'sawtooth', duration: .24, level: .18 },
  graze: { start: 1500, end: 2250, wave: 'sine', duration: .08, level: .12 }, coin: { start: 880, end: 1320, wave: 'sine', duration: .12, level: .12 },
  levelUp: { start: 392, end: 1175, wave: 'triangle', duration: .42, level: .16 }, card: { start: 520, end: 780, wave: 'sine', duration: .16, level: .12 },
  warning: { start: 660, end: 440, wave: 'square', duration: .32, level: .11 }, break: { start: 130, end: 65, wave: 'sine', duration: .48, level: .2 },
  victory: { start: 392, end: 784, wave: 'triangle', duration: .85, level: .18 }, defeat: { start: 260, end: 65, wave: 'triangle', duration: .8, level: .18 },
  w1: { start: 980, end: 1540, wave: 'sine', duration: .13, level: .13 }, w2: {
    start: 180, end: 90, wave: 'sawtooth', duration: .21, level: .11,
    layers: [{ source: 'noise', duration: .21, level: .105, filter: { type: 'bandpass', start: 1_600, end: 520, q: .8 } }],
  },
  w3: {
    start: 170, end: 920, wave: 'triangle', duration: .38, level: .17,
    layers: [
      { source: 'tone', start: 82, end: 54, wave: 'sine', duration: .42, level: .14 },
      { source: 'tone', start: 260, end: 2_400, wave: 'sawtooth', duration: .34, level: .065,
        filter: { type: 'lowpass', start: 5_200, end: 1_900, q: .7 } },
    ],
  }, w4: { start: 420, end: 150, wave: 'square', duration: .17, level: .11 },
  w5: { start: 620, end: 210, wave: 'sawtooth', duration: .2, level: .12 }, w6: { start: 310, end: 1240, wave: 'sine', duration: .23, level: .12 },
  w7: { start: 740, end: 370, wave: 'triangle', duration: .2, level: .12 }, w8: { start: 220, end: 660, wave: 'square', duration: .2, level: .12 },
  w9: { start: 520, end: 1040, wave: 'triangle', duration: .18, level: .12 }, w10: { start: 150, end: 300, wave: 'sawtooth', duration: .3, level: .14 },
  w11: { start: 180, end: 960, wave: 'sawtooth', duration: .42, level: .15 }, w12: { start: 880, end: 220, wave: 'square', duration: .16, level: .11 },
  w13: { start: 300, end: 1200, wave: 'triangle', duration: .26, level: .13 }, w14: { start: 72, end: 44, wave: 'sine', duration: .55, level: .2 },
  w15: { start: 460, end: 120, wave: 'sawtooth', duration: .28, level: .14 }, w16: { start: 1850, end: 720, wave: 'square', duration: .11, level: .13 },
  w17: {
    start: 1_180, end: 260, wave: 'triangle', duration: .2, level: .15,
    layers: [
      { source: 'tone', start: 2_900, end: 780, wave: 'sine', duration: .11, level: .055,
        filter: { type: 'bandpass', start: 3_200, end: 1_000, q: 3.2 } },
      { source: 'tone', start: 4_870, end: 1_490, wave: 'sine', duration: .085, level: .035,
        filter: { type: 'bandpass', start: 4_800, end: 1_600, q: 3.8 } },
      { source: 'noise', duration: .12, level: .045, filter: { type: 'bandpass', start: 2_400, end: 620, q: .9 } },
    ],
  },
  w18: {
    start: 95, end: 35, wave: 'sawtooth', duration: .62, level: .22,
    layers: [
      { source: 'tone', start: 58, end: 24, wave: 'sine', duration: .72, level: .18,
        filter: { type: 'lowpass', start: 115, end: 55, q: .65 } },
      { source: 'noise', duration: .17, level: .11, filter: { type: 'lowpass', start: 220, end: 75, q: .7 } },
    ],
  },
  fire: { start: 130, end: 280, wave: 'sawtooth', duration: .16, level: .12 }, ice: { start: 1600, end: 520, wave: 'sine', duration: .3, level: .13 },
  volt: { start: 1700, end: 340, wave: 'square', duration: .15, level: .13 }, corrosive: { start: 320, end: 75, wave: 'sawtooth', duration: .27, level: .12 },
  radiant: { start: 500, end: 1500, wave: 'sine', duration: .4, level: .14 }, void: { start: 110, end: 42, wave: 'sine', duration: .48, level: .17 },
  fusion: { start: 260, end: 1040, wave: 'triangle', duration: .4, level: .16 }, shield: { start: 420, end: 820, wave: 'sine', duration: .22, level: .13 },
  dash: { start: 900, end: 180, wave: 'sawtooth', duration: .14, level: .11 }, heal: { start: 330, end: 990, wave: 'sine', duration: .36, level: .13 },
  pickup: { start: 660, end: 990, wave: 'sine', duration: .1, level: .1 }, combo: { start: 440, end: 880, wave: 'triangle', duration: .17, level: .1 },
  menu: { start: 520, end: 620, wave: 'sine', duration: .055, level: .07 }, confirm: { start: 660, end: 880, wave: 'sine', duration: .09, level: .1 },
  cancel: { start: 390, end: 250, wave: 'sine', duration: .1, level: .09 }, teleport: { start: 260, end: 1200, wave: 'sine', duration: .22, level: .13 },
  laser: { start: 1800, end: 110, wave: 'sawtooth', duration: .4, level: .13 }, impact: { start: 130, end: 52, wave: 'triangle', duration: .13, level: .16 },
  alarm: { start: 880, end: 660, wave: 'square', duration: .24, level: .11 }, stagger: { start: 240, end: 920, wave: 'triangle', duration: .36, level: .16 },
  critical: { start: 1040, end: 260, wave: 'square', duration: .15, level: .15 }, rescue: { start: 330, end: 1320, wave: 'sine', duration: .46, level: .15 },
  summon: { start: 140, end: 560, wave: 'triangle', duration: .3, level: .14 }, parry: { start: 1760, end: 880, wave: 'sine', duration: .12, level: .14 },
  replay: { start: 260, end: 520, wave: 'triangle', duration: .22, level: .1 },
}

const SCALE = [0, 3, 5, 7, 10, 12, 15, 17, 19, 22, 24, 27, 29, 31, 34, 36]
const PENTATONIC_VARIATION = [1, 1.122, 1.26, 1.498, 1.682] as const
// W1 can generate up to 32 ricochet events per simulation tick. Keep the
// infinite-bounce feedback audible without allocating a sound node per arc.
const W1_MIN_SOUND_INTERVAL_SECONDS = .075

/** Major-pentatonic accent used to make successive kills, combos, and pickups rise musically. */
export function pentatonicPitchMultiplier(sound: Sound, noteIndex: number): number {
  if (sound !== 'explode' && sound !== 'combo' && sound !== 'coin') return 1
  const index = Number.isFinite(noteIndex) ? Math.trunc(noteIndex) : 0
  return PENTATONIC_VARIATION[((index % PENTATONIC_VARIATION.length) + PENTATONIC_VARIATION.length) % PENTATONIC_VARIATION.length]!
}

export function soundProfile(sound: Sound): Readonly<Voice> {
  return VOICES[sound]
}

const CHORDS: Record<MusicScene, number[][]> = {
  hangar: [[0, 3, 7], [5, 8, 12], [3, 7, 10], [7, 10, 14]],
  combat: [[0, 3, 7], [8, 12, 15], [5, 8, 12], [10, 14, 17]],
  boss: [[0, 3, 6], [1, 5, 8], [6, 10, 13], [5, 8, 11]],
  victory: [[0, 4, 7], [5, 9, 12], [7, 11, 14], [0, 4, 7]],
}
const BPM: Record<MusicScene, number> = { hangar: 82, combat: 112, boss: 142, victory: 96 }

class ProceduralAudio {
  private context: AudioContext | null = null
  private noiseBuffer: AudioBuffer | null = null
  private master: GainNode | null = null
  private musicBus: GainNode | null = null
  private effectsBus: GainNode | null = null
  private musicFilter: BiquadFilterNode | null = null
  private volume = .8
  private musicVolume = .48
  private effectsVolume = .7
  private scene: MusicScene = 'hangar'
  private muted = false
  private timer = 0
  private step = 0
  private nextStep = 0
  private intensity = 0
  private serial = 0
  private outcomeScene: 'victory' | null = null
  private bossPhase: 1 | 2 | 3 = 1
  private lastW1SoundAt = Number.NEGATIVE_INFINITY

  unlock(): void {
    if (!this.context) this.createContext()
    if (this.context?.state === 'suspended') void this.context.resume().catch(() => undefined)
  }

  private createContext(): void {
    const extendedWindow = typeof window === 'undefined'
      ? null
      : window as Window & { webkitAudioContext?: typeof AudioContext }
    const Context = globalThis.AudioContext ?? extendedWindow?.webkitAudioContext
    if (!Context) return

    let context: AudioContext
    try {
      context = new Context()
    } catch {
      return
    }
    const master = context.createGain()
    const music = context.createGain()
    const effects = context.createGain()
    const filter = context.createBiquadFilter()
    filter.type = 'lowpass'; filter.frequency.value = 4_800; filter.Q.value = .6
    music.gain.value = this.musicVolume * this.volume
    effects.gain.value = this.effectsVolume * this.volume
    master.gain.value = this.muted ? 0 : 1
    music.connect(filter); filter.connect(master); effects.connect(master); master.connect(context.destination)
    this.context = context; this.master = master; this.musicBus = music; this.effectsBus = effects; this.musicFilter = filter
    this.step = 0; this.nextStep = context.currentTime + .04
    this.timer = globalThis.setInterval(() => this.schedule(), 25)
  }

  private schedule(): void {
    const context = this.context
    if (!context || context.state !== 'running' || !this.musicBus || !this.musicFilter) return
    const bossTempo = this.scene === 'boss' ? (this.bossPhase - 1) * 8 : 0
    const beat = 60 / (BPM[this.scene] + bossTempo) / 4
    // A suspended tab can leave the scheduler several bars behind. Skip missed
    // steps instead of queueing a burst of notes when the context resumes.
    if (this.nextStep < context.currentTime - .08) {
      const skippedSteps = Math.ceil((context.currentTime - .03 - this.nextStep) / beat)
      this.nextStep += skippedSteps * beat
      this.step += skippedSteps
    }
    while (this.nextStep < context.currentTime + .12) {
      const step = this.step % 16
      const chord = CHORDS[this.scene][Math.floor(step / 4)]
      const scaleDegree = SCALE[(step * 5 + Math.floor(step / 4) * 3) % SCALE.length]
      const phaseTranspose = this.scene === 'boss' ? this.bossPhase - 1 : 0
      const root = (this.scene === 'boss' ? 46.25 : this.scene === 'victory' ? 55 : 49) * 2 ** (phaseTranspose / 12)
      if (step % 4 === 0) {
        // Sub-bass and sustained chord pad form separate low and high layers.
        this.note(root, this.nextStep, beat * 3.6, 'triangle', .075, this.musicBus)
        for (const tone of chord) {
          this.note(root * 2 * 2 ** (tone / 12), this.nextStep, beat * 3.4, 'sine', .018, this.musicBus)
        }
      }
      if (this.scene !== 'hangar' || step % 2 === 0) {
        this.note(root * 4 * 2 ** (scaleDegree / 12), this.nextStep, beat * .68, 'square', .018 + this.intensity * .027, this.musicBus)
        if (this.scene !== 'hangar' && this.intensity >= .38 && step % 2 === 0) {
          this.note(root * 8 * 2 ** (scaleDegree / 12), this.nextStep, beat * .42, 'square', .012 + this.intensity * .022, this.musicBus)
        }
      }
      if (this.scene !== 'hangar') {
        if (step === 0 || step === 8) this.drum(this.nextStep, 'kick')
        else if (step === 4 || step === 12) this.drum(this.nextStep, 'snare')
        else if (step % 2 === 0 && this.intensity >= .18) this.drum(this.nextStep, 'hat')
      }
      this.step++; this.nextStep += beat
    }
    const target = 1_100 + this.intensity * 8_000 + (this.scene === 'boss' ? 5_500 : 0)
    this.musicFilter.frequency.setTargetAtTime(target, context.currentTime, .16)
  }

  private note(frequency: number, at: number, duration: number, wave: OscillatorType, level: number, bus: AudioNode): void {
    const context = this.context
    if (!context) return
    const oscillator = context.createOscillator(); const gain = context.createGain()
    oscillator.type = wave; oscillator.frequency.setValueAtTime(frequency, at)
    gain.gain.setValueAtTime(.0001, at); gain.gain.exponentialRampToValueAtTime(Math.max(.0002, level), at + .012)
    gain.gain.exponentialRampToValueAtTime(.0001, at + duration)
    oscillator.connect(gain); gain.connect(bus)
    oscillator.onended = () => { oscillator.disconnect(); gain.disconnect() }
    oscillator.start(at); oscillator.stop(at + duration + .02)
  }

  private drum(at: number, kind: 'kick' | 'snare' | 'hat'): void {
    const context = this.context; const bus = this.musicBus
    if (!context || !bus) return
    const duration = kind === 'kick' ? .18 : kind === 'snare' ? .13 : .045
    const gain = context.createGain()
    gain.gain.setValueAtTime(kind === 'kick' ? .075 : kind === 'snare' ? .035 : .012, at)
    gain.gain.exponentialRampToValueAtTime(.0001, at + duration)

    if (kind === 'kick') {
      const oscillator = context.createOscillator()
      oscillator.type = 'sine'
      oscillator.frequency.setValueAtTime(115, at)
      oscillator.frequency.exponentialRampToValueAtTime(42, at + .09)
      oscillator.connect(gain); gain.connect(bus)
      oscillator.onended = () => { oscillator.disconnect(); gain.disconnect() }
      oscillator.start(at); oscillator.stop(at + duration + .02)
      return
    }

    const source = context.createBufferSource()
    const filter = context.createBiquadFilter()
    source.buffer = this.getNoiseBuffer(context)
    filter.type = kind === 'snare' ? 'bandpass' : 'highpass'
    filter.frequency.setValueAtTime(kind === 'snare' ? 2_200 : 9_000, at)
    filter.frequency.exponentialRampToValueAtTime(kind === 'snare' ? 1_100 : 4_500, at + duration)
    filter.Q.value = kind === 'snare' ? .8 : .6
    source.connect(filter); filter.connect(gain); gain.connect(bus)
    source.onended = () => { source.disconnect(); filter.disconnect(); gain.disconnect() }
    source.start(at); source.stop(at + duration + .02)
  }

  setScene(scene: MusicScene): void {
    if (scene !== 'victory' && scene !== 'hangar') this.outcomeScene = null
    if (scene === this.scene) return
    this.scene = scene
    if (this.context) { this.step = 0; this.nextStep = this.context.currentTime + .03 }
  }

  private setBossPhase(phase: 1 | 2 | 3): void {
    if (phase === this.bossPhase) return
    this.bossPhase = phase
    if (this.scene === 'boss' && this.context) {
      this.step = 0
      this.nextStep = this.context.currentTime + .03
    }
  }

  setIntensity(value: number): void { this.intensity = Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0)) }

  /** Synchronizes the music scene and adaptive intensity to one simulation snapshot. */
  syncGameplayState(state: GameplayAudioState): void {
    const mix = gameplayMusicMix(state)
    if (!state.active) this.outcomeScene = null
    this.setBossPhase(state.bossPhase ?? 1)
    this.setScene(this.outcomeScene ?? mix.scene)
    this.setIntensity(mix.intensity)
  }

  /** Plays one typed Rust simulation event using its world-space stereo position. */
  dispatchGameplayEvent(event: GameplayAudioEvent, arenaWidth = 450): void {
    if (event.type === 'boss-phase') {
      this.setBossPhase(event.phase)
      this.setScene('boss')
    }
    if (event.type === 'outcome') {
      this.outcomeScene = event.outcome === 'victory' ? 'victory' : null
      this.setScene(event.outcome === 'victory' ? 'victory' : 'hangar')
    }
    const playback = gameplayAudioPlayback(event, arenaWidth)
    this.play(playback.sound, playback.pan)
  }

  /** Applies a frame's music snapshot before dispatching its ordered combat events. */
  consumeGameplayFrame(
    state: GameplayAudioState,
    events: readonly GameplayAudioEvent[],
    arenaWidth = 450,
  ): void {
    this.syncGameplayState(state)
    for (const event of events) this.dispatchGameplayEvent(event, arenaWidth)
  }

  setMuted(value: boolean): void { this.muted = value; this.applyVolume() }
  setVolume(value: number): void { this.volume = clamp01(value); this.applyVolume() }
  setMusicVolume(value: number): void { this.musicVolume = clamp01(value); this.applyVolume() }
  setEffectsVolume(value: number): void { this.effectsVolume = clamp01(value); this.applyVolume() }

  private applyVolume(): void {
    if (!this.context) return
    const now = this.context.currentTime
    this.master?.gain.setTargetAtTime(this.muted ? 0 : 1, now, .025)
    this.musicBus?.gain.setTargetAtTime(this.musicVolume * this.volume, now, .025)
    this.effectsBus?.gain.setTargetAtTime(this.effectsVolume * this.volume, now, .025)
  }

  play(sound: Sound, position = 0): void {
    this.unlock()
    const context = this.context; const bus = this.effectsBus
    if (!context || !bus || this.muted || this.effectsVolume === 0) return
    const definition = VOICES[sound]
    if (!definition) return
    const now = context.currentTime
    if (sound === 'w1') {
      if (now - this.lastW1SoundAt < W1_MIN_SOUND_INTERVAL_SECONDS) return
      this.lastW1SoundAt = now
    }
    const panner = context.createStereoPanner()
    const variation = pentatonicPitchMultiplier(sound, this.serial)
    if (sound === 'coin' || sound === 'combo' || sound === 'explode') this.serial++
    panner.pan.setValueAtTime(clampPan(position), now)
    panner.connect(bus)

    const layers: VoiceLayer[] = [
      { source: 'tone', start: definition.start, end: definition.end, wave: definition.wave,
        duration: definition.duration, level: definition.level },
      ...(definition.layers ?? []),
    ]
    let activeLayers = layers.length
    for (const layer of layers) {
      const duration = layer.duration ?? definition.duration
      const gain = context.createGain()
      let source: OscillatorNode | AudioBufferSourceNode

      if (layer.source === 'noise') {
        source = context.createBufferSource()
        source.buffer = this.getNoiseBuffer(context)
      } else {
        const oscillator = context.createOscillator()
        oscillator.type = layer.wave ?? definition.wave
        oscillator.frequency.setValueAtTime((layer.start ?? definition.start) * variation, now)
        oscillator.frequency.exponentialRampToValueAtTime(
          Math.max(1, (layer.end ?? definition.end) * variation), now + duration,
        )
        source = oscillator
      }

      const filter = layer.filter ? context.createBiquadFilter() : null
      if (filter && layer.filter) {
        filter.type = layer.filter.type
        filter.Q.value = layer.filter.q ?? .7
        filter.frequency.setValueAtTime(layer.filter.start, now)
        filter.frequency.exponentialRampToValueAtTime(layer.filter.end, now + duration)
        gain.connect(filter)
        filter.connect(panner)
      } else {
        gain.connect(panner)
      }

      gain.gain.setValueAtTime(.0001, now)
      gain.gain.exponentialRampToValueAtTime(layer.level, now + Math.min(.012, duration / 3))
      gain.gain.exponentialRampToValueAtTime(.0001, now + duration)
      source.connect(gain)
      source.onended = () => {
        source.disconnect()
        gain.disconnect()
        filter?.disconnect()
        activeLayers--
        if (activeLayers === 0) panner.disconnect()
      }
      source.start(now)
      source.stop(now + duration + .02)
    }
  }

  private getNoiseBuffer(context: AudioContext): AudioBuffer {
    if (!this.noiseBuffer) {
      const sampleCount = context.sampleRate
      const buffer = context.createBuffer(1, sampleCount, context.sampleRate)
      const samples = buffer.getChannelData(0)
      for (let index = 0; index < samples.length; index++) samples[index] = Math.random() * 2 - 1
      this.noiseBuffer = buffer
    }
    return this.noiseBuffer
  }
}

function clamp01(value: number): number { return Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0)) }

function clampPan(value: number): number {
  return Number.isFinite(value) ? Math.max(-1, Math.min(1, value)) : 0
}

export const audio = new ProceduralAudio()
