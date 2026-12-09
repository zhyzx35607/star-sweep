import { afterEach, describe, expect, it, vi } from 'vitest'
import { advanceVisualTimeByTicks, bossPartIsVisible, createArenaRenderer, inspectCockpitTelemetry, inspectReactionAccent, inspectRenderFrame, inspectScreenEffectImpulse, inspectSectorPalette, inspectShipDamageEvents, inspectVirusVisualEffects } from '../web/src/renderer'

afterEach(() => vi.unstubAllGlobals())

interface FakeCanvasParent {
  style: Record<string, string>
  append(canvas: HTMLCanvasElement): void
}

function makeCanvas(
  parent: FakeCanvasParent,
  getContext: (kind: string) => unknown,
): HTMLCanvasElement {
  return {
    width: 320,
    height: 240,
    className: 'arena',
    style: {} as CSSStyleDeclaration,
    parentElement: parent as unknown as HTMLElement,
    offsetLeft: 0,
    offsetTop: 0,
    getContext,
    getBoundingClientRect: () => ({ width: 320, height: 240 }) as DOMRect,
    addEventListener: () => undefined,
    setAttribute: () => undefined,
    getAttribute: () => null,
    dispatchEvent: () => true,
  } as unknown as HTMLCanvasElement
}

function installFakeDocument(parent: FakeCanvasParent): HTMLCanvasElement[] {
  const appended: HTMLCanvasElement[] = []
  parent.append = canvas => appended.push(canvas)
  const context = {} as CanvasRenderingContext2D
  vi.stubGlobal('document', {
    querySelector: () => null,
    createElement: () => makeCanvas(parent, () => context),
  })
  return appended
}

function makeWebGlContext(): { context: WebGL2RenderingContext; setFramebufferComplete(complete: boolean): void } {
  let framebufferComplete = true
  const context = new Proxy({ FRAMEBUFFER_COMPLETE: 0x8cd5 }, {
    get(target, property) {
      if (property in target) return target[property as keyof typeof target]
      if (property === 'getShaderParameter' || property === 'getProgramParameter') return () => true
      if (property === 'getUniformLocation') return () => ({})
      if (property === 'checkFramebufferStatus') return () => framebufferComplete ? 0x8cd5 : 0
      if (property === 'createShader' || property === 'createProgram' || property === 'createTexture'
        || property === 'createFramebuffer' || property === 'createVertexArray' || property === 'createBuffer') {
        return () => ({})
      }
      return () => undefined
    },
  }) as unknown as WebGL2RenderingContext
  return { context, setFramebufferComplete: complete => { framebufferComplete = complete } }
}

