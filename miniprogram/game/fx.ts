// 特效池：飘字/粒子/激光束/冲击环/链式闪电/星空背景的衰减、清理与绘制。
// 从 world.ts 拆出（纯结构重构，无行为变化）：逻辑层仍按原顺序推入公开池数组，
// 渲染层按原顺序读取；headless 模式下推入仍发生、update 时整体清空（与原实现一致）。
import { Beam, FloatText, Lightning, Particle, Ring, Star } from './worldTypes'

// 粒子池上限（2026-09-07 性能）：分裂树收束瞬间数十只同时死亡会爆发粒子洪峰，
// 无上限推入会在真机上造成一帧卡死。超限时丢弃最旧粒子（视觉上只损失最早几点光斑）。
export const MAX_FX_PARTICLES = 480

export class FxPool {
  texts: FloatText[] = []
  particles: Particle[] = []
  beams: Beam[] = []
  rings: Ring[] = []
  lightnings: Lightning[] = []
  stars: Star[] = []

  constructor(
    private readonly headless: boolean,
    private readonly fxRandom: () => number,
    private readonly W: number,
    private readonly H: number,
  ) {
    for (let i = 0; i < 40; i++) {
      this.stars.push({ x: this.fxRandom() * W, y: this.fxRandom() * H, s: 20 + this.fxRandom() * 60 })
    }
  }

  addText(x: number, y: number, text: string, color: string): void {
    if (this.headless) return
    this.texts.push({ x, y, text, color, ttl: 0.7 })
  }

  // 粒子统一入口：全池封顶，超限逐出最旧粒子
  pushParticle(p: Particle): void {
    if (this.headless) return
    if (this.particles.length >= MAX_FX_PARTICLES) this.particles.shift()
    this.particles.push(p)
  }

  boom(x: number, y: number, color: string, count: number): void {
    if (this.headless) return
    for (let i = 0; i < count; i++) {
      const a = this.fxRandom() * Math.PI * 2
      const sp = 60 + this.fxRandom() * 160
      this.pushParticle({
        x, y,
        vx: Math.cos(a) * sp,
        vy: Math.sin(a) * sp,
        r: 2 + this.fxRandom() * 3,
        color,
        ttl: 0.4 + this.fxRandom() * 0.4,
      })
    }
  }

  update(dt: number): void {
    if (this.headless) {
      this.texts = []
      this.particles = []
      this.beams = []
      this.rings = []
      this.lightnings = []
      this.stars = []
      return
    }
    for (const t of this.texts) {
      t.y -= 40 * dt
      t.ttl -= dt
    }
    this.texts = this.texts.filter(t => t.ttl > 0)
    for (const p of this.particles) {
      p.x += p.vx * dt
      p.y += p.vy * dt
      p.ttl -= dt
    }
    this.particles = this.particles.filter(p => p.ttl > 0)
    for (const b of this.beams) {
      b.ttl -= dt
    }
    this.beams = this.beams.filter(b => b.ttl > 0)
    for (const r of this.rings) {
      r.ttl -= dt
      r.r = r.maxR * (1 - r.ttl / r.maxTtl)
    }
    this.rings = this.rings.filter(r => r.ttl > 0)
    for (const l of this.lightnings) {
      l.ttl -= dt
    }
    this.lightnings = this.lightnings.filter(l => l.ttl > 0)
    for (const s of this.stars) {
      s.y += s.s * dt
      if (s.y > this.H) {
        s.y = -4
        s.x = this.fxRandom() * this.W
      }
    }
  }

  // ---------- 渲染（调用顺序与原 world.render 内联代码一致） ----------

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  renderStars(ctx: any): void {
    ctx.fillStyle = 'rgba(255,255,255,0.5)'
    for (const s of this.stars) {
      ctx.fillRect(s.x, s.y, 2, 2)
    }
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  renderBeams(ctx: any, fallbackY: number): void {
    for (const b of this.beams) {
      const beamBottom = b.y !== undefined ? b.y : fallbackY
      ctx.globalAlpha = Math.max(0, Math.min(1, b.ttl / 0.15))
      ctx.fillStyle = b.color
      ctx.fillRect(b.x - b.w / 2, 0, b.w, beamBottom)
      ctx.fillStyle = '#ffffff'
      ctx.fillRect(b.x - 1, 0, 2, beamBottom)
    }
    ctx.globalAlpha = 1
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  renderParticles(ctx: any): void {
    for (const p of this.particles) {
      ctx.globalAlpha = Math.max(0, Math.min(1, p.ttl * 2))
      ctx.fillStyle = p.color
      ctx.beginPath()
      ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2)
      ctx.fill()
    }
    ctx.globalAlpha = 1
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  renderRings(ctx: any): void {
    for (const r of this.rings) {
      ctx.globalAlpha = Math.max(0, Math.min(1, (r.ttl / r.maxTtl) * 0.9))
      ctx.strokeStyle = r.color
      ctx.lineWidth = 3
      ctx.beginPath()
      ctx.arc(r.x, r.y, r.r, 0, Math.PI * 2)
      ctx.stroke()
    }
    ctx.globalAlpha = 1
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  renderTexts(ctx: any): void {
    for (const t of this.texts) {
      ctx.globalAlpha = Math.max(0, Math.min(1, t.ttl * 2))
      ctx.fillStyle = t.color
      ctx.font = '12px sans-serif'
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText(t.text, t.x, t.y)
    }
    ctx.globalAlpha = 1
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  renderLightnings(ctx: any): void {
    for (const l of this.lightnings) {
      ctx.globalAlpha = Math.max(0, Math.min(1, l.ttl / 0.18))
      ctx.strokeStyle = l.color
      ctx.lineWidth = 2.5
      ctx.beginPath()
      ctx.moveTo(l.pts[0], l.pts[1])
      for (let i = 2; i < l.pts.length - 1; i += 2) {
        const mx = (l.pts[i - 2] + l.pts[i]) / 2 + (this.fxRandom() - 0.5) * 16
        const my = (l.pts[i - 1] + l.pts[i + 1]) / 2 + (this.fxRandom() - 0.5) * 16
        ctx.lineTo(mx, my)
        ctx.lineTo(l.pts[i], l.pts[i + 1])
      }
      ctx.stroke()
    }
    ctx.globalAlpha = 1
  }
}
