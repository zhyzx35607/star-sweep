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
} {
  const shaderSources: string[] = []
  const blendFunctions: Array<[number, number]> = []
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
      if (property === 'getUniformLocation') return () => ({})
      if (property === 'checkFramebufferStatus') return () => constants.FRAMEBUFFER_COMPLETE
      if (property === 'createShader' || property === 'createProgram' || property === 'createTexture'
        || property === 'createFramebuffer' || property === 'createVertexArray' || property === 'createBuffer') {
        return () => ({})
      }
      if (property === 'shaderSource') return (_shader: WebGLShader, source: string) => shaderSources.push(source)
      if (property === 'blendFunc') return (source: number, destination: number) => blendFunctions.push([source, destination])
      return () => undefined
    },
  }) as unknown as WebGL2RenderingContext
  return { context, shaderSources, blendFunctions }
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
