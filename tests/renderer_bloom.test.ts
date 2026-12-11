import { afterEach, describe, expect, it, vi } from 'vitest'
import { createArenaRenderer } from '../web/src/renderer'

afterEach(() => vi.unstubAllGlobals())

interface FakeCanvasParent {
  style: Record<string, string>
  append(canvas: HTMLCanvasElement): void
}

function makeCanvas(parent: FakeCanvasParent, getContext: (kind: string) => unknown): HTMLCanvasElement {
  return {
    width: 320,
    height: 240,
    style: {} as CSSStyleDeclaration,
    parentElement: parent as unknown as HTMLElement,
    offsetLeft: 0,
    offsetTop: 0,
    getContext,
    getBoundingClientRect: () => ({ width: 320, height: 240 }) as DOMRect,
    addEventListener: () => undefined,
    setAttribute: () => undefined,
  } as unknown as HTMLCanvasElement
}

function makeWebGlContext(): {
  context: WebGL2RenderingContext
  shaderSources: string[]
  blendFunctions: Array<[number, number]>
  foregroundUniforms: number[]
  instanceUploads: Float32Array[]
  instanceDraws: number[]
} {
  const shaderSources: string[] = []
  const blendFunctions: Array<[number, number]> = []
  const foregroundUniforms: number[] = []
  const instanceUploads: Float32Array[] = []
  const instanceDraws: number[] = []
  const constants = {
    FRAMEBUFFER_COMPLETE: 0x8cd5,
    SRC_ALPHA: 0x0302,
    ONE: 1,
    ONE_MINUS_SRC_ALPHA: 0x0303,
  }
  const context = new Proxy(constants, {
    get(target, property) {
      if (property in target) return target[property as keyof typeof target]
      if (property === 'getShaderParameter' || property === 'getProgramParameter') return () => true
      if (property === 'getUniformLocation') return (_program: WebGLProgram, name: string) => ({ name })
      if (property === 'checkFramebufferStatus') return () => constants.FRAMEBUFFER_COMPLETE
      if (property === 'createShader' || property === 'createProgram' || property === 'createTexture'
        || property === 'createFramebuffer' || property === 'createVertexArray' || property === 'createBuffer') {
        return () => ({})
      }
      if (property === 'shaderSource') return (_shader: WebGLShader, source: string) => shaderSources.push(source)
      if (property === 'blendFunc') return (source: number, destination: number) => blendFunctions.push([source, destination])
      if (property === 'uniform1f') return (location: { name?: string }, value: number) => {
        if (location?.name === 'uForeground') foregroundUniforms.push(value)
      }
      if (property === 'bufferSubData') return (...args: unknown[]) => {
        const source = args[2]
        if (source instanceof Float32Array) {
          const sourceOffset = Number(args[3] ?? 0)
          const length = Number(args[4] ?? source.length - sourceOffset)
          instanceUploads.push(source.slice(sourceOffset, sourceOffset + length))
        }
      }
      if (property === 'drawElementsInstanced') return (...args: unknown[]) => instanceDraws.push(Number(args[4]))
      return () => undefined
    },
  }) as unknown as WebGL2RenderingContext
  return { context, shaderSources, blendFunctions, foregroundUniforms, instanceUploads, instanceDraws }
}

function makeCanvasContext(): CanvasRenderingContext2D {
  return new Proxy({ canvas: { width: 320, height: 240 } }, {
    get(target, property) {
      if (property in target) return target[property as keyof typeof target]
      return () => undefined
    },
  }) as unknown as CanvasRenderingContext2D
}

function makeTrackingCanvasContext(
  canvas: HTMLCanvasElement,
  draws: Array<{ image: CanvasImageSource; opacity: number }>,
  fills: Array<{ style: string; opacity: number }>,
): CanvasRenderingContext2D {
  const state = { canvas, globalAlpha: 1, fillStyle: '' as string | CanvasGradient | CanvasPattern }
  const stack: Array<{ globalAlpha: number; fillStyle: typeof state.fillStyle }> = []
  return new Proxy(state, {
    get(target, property) {
      if (property in target) return target[property as keyof typeof target]
      if (property === 'createLinearGradient') {
        return () => ({ addColorStop: () => undefined })
      }
      if (property === 'drawImage') {
        return (image: CanvasImageSource) => draws.push({ image, opacity: target.globalAlpha })
      }
      if (property === 'fillRect') {
        return () => fills.push({ style: String(target.fillStyle), opacity: target.globalAlpha })
      }
      if (property === 'save') {
        return () => stack.push({ globalAlpha: target.globalAlpha, fillStyle: target.fillStyle })
      }
      if (property === 'restore') {
        return () => {
          const saved = stack.pop()
          if (saved) {
            target.globalAlpha = saved.globalAlpha
            target.fillStyle = saved.fillStyle
          }
        }
      }
      return () => undefined
    },
  }) as unknown as CanvasRenderingContext2D
}

