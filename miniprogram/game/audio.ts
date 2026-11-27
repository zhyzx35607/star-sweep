// 音效管理：微信小程序 InnerAudioContext 池 + 浏览器 Web Audio API 零外部资源程序化合成 + 静音 + 高频节流
// headless 模拟环境（无 wx 且无 AudioContext）下全部调用安全 no-op。

export type SfxName =
  | 'shoot' | 'wing_fire' | 'explode_small' | 'explode_big'
  | 'coin' | 'hit' | 'warning' | 'win' | 'lose' | 'upgrade'

interface SfxRule {
  pool: number      // 同时发声实例数（防重叠截断）
  minGap: number    // 同一音效最小触发间隔 ms
  volume: number    // 0-1
}

const RULES: Record<SfxName, SfxRule> = {
  shoot: { pool: 2, minGap: 50, volume: 0.5 },
  wing_fire: { pool: 2, minGap: 60, volume: 0.55 },
  explode_small: { pool: 3, minGap: 40, volume: 0.7 },
  explode_big: { pool: 2, minGap: 120, volume: 0.85 },
  coin: { pool: 2, minGap: 45, volume: 0.6 },
  hit: { pool: 1, minGap: 200, volume: 0.9 },
  warning: { pool: 1, minGap: 300, volume: 0.8 },
  win: { pool: 1, minGap: 500, volume: 0.9 },
  lose: { pool: 1, minGap: 500, volume: 0.9 },
  upgrade: { pool: 1, minGap: 100, volume: 0.8 },
}

interface SynthStep {
  freq: number
  endFreq?: number
  dur: number
  wave: 'square' | 'sine' | 'sawtooth' | 'triangle' | 'noise'
  vol: number
  delay?: number
}

const WEB_SYNTH_PATCHES: Record<SfxName, SynthStep[]> = {
  shoot: [{ freq: 880, endFreq: 580, dur: 0.055, wave: 'square', vol: 0.12 }],
  wing_fire: [{ freq: 520, endFreq: 320, dur: 0.085, wave: 'sawtooth', vol: 0.16 }],
  explode_small: [
    { freq: 420, endFreq: 130, dur: 0.13, wave: 'noise', vol: 0.24 },
    { freq: 300, endFreq: 110, dur: 0.11, wave: 'square', vol: 0.14 },
  ],
  explode_big: [
    { freq: 200, endFreq: 48, dur: 0.34, wave: 'noise', vol: 0.36 },
    { freq: 135, endFreq: 45, dur: 0.28, wave: 'sawtooth', vol: 0.24 },
  ],
  coin: [
    { freq: 988, dur: 0.05, wave: 'square', vol: 0.16 },
    { freq: 1319, dur: 0.09, wave: 'square', vol: 0.16, delay: 0.05 },
  ],
  hit: [
    { freq: 190, endFreq: 68, dur: 0.22, wave: 'sawtooth', vol: 0.32 },
    { freq: 240, endFreq: 85, dur: 0.18, wave: 'noise', vol: 0.24 },
  ],
  warning: [
    { freq: 440, dur: 0.09, wave: 'square', vol: 0.24 },
    { freq: 440, dur: 0.09, wave: 'square', vol: 0.24, delay: 0.14 },
  ],
  win: [
    { freq: 523.25, dur: 0.13, wave: 'triangle', vol: 0.24, delay: 0 },
    { freq: 659.25, dur: 0.13, wave: 'triangle', vol: 0.24, delay: 0.11 },
    { freq: 783.99, dur: 0.13, wave: 'triangle', vol: 0.24, delay: 0.22 },
    { freq: 1046.5, dur: 0.22, wave: 'triangle', vol: 0.28, delay: 0.33 },
  ],
  lose: [
    { freq: 392, dur: 0.18, wave: 'sawtooth', vol: 0.22, delay: 0 },
    { freq: 329.63, dur: 0.18, wave: 'sawtooth', vol: 0.22, delay: 0.16 },
    { freq: 261.63, dur: 0.26, wave: 'sawtooth', vol: 0.24, delay: 0.32 },
  ],
  upgrade: [
    { freq: 500, endFreq: 1220, dur: 0.14, wave: 'triangle', vol: 0.22 },
  ],
}

class AudioManager {
  private muted = false
  private contexts = new Map<SfxName, WechatMiniprogram.InnerAudioContext[]>()
  private cursor = new Map<SfxName, number>()
  private lastPlayAt = new Map<SfxName, number>()
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private webCtx: any = null
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private noiseBuf: any = null

