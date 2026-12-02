import { audio } from './audio'
import { describeVirus, populateVirusCatalog } from './encyclopedia'
import { migrateLegacySaves } from './save'

try {
  migrateLegacySaves(window.localStorage)
} catch {
  // Browsers can deny storage access in private or sandboxed contexts.
}

type RustGame = {
  set_pointer(x: number, y: number, active: boolean): void
  set_overdrive(active: boolean): void
  step(): bigint
  render_data(): number
  render_data_len(): number
  render_data_ptr(): number
  tick(): bigint
  spawn_demo_virus(species: number, x: number, y: number): boolean
}

type WasmModule = {
  default: () => Promise<void>
  linear_memory: () => WebAssembly.Memory
  WasmGame: new (seed: number) => RustGame
}

const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
const ctx = canvas.getContext('webgl2', { alpha: false, antialias: true })
const fallback = ctx ? null : canvas.getContext('2d')
const status = document.querySelector<HTMLElement>('#status')!
const score = document.querySelector<HTMLElement>('#score')!
const startButton = document.querySelector<HTMLButtonElement>('#start')!
const studio = document.querySelector<HTMLElement>('#studio')!
const virusKind = document.querySelector<HTMLSelectElement>('#virusKind')!
const virusDescription = document.querySelector<HTMLElement>('#virusDescription')!
const gameUrl = new URL('wasm-pkg/starsweep_wasm.js', document.baseURI).href
const renderPoints = new Float32Array(513 * 5)

let game: RustGame | null = null
let data: Float32Array | null = null
let running = false
let pointer = { x: 225, y: 650 }
let overdrive = false
let tickAccumulator = 0
let previousFrame = 0
let glProgram: WebGLProgram | null = null
let glBuffer: WebGLBuffer | null = null

function shader(gl: WebGL2RenderingContext, kind: number, source: string): WebGLShader {
  const result = gl.createShader(kind)
  if (!result) throw new Error('WebGL shader allocation failed')
  gl.shaderSource(result, source)
  gl.compileShader(result)
  if (!gl.getShaderParameter(result, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(result) ?? 'shader compile failed')
  return result
}

function createPipeline(gl: WebGL2RenderingContext): void {
  const vertex = shader(gl, gl.VERTEX_SHADER, `#version 300 es
    in vec2 position; in vec3 tint; out vec3 color; void main(){gl_Position=vec4(position,0.,1.); gl_PointSize=11.; color=tint;}`)
  const fragment = shader(gl, gl.FRAGMENT_SHADER, `#version 300 es
    precision highp float; in vec3 color; out vec4 outColor; void main(){vec2 p=gl_PointCoord-.5; float d=dot(p,p); if(d>.25) discard; float glow=exp(-d*14.); outColor=vec4(color*(.5+glow*1.8),1.);}`)
  glProgram = gl.createProgram()
  if (!glProgram) throw new Error('WebGL program allocation failed')
  gl.attachShader(glProgram, vertex); gl.attachShader(glProgram, fragment); gl.linkProgram(glProgram)
  if (!gl.getProgramParameter(glProgram, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(glProgram) ?? 'shader link failed')
  glBuffer = gl.createBuffer()
  gl.useProgram(glProgram)
  gl.bindBuffer(gl.ARRAY_BUFFER, glBuffer)
  gl.bufferData(gl.ARRAY_BUFFER, renderPoints.byteLength, gl.DYNAMIC_DRAW)
  const position = gl.getAttribLocation(glProgram, 'position')
  const tint = gl.getAttribLocation(glProgram, 'tint')
  gl.enableVertexAttribArray(position); gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 20, 0)
  gl.enableVertexAttribArray(tint); gl.vertexAttribPointer(tint, 3, gl.FLOAT, false, 20, 8)
}

function resize(): void {
  const box = canvas.getBoundingClientRect()
  const ratio = Math.min(devicePixelRatio || 1, 2)
  canvas.width = Math.max(1, Math.floor(box.width * ratio))
  canvas.height = Math.max(1, Math.floor(box.height * ratio))
  if (ctx) ctx.viewport(0, 0, canvas.width, canvas.height)
  draw()
}

function draw(): void {
  if (!data) return
  const gl = ctx
  if (gl && glProgram && glBuffer) {
    let pointCount = 1
    renderPoints[0] = data[8] / 225 - 1
    renderPoints[1] = 1 - data[9] / 400
    renderPoints[2] = 0.25
    renderPoints[3] = 0.95
    renderPoints[4] = 0.86
    const count = Math.min(512, data[3])
    for (let i = 0, offset = 16; i < count; i++, offset += 10) {
      const boss = data[offset + 7] > 1
      const pointOffset = pointCount * 5
      renderPoints[pointOffset] = data[offset] / 225 - 1
      renderPoints[pointOffset + 1] = 1 - data[offset + 1] / 400
      renderPoints[pointOffset + 2] = boss ? 1 : 0.95
      renderPoints[pointOffset + 3] = boss ? 0.2 : 0.38
      renderPoints[pointOffset + 4] = boss ? 0.45 : 0.75
      pointCount++
    }
    gl.clearColor(0.015, 0.025, 0.075, 1); gl.clear(gl.COLOR_BUFFER_BIT)
    gl.useProgram(glProgram); gl.bindBuffer(gl.ARRAY_BUFFER, glBuffer)
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, renderPoints, 0, pointCount * 5)
    gl.drawArrays(gl.POINTS, 0, pointCount)
  } else if (fallback) {
    fallback.fillStyle = '#05091c'; fallback.fillRect(0, 0, canvas.width, canvas.height)
    fallback.fillStyle = '#42f4dd'; fallback.beginPath(); fallback.arc(data[8] * canvas.width / 450, data[9] * canvas.height / 800, 9, 0, Math.PI * 2); fallback.fill()
    for (let i = 0, offset = 16; i < data[3]; i++, offset += 10) {
      fallback.fillStyle = data[offset + 7] > 1 ? '#ff5470' : '#b986ff'; fallback.beginPath(); fallback.arc(data[offset] * canvas.width / 450, data[offset + 1] * canvas.height / 800, Math.max(4, data[offset + 4] * canvas.width / 450), 0, Math.PI * 2); fallback.fill()
    }
  }
}