describe('cockpit render telemetry', () => {
  it('shifts the Sector VI palette smoothly as Endless waves advance', () => {
    const sectorV = inspectSectorPalette(250)
    const firstEndlessWave = inspectSectorPalette(251)
    const midpoint = inspectSectorPalette(276)
    const nextPalette = inspectSectorPalette(301)
    const laterEndlessWave = inspectSectorPalette(451)

    expect(sectorV.sector).toBe(4)
    expect(firstEndlessWave).toEqual({
      sector: 5,
      primary: [0.16, 0.09, 0.38],
      secondary: [0.95, 0.78, 0.35],
    })
    expect(midpoint.sector).toBe(5)
    expect(midpoint.primary[0]).toBeCloseTo(0.12, 6)
    expect(midpoint.primary[1]).toBeCloseTo(0.165, 6)
    expect(midpoint.primary[2]).toBeCloseTo(0.5, 6)
    expect(midpoint.secondary[0]).toBeCloseTo(0.575, 6)
    expect(midpoint.secondary[1]).toBeCloseTo(0.85, 6)
    expect(midpoint.secondary[2]).toBeCloseTo(0.675, 6)
    expect(nextPalette.primary).toEqual([0.08, 0.24, 0.62])
    expect(nextPalette.secondary).toEqual([0.2, 0.92, 1])
    expect(laterEndlessWave.primary).not.toEqual(firstEndlessWave.primary)
    expect(inspectSectorPalette(300).primary[0]).toBeCloseTo(inspectSectorPalette(301).primary[0], 3)
    expect(inspectSectorPalette(Number.NaN)).toEqual(inspectSectorPalette(1))
  })

  it('keeps every Endless palette boundary continuous, including the cycle wrap', () => {
    const boundaries = [301, 351, 401, 451, 501, 551]

    for (const wave of boundaries) {
      const before = inspectSectorPalette(wave - 1)
      const atBoundary = inspectSectorPalette(wave)
      const nextFrame = inspectSectorPalette(wave)

      expect(atBoundary.sector).toBe(5)
      expect(atBoundary).toEqual(nextFrame)
      for (const channel of [0, 1, 2] as const) {
        expect(Math.abs(atBoundary.primary[channel] - before.primary[channel])).toBeLessThan(0.001)
        expect(Math.abs(atBoundary.secondary[channel] - before.secondary[channel])).toBeLessThan(0.001)
      }
    }
  })

  it('bounds every bridge instance count before frame construction', () => {
    const data = new Float32Array(46_852)
    const metadata = 5_244
    data[2] = 12
    data[3] = 700
    data[7] = 4_200
    data[metadata + 1] = 300
    data[metadata] = 1_200
    data[metadata + 2] = 130
    data[metadata + 3] = 8
    data[metadata + 4] = 32
    data[metadata + 5] = 96
    data[metadata + 6] = 512

    expect(inspectRenderFrame(data)).toEqual({
      ships: 10,
      viruses: 512,
      projectiles: 4_096,
      enemyOrbs: 1_024,
      attacks: 128,
      bosses: 4,
      bossParts: 16,
      clouds: 48,
      effects: 256,
      sector: 5,
    })
  })

  it('hides a destroyed boss part by its current health', () => {
    expect(bossPartIsVisible(0)).toBe(false)
    expect(bossPartIsVisible(0.01)).toBe(true)
    expect(bossPartIsVisible(Number.NaN)).toBe(false)
  })

  it('decodes live player, campaign, score, overdrive, and Boss state', () => {
    const data = new Float32Array(46_852)
    const metadata = 5_244
    const boss = 45_196
    data[2] = 4
    data[3] = 2
    data[metadata + 1] = 65
    data[metadata + 14] = 3
    data[metadata + 15] = 9
    data[metadata + 3] = 1
    data[metadata + 8] = 0.75
    data[metadata + 9] = 123_456
    data[metadata + 12] = 0.8
    data[metadata + 13] = 0.4
    data[boss + 2] = 0.65
    data[boss + 4] = 0.25
    data[boss + 5] = 2
    data[boss + 7] = 6

    const telemetry = inspectCockpitTelemetry(data)
    expect(telemetry).toMatchObject({
      level: 65,
      wave: 3,
      remaining: 2,
      plannedRemaining: 9,
      score: 123_456,
      ships: 4,
      overdrive: 0.75,
      boss: { id: 6, phase: 2 },
    })
    expect(telemetry.hitPoints).toBeCloseTo(0.8, 6)
    expect(telemetry.shield).toBeCloseTo(0.4, 6)
    expect(telemetry.boss?.hitPoints).toBeCloseTo(0.65, 6)
    expect(telemetry.boss?.stagger).toBeCloseTo(0.25, 6)
  })

  it('shows stable standby values before WASM initialization', () => {
    expect(inspectCockpitTelemetry(null)).toEqual({
      hitPoints: 0,
      shield: 0,
      level: 1,
      wave: 1,
      remaining: 0,
      plannedRemaining: 0,
      score: 0,
      ships: 1,
      overdrive: 0,
      boss: null,
    })
  })

  it('extracts real hit damage by source ship and ignores unrelated or unattributed effects', () => {
    const data = new Float32Array(46_852)
    const metadata = 5_244
    const fxStart = 45_572
    data[metadata + 6] = 4
    data.set([1, 30, 40, 12.5, 2], fxStart)
    data.set([2, 30, 40, 8, 2], fxStart + 5)
    data.set([1, 30, 40, 6, 255], fxStart + 10)
    data.set([1, 30, 40, 3.25, 0], fxStart + 15)

    expect(inspectShipDamageEvents(data)).toEqual([
      { slot: 2, damage: 12.5 },
      { slot: 0, damage: 3.25 },
    ])
    expect(inspectShipDamageEvents(null)).toEqual([])
  })

  it('derives damage fractures and a localized, decaying hit flash from bridge values', () => {
    const impacts = [{ x: 101, y: 200, tick: 40 }]
    const effects = inspectVirusVisualEffects(40, 100, 104, 203, 20, 43, impacts)

    expect(effects.damage).toBeCloseTo(0.6, 6)
    expect(effects.hitFlash).toBeCloseTo((1 - 3 / 9) * (1 - Math.sqrt(18) / 32), 6)
    expect(inspectVirusVisualEffects(40, 100, 180, 203, 20, 43, impacts).hitFlash).toBe(0)
    expect(inspectVirusVisualEffects(40, 100, 104, 203, 20, 49, impacts).hitFlash).toBe(0)
  })

  it('uses a distinct accent for each Rust elemental reaction', () => {
    const accents = Array.from({ length: 6 }, (_, variant) => inspectReactionAccent(variant))

    expect(new Set(accents.map(accent => accent.join(','))).size).toBe(6)
    expect(inspectReactionAccent(0)).toEqual([1, 0.55, 0.22])
    expect(inspectReactionAccent(99)).toEqual(accents[5])
  })
})