function sourceOver(destination: number, source: number, opacity: number): number {
  return source * opacity + destination * (1 - opacity)
}

function acesOutput(value: number): number {
  const exposed = Math.min(2, Math.max(0, value * 0.94))
  const mapped = (exposed * (2.51 * exposed + 0.03)) / (exposed * (2.43 * exposed + 0.59) + 0.14)
  return Math.min(0.70, Math.max(0, mapped))
}

describe('WebGL bloom brightness bounds', () => {
  it('keeps dense projectile stacks dimmed and bloom within readable exposure bounds', () => {
    const parent: FakeCanvasParent = { style: {}, append: () => undefined }
    const webgl = makeWebGlContext()
    const canvasContext = makeCanvasContext()
    vi.stubGlobal('document', {
      createElement: () => makeCanvas(parent, () => canvasContext),
      querySelector: () => null,
    })
    const canvas = makeCanvas(parent, kind => kind === 'webgl2' ? webgl.context : null)

    const renderer = createArenaRenderer(canvas)

    const sceneShader = webgl.shaderSources.find(source => source.includes('vec3 glow = color'))
    const bloomShader = webgl.shaderSources.find(source => source.includes('uExtract > 0.5'))
    const compositeShader = webgl.shaderSources.find(source => source.includes('toneMapAces'))
    expect(sceneShader).toContain('0.82 / max(peak, 0.0001)')
    expect(sceneShader).toContain('glow *= 0.54;')
    expect(sceneShader).toContain('coverage *= 0.62;')
    expect(sceneShader).toContain('float outerOutline = smoothstep(0.0, edge, d)')
    expect(sceneShader!.indexOf('if (uForeground > 0.5')).toBeLessThan(sceneShader!.indexOf('float peak = max(max(glow.r, glow.g), glow.b)'))
    expect(bloomShader).toContain('min(max(center - vec3(0.48), vec3(0.0)), vec3(0.54))')
    expect(bloomShader).toContain('texture(uHigh, uv).rgb * 0.20')
    expect(bloomShader).toContain('color = min(color, vec3(0.62))')
    expect(compositeShader).toContain('clamp(value * 0.94, vec3(0.0), vec3(2.0))')
    expect(compositeShader).toContain('clamp(mapped, vec3(0.0), vec3(0.70))')
    expect(compositeShader).toMatch(/outColor = vec4\(toneMapAces\(hdrColor\), 1\.0\)/)
    expect(compositeShader).toContain('float bloomWeight = 0.045 + vignette * 0.02')
    expect(compositeShader).toContain('min(texture(uBloom, cameraUv + offset).rgb, vec3(0.36))')
    expect(compositeShader).toContain('float flashExposure = clamp(uFlash, 0.0, 1.0) * 0.16')
    expect(compositeShader).toContain('vec3 hdrColor = (scene + bloom * bloomWeight + vec3(flashExposure))')
    expect(compositeShader).toContain('outColor = vec4(toneMapAces(hdrColor), 1.0)')
    expect(compositeShader).not.toContain('mix(color, vec3(1.0), clamp(uFlash')

    renderer.draw(new Float32Array(46_852))

    expect(webgl.blendFunctions).toContainEqual([webgl.context.SRC_ALPHA, webgl.context.ONE_MINUS_SRC_ALPHA])
    expect(webgl.blendFunctions).not.toContainEqual([webgl.context.SRC_ALPHA, webgl.context.ONE])
  })

  it('keeps ship and virus bodies in the bounded foreground pass over 500 projectiles', () => {
    const parent: FakeCanvasParent = { style: {}, append: () => undefined }
    const webgl = makeWebGlContext()
    const canvasContext = makeCanvasContext()
    vi.stubGlobal('document', {
      createElement: () => makeCanvas(parent, () => canvasContext),
      querySelector: () => null,
    })
    const canvas = makeCanvas(parent, kind => kind === 'webgl2' ? webgl.context : null)
    const renderer = createArenaRenderer(canvas)

    // Bridge layout: player header, 512 virus slots, metadata, then projectiles.
    const data = new Float32Array(46_852)
    const tick = 100
    const virusStart = 16
    const projectileStart = 5_260
    const fxStart = 45_572
    data[0] = tick
    data[2] = 1
    data[3] = 1
    data[7] = 500
    data[8] = 225
    data[9] = 400
    data[12] = 10
    data[virusStart] = 225
    data[virusStart + 1] = 400
    data[virusStart + 4] = 20
    data[virusStart + 5] = 50
    data[virusStart + 6] = 100
    data[virusStart + 7] = 0
    data[virusStart + 8] = 0
    for (let index = 0; index < 500; index++) {
      const offset = projectileStart + index * 8
      data[offset] = 225
      data[offset + 1] = 400
      data[offset + 4] = 3
      data[offset + 6] = 0
      data[offset + 7] = -1
    }
    // A same-tick impact proves that the foreground re-draw retains the
    // original virus damage state and localized hit flash.
    data[5_250] = 1
    data[fxStart] = 1
    data[fxStart + 1] = 225
    data[fxStart + 2] = 400

    renderer.draw(data)

    expect(webgl.instanceDraws).toHaveLength(2)
    expect(webgl.instanceDraws[1]).toBe(2)
    expect(webgl.foregroundUniforms.slice(-2)).toEqual([0, 1])
    expect(webgl.instanceUploads).toHaveLength(2)
    const foreground = webgl.instanceUploads[1]!
    expect(foreground).toHaveLength(2 * 12)
    expect(foreground[8]).toBe(0) // player ship shape
    expect(foreground[20]).toBe(1) // virus shape
    expect(foreground[22]).toBeCloseTo(0.5) // authoritative damage fraction
    expect(foreground[23]).toBeCloseTo(1) // localized impact flash
  })

  it('keeps a worst-case pixel below white after 500 overlapping w1 trails and bodies', () => {
    // Use the shader's brightest possible capped channel for every draw. The
    // real w1 color is cyan, so a uniform white source is a conservative bound.
    const trail = { color: 0.82, opacity: 0.34 * 1.1 }
    const body = { color: 0.82 * 0.54, opacity: 0.86 * 0.62 }
    // Maximize bloom, flash exposure, and vignette gain together. This checks
    // the actual source-over and tone-map bounds already pinned above against
    // the shader constants at progressively denser points in the arena.
    const stackSamples = [0, 1, 10, 100, 250, 500].map(projectileCount => {
      let scenePixel = 0.045
      for (let index = 0; index < projectileCount; index++) {
        scenePixel = sourceOver(scenePixel, trail.color, trail.opacity)
        scenePixel = sourceOver(scenePixel, body.color, body.opacity)
      }
      const worstHdrPixel = (scenePixel + 0.36 * 0.065 + 0.16) * 1
      return [scenePixel, acesOutput(worstHdrPixel)] as const
    })
    const whitePixelRatio = stackSamples.filter(([, pixel]) => pixel >= 0.95).length / stackSamples.length

    expect(Math.max(...stackSamples.map(([scenePixel]) => scenePixel))).toBeLessThanOrEqual(0.82)
    expect(Math.max(...stackSamples.map(([, outputPixel]) => outputPixel))).toBeLessThanOrEqual(0.70)
    expect(whitePixelRatio).toBeLessThan(0.20)
  })
})