function frame(time: number): void {
  if (!running || !game || !data) return
  const elapsed = Math.min(100, time - previousFrame); previousFrame = time
  tickAccumulator += elapsed
  while (tickAccumulator >= 1000 / 60) {
    game.step(); tickAccumulator -= 1000 / 60
    score.textContent = `TICK ${game.tick().toString().padStart(6, '0')} · HASH ${data[1].toString(16).padStart(8, '0')}`
  }
  draw(); requestAnimationFrame(frame)
}

async function launch(): Promise<void> {
  startButton.disabled = true
  try {
    audio.setScene('combat')
    audio.unlock()
    const module = await import(/* @vite-ignore */ gameUrl) as WasmModule
    await module.default()
    game = new module.WasmGame(20260417)
    game.spawn_demo_virus(0, 225, 160); game.spawn_demo_virus(7, 115, 240); game.spawn_demo_virus(12, 335, 220)
    game.set_pointer(pointer.x, pointer.y, true)
    const wasmMemory = module.linear_memory()
    data = new Float32Array(wasmMemory.buffer, game.render_data_ptr(), game.render_data_len())
    status.textContent = 'RUST SIMULATION ONLINE · 60 HZ'
    running = true; previousFrame = performance.now(); requestAnimationFrame(frame)
    audio.play('shoot')
  } catch (error) {
    status.textContent = `Build the Rust runtime with wasm-pack to launch · ${String(error)}`
  } finally { startButton.disabled = false }
}

canvas.addEventListener('pointermove', event => {
  const box = canvas.getBoundingClientRect()
  pointer = { x: (event.clientX - box.left) * 450 / box.width, y: (event.clientY - box.top) * 800 / box.height }
  game?.set_pointer(pointer.x, pointer.y, true)
})
canvas.addEventListener('pointerleave', () => game?.set_pointer(pointer.x, pointer.y, false))
document.addEventListener('keydown', event => { if (event.code === 'Space') { overdrive = true; game?.set_overdrive(true) } })
document.addEventListener('keyup', event => { if (event.code === 'Space') { overdrive = false; game?.set_overdrive(false) } })
startButton.addEventListener('click', () => void launch())
document.querySelector<HTMLButtonElement>('#studioToggle')!.addEventListener('click', () => studio.hidden = !studio.hidden)
populateVirusCatalog(virusKind)
virusKind.addEventListener('change', () => { virusDescription.textContent = describeVirus(Number(virusKind.value)) })
virusDescription.textContent = describeVirus(Number(virusKind.value))
document.querySelector<HTMLButtonElement>('#addVirus')!.addEventListener('click', () => {
  const species = Number(virusKind.value)
  if (game?.spawn_demo_virus(species, 80 + Math.random() * 290, 90)) status.textContent = `ENCYCLOPEDIA · ${virusKind.selectedOptions[0]?.textContent?.split(' · ')[1] ?? 'VIRUS'} SPAWNED IN LIVE RUST SIMULATION`
  else status.textContent = 'START THE SIMULATION BEFORE SPAWNING A SPECIES'
})
document.querySelector<HTMLInputElement>('#volume')!.addEventListener('input', event => audio.setVolume(Number((event.target as HTMLInputElement).value) / 100))
document.querySelector<HTMLInputElement>('#musicVolume')!.addEventListener('input', event => audio.setMusicVolume(Number((event.target as HTMLInputElement).value) / 100))
document.querySelector<HTMLInputElement>('#effectsVolume')!.addEventListener('input', event => audio.setEffectsVolume(Number((event.target as HTMLInputElement).value) / 100))
document.querySelector<HTMLButtonElement>('#mute')!.addEventListener('click', event => {
  const button = event.currentTarget as HTMLButtonElement
  const muted = button.getAttribute('aria-pressed') !== 'true'
  button.setAttribute('aria-pressed', String(muted)); button.textContent = muted ? 'UNMUTE' : 'MUTE'; audio.setMuted(muted)
})
if (ctx) createPipeline(ctx)
window.addEventListener('resize', resize)
resize()