describe('deterministic screen presentation impulses', () => {
  it('slows renderer animation by authoritative ticks without changing tick progression', () => {
    expect(advanceVisualTimeByTicks(1, 4)).toEqual({ visualSteps: 0.28, slowMotionTicks: 3 })
    expect(advanceVisualTimeByTicks(5, 2)).toEqual({ visualSteps: 3.56, slowMotionTicks: 0 })
    expect(advanceVisualTimeByTicks(0, 2)).toEqual({ visualSteps: 0, slowMotionTicks: 2 })
  })

  it('maps an explicit overdrive event to a bounded camera, flash, and slow-motion impulse', () => {
    expect(inspectScreenEffectImpulse(5, 1, 120, 2)).toMatchObject({
      shake: 7,
      zoom: 0.07,
      flash: 0.3,
      slowMotionTicks: 8,
    })
  })

  it('gives a nuclear event a stronger impulse and maps completion events separately', () => {
    expect(inspectScreenEffectImpulse(5, 180, 120, 2)).toMatchObject({
      shake: 17,
      zoom: 0.15,
      flash: 0.9,
      slowMotionTicks: 28,
    })
    expect(inspectScreenEffectImpulse(22, 0, 120, 2)?.slowMotionTicks).toBe(24)
    expect(inspectScreenEffectImpulse(22, 3, 120, 2)?.slowMotionTicks).toBe(8)
  })

  it('keeps event impulses reproducible and ignores non-impact events', () => {
    const first = inspectScreenEffectImpulse(21, 1, 900, 4)
    const repeated = inspectScreenEffectImpulse(21, 1, 900, 4)

    expect(first).toEqual(repeated)
    expect(first).toMatchObject({ shake: 11, zoom: 0.085, flash: 0.4, slowMotionTicks: 16 })
    expect(inspectScreenEffectImpulse(0, 1, 900)).toBeNull()
    expect(inspectScreenEffectImpulse(5, 0.2, 900)).toBeNull()
  })
})

describe('arena renderer fallback', () => {
  it('uses the source canvas when WebGL2 is unavailable', () => {
    const parent: FakeCanvasParent = { style: {}, append: () => undefined }
    const appended = installFakeDocument(parent)
    const requestedContexts: string[] = []
    const context = {} as CanvasRenderingContext2D
    const canvas = makeCanvas(parent, kind => {
      requestedContexts.push(kind)
      return kind === '2d' ? context : null
    })

    const renderer = createArenaRenderer(canvas)

    expect(requestedContexts).toEqual(['webgl2', '2d'])
    expect(appended).toHaveLength(0)
    expect(() => renderer.resize(640, 480)).not.toThrow()
    expect(() => renderer.draw(null)).not.toThrow()
  })

  it('creates an overlay Canvas2D renderer when WebGL2 initialization fails', () => {
    const parent: FakeCanvasParent = { style: {}, append: () => undefined }
    const appended = installFakeDocument(parent)
    const failedContext = new Proxy({}, {
      get(_target, property) {
        if (property === 'createShader') return () => null
        return () => undefined
      },
    })
    const canvas = makeCanvas(parent, kind => kind === 'webgl2' ? failedContext : {} as CanvasRenderingContext2D)

    const renderer = createArenaRenderer(canvas)

    expect(appended).toHaveLength(1)
    expect(appended[0]?.style.position).toBe('absolute')
    expect(canvas.style.visibility).toBe('hidden')
    expect(() => renderer.resize(640, 480)).not.toThrow()
    expect(() => renderer.draw(null)).not.toThrow()
  })

  it('switches to the overlay Canvas2D renderer when a resized framebuffer is incomplete', () => {
    const parent: FakeCanvasParent = { style: {}, append: () => undefined }
    const appended = installFakeDocument(parent)
    const webgl = makeWebGlContext()
    const canvas = makeCanvas(parent, kind => kind === 'webgl2' ? webgl.context : {} as CanvasRenderingContext2D)
    const renderer = createArenaRenderer(canvas)

    webgl.setFramebufferComplete(false)
    expect(() => renderer.resize(640, 480)).not.toThrow()
    expect(appended).toHaveLength(2)
    expect(appended[1]?.width).toBe(640)
    expect(appended[1]?.height).toBe(480)
    expect(canvas.style.visibility).toBe('hidden')
    expect(() => renderer.resize(800, 600)).not.toThrow()
    expect(() => renderer.draw(null)).not.toThrow()
  })
})