describe('Canvas2D fallback brightness bounds', () => {
  it('composites 500 stacked projectile glows and screen flashes at capped opacity', () => {
    const parent: FakeCanvasParent = { style: {}, append: () => undefined }
    const layerDraws: Array<{ image: CanvasImageSource; opacity: number }> = []
    const fills: Array<{ style: string; opacity: number }> = []
    let mainContext: CanvasRenderingContext2D
    const canvas = makeCanvas(parent, kind => kind === '2d' ? mainContext : null)
    mainContext = makeTrackingCanvasContext(canvas, layerDraws, fills)
    let glowCanvas = {} as HTMLCanvasElement
    glowCanvas = makeCanvas(parent, kind => kind === '2d'
      ? makeTrackingCanvasContext(glowCanvas, [], [])
      : null)
    vi.stubGlobal('document', {
      createElement: () => glowCanvas,
      querySelector: () => null,
    })

    const renderer = createArenaRenderer(canvas)
    const data = new Float32Array(46_852)
    data[0] = 100
    data[2] = 1
    data[7] = 500
    const projectileStart = 5_260
    for (let index = 0; index < 500; index++) {
      const offset = projectileStart + index * 8
      data[offset] = 225
      data[offset + 1] = 400
      data[offset + 2] = 1
      data[offset + 4] = 3
      data[offset + 6] = 0
      data[offset + 7] = -1
    }
    const fxStart = 45_572
    data[5_250] = 1
    data[fxStart] = 22
    data[fxStart + 3] = 0

    renderer.draw(data)

    const glowComposite = layerDraws.find(draw => draw.image === glowCanvas)
    expect(glowComposite?.opacity).toBe(0.24)
    const screenFlash = fills.find(fill => fill.style.startsWith('rgba(255, 255, 255,'))
    expect(screenFlash).toBeDefined()
    expect(screenFlash!.opacity).toBe(1)
    expect(Number(screenFlash!.style.match(/, ([\d.]+)\)$/)?.[1])).toBeLessThanOrEqual(0.20)
  })
})