  private get wxAvailable(): boolean {
    return typeof wx !== 'undefined' && typeof wx.createInnerAudioContext === 'function'
  }

  private get webAvailable(): boolean {
    if (typeof globalThis === 'undefined') return false
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const g = globalThis as any
    return Boolean(g.AudioContext || g.webkitAudioContext)
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private ensureWebCtx(): any {
    if (this.webCtx) {
      if (this.webCtx.state === 'suspended' && typeof this.webCtx.resume === 'function') {
        this.webCtx.resume().catch(() => undefined)
      }
      return this.webCtx
    }
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const g = globalThis as any
    const Ctor = g.AudioContext || g.webkitAudioContext
    if (!Ctor) return null
    try {
      const ctx = new Ctor()
      this.webCtx = ctx
      const len = Math.floor(ctx.sampleRate * 0.4)
      const buf = ctx.createBuffer(1, len, ctx.sampleRate)
      const data = buf.getChannelData(0)
      let seed = 2463534242
      for (let i = 0; i < len; i++) {
        seed ^= seed << 13
        seed ^= seed >>> 17
        seed ^= seed << 5
        data[i] = ((seed >>> 0) / 0xffffffff) * 2 - 1
      }
      this.noiseBuf = buf
      return ctx
    } catch {
      return null
    }
  }

  unlock(): void {
    if (this.webAvailable) this.ensureWebCtx()
  }

  setMuted(muted: boolean): void {
    this.muted = muted
  }

  isMuted(): boolean {
    return this.muted
  }

  play(name: SfxName): void {
    if (this.muted) return
    const rule = RULES[name]
    const now = Date.now()
    if (now - (this.lastPlayAt.get(name) || 0) < rule.minGap) return
    this.lastPlayAt.set(name, now)

    if (this.wxAvailable) {
      let pool = this.contexts.get(name)
      if (!pool) {
        pool = []
        for (let i = 0; i < rule.pool; i++) {
          const ctx = wx.createInnerAudioContext()
          ctx.src = `/assets/audio/${name}.wav`
          ctx.volume = rule.volume
          pool.push(ctx)
        }
        this.contexts.set(name, pool)
      }
      const index = (this.cursor.get(name) || 0) % pool.length
      this.cursor.set(name, index + 1)
      const ctx = pool[index]
      try {
        ctx.stop()
        ctx.play()
      } catch {
        // 音频解码失败不阻断游戏
      }
      return
    }

    if (this.webAvailable) {
      const ctx = this.ensureWebCtx()
      if (!ctx || ctx.state === 'suspended') return
      const steps = WEB_SYNTH_PATCHES[name]
      const baseTime = ctx.currentTime
      for (const s of steps) {
        try {
          const t0 = baseTime + (s.delay || 0)
          const gain = ctx.createGain()
          const peak = s.vol * rule.volume
          gain.gain.setValueAtTime(0.0001, t0)
          gain.gain.linearRampToValueAtTime(peak, t0 + Math.min(0.008, s.dur * 0.25))
          gain.gain.exponentialRampToValueAtTime(0.0001, t0 + s.dur)
          gain.connect(ctx.destination)

          if (s.wave === 'noise' && this.noiseBuf) {
            const src = ctx.createBufferSource()
            src.buffer = this.noiseBuf
            const filter = ctx.createBiquadFilter()
            filter.type = 'bandpass'
            filter.frequency.setValueAtTime(s.freq, t0)
            if (s.endFreq !== undefined) {
              filter.frequency.exponentialRampToValueAtTime(Math.max(30, s.endFreq), t0 + s.dur)
            }
            src.connect(filter)
            filter.connect(gain)
            src.start(t0)
            src.stop(t0 + s.dur + 0.02)
          } else {
            const osc = ctx.createOscillator()
            osc.type = s.wave === 'noise' ? 'square' : s.wave
            osc.frequency.setValueAtTime(s.freq, t0)
            if (s.endFreq !== undefined) {
              osc.frequency.exponentialRampToValueAtTime(Math.max(20, s.endFreq), t0 + s.dur)
            }
            osc.connect(gain)
            osc.start(t0)
            osc.stop(t0 + s.dur + 0.02)
          }
        } catch {
          // Web Audio API 异常安全忽略
        }
      }
    }
  }
}

export const audio = new AudioManager()
