type Sound = 'shoot' | 'explode' | 'boss' | 'overdrive'

class ProceduralAudio {
  private context: AudioContext | null = null
  private master: GainNode | null = null
  private volume = 0.35

  unlock(): void {
    if (!this.context) {
      this.context = new AudioContext()
      this.master = this.context.createGain()
      this.master.gain.value = this.volume
      this.master.connect(this.context.destination)
    }
    if (this.context.state === 'suspended') void this.context.resume()
  }

  setMuted(muted: boolean): void { this.setVolume(muted ? 0 : 0.35) }
  setVolume(value: number): void {
    this.volume = Math.max(0, Math.min(1, value))
    if (this.master && this.context) this.master.gain.setTargetAtTime(this.volume, this.context.currentTime, 0.025)
  }

  play(sound: Sound): void {
    this.unlock()
    if (!this.context || !this.master || this.volume === 0) return
    const now = this.context.currentTime
    const oscillator = this.context.createOscillator()
    const gain = this.context.createGain()
    const panner = this.context.createStereoPanner()
    const pitches: Record<Sound, [number, number, OscillatorType, number]> = {
      shoot: [740, 310, 'square', 0.045],
      explode: [170, 48, 'sawtooth', 0.28],
      boss: [110, 74, 'triangle', 0.65],
      overdrive: [240, 960, 'sawtooth', 0.24],
    }
    const [start, end, wave, duration] = pitches[sound]
    oscillator.type = wave
    oscillator.frequency.setValueAtTime(start, now)
    oscillator.frequency.exponentialRampToValueAtTime(end, now + duration)
    gain.gain.setValueAtTime(0.0001, now)
    gain.gain.exponentialRampToValueAtTime(sound === 'shoot' ? 0.09 : 0.2, now + 0.012)
    gain.gain.exponentialRampToValueAtTime(0.0001, now + duration)
    panner.pan.value = Math.random() * 1.2 - 0.6
    oscillator.connect(gain)
    gain.connect(panner)
    panner.connect(this.master)
    oscillator.start(now)
    oscillator.stop(now + duration + 0.01)
  }
}

export const audio = new ProceduralAudio()
