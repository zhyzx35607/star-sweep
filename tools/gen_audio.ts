// 程序化音效生成：PCM 合成 8-bit 风格 WAV，输出到 miniprogram/assets/audio/
// 运行：npm run gen:audio（生成物即资产，随仓库提交，可随时改参重新生成）
declare const require: { (name: string): any; main: unknown }
declare const module: unknown
declare const __dirname: string

// 不引入 @types/node：全部走 any，保持与 tools/ 其余文件一致的最小声明风格
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const fs: any = require('fs')
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const path: any = require('path')
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const Buffer: any = require('buffer').Buffer

export {}

const SAMPLE_RATE = 22050

type Wave = 'square' | 'sine' | 'noise'

interface ToneOpts {
  freq: number          // 起始频率
  endFreq?: number      // 扫频目标（缺省恒定）
  dur: number           // 秒
  wave: Wave
  volume?: number       // 0-1
  attack?: number       // 秒
  decay?: number        // 包络释音秒（缺省收尾快速淡出）
  delay?: number        // 起始延迟（用于多音拼接）
}

function synthesize(tones: ToneOpts[]): Float32Array {
  const total = Math.max(...tones.map(t => t.delay || 0)) + Math.max(...tones.map(t => t.dur))
  const n = Math.ceil(total * SAMPLE_RATE)
  const out = new Float32Array(n)
  let noiseSeed = 22222
  const noise = () => {
    // 简单 LCG，可复现
    noiseSeed = (noiseSeed * 1103515245 + 12345) & 0x7fffffff
    return (noiseSeed / 0x40000000) - 1
  }
  for (const t of tones) {
    const start = Math.floor((t.delay || 0) * SAMPLE_RATE)
    const len = Math.floor(t.dur * SAMPLE_RATE)
    const vol = t.volume ?? 0.5
    const attack = Math.max(1, Math.floor((t.attack ?? 0.004) * SAMPLE_RATE))
    const decay = Math.max(1, Math.floor((t.decay ?? Math.min(0.05, t.dur * 0.5)) * SAMPLE_RATE))
    for (let i = 0; i < len; i++) {
      const idx = start + i
      if (idx >= n) break
      const p = i / len
      const freq = t.endFreq !== undefined ? t.freq + (t.endFreq - t.freq) * p : t.freq
      const phase = (i / SAMPLE_RATE) * freq
      let sample: number
      if (t.wave === 'square') sample = (phase % 1) < 0.5 ? 1 : -1
      else if (t.wave === 'sine') sample = Math.sin(phase * Math.PI * 2)
      else sample = noise()
      let env = 1
      if (i < attack) env = i / attack
      else if (i > len - decay) env = Math.max(0, (len - i) / decay)
      out[idx] += sample * vol * env
    }
  }
  // 软削波，防止叠加溢出
  for (let i = 0; i < n; i++) out[i] = Math.tanh(out[i])
  return out
}

function writeWav(file: string, samples: Float32Array): void {
  const n = samples.length
  const buffer = Buffer.alloc(44 + n * 2)
  buffer.write('RIFF', 0)
  buffer.writeUInt32LE(36 + n * 2, 4)
  buffer.write('WAVE', 8)
  buffer.write('fmt ', 12)
  buffer.writeUInt32LE(16, 16)
  buffer.writeUInt16LE(1, 20)          // PCM
  buffer.writeUInt16LE(1, 22)          // mono
  buffer.writeUInt32LE(SAMPLE_RATE, 24)
  buffer.writeUInt32LE(SAMPLE_RATE * 2, 28)
  buffer.writeUInt16LE(2, 32)
  buffer.writeUInt16LE(16, 34)
  buffer.write('data', 36)
  buffer.writeUInt32LE(n * 2, 40)
  for (let i = 0; i < n; i++) {
    buffer.writeInt16LE(Math.max(-32768, Math.min(32767, Math.round(samples[i] * 32767))), 44 + i * 2)
  }
  fs.writeFileSync(file, buffer)
}

const SFX: Record<string, ToneOpts[]> = {
  // 主武器射击：极轻短促，高频节流后不吵
  shoot: [{ freq: 880, endFreq: 620, dur: 0.06, wave: 'square', volume: 0.16 }],
  // 副武器发射：略厚实的拨片音
  wing_fire: [{ freq: 520, endFreq: 340, dur: 0.09, wave: 'square', volume: 0.22 }],
  // 小型病毒爆开
  explode_small: [
    { freq: 420, endFreq: 140, dur: 0.14, wave: 'noise', volume: 0.3, attack: 0.002 },
    { freq: 320, endFreq: 120, dur: 0.12, wave: 'square', volume: 0.18 },
  ],
  // 大型病毒/Boss 爆开：低频轰鸣
  explode_big: [
    { freq: 200, endFreq: 55, dur: 0.35, wave: 'noise', volume: 0.42, attack: 0.002, decay: 0.25 },
    { freq: 130, endFreq: 50, dur: 0.3, wave: 'square', volume: 0.28, decay: 0.2 },
  ],
  // 金币拾取：上行双音
  coin: [
    { freq: 988, dur: 0.05, wave: 'square', volume: 0.2 },
    { freq: 1319, dur: 0.09, wave: 'square', volume: 0.2, delay: 0.05 },
  ],
  // 玩家受击
  hit: [
    { freq: 180, endFreq: 70, dur: 0.22, wave: 'square', volume: 0.4, attack: 0.002 },
    { freq: 240, endFreq: 90, dur: 0.18, wave: 'noise', volume: 0.3, attack: 0.002 },
  ],
  // Boss/技能预警：双脉冲
  warning: [
    { freq: 440, dur: 0.09, wave: 'square', volume: 0.3 },
    { freq: 440, dur: 0.09, wave: 'square', volume: 0.3, delay: 0.15 },
  ],
  // 通关：上行琶音 C5 E5 G5 C6
  win: [523, 659, 784, 1047].map((f, i) => ({ freq: f, dur: 0.14, wave: 'square' as Wave, volume: 0.26, delay: i * 0.11 })),
  // 失败：下行三音
  lose: [392, 330, 262].map((f, i) => ({ freq: f, dur: 0.2, wave: 'square' as Wave, volume: 0.26, delay: i * 0.16 })),
  // 升级确认
  upgrade: [{ freq: 500, endFreq: 1200, dur: 0.14, wave: 'square', volume: 0.24 }],
}

function main(): void {
  const outDir = path.join(__dirname, '..', '..', 'miniprogram', 'assets', 'audio')
  fs.mkdirSync(outDir, { recursive: true })
  for (const [name, tones] of Object.entries(SFX)) {
    const file = path.join(outDir, `${name}.wav`)
    writeWav(file, synthesize(tones))
    console.log(`generated ${name}.wav (${fs.statSync(file).size} bytes)`)
  }
}

if (require.main === module) main()
