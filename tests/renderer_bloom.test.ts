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
    expect(sceneShader).toContain('if (kind == 5) glow *= 0.68')
    expect(bloomShader).toContain('min(max(center - vec3(0.48), vec3(0.0)), vec3(0.54))')
    expect(bloomShader).toContain('texture(uHigh, uv).rgb * 0.20')
    expect(bloomShader).toContain('color = min(color, vec3(0.62))')
    expect(compositeShader).toContain('clamp(value * 0.94, vec3(0.0), vec3(2.0))')
    expect(compositeShader).toContain('clamp(mapped, vec3(0.0), vec3(0.90))')
    expect(compositeShader).toContain('float bloomWeight = 0.055 + vignette * 0.025')
    expect(compositeShader).toContain('min(texture(uBloom, cameraUv + offset).rgb, vec3(0.48))')
    expect(compositeShader).toContain('float flashExposure = clamp(uFlash, 0.0, 1.0) * 0.24')
    expect(compositeShader).toContain('vec3 hdrColor = (scene + bloom * bloomWeight + vec3(flashExposure))')
    expect(compositeShader).toContain('outColor = vec4(toneMapAces(hdrColor), 1.0)')
    expect(compositeShader).not.toContain('mix(color, vec3(1.0), clamp(uFlash')

    renderer.draw(new Float32Array(46_852))

    expect(webgl.blendFunctions).toContainEqual([webgl.context.SRC_ALPHA, webgl.context.ONE_MINUS_SRC_ALPHA])
    expect(webgl.blendFunctions).not.toContainEqual([webgl.context.SRC_ALPHA, webgl.context.ONE])
  })
})
