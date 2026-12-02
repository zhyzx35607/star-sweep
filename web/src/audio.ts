export const SOUND_EFFECTS = [
  'shoot', 'explode', 'boss', 'overdrive', 'graze', 'coin', 'levelUp', 'card', 'warning', 'break', 'victory', 'defeat',
  'w1', 'w2', 'w3', 'w4', 'w5', 'w6', 'w7', 'w8', 'w9', 'w10', 'w11', 'w12', 'w13', 'w14', 'w15', 'w16', 'w17', 'w18',
  'fire', 'ice', 'volt', 'corrosive', 'radiant', 'void', 'fusion', 'shield', 'dash', 'heal', 'pickup', 'combo', 'menu', 'confirm', 'cancel', 'teleport', 'laser', 'impact', 'alarm', 'stagger', 'critical', 'rescue', 'summon', 'parry', 'replay',
] as const

export type Sound = typeof SOUND_EFFECTS[number]
export type MusicScene = 'hangar' | 'combat' | 'boss' | 'victory'

type Voice = { start: number; end: number; wave: OscillatorType; duration: number; level: number; bend?: number }

const VOICES: Record<Sound, Voice> = {
  shoot: { start: 740, end: 310, wave: 'square', duration: .045, level: .08 }, explode: { start: 170, end: 48, wave: 'sawtooth', duration: .28, level: .2 },
  boss: { start: 110, end: 74, wave: 'triangle', duration: .65, level: .2 }, overdrive: { start: 240, end: 960, wave: 'sawtooth', duration: .24, level: .18 },
  graze: { start: 1500, end: 2250, wave: 'sine', duration: .08, level: .12 }, coin: { start: 880, end: 1320, wave: 'sine', duration: .12, level: .12 },
  levelUp: { start: 392, end: 1175, wave: 'triangle', duration: .42, level: .16 }, card: { start: 520, end: 780, wave: 'sine', duration: .16, level: .12 },
  warning: { start: 660, end: 440, wave: 'square', duration: .32, level: .11 }, break: { start: 130, end: 65, wave: 'sine', duration: .48, level: .2 },
  victory: { start: 392, end: 784, wave: 'triangle', duration: .85, level: .18 }, defeat: { start: 260, end: 65, wave: 'triangle', duration: .8, level: .18 },
  w1: { start: 980, end: 1540, wave: 'sine', duration: .13, level: .13 }, w2: { start: 180, end: 90, wave: 'sawtooth', duration: .21, level: .11 },
  w3: { start: 170, end: 920, wave: 'triangle', duration: .38, level: .17 }, w4: { start: 420, end: 150, wave: 'square', duration: .17, level: .11 },
  w5: { start: 620, end: 210, wave: 'sawtooth', duration: .2, level: .12 }, w6: { start: 310, end: 1240, wave: 'sine', duration: .23, level: .12 },
  w7: { start: 740, end: 370, wave: 'triangle', duration: .2, level: .12 }, w8: { start: 220, end: 660, wave: 'square', duration: .2, level: .12 },
  w9: { start: 520, end: 1040, wave: 'triangle', duration: .18, level: .12 }, w10: { start: 150, end: 300, wave: 'sawtooth', duration: .3, level: .14 },
  w11: { start: 180, end: 960, wave: 'sawtooth', duration: .42, level: .15 }, w12: { start: 880, end: 220, wave: 'square', duration: .16, level: .11 },
  w13: { start: 300, end: 1200, wave: 'triangle', duration: .26, level: .13 }, w14: { start: 72, end: 44, wave: 'sine', duration: .55, level: .2 },
  w15: { start: 460, end: 120, wave: 'sawtooth', duration: .28, level: .14 }, w16: { start: 1850, end: 720, wave: 'square', duration: .11, level: .13 },
  w17: { start: 1180, end: 260, wave: 'triangle', duration: .2, level: .15 }, w18: { start: 95, end: 35, wave: 'sawtooth', duration: .62, level: .22 },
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

  unlock(): void {
    if (!this.context) this.createContext()
    if (this.context?.state === 'suspended') void this.context.resume()
  }

  private createContext(): void {
    const context = new AudioContext()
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
    this.timer = window.setInterval(() => this.schedule(), 25)
  }

  private schedule(): void {
    const context = this.context
    if (!context || context.state !== 'running' || !this.musicBus || !this.musicFilter) return
    const beat = 60 / BPM[this.scene] / 4
    while (this.nextStep < context.currentTime + .12) {
      const step = this.step % 16
      const chord = CHORDS[this.scene][Math.floor(step / 4)]
      const scaleDegree = SCALE[(step * 5 + Math.floor(step / 4) * 3) % SCALE.length]
      const root = this.scene === 'boss' ? 46.25 : this.scene === 'victory' ? 55 : 49
      this.note(root * 2 ** (chord[0] / 12), this.nextStep, beat * 1.8, 'triangle', .08, this.musicBus)
      if (this.scene !== 'hangar' || step % 2 === 0) {
        this.note(root * 4 * 2 ** (scaleDegree / 12), this.nextStep, beat * .68, 'square', .025 + this.intensity * .035, this.musicBus)
      }
      if (step % 4 === 0) {
        const chordTone = chord[(step / 4) % chord.length]
        this.note(root * 8 * 2 ** (chordTone / 12), this.nextStep, beat * 3.5, 'sine', .025, this.musicBus)
      }
      if (this.scene !== 'hangar' && step % 4 === 0) this.drum(this.nextStep, step === 0 || step === 8)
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
    oscillator.connect(gain); gain.connect(bus); oscillator.start(at); oscillator.stop(at + duration + .02)
  }

  private drum(at: number, kick: boolean): void {
    const context = this.context; const bus = this.musicBus
    if (!context || !bus) return
    const oscillator = context.createOscillator(); const gain = context.createGain()
    oscillator.type = kick ? 'sine' : 'triangle'; oscillator.frequency.setValueAtTime(kick ? 115 : 1_800, at)
    oscillator.frequency.exponentialRampToValueAtTime(kick ? 42 : 620, at + .09)
    gain.gain.setValueAtTime(.075, at); gain.gain.exponentialRampToValueAtTime(.0001, at + (kick ? .18 : .07))
    oscillator.connect(gain); gain.connect(bus); oscillator.start(at); oscillator.stop(at + .2)
  }

  setScene(scene: MusicScene): void {
    if (scene === this.scene) return
    this.scene = scene
    if (this.context) { this.step = 0; this.nextStep = this.context.currentTime + .03 }
  }

  setIntensity(value: number): void { this.intensity = Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0)) }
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
    const oscillator = context.createOscillator(); const gain = context.createGain(); const panner = context.createStereoPanner()
    const variation = sound === 'coin' || sound === 'combo' ? [1, 1.122, 1.26, 1.498, 1.682][this.serial++ % 5] : 1
    oscillator.type = definition.wave; oscillator.frequency.setValueAtTime(definition.start * variation, now)
    oscillator.frequency.exponentialRampToValueAtTime(Math.max(1, definition.end * variation), now + definition.duration)
    gain.gain.setValueAtTime(.0001, now); gain.gain.exponentialRampToValueAtTime(definition.level, now + .012)
    gain.gain.exponentialRampToValueAtTime(.0001, now + definition.duration)
    panner.pan.setValueAtTime(Math.max(-1, Math.min(1, position)), now)
    oscillator.connect(gain); gain.connect(panner); panner.connect(bus)
    oscillator.start(now); oscillator.stop(now + definition.duration + .02)
  }
}

function clamp01(value: number): number { return Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0)) }

export const audio = new ProceduralAudio()
