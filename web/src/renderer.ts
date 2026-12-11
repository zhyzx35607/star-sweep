import type { ShipDamageEvent } from './ai-commander'

const HEADER_FLOATS = 8
const SHIP_FLOATS = 8
const VIRUS_FLOATS = 10
const MAX_RENDER_VIRUSES = 512
const MAX_AI_SHIPS = 9
const AI_SHIP_FLOATS = 12
const VIRUS_RENDER_START = HEADER_FLOATS + SHIP_FLOATS
const AI_SHIP_RENDER_START = VIRUS_RENDER_START + MAX_RENDER_VIRUSES * VIRUS_FLOATS
const META_START = AI_SHIP_RENDER_START + MAX_AI_SHIPS * AI_SHIP_FLOATS
const META_FLOATS = 16
const PROJECTILE_FLOATS = 8
const MAX_PROJECTILES = 4_096
const PROJECTILE_RENDER_START = META_START + META_FLOATS
const ENEMY_ORB_FLOATS = 5
const MAX_ENEMY_ORBS = 1_024
const ENEMY_ORB_RENDER_START = PROJECTILE_RENDER_START + PROJECTILE_FLOATS * MAX_PROJECTILES
const ATTACK_FLOATS = 16
const MAX_ATTACKS = 128
const ATTACK_RENDER_START = ENEMY_ORB_RENDER_START + ENEMY_ORB_FLOATS * MAX_ENEMY_ORBS
const BOSS_FLOATS = 10
const MAX_BOSSES = 4
const BOSS_RENDER_START = ATTACK_RENDER_START + ATTACK_FLOATS * MAX_ATTACKS
const BOSS_PART_FLOATS = 9
const MAX_BOSS_PARTS = 16
const BOSS_PART_RENDER_START = BOSS_RENDER_START + BOSS_FLOATS * MAX_BOSSES
const CLOUD_FLOATS = 4
const MAX_CLOUDS = 48
const CLOUD_RENDER_START = BOSS_PART_RENDER_START + BOSS_PART_FLOATS * MAX_BOSS_PARTS
const FX_FLOATS = 5
const MAX_FX = 256
const FX_RENDER_START = CLOUD_RENDER_START + CLOUD_FLOATS * MAX_CLOUDS
const INSTANCE_FLOATS = 12
const MAX_PARTICLES = 2_048
// Covers projectile trails as well as the full bridge, effect, and danger-zone counts.
const MAX_INSTANCES = 15_360

const SHIP = 0
const VIRUS = 1
const BOSS = 2
const ALLY = 3
const LINE = 4
const PROJECTILE = 5
const ENEMY_ORB = 6
const PART = 7
const PARTICLE = 8
const RING = 9
const RECT = 10
const WEDGE = 11
const FLAME = 12

type Color = readonly [number, number, number]
type Quality = 'high' | 'medium' | 'low'

export interface CockpitTelemetry {
  hitPoints: number
  shield: number
  level: number
  wave: number
  remaining: number
  plannedRemaining: number
  score: number
  ships: number
  overdrive: number
  boss: {
    id: number
    phase: number
    hitPoints: number
    stagger: number
  } | null
}

export interface ArenaRenderer {
  resize(width: number, height: number): void
  draw(data: Float32Array | null): void
  setReplayGhostTrail(points: readonly ReplayGhostPoint[]): void
}

export interface ReplayGhostPoint {
  x: number
  y: number
}

export interface RenderImpact {
  x: number
  y: number
  tick: number
}

export interface VirusVisualEffects {
  damage: number
  hitFlash: number
}

export interface CombatCallout {
  x: number
  y: number
  text: string
  color: string
  tick: number
}

const HIT_FLASH_TICKS = 9
const MAX_HIT_FLASHES = 32
const CALLOUT_LIFETIME_TICKS = 42
const MAX_COMBAT_CALLOUTS = 18
const MAX_REPLAY_GHOST_TRAIL = 90
const CANVAS_PROJECTILE_GLOW_OPACITY = 0.24
const CANVAS_SCREEN_FLASH_OPACITY = 0.20
const REACTION_COLORS: readonly Color[] = [
  [1, 0.55, 0.22],
  [1, 0.25, 0.18],
  [0.38, 0.82, 1],
  [0.43, 1, 0.36],
  [0.70, 0.42, 1],
  [1, 0.83, 0.42],
]

interface ParticleState {
  x: number
  y: number
  vx: number
  vy: number
  radius: number
  life: number
  color: Color
}

interface ShockwaveState {
  x: number
  y: number
  strength: number
  life: number
}

interface ScreenPresentationState {
  shakeAmplitude: number
  shakePhase: number
  zoomAmount: number
  flash: number
  slowMotionTicks: number
  visualTick: number
}

interface ScreenPresentationSnapshot {
  offsetX: number
  offsetY: number
  zoom: number
  flash: number
  visualTick: number
}

export interface ScreenEffectImpulse {
  shake: number
  zoom: number
  flash: number
  slowMotionTicks: number
  phase: number
}

export interface VisualTimeAdvance {
  visualSteps: number
  slowMotionTicks: number
}

interface RenderTarget {
  texture: WebGLTexture
  framebuffer: WebGLFramebuffer
  width: number
  height: number
}

const SECTOR_COLORS: readonly (readonly [Color, Color])[] = [
  [[0.06, 0.20, 0.55], [0.12, 0.82, 0.92]],
  [[0.42, 0.10, 0.31], [1.00, 0.48, 0.12]],
  [[0.04, 0.32, 0.55], [0.38, 0.94, 1.00]],
  [[0.24, 0.05, 0.33], [0.35, 0.95, 0.48]],
  [[0.50, 0.08, 0.06], [1.00, 0.49, 0.12]],
  [[0.16, 0.09, 0.38], [0.95, 0.78, 0.35]],
]

const ENDLESS_SECTOR_PALETTES: readonly (readonly [Color, Color])[] = [
  SECTOR_COLORS[5]!,
  [[0.08, 0.24, 0.62], [0.20, 0.92, 1.00]],
  [[0.48, 0.08, 0.54], [1.00, 0.34, 0.78]],
  [[0.04, 0.36, 0.40], [0.62, 1.00, 0.42]],
  [[0.48, 0.13, 0.10], [1.00, 0.48, 0.16]],
]

const ENDLESS_PALETTE_LEVELS = 50

const WEAPON_COLORS: readonly Color[] = [
  [0.24, 0.93, 1.00], [1.00, 0.38, 0.12], [0.54, 0.86, 1.00], [1.00, 0.72, 0.27],
  [0.47, 0.86, 1.00], [0.35, 0.80, 1.00], [0.46, 0.94, 0.91], [1.00, 0.31, 0.38],
  [0.57, 1.00, 0.28], [0.39, 0.85, 1.00], [1.00, 0.31, 0.08], [0.64, 0.80, 1.00],
  [0.75, 0.46, 1.00], [0.72, 0.38, 1.00], [1.00, 0.86, 0.48], [0.44, 0.97, 1.00],
  [1.00, 0.52, 0.78], [1.00, 0.90, 0.48],
]

const REACTION_CALLOUTS = ['热能碎击', '熔火爆发', '超导', '电蚀', '奇点扩散', '辉光过载']

export function combatCalloutForFx(kind: number, variant: number): Pick<CombatCallout, 'text' | 'color'> | null {
  switch (kind) {
    case 2: return { text: '暴击', color: '#ffd36a' }
    case 4: return { text: '擦弹', color: '#71f5e8' }
    case 5: return { text: '暴走', color: '#c49cff' }
    case 6: return { text: '护盾破裂', color: '#77bbff' }
    case 7: return { text: '受到攻击', color: '#ff718c' }
    case 8: return { text: '破防', color: '#ffca62' }
    case 9: {
      const text = REACTION_CALLOUTS[variant]
      return text ? { text, color: '#ff8add' } : null
    }
    case 20: return { text: '部位破坏', color: '#ffd36a' }
    case 21: return { text: '眩晕', color: '#ffa7d7' }
    case 22: return { text: '终结', color: '#f4e5ff' }
    default: return null
  }
}

/** Builds an instanced WebGL2 scene and postprocess chain, with a working Canvas2D fallback. */
export function createArenaRenderer(canvas: HTMLCanvasElement): ArenaRenderer {
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: true, powerPreference: 'high-performance' })
  if (gl) {
    try {
      return new InstancedArenaRenderer(gl, canvas)
    } catch {
      return createOverlayCanvasFallback(canvas)
    }
  }
  const context = canvas.getContext('2d')
  if (!context) throw new Error('Neither WebGL2 nor Canvas2D is available')
  return new CanvasArenaRenderer(context, canvas)
}

/** Exposes the fixed bridge counts for smoke tests and renderer diagnostics. */
export function inspectRenderFrame(data: Float32Array): {
  ships: number
  viruses: number
  projectiles: number
  enemyOrbs: number
  attacks: number
  bosses: number
  bossParts: number
  clouds: number
  effects: number
  sector: number
} {
  return {
    ships: boundedCount(data[2], MAX_AI_SHIPS + 1),
    viruses: boundedCount(data[3], MAX_RENDER_VIRUSES),
    projectiles: boundedCount(data[7], MAX_PROJECTILES),
    enemyOrbs: boundedCount(data[META_START], MAX_ENEMY_ORBS),
    attacks: boundedCount(data[META_START + 2], MAX_ATTACKS),
    bosses: boundedCount(data[META_START + 3], MAX_BOSSES),
    bossParts: boundedCount(data[META_START + 4], MAX_BOSS_PARTS),
    clouds: boundedCount(data[META_START + 5], MAX_CLOUDS),
    effects: boundedCount(data[META_START + 6], MAX_FX),
    sector: inspectSectorPalette(data[META_START + 1]).sector,
  }
}

/** Returns the sector backdrop palette at a wave for deterministic visual checks. */
export function inspectSectorPalette(wave: number): { sector: number; primary: Color; secondary: Color } {
  const level = Number.isFinite(wave) ? Math.max(1, Math.floor(wave)) : 1
  const sector = Math.min(5, Math.floor((level - 1) / 50))
  if (sector < 5) {
    const [primary, secondary] = SECTOR_COLORS[sector]!
    return { sector, primary, secondary }
  }

  const palettePosition = ((level - 251) / ENDLESS_PALETTE_LEVELS) % ENDLESS_SECTOR_PALETTES.length
  const paletteIndex = Math.floor(palettePosition)
  const nextPaletteIndex = (paletteIndex + 1) % ENDLESS_SECTOR_PALETTES.length
  const progress = palettePosition - paletteIndex
  const blend = progress * progress * (3 - 2 * progress)
  const current = ENDLESS_SECTOR_PALETTES[paletteIndex]!
  const next = ENDLESS_SECTOR_PALETTES[nextPaletteIndex]!
  return {
    sector,
    primary: blendColor(current[0], next[0], blend),
    secondary: blendColor(current[1], next[1], blend),
  }
}

function blendColor(from: Color, to: Color, amount: number): Color {
  return [
    from[0] + (to[0] - from[0]) * amount,
    from[1] + (to[1] - from[1]) * amount,
    from[2] + (to[2] - from[2]) * amount,
  ]
}

function colorToCss(color: Color): string {
  return `rgb(${color.map(channel => Math.round(unitInterval(channel) * 255)).join(', ')})`
}

function colorWithAlpha(color: Color, alpha: number): string {
  return `rgba(${color.map(channel => Math.round(unitInterval(channel) * 255)).join(', ')}, ${unitInterval(alpha)})`
}

export function inspectCockpitTelemetry(data: Float32Array | null): CockpitTelemetry {
  if (!data || data.length < FX_RENDER_START + MAX_FX * FX_FLOATS) {
    return {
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
    }
  }

  const bossCount = boundedCount(data[META_START + 3], MAX_BOSSES)
  const bossOffset = BOSS_RENDER_START
  return {
    hitPoints: unitInterval(data[META_START + 12]),
    shield: unitInterval(data[META_START + 13]),
    level: Math.max(1, Math.floor(data[META_START + 1] ?? 1)),
    wave: Math.max(1, Math.floor(data[META_START + 14] ?? 1)),
    remaining: boundedCount(data[3], MAX_RENDER_VIRUSES),
    plannedRemaining: boundedCount(data[META_START + 15], Number.MAX_SAFE_INTEGER),
    score: Math.max(0, Math.floor(data[META_START + 9] ?? 0)),
    ships: boundedCount(data[2], MAX_AI_SHIPS + 1),
    overdrive: unitInterval(data[META_START + 8]),
    boss: bossCount > 0 ? {
      id: Math.max(0, Math.floor(data[bossOffset + 7] ?? 0)),
      phase: Math.max(0, Math.floor(data[bossOffset + 5] ?? 0)),
      hitPoints: unitInterval(data[bossOffset + 2]),
      stagger: unitInterval(data[bossOffset + 4]),
    } : null,
  }
}

/** Extracts the Rust hit events carrying authoritative damage and source ship slots. */
export function inspectShipDamageEvents(data: Float32Array | null): ShipDamageEvent[] {
  if (!data || data.length < FX_RENDER_START + MAX_FX * FX_FLOATS) return []
  const count = boundedCount(data[META_START + 6], MAX_FX)
  const events: ShipDamageEvent[] = []
  for (let index = 0, offset = FX_RENDER_START; index < count; index++, offset += FX_FLOATS) {
    if (Math.floor(data[offset] ?? -1) !== 1) continue
    const damage = data[offset + 3] ?? 0
    const slot = Math.floor(data[offset + 4] ?? -1)
    if (Number.isFinite(damage) && damage > 0 && slot >= 0 && slot < 10) events.push({ slot, damage })
  }
  return events
}

/** Reports whether a boss part with the given current health should be drawn. */
export function bossPartIsVisible(currentHitPoints: number): boolean {
  return Number.isFinite(currentHitPoints) && currentHitPoints > 0
}

function unitInterval(value: number | undefined): number {
  return Number.isFinite(value) ? Math.max(0, Math.min(1, value ?? 0)) : 0
}

/** Converts bridge health and nearby hit events into normalized shader/fallback accents. */
export function inspectVirusVisualEffects(
  hitPoints: number,
  maxHitPoints: number,
  x: number,
  y: number,
  radius: number,
  tick: number,
  impacts: readonly RenderImpact[],
): VirusVisualEffects {
  const damage = unitInterval(1 - unitInterval(hitPoints / Math.max(1, maxHitPoints)))
  const flashRadius = Math.max(12, radius * 1.6)
  let hitFlash = 0
  for (const impact of impacts) {
    const age = tick - impact.tick
    if (age < 0 || age >= HIT_FLASH_TICKS) continue
    const distance = Math.hypot(x - impact.x, y - impact.y)
    if (distance >= flashRadius) continue
    const timeFade = 1 - age / HIT_FLASH_TICKS
    const distanceFade = 1 - distance / flashRadius
    hitFlash = Math.max(hitFlash, timeFade * distanceFade)
  }
  return { damage, hitFlash }
}

/** Returns the accent used for one of the six Rust reaction variants. */
export function inspectReactionAccent(variant: number): Color {
  return REACTION_COLORS[Math.max(0, Math.min(REACTION_COLORS.length - 1, Math.floor(variant)))]!
}

/** Maps authoritative presentation events to deterministic screen impulses. */
export function inspectScreenEffectImpulse(
  kind: number,
  magnitude: number,
  tick: number,
  eventIndex = 0,
): ScreenEffectImpulse | null {
  let impulse: Omit<ScreenEffectImpulse, 'phase'> | null = null
  switch (kind) {
    case 3:
      if (magnitude >= 40) {
        impulse = { shake: Math.min(7, magnitude * 0.035), zoom: 0.018, flash: 0.12, slowMotionTicks: 3 }
      }
      break
    case 5:
      if (magnitude === 1) {
        impulse = { shake: 7, zoom: 0.07, flash: 0.30, slowMotionTicks: 8 }
      } else if (magnitude > 1) {
        const intensity = unitInterval(magnitude / 180)
        impulse = {
          shake: 7 + intensity * 10,
          zoom: 0.06 + intensity * 0.09,
          flash: 0.28 + intensity * 0.62,
          slowMotionTicks: 16 + Math.round(intensity * 12),
        }
      }
      break
    case 6:
      impulse = { shake: 3.5, zoom: 0.015, flash: 0.16, slowMotionTicks: 0 }
      break
    case 7:
      impulse = { shake: 6.5, zoom: 0.025, flash: 0.23, slowMotionTicks: 0 }
      break
    case 16:
      impulse = { shake: 2.5, zoom: 0.035, flash: 0.12, slowMotionTicks: 8 }
      break
    case 19:
      impulse = { shake: 7, zoom: 0.06, flash: 0.26, slowMotionTicks: 8 }
      break
    case 20:
      impulse = { shake: 5, zoom: 0.04, flash: 0.22, slowMotionTicks: 5 }
      break
    case 21:
      impulse = { shake: 11, zoom: 0.085, flash: 0.40, slowMotionTicks: 16 }
      break
    case 22:
      impulse = magnitude <= 0
        ? { shake: 16, zoom: 0.12, flash: 0.72, slowMotionTicks: 24 }
        : { shake: 5, zoom: 0.04, flash: 0.18, slowMotionTicks: 8 }
      break
    default:
      break
  }
  if (!impulse) return null

  const seed = hash32((Math.floor(tick) * 31 + eventIndex * 67 + kind * 101) >>> 0)
  return { ...impulse, phase: seed / 0x1_0000_0000 * Math.PI * 2 }
}

/** Scales renderer animation time while preserving the authoritative tick count. */
export function advanceVisualTimeByTicks(authoritativeTicks: number, slowMotionTicks: number): VisualTimeAdvance {
  const steps = Number.isFinite(authoritativeTicks) ? Math.max(0, Math.floor(authoritativeTicks)) : 0
  const remaining = Number.isFinite(slowMotionTicks) ? Math.max(0, Math.floor(slowMotionTicks)) : 0
  const slowedSteps = Math.min(steps, remaining)
  return {
    visualSteps: slowedSteps * 0.28 + (steps - slowedSteps),
    slowMotionTicks: Math.max(0, remaining - steps),
  }
}

function createScreenPresentationState(): ScreenPresentationState {
  return { shakeAmplitude: 0, shakePhase: 0, zoomAmount: 0, flash: 0, slowMotionTicks: 0, visualTick: 0 }
}

/** Advances visual time by authoritative ticks so replay and pause remain deterministic. */
function advanceScreenPresentation(state: ScreenPresentationState, tick: number, previousTick: number): number {
  if (previousTick < 0 || tick < previousTick) {
    state.shakeAmplitude = 0
    state.shakePhase = 0
    state.zoomAmount = 0
    state.flash = 0
    state.slowMotionTicks = 0
    state.visualTick = tick
    return 0
  }

  const steps = tick - previousTick
  if (steps === 0) return 0
  const time = advanceVisualTimeByTicks(steps, state.slowMotionTicks)
  state.visualTick += time.visualSteps
  state.slowMotionTicks = time.slowMotionTicks
  state.shakePhase += time.visualSteps * 2.35
  state.shakeAmplitude *= Math.pow(0.66, time.visualSteps)
  state.zoomAmount *= Math.pow(0.78, time.visualSteps)
  state.flash *= Math.pow(0.72, time.visualSteps)
  return time.visualSteps
}

function applyScreenEffectImpulse(state: ScreenPresentationState, impulse: ScreenEffectImpulse): void {
  state.shakeAmplitude = Math.min(18, state.shakeAmplitude + impulse.shake)
  state.shakePhase += impulse.phase
  state.zoomAmount = Math.max(state.zoomAmount, impulse.zoom)
  state.flash = Math.max(state.flash, impulse.flash)
  state.slowMotionTicks = Math.max(state.slowMotionTicks, impulse.slowMotionTicks)
}

function screenPresentationSnapshot(state: ScreenPresentationState): ScreenPresentationSnapshot {
  return {
    offsetX: Math.sin(state.shakePhase) * state.shakeAmplitude,
    offsetY: Math.sin(state.shakePhase * 1.31 + 1.2) * state.shakeAmplitude * 0.66,
    zoom: 1 + state.zoomAmount,
    flash: unitInterval(state.flash),
    visualTick: state.visualTick,
  }
}

function pruneHitFlashes(impacts: RenderImpact[], tick: number): void {
  for (let index = impacts.length - 1; index >= 0; index--) {
    const age = tick - impacts[index]!.tick
    if (age < 0 || age >= HIT_FLASH_TICKS) impacts.splice(index, 1)
  }
}

class InstancedArenaRenderer implements ArenaRenderer {
  private readonly gl: WebGL2RenderingContext
  private readonly scene: RenderTarget
  private readonly bloomTargets: RenderTarget[]
  private readonly sceneProgram: WebGLProgram
  private readonly sceneUniforms: Record<string, WebGLUniformLocation>
  private readonly backgroundProgram: WebGLProgram
  private readonly blurProgram: WebGLProgram
  private readonly compositeProgram: WebGLProgram
  private readonly sceneVao: WebGLVertexArrayObject
  private readonly fullscreenVao: WebGLVertexArrayObject
  private readonly instanceBuffer: WebGLBuffer
  private readonly backgroundUniforms: Record<string, WebGLUniformLocation>
  private readonly blurUniforms: Record<string, WebGLUniformLocation>
  private readonly compositeUniforms: Record<string, WebGLUniformLocation>
  private readonly instanceData = new Float32Array(MAX_INSTANCES * INSTANCE_FLOATS)
  private readonly particles: ParticleState[] = []
  private readonly hitFlashes: RenderImpact[] = []
  private readonly combatCallouts: CombatCallout[] = []
  private readonly screenPresentation = createScreenPresentationState()
  private replayGhostTrail: readonly ReplayGhostPoint[] = []
  private readonly hud: HTMLCanvasElement
  private readonly hudContext: CanvasRenderingContext2D
  private quality: Quality = 'high'
  private lastFxTick = -1
  private lastTick = -1
  private shockwave: ShockwaveState | null = null
  private chromatic = 0
  private bloomResult: WebGLTexture
  private fallbackRenderer: ArenaRenderer | null = null
  private tacticalOverlay = false

  constructor(gl: WebGL2RenderingContext, private readonly canvas: HTMLCanvasElement) {
    this.gl = gl
    this.sceneProgram = createProgram(gl, sceneVertexShader, sceneFragmentShader)
    this.sceneUniforms = uniforms(gl, this.sceneProgram, ['uTick', 'uForeground'])
    this.backgroundProgram = createProgram(gl, fullscreenVertexShader, backgroundFragmentShader)
    this.blurProgram = createProgram(gl, fullscreenVertexShader, blurFragmentShader)
    this.compositeProgram = createProgram(gl, fullscreenVertexShader, compositeFragmentShader)
    this.scene = createTarget(gl, 1, 1)
    this.bloomTargets = Array.from({ length: 7 }, () => createTarget(gl, 1, 1))
    this.bloomResult = this.bloomTargets[0]!.texture
    const sceneBuffers = createSceneVao(gl, this.instanceData.byteLength)
    this.sceneVao = sceneBuffers.vao
    this.instanceBuffer = sceneBuffers.instanceBuffer
    this.fullscreenVao = createFullscreenVao(gl)
    this.backgroundUniforms = uniforms(gl, this.backgroundProgram, ['uTick', 'uSector', 'uPrimary', 'uSecondary'])
    this.blurUniforms = uniforms(gl, this.blurProgram, ['uSource', 'uHigh', 'uTexel', 'uExtract', 'uAdd'])
    this.compositeUniforms = uniforms(gl, this.compositeProgram, ['uScene', 'uBloom', 'uTexel', 'uShockCenter', 'uShock', 'uChromatic', 'uTick', 'uCameraOffset', 'uZoom', 'uFlash'])
    const hud = document.createElement('canvas')
    hud.className = 'arena-hud-overlay'
    hud.setAttribute('aria-hidden', 'true')
    Object.assign(hud.style, { position: 'absolute', pointerEvents: 'none', zIndex: '2', background: 'transparent', backgroundColor: 'transparent', backgroundImage: 'none' })
    canvas.parentElement?.append(hud)
    const context = hud.getContext('2d')
    if (!context) throw new Error('Canvas2D HUD overlay is unavailable')
    this.hud = hud
    this.hudContext = context
    const tacticalToggle = document.querySelector<HTMLInputElement>('#tacticalOverlay')
    if (tacticalToggle) {
      this.tacticalOverlay = tacticalToggle.checked
      tacticalToggle.addEventListener('change', () => {
        this.tacticalOverlay = tacticalToggle.checked
      })
    }
    canvas.addEventListener('webglcontextlost', event => {
      event.preventDefault()
      if (this.fallbackRenderer) return
      this.activateFallback(canvas.width, canvas.height)
    })
    const qualitySelect = document.querySelector<HTMLSelectElement>('#graphicsQuality')
    if (qualitySelect) {
      qualitySelect.addEventListener('change', () => {
        const value = qualitySelect.value
        if (value === 'high' || value === 'medium' || value === 'low') this.quality = value
      })
    }
    this.resize(canvas.width, canvas.height)
  }

  resize(width: number, height: number): void {
    if (this.fallbackRenderer) {
      this.fallbackRenderer.resize(width, height)
      this.hud.style.display = 'none'
      return
    }
    try {
      const gl = this.gl
      const safeWidth = Math.max(1, width)
      const safeHeight = Math.max(1, height)
      resizeTarget(gl, this.scene, safeWidth, safeHeight)
      const scales = [0.5, 0.25, 0.125, 0.0625, 0.125, 0.25, 0.5]
      for (let index = 0; index < this.bloomTargets.length; index++) {
        const scale = scales[index]!
        resizeTarget(gl, this.bloomTargets[index]!, Math.max(1, Math.floor(safeWidth * scale)), Math.max(1, Math.floor(safeHeight * scale)))
      }
      const box = this.canvas.getBoundingClientRect()
      const parent = this.canvas.parentElement
      if (parent) parent.style.position = 'relative'
      this.hud.width = safeWidth
      this.hud.height = safeHeight
      Object.assign(this.hud.style, {
        left: `${this.canvas.offsetLeft}px`,
        top: `${this.canvas.offsetTop}px`,
        width: `${box.width}px`,
        height: `${box.height}px`,
      })
    } catch {
      this.activateFallback(width, height)
    }
  }

  private activateFallback(width: number, height: number): void {
    this.fallbackRenderer = createOverlayCanvasFallback(this.canvas)
    this.fallbackRenderer.resize(width, height)
    this.hud.style.display = 'none'
  }

  setReplayGhostTrail(points: readonly ReplayGhostPoint[]): void {
    this.replayGhostTrail = points.length > MAX_REPLAY_GHOST_TRAIL
      ? points.slice(-MAX_REPLAY_GHOST_TRAIL)
      : points
    this.fallbackRenderer?.setReplayGhostTrail(this.replayGhostTrail)
  }

  draw(data: Float32Array | null): void {
    if (this.fallbackRenderer) {
      this.fallbackRenderer.draw(data)
      return
    }
    if (!data || data.length < FX_RENDER_START + MAX_FX * FX_FLOATS) return
    const tick = Math.floor(data[0] ?? 0)
    const frame = inspectRenderFrame(data)
    this.advanceEffects(data, tick, frame.effects)
    const presentation = screenPresentationSnapshot(this.screenPresentation)
    let count = 0
    const add = (
      x: number,
      y: number,
      rx: number,
      ry: number,
      color: Color,
      shape: number,
      angle = 0,
      alpha = 1,
      intensity = 1,
      damage = 0,
      hitFlash = 0,
    ): void => {
      if (count >= MAX_INSTANCES || !Number.isFinite(x + y + rx + ry + angle + alpha)) return
      const offset = count++ * INSTANCE_FLOATS
      this.instanceData[offset] = x
      this.instanceData[offset + 1] = y
      this.instanceData[offset + 2] = Math.max(1, rx)
      this.instanceData[offset + 3] = Math.max(1, ry)
      this.instanceData[offset + 4] = angle
      this.instanceData[offset + 5] = color[0]
      this.instanceData[offset + 6] = color[1]
      this.instanceData[offset + 7] = color[2]
      this.instanceData[offset + 8] = shape
      this.instanceData[offset + 9] = unitInterval(Math.min(1, alpha) * Math.max(0, intensity))
      this.instanceData[offset + 10] = unitInterval(damage)
      this.instanceData[offset + 11] = unitInterval(hitFlash)
    }

    if (data[2] > 0) {
      const radius = Math.max(8, data[12] * 1.45)
      const bank = shipBank(data[10])
      const shield = Math.max(0, data[14])
      const overdrive = unitInterval(data[META_START + 8])
      add(data[8], data[9] + radius * 0.92, radius * 0.34, radius * 0.72, [1, 0.37, 0.14], FLAME, 0, 0.88, 1.2)
      add(data[8], data[9] + radius * 0.88, radius * 0.19, radius * 0.45, [0.42, 0.91, 1], FLAME, 0, 0.78, 1.1)
      add(data[8], data[9], radius, radius * 1.28, [0.24, 0.98, 0.86], SHIP, bank, 1, 1.25)
      add(data[8], data[9] + radius * 0.28, radius * 0.66, radius * 0.07, [0.28, 0.76, 1], LINE, bank * 1.7, 0.72)
      if (shield > 0) add(data[8], data[9], radius * 1.42, radius * 1.62, [0.35, 0.67, 1], RING, 0, Math.min(0.72, 0.22 + shield / 180))
      if (overdrive > 0.65) add(data[8], data[9], radius * (1.66 + 0.08 * Math.sin(tick * 0.12)), radius * (1.92 + 0.08 * Math.sin(tick * 0.12)), [0.45, 0.48, 1], RING, 0, (overdrive - 0.55) * 0.52, 1.25)
    }
    const playerRadius = Math.max(8, data[12] * 1.45)
    const playerBank = shipBank(data[10])
    const playerActive = data[2] > 0
    const foregroundVirusEffects: VirusVisualEffects[] = []

    for (let i = 0, offset = VIRUS_RENDER_START; i < frame.viruses; i++, offset += VIRUS_FLOATS) {
      const rank = data[offset + 7]
      const radius = Math.max(5, data[offset + 4])
      const angle = Math.atan2(data[offset + 3], data[offset + 2])
      const boss = rank >= 3
      const effects = inspectVirusVisualEffects(data[offset + 5]!, data[offset + 6]!, data[offset]!, data[offset + 1]!, radius, tick, this.hitFlashes)
      foregroundVirusEffects.push(effects)
      add(data[offset], data[offset + 1], radius * (boss ? 1.22 : 1), radius * (boss ? 1.22 : 1), boss ? [1, 0.18, 0.39] : virusColor(Math.floor(data[offset + 8])), boss ? BOSS : VIRUS, angle, boss ? 0.98 : 0.82, boss ? 1.5 : 1, effects.damage, effects.hitFlash)
      const hp = data[offset + 5] / Math.max(1, data[offset + 6])
      if (rank > 0 && hp < 0.8) add(data[offset], data[offset + 1], radius * 1.18, radius * 1.18, [1, 0.36, 0.27], RING, 0, 0.24)
    }

    for (let i = 0, offset = AI_SHIP_RENDER_START; i < Math.min(MAX_AI_SHIPS, frame.ships - 1); i++, offset += AI_SHIP_FLOATS) {
      const radius = Math.max(7, data[offset + 4] * 1.35)
      const bank = shipBank(data[offset + 2])
      add(data[offset], data[offset + 1] + radius * 0.92, radius * 0.30, radius * 0.64, [0.35, 0.57, 1], FLAME, 0, 0.74, 1.1)
      add(data[offset], data[offset + 1], radius, radius * 1.25, [0.30, 0.62, 1], ALLY, bank)
      add(data[offset], data[offset + 1] + radius * 0.28, radius * 0.64, radius * 0.06, [0.40, 0.70, 1], LINE, bank * 1.7, 0.68)
      if (data[offset + 5] <= 0) add(data[offset], data[offset + 1], radius * 1.6, radius * 1.9, [1, 0.62, 0.29], RING, 0, 0.76)
      if (this.tacticalOverlay && data[offset + 11] > 0.5) {
        const dx = data[offset + 8] - data[offset]
        const dy = data[offset + 9] - data[offset + 1]
        const length = Math.hypot(dx, dy)
        if (length > 1) add((data[offset + 8] + data[offset]) * 0.5, (data[offset + 9] + data[offset + 1]) * 0.5, length * 0.5, 1.5, [0.35, 0.56, 0.96], LINE, Math.atan2(dy, dx), 0.35)
        add(data[offset + 8], data[offset + 9], 9, 9, [1, 0.76, 0.28], RING, 0, 0.65)
      }
    }

    for (let i = 0, offset = PROJECTILE_RENDER_START; i < frame.projectiles; i++, offset += PROJECTILE_FLOATS) {
      const weapon = Math.floor(data[offset + 6])
      const element = Math.floor(data[offset + 7])
      const color: Color = element >= 0 ? elementColor(element) : weapon >= 0 ? WEAPON_COLORS[weapon % WEAPON_COLORS.length]! : [0.22, 0.94, 1]
      const angle = Math.atan2(data[offset + 3], data[offset + 2])
      const speed = Math.hypot(data[offset + 2], data[offset + 3])
      if (speed > 1) {
        const trailLength = Math.min(25, 5 + speed * 0.022)
        const trailX = data[offset] - data[offset + 2] / speed * trailLength * 0.5
        const trailY = data[offset + 1] - data[offset + 3] / speed * trailLength * 0.5
        add(trailX, trailY, trailLength * 0.5, Math.max(1, data[offset + 4] * 0.42), color, LINE, angle, 0.34, 1.1)
      }
      add(data[offset], data[offset + 1], Math.max(2.2, data[offset + 4] * 1.5), Math.max(2.2, data[offset + 4] * 1.5), color, PROJECTILE, angle, 0.86, 1.3)
    }

    for (let i = 0, offset = ENEMY_ORB_RENDER_START; i < frame.enemyOrbs; i++, offset += ENEMY_ORB_FLOATS) {
      const speed = Math.hypot(data[offset + 2], data[offset + 3])
      if (speed > 1) {
        const trailLength = Math.min(22, 4 + speed * 0.02)
        add(
          data[offset] - data[offset + 2] / speed * trailLength * 0.5,
          data[offset + 1] - data[offset + 3] / speed * trailLength * 0.5,
          trailLength * 0.5,
          Math.max(1, data[offset + 4] * 0.45),
          [1, 0.33, 0.45],
          LINE,
          Math.atan2(data[offset + 3], data[offset + 2]),
          0.32,
          1.1,
        )
      }
      add(data[offset], data[offset + 1], Math.max(3, data[offset + 4] * 1.3), Math.max(3, data[offset + 4] * 1.3), [1, 0.33, 0.45], ENEMY_ORB, 0, 0.86, 1.35)
    }

    this.addAttackInstances(data, frame.attacks, add)
    for (let i = 0, offset = BOSS_PART_RENDER_START; i < frame.bossParts; i++, offset += BOSS_PART_FLOATS) {
      if (!bossPartIsVisible(data[offset + 4]!)) continue
      const color: Color = data[offset + 6] >= 0 ? elementColor(data[offset + 6]) : [1, 0.78, 0.32]
      add(data[offset + 2], data[offset + 3], 10, 10, color, PART, 0, 0.95, 1.4)
      add(data[offset + 2], data[offset + 3], 15, 15, color, RING, 0, 0.42)
    }
    for (let i = 0, offset = CLOUD_RENDER_START; i < frame.clouds; i++, offset += CLOUD_FLOATS) {
      add(data[offset], data[offset + 1], data[offset + 2], data[offset + 2], [0.59, 0.17, 0.77], RING, 0, 0.24)
      add(data[offset], data[offset + 1], data[offset + 2] * 0.92, data[offset + 2] * 0.92, [0.38, 0.10, 0.52], RING, 0, 0.10)
    }
    for (const particle of this.particles) {
      const alpha = particle.life / 40
      add(particle.x, particle.y, particle.radius * alpha, particle.radius * alpha, particle.color, PARTICLE, 0, alpha, 1.5)
    }
    this.addBossHud(data, frame.bosses, add)
    const sceneInstanceCount = count
    // Repaint only the combat-critical bodies after projectiles, telegraphs,
    // clouds, and particles. This keeps stacked w1 visuals behind the player
    // and viruses while preserving their full bounce/stack gameplay behavior.
    if (playerActive) add(data[8], data[9], playerRadius, playerRadius * 1.28, [0.24, 0.98, 0.86], SHIP, playerBank, 1, 1.25)
    for (let i = 0, offset = VIRUS_RENDER_START; i < frame.viruses; i++, offset += VIRUS_FLOATS) {
      const radius = Math.max(5, data[offset + 4])
      const boss = data[offset + 7] >= 3
      const effects = foregroundVirusEffects[i] ?? { damage: 0, hitFlash: 0 }
      add(
        data[offset],
        data[offset + 1],
        radius * (boss ? 1.22 : 1),
        radius * (boss ? 1.22 : 1),
        boss ? [1, 0.18, 0.39] : virusColor(Math.floor(data[offset + 8])),
        boss ? BOSS : VIRUS,
        Math.atan2(data[offset + 3], data[offset + 2]),
        boss ? 0.98 : 0.82,
        boss ? 1.5 : 1,
        effects.damage,
        effects.hitFlash,
      )
    }
    for (let i = 0, offset = AI_SHIP_RENDER_START; i < Math.min(MAX_AI_SHIPS, frame.ships - 1); i++, offset += AI_SHIP_FLOATS) {
      const radius = Math.max(7, data[offset + 4] * 1.35)
      add(data[offset], data[offset + 1], radius, radius * 1.25, [0.30, 0.62, 1], ALLY, shipBank(data[offset + 2]))
    }
    const foregroundInstanceCount = count - sceneInstanceCount

    const gl = this.gl
    const { sector, primary, secondary } = inspectSectorPalette(data[META_START + 1])
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.scene.framebuffer)
    gl.viewport(0, 0, this.scene.width, this.scene.height)
    gl.disable(gl.BLEND)
    gl.useProgram(this.backgroundProgram)
    gl.bindVertexArray(this.fullscreenVao)
    gl.uniform1f(this.backgroundUniforms.uTick!, presentation.visualTick)
    gl.uniform1f(this.backgroundUniforms.uSector!, sector)
    gl.uniform3f(this.backgroundUniforms.uPrimary!, ...primary)
    gl.uniform3f(this.backgroundUniforms.uSecondary!, ...secondary)
    gl.drawArrays(gl.TRIANGLES, 0, 6)

    gl.enable(gl.BLEND)
    // Source-over keeps dense projectile stacks bright without accumulating
    // unbounded RGB values in the 8-bit scene target.
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA)
    gl.useProgram(this.sceneProgram)
    gl.uniform1f(this.sceneUniforms.uTick!, presentation.visualTick)
    gl.uniform1f(this.sceneUniforms.uForeground!, 0)
    gl.bindVertexArray(this.sceneVao)
    gl.bindBuffer(gl.ARRAY_BUFFER, this.instanceBuffer)
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.instanceData, 0, sceneInstanceCount * INSTANCE_FLOATS)
    gl.drawElementsInstanced(gl.TRIANGLES, 6, gl.UNSIGNED_BYTE, 0, sceneInstanceCount)
    if (foregroundInstanceCount > 0) {
      gl.uniform1f(this.sceneUniforms.uForeground!, 1)
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.instanceData, sceneInstanceCount * INSTANCE_FLOATS, foregroundInstanceCount * INSTANCE_FLOATS)
      gl.drawElementsInstanced(gl.TRIANGLES, 6, gl.UNSIGNED_BYTE, 0, foregroundInstanceCount)
    }
    gl.disable(gl.BLEND)
    this.runBloom()
    this.runComposite(presentation)
    drawHud(this.hudContext, this.hud.width, this.hud.height, data, frame.bosses, true, this.combatCallouts, this.replayGhostTrail)
  }

  private addAttackInstances(data: Float32Array, count: number, add: (x: number, y: number, rx: number, ry: number, color: Color, shape: number, angle?: number, alpha?: number, intensity?: number) => void): void {
    for (let i = 0, offset = ATTACK_RENDER_START; i < count; i++, offset += ATTACK_FLOATS) {
      const shape = Math.floor(data[offset])
      const active = data[offset + 1] > 0.5
      const x1 = data[offset + 3], y1 = data[offset + 4]
      const x2 = data[offset + 5], y2 = data[offset + 6]
      const radius = Math.max(1, data[offset + 7])
      const alpha = active ? 0.48 : 0.18
      const danger: Color = active ? [1, 0.18, 0.25] : [1, 0.58, 0.20]
      if (shape === 1 || shape === 0) {
        const dx = x2 - x1, dy = y2 - y1
        const length = Math.hypot(dx, dy)
        add((x1 + x2) * 0.5, (y1 + y2) * 0.5, Math.max(3, length * 0.5), Math.max(2, radius), danger, LINE, Math.atan2(dy, dx), alpha, 1.2)
      } else if (shape === 2 || shape === 4) {
        const color: Color = shape === 4 ? [0.76, 0.37, 1] : danger
        add(x1, y1, radius, radius, color, RING, 0, alpha)
        add(x1, y1, radius * 0.82, radius * 0.82, color, RING, 0, alpha * 0.42)
      } else if (shape === 3) {
        add(x1, y1, radius, radius, [1, 0.39, 0.24], WEDGE, Math.atan2(y2, x2), alpha)
        add(x1, y1, radius, radius, [1, 0.52, 0.22], RING, 0, alpha * 0.6)
      } else if (shape === 5) {
        const ex = Math.max(4, data[offset + 8]), ey = Math.max(4, data[offset + 9])
        add(x1, y1, ex, ey, [0.21, 0.97, 0.68], RECT, 0, 0.12)
        add(x1, y1, ex, ey, [0.21, 0.97, 0.68], RING, 0, 0.3)
      }
      const laneCenter = data[offset + 10]
      const laneHalf = data[offset + 11]
      if (laneHalf > 1) {
        add(laneCenter - laneHalf, 400, 1.3, 400, [0.31, 1, 0.69], LINE, Math.PI / 2, 0.14)
        add(laneCenter + laneHalf, 400, 1.3, 400, [0.31, 1, 0.69], LINE, Math.PI / 2, 0.14)
      }
    }
  }

  private addBossHud(data: Float32Array, count: number, add: (x: number, y: number, rx: number, ry: number, color: Color, shape: number, angle?: number, alpha?: number, intensity?: number) => void): void {
    if (count === 0) return
    const width = 164
    for (let i = 0, offset = BOSS_RENDER_START; i < count; i++, offset += BOSS_FLOATS) {
      const y = 28 + i * 18
      const hp = Math.max(0, Math.min(1, data[offset + 2]))
      const stagger = Math.max(0, Math.min(1, data[offset + 4]))
      add(225, y, width, 3.4, [0.10, 0.13, 0.25], LINE, 0, 0.9)
      add(225 - width + width * hp, y, width * hp, 3.4, [1, 0.19 + i * 0.08, 0.33], LINE, 0, 0.96, 1.6)
      add(225 - width + width * stagger, y + 5, width * stagger, 1.5, [1, 0.77, 0.30], LINE, 0, 0.85)
      const phase = Math.floor(data[offset + 5])
      for (let pip = 0; pip < 3; pip++) {
        add(225 + width + 9 + pip * 7, y, 2, 2, pip + 1 <= phase ? [1, 0.75, 0.34] : [0.26, 0.32, 0.49], RING, 0, 0.9)
      }
    }
    const overdrive = Math.max(0, Math.min(1, data[META_START + 8]))
    add(225, 780, 105, 3, [0.08, 0.12, 0.22], LINE, 0, 0.86)
    add(120 + 210 * overdrive, 780, 105 * overdrive, 3, [0.23, 0.92, 1], LINE, 0, 0.88, 1.4)
  }

  private advanceEffects(data: Float32Array, tick: number, count: number): void {
    if (tick !== this.lastTick) {
      if (tick < this.lastTick) {
        this.hitFlashes.length = 0
        this.combatCallouts.length = 0
      }
      const steps = Math.max(1, tick - this.lastTick)
      const visualSteps = advanceScreenPresentation(this.screenPresentation, tick, this.lastTick)
      const damping = Math.pow(0.985, visualSteps)
      for (const particle of this.particles) {
        particle.x += particle.vx / 60 * visualSteps
        particle.y += particle.vy / 60 * visualSteps
        particle.vx *= damping
        particle.vy *= damping
        particle.life -= visualSteps
      }
      for (let i = this.particles.length - 1; i >= 0; i--) if (this.particles[i]!.life <= 0) this.particles.splice(i, 1)
      if (this.shockwave) {
        this.shockwave.life -= steps
        if (this.shockwave.life <= 0) this.shockwave = null
      }
      this.chromatic = Math.max(0, this.chromatic - steps * 0.06)
      this.lastTick = tick
      pruneHitFlashes(this.hitFlashes, tick)
    }
    if (tick === this.lastFxTick) return
    this.lastFxTick = tick
    for (let i = 0, offset = FX_RENDER_START; i < count; i++, offset += FX_FLOATS) {
      const kind = Math.floor(data[offset])
      const x = data[offset + 1], y = data[offset + 2]
      const rawMagnitude = data[offset + 3] ?? 0
      const magnitude = Math.max(0.1, rawMagnitude)
      const variant = Math.floor(data[offset + 4])
      const screenImpulse = inspectScreenEffectImpulse(kind, rawMagnitude, tick, i)
      if (screenImpulse) applyScreenEffectImpulse(this.screenPresentation, screenImpulse)
      const callout = combatCalloutForFx(kind, variant)
      if (callout) {
        this.combatCallouts.push({ x, y, ...callout, tick })
        if (this.combatCallouts.length > MAX_COMBAT_CALLOUTS) {
          this.combatCallouts.splice(0, this.combatCallouts.length - MAX_COMBAT_CALLOUTS)
        }
      }
      if (kind === 1) {
        this.hitFlashes.push({ x, y, tick })
        if (this.hitFlashes.length > MAX_HIT_FLASHES) this.hitFlashes.splice(0, this.hitFlashes.length - MAX_HIT_FLASHES)
      }
      const color = fxColor(kind, variant)
      const burst = kind === 8 || kind === 21 || kind === 22 ? 28 : kind === 15 || kind === 3 || kind === 9 ? 18 : 8
      for (let particleIndex = 0; particleIndex < burst && this.particles.length < MAX_PARTICLES; particleIndex++) {
        const seed = hash32((tick * 31 + i * 67 + particleIndex * 101) >>> 0)
        const angle = (seed / 0x1_0000_0000) * Math.PI * 2
        const speed = 28 + ((seed >>> 8) % 240)
        this.particles.push({ x, y, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed, radius: 1.3 + ((seed >>> 16) % 5), life: 22 + ((seed >>> 24) % 18), color })
      }
      if (kind === 8 || kind === 21 || kind === 22 || kind === 15) {
        this.shockwave = { x: x / 450, y: 1 - y / 800, strength: Math.min(1, 0.25 + magnitude / 250), life: 30 }
      }
      if (kind === 5 || kind === 6 || kind === 7 || kind === 16 || kind === 17 || kind === 20) {
        this.chromatic = Math.max(this.chromatic, kind === 7 ? 0.48 : 0.35)
      }
      if (kind === 6 || kind === 7) {
        this.shockwave = { x: x / 450, y: 1 - y / 800, strength: kind === 7 ? 0.38 : 0.25, life: 20 }
      }
      if (kind === 9) {
        this.shockwave = { x: x / 450, y: 1 - y / 800, strength: 0.17, life: 14 }
      }
    }
    pruneCombatCallouts(this.combatCallouts, tick)
  }

  private runBloom(): void {
    const qualityLevels = this.quality === 'high' ? 4 : this.quality === 'medium' ? 3 : 1
    const downTargets = this.bloomTargets
    this.runBlurPass(this.scene.texture, downTargets[0]!, true, null)
    for (let index = 1; index < qualityLevels; index++) this.runBlurPass(downTargets[index - 1]!.texture, downTargets[index]!, false, null)
    this.bloomResult = downTargets[qualityLevels - 1]!.texture
    if (this.quality === 'low') return
    let source = downTargets[qualityLevels - 1]!
    let targetIndex = 4
    for (let index = qualityLevels - 2; index >= 0; index--, targetIndex++) {
      const target = downTargets[targetIndex]!
      this.runBlurPass(source.texture, target, false, downTargets[index]!.texture)
      source = target
      this.bloomResult = target.texture
    }
  }

  private runBlurPass(source: WebGLTexture, target: RenderTarget, extract: boolean, high: WebGLTexture | null): void {
    const gl = this.gl
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer)
    gl.viewport(0, 0, target.width, target.height)
    gl.useProgram(this.blurProgram)
    gl.bindVertexArray(this.fullscreenVao)
    gl.activeTexture(gl.TEXTURE0)
    gl.bindTexture(gl.TEXTURE_2D, source)
    gl.uniform1i(this.blurUniforms.uSource!, 0)
    gl.activeTexture(gl.TEXTURE1)
    // uHigh remains an active sampler even when this pass does not add another
    // bloom level. Keep it complete on every draw to avoid WebGL invalidation.
    gl.bindTexture(gl.TEXTURE_2D, high ?? source)
    gl.uniform1i(this.blurUniforms.uHigh!, 1)
    gl.uniform2f(this.blurUniforms.uTexel!, 1 / target.width, 1 / target.height)
    gl.uniform1f(this.blurUniforms.uExtract!, extract ? 1 : 0)
    gl.uniform1f(this.blurUniforms.uAdd!, high ? 1 : 0)
    gl.drawArrays(gl.TRIANGLES, 0, 6)
  }

  private runComposite(presentation: ScreenPresentationSnapshot): void {
    const gl = this.gl
    const bloom = this.bloomResult
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight)
    gl.useProgram(this.compositeProgram)
    gl.bindVertexArray(this.fullscreenVao)
    gl.activeTexture(gl.TEXTURE0)
    gl.bindTexture(gl.TEXTURE_2D, this.scene.texture)
    gl.uniform1i(this.compositeUniforms.uScene!, 0)
    gl.activeTexture(gl.TEXTURE1)
    gl.bindTexture(gl.TEXTURE_2D, bloom)
    gl.uniform1i(this.compositeUniforms.uBloom!, 1)
    gl.uniform2f(this.compositeUniforms.uTexel!, 1 / this.scene.width, 1 / this.scene.height)
    const shockStrength = this.shockwave
      ? this.shockwave.strength * Math.min(1, this.shockwave.life / 18)
      : 0
    const cameraX = presentation.offsetX / 450
    const cameraY = -presentation.offsetY / 800
    const shockX = this.shockwave ? (this.shockwave.x - 0.5) * presentation.zoom + 0.5 + cameraX : 0.5
    const shockY = this.shockwave ? (this.shockwave.y - 0.5) * presentation.zoom + 0.5 + cameraY : 0.5
    gl.uniform2f(this.compositeUniforms.uShockCenter!, shockX, shockY)
    gl.uniform1f(this.compositeUniforms.uShock!, shockStrength)
    gl.uniform1f(this.compositeUniforms.uChromatic!, this.chromatic)
    gl.uniform1f(this.compositeUniforms.uTick!, presentation.visualTick)
    gl.uniform2f(this.compositeUniforms.uCameraOffset!, cameraX, cameraY)
    gl.uniform1f(this.compositeUniforms.uZoom!, presentation.zoom)
    gl.uniform1f(this.compositeUniforms.uFlash!, presentation.flash)
    gl.drawArrays(gl.TRIANGLES, 0, 6)
  }
}

class CanvasArenaRenderer implements ArenaRenderer {
  private readonly particles: ParticleState[] = []
  private readonly hitFlashes: RenderImpact[] = []
  private readonly combatCallouts: CombatCallout[] = []
  private readonly screenPresentation = createScreenPresentationState()
  private readonly projectileGlowContext: CanvasRenderingContext2D | null
  private replayGhostTrail: readonly ReplayGhostPoint[] = []
  private lastTick = -1
  private lastFxTick = -1
  private shockwave: ShockwaveState | null = null
  private tacticalOverlay = false

  constructor(private readonly context: CanvasRenderingContext2D, private readonly canvas: HTMLCanvasElement) {
    const projectileGlowCanvas = document.createElement('canvas')
    projectileGlowCanvas.width = 450
    projectileGlowCanvas.height = 800
    this.projectileGlowContext = projectileGlowCanvas.getContext('2d')
    const tacticalToggle = document.querySelector<HTMLInputElement>('#tacticalOverlay')
    if (tacticalToggle) {
      this.tacticalOverlay = tacticalToggle.checked
      tacticalToggle.addEventListener('change', () => {
        this.tacticalOverlay = tacticalToggle.checked
      })
    }
  }

  resize(): void {
    // The main loop sets the canvas bitmap dimensions before asking the renderer to resize.
  }

  setReplayGhostTrail(points: readonly ReplayGhostPoint[]): void {
    this.replayGhostTrail = points.length > MAX_REPLAY_GHOST_TRAIL
      ? points.slice(-MAX_REPLAY_GHOST_TRAIL)
      : points
  }

  draw(data: Float32Array | null): void {
    if (!data || data.length < FX_RENDER_START + MAX_FX * FX_FLOATS) return
    const frame = inspectRenderFrame(data)
    const tick = Math.floor(data[0] ?? 0)
    this.advanceEffects(data, tick, frame.effects)
    drawCanvasArena(
      this.context,
      data,
      this.particles,
      this.shockwave,
      this.hitFlashes,
      this.tacticalOverlay,
      screenPresentationSnapshot(this.screenPresentation),
      this.projectileGlowContext,
    )
    drawHud(this.context, this.canvas.width, this.canvas.height, data, frame.bosses, false, this.combatCallouts, this.replayGhostTrail)
  }

  private advanceEffects(data: Float32Array, tick: number, count: number): void {
    if (tick !== this.lastTick) {
      if (tick < this.lastTick) {
        this.hitFlashes.length = 0
        this.combatCallouts.length = 0
      }
      const steps = Math.max(1, tick - this.lastTick)
      const visualSteps = advanceScreenPresentation(this.screenPresentation, tick, this.lastTick)
      const damping = Math.pow(0.985, visualSteps)
      for (const particle of this.particles) {
        particle.x += particle.vx / 60 * visualSteps
        particle.y += particle.vy / 60 * visualSteps
        particle.vx *= damping
        particle.vy *= damping
        particle.life -= visualSteps
      }
      for (let i = this.particles.length - 1; i >= 0; i--) {
        if (this.particles[i]!.life <= 0) this.particles.splice(i, 1)
      }
      if (this.shockwave) {
        this.shockwave.life -= steps
        if (this.shockwave.life <= 0) this.shockwave = null
      }
      this.lastTick = tick
      pruneHitFlashes(this.hitFlashes, tick)
    }
    if (tick === this.lastFxTick) return
    this.lastFxTick = tick
    for (let i = 0, offset = FX_RENDER_START; i < count; i++, offset += FX_FLOATS) {
      const kind = Math.floor(data[offset])
      const x = data[offset + 1], y = data[offset + 2]
      const rawMagnitude = data[offset + 3] ?? 0
      const magnitude = Math.max(0.1, rawMagnitude)
      const variant = Math.floor(data[offset + 4])
      const screenImpulse = inspectScreenEffectImpulse(kind, rawMagnitude, tick, i)
      if (screenImpulse) applyScreenEffectImpulse(this.screenPresentation, screenImpulse)
      const callout = combatCalloutForFx(kind, variant)
      if (callout) {
        this.combatCallouts.push({ x, y, ...callout, tick })
        if (this.combatCallouts.length > MAX_COMBAT_CALLOUTS) {
          this.combatCallouts.splice(0, this.combatCallouts.length - MAX_COMBAT_CALLOUTS)
        }
      }
      if (kind === 1) {
        this.hitFlashes.push({ x, y, tick })
        if (this.hitFlashes.length > MAX_HIT_FLASHES) this.hitFlashes.splice(0, this.hitFlashes.length - MAX_HIT_FLASHES)
      }
      const color = fxColor(kind, variant)
      const burst = kind === 8 || kind === 21 || kind === 22 ? 28 : kind === 15 || kind === 3 || kind === 9 ? 18 : 8
      for (let particleIndex = 0; particleIndex < burst && this.particles.length < MAX_PARTICLES; particleIndex++) {
        const seed = hash32((tick * 31 + i * 67 + particleIndex * 101) >>> 0)
        const angle = (seed / 0x1_0000_0000) * Math.PI * 2
        const speed = 28 + ((seed >>> 8) % 240)
        this.particles.push({
          x, y,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed,
          radius: 1.3 + ((seed >>> 16) % 5),
          life: 22 + ((seed >>> 24) % 18),
          color,
        })
      }
      if (kind === 8 || kind === 21 || kind === 22 || kind === 15) {
        this.shockwave = { x, y, strength: Math.min(1, 0.25 + magnitude / 250), life: 30 }
      }
      if (kind === 6 || kind === 7) {
        this.shockwave = { x, y, strength: kind === 7 ? 0.38 : 0.25, life: 20 }
      }
      if (kind === 9) this.shockwave = { x, y, strength: 0.17, life: 14 }
    }
    pruneCombatCallouts(this.combatCallouts, tick)
  }
}

class OverlayCanvasFallback implements ArenaRenderer {
  private readonly renderer: CanvasArenaRenderer

  constructor(private readonly sourceCanvas: HTMLCanvasElement, private readonly fallbackCanvas: HTMLCanvasElement, context: CanvasRenderingContext2D) {
    this.renderer = new CanvasArenaRenderer(context, fallbackCanvas)
    const forward = (event: PointerEvent): void => {
      sourceCanvas.dispatchEvent(new PointerEvent(event.type, {
        bubbles: true,
        cancelable: event.cancelable,
        clientX: event.clientX,
        clientY: event.clientY,
        pointerId: event.pointerId,
        pointerType: event.pointerType,
        isPrimary: event.isPrimary,
        button: event.button,
        buttons: event.buttons,
        pressure: event.pressure,
      }))
    }
    for (const type of ['pointerdown', 'pointermove', 'pointerleave', 'pointerup', 'pointercancel'] as const) {
      fallbackCanvas.addEventListener(type, forward)
    }
  }

  resize(width: number, height: number): void {
    this.fallbackCanvas.width = width
    this.fallbackCanvas.height = height
    this.fallbackCanvas.style.left = `${this.sourceCanvas.offsetLeft}px`
    this.fallbackCanvas.style.top = `${this.sourceCanvas.offsetTop}px`
    this.fallbackCanvas.style.width = `${this.sourceCanvas.getBoundingClientRect().width}px`
    this.fallbackCanvas.style.height = `${this.sourceCanvas.getBoundingClientRect().height}px`
    this.renderer.resize()
  }

  draw(data: Float32Array | null): void { this.renderer.draw(data) }

  setReplayGhostTrail(points: readonly ReplayGhostPoint[]): void {
    this.renderer.setReplayGhostTrail(points)
  }
}

function createOverlayCanvasFallback(source: HTMLCanvasElement): ArenaRenderer {
  const fallback = document.createElement('canvas')
  fallback.className = source.className
  fallback.setAttribute('aria-label', source.getAttribute('aria-label') ?? 'StarSweep fallback simulation')
  const parent = source.parentElement
  if (!parent) throw new Error('Cannot attach Canvas2D fallback')
  parent.style.position = 'relative'
  Object.assign(fallback.style, {
    position: 'absolute',
    left: `${source.offsetLeft}px`,
    top: `${source.offsetTop}px`,
    zIndex: '1',
    touchAction: 'none',
  })
  parent.append(fallback)
  source.style.visibility = 'hidden'
  const context = fallback.getContext('2d')
  if (!context) throw new Error('Canvas2D fallback context is unavailable')
  const renderer = new OverlayCanvasFallback(source, fallback, context)
  renderer.resize(source.width, source.height)
  return renderer
}

function drawCanvasArena(
  context: CanvasRenderingContext2D,
  data: Float32Array,
  particles: readonly ParticleState[] = [],
  shockwave: ShockwaveState | null = null,
  hitFlashes: readonly RenderImpact[] = [],
  tacticalOverlay = false,
  presentation: ScreenPresentationSnapshot = {
    offsetX: 0,
    offsetY: 0,
    zoom: 1,
    flash: 0,
    visualTick: Math.floor(data[0] ?? 0),
  },
  projectileGlowContext: CanvasRenderingContext2D | null = null,
): void {
  const canvas = context.canvas
  const sx = canvas.width / 450
  const sy = canvas.height / 800
  const tick = presentation.visualTick
  const { sector, primary, secondary } = inspectSectorPalette(data[META_START + 1])
  const gradient = context.createLinearGradient(0, 0, canvas.width * 0.7, canvas.height)
  gradient.addColorStop(0, sector === 5 ? '#05030f' : `rgb(${Math.round(primary[0] * 36)}, ${Math.round(primary[1] * 30)}, ${Math.round(primary[2] * 58)})`)
  gradient.addColorStop(1, '#040719')
  context.fillStyle = gradient
  context.fillRect(0, 0, canvas.width, canvas.height)
  context.save()
  context.scale(sx, sy)
  context.translate(225 + presentation.offsetX, 400 + presentation.offsetY)
  context.scale(presentation.zoom, presentation.zoom)
  context.translate(-225, -400)
  if (projectileGlowContext) {
    projectileGlowContext.setTransform(1, 0, 0, 1, 0, 0)
    projectileGlowContext.globalAlpha = 1
    projectileGlowContext.globalCompositeOperation = 'source-over'
    projectileGlowContext.clearRect(0, 0, projectileGlowContext.canvas.width, projectileGlowContext.canvas.height)
    projectileGlowContext.save()
    projectileGlowContext.translate(225 + presentation.offsetX, 400 + presentation.offsetY)
    projectileGlowContext.scale(presentation.zoom, presentation.zoom)
    projectileGlowContext.translate(-225, -400)
  }
  drawSectorCanvasBackdrop(context, sector, tick, primary, secondary)
  for (let layer = 0; layer < 6; layer++) {
    const stars = 18 + layer * 7
    for (let index = 0; index < stars; index++) {
      const seed = hash32((index * 0x9e37 + layer * 0x51ed) >>> 0)
      const x = seed % 450
      const drift = ((tick * (1 + layer) / 60) % 850)
      const y = ((seed >>> 9) + drift) % 800
      context.globalAlpha = 0.18 + layer * 0.055
      context.fillStyle = layer % 2 ? '#9bc9ff' : '#b8fff2'
      context.beginPath()
      context.arc(x, y, 0.5 + layer * 0.15, 0, Math.PI * 2)
      context.fill()
    }
  }
  context.globalAlpha = 1

  const glowCircle = (x: number, y: number, radius: number, color: string, alpha = 1, target = context): void => {
    target.save()
    target.globalAlpha = alpha
    target.shadowBlur = Math.max(10, radius * 2.4)
    target.shadowColor = color
    target.fillStyle = color
    target.beginPath()
    target.arc(x, y, Math.max(2, radius), 0, Math.PI * 2)
    target.fill()
    target.restore()
  }
  const ring = (x: number, y: number, radius: number, color: string, alpha = 0.5): void => {
    context.save()
    context.globalAlpha = alpha
    context.strokeStyle = color
    context.lineWidth = 1.4
    context.shadowBlur = 10
    context.shadowColor = color
    context.beginPath()
    context.arc(x, y, Math.max(3, radius), 0, Math.PI * 2)
    context.stroke()
    context.restore()
  }
  const ship = (x: number, y: number, radius: number, angle: number, color: string): void => {
    context.save()
    context.translate(x, y)
    context.rotate(angle)
    context.fillStyle = color
    context.shadowBlur = radius * 2
    context.shadowColor = color
    context.beginPath()
    context.moveTo(0, -radius * 1.45)
    context.lineTo(radius * 0.94, radius)
    context.lineTo(0, radius * 0.53)
    context.lineTo(-radius * 0.94, radius)
    context.closePath()
    context.fill()
    context.restore()
  }
  const line = (x1: number, y1: number, x2: number, y2: number, color: string, width: number, alpha: number, target = context): void => {
    target.save()
    target.globalAlpha = alpha
    target.strokeStyle = color
    target.lineWidth = width
    target.lineCap = 'round'
    target.shadowBlur = 10
    target.shadowColor = color
    target.beginPath()
    target.moveTo(x1, y1)
    target.lineTo(x2, y2)
    target.stroke()
    target.restore()
  }

  const count = inspectRenderFrame(data)
  if (data[2] > 0) {
    const radius = Math.max(8, data[12] * 1.35)
    const bank = shipBank(data[10])
    const overdrive = unitInterval(data[META_START + 8])
    glowCircle(data[8], data[9] + radius * 1.08, radius * 0.25, '#ff6133', 0.76)
    glowCircle(data[8], data[9] + radius * 0.91, radius * 0.13, '#69eaff', 0.82)
    line(data[8] - radius * 0.62, data[9] + radius * 0.25, data[8] + radius * 0.62, data[9] + radius * 0.25, '#58c9ff', 2.2, 0.68)
    ship(data[8], data[9], radius, bank, '#45f6dc')
    if (data[14] > 0) ring(data[8], data[9], radius * 1.42, '#5faeff', Math.min(0.72, 0.22 + data[14] / 180))
    if (overdrive > 0.65) ring(data[8], data[9], radius * (1.72 + 0.12 * Math.sin(tick * 0.12)), '#807bff', (overdrive - 0.55) * 0.52)
  }
  for (let i = 0, offset = VIRUS_RENDER_START; i < count.viruses; i++, offset += VIRUS_FLOATS) {
    const radius = Math.max(5, data[offset + 4]!)
    const boss = data[offset + 7] >= 3
    const effects = inspectVirusVisualEffects(data[offset + 5]!, data[offset + 6]!, data[offset]!, data[offset + 1]!, radius, tick, hitFlashes)
    const baseColor = boss ? [1, 0.18, 0.39] as const : virusColor(Math.floor(data[offset + 8]))
    const glow = colorCss(mixColor(baseColor, [1, 1, 1], effects.hitFlash * 0.88))
    glowCircle(data[offset], data[offset + 1], radius * (boss ? 1.05 : 0.82), glow, Math.min(1, (boss ? 1 : 0.85) + effects.hitFlash * 0.15))
    if (effects.damage > 0.2) {
      const crack = colorCss([1, 0.18 + effects.hitFlash * 0.55, 0.36 + effects.hitFlash * 0.45])
      const severity = (effects.damage - 0.2) / 0.8
      for (let branch = 0; branch < 3; branch++) {
        const angle = branch * Math.PI * 2 / 3 + 0.24
        const innerRadius = radius * 0.12
        const middleRadius = radius * (0.44 + 0.08 * branch)
        const outerRadius = radius * (0.70 + 0.05 * (branch % 2))
        const middleAngle = angle + (branch - 1) * 0.24
        const outerAngle = angle - 0.12
        const innerX = data[offset] + Math.cos(angle) * innerRadius
        const innerY = data[offset + 1] + Math.sin(angle) * innerRadius
        const middleX = data[offset] + Math.cos(middleAngle) * middleRadius
        const middleY = data[offset + 1] + Math.sin(middleAngle) * middleRadius
        const outerX = data[offset] + Math.cos(outerAngle) * outerRadius
        const outerY = data[offset + 1] + Math.sin(outerAngle) * outerRadius
        line(innerX, innerY, middleX, middleY, crack, 0.8 + severity * 0.8, 0.25 + severity * 0.42)
        line(middleX, middleY, outerX, outerY, crack, 0.8 + severity * 0.8, 0.25 + severity * 0.42)
      }
    }
    if (effects.hitFlash > 0.25) ring(data[offset], data[offset + 1], radius * 1.12, '#f5ffff', effects.hitFlash * 0.44)
  }
  for (let i = 0, offset = AI_SHIP_RENDER_START; i < Math.min(MAX_AI_SHIPS, count.ships - 1); i++, offset += AI_SHIP_FLOATS) {
    const radius = Math.max(7, data[offset + 4])
    glowCircle(data[offset], data[offset + 1] + radius, radius * 0.24, '#527cff', 0.72)
    ship(data[offset], data[offset + 1], radius, shipBank(data[offset + 2]), '#559dff')
    if (data[offset + 5] <= 0) ring(data[offset], data[offset + 1], radius * 1.6, '#ff9e4a', 0.76)
    if (tacticalOverlay && data[offset + 11] > 0.5) line(data[offset], data[offset + 1], data[offset + 8], data[offset + 9], '#568bf4', 1, 0.38)
  }
  for (let i = 0, offset = PROJECTILE_RENDER_START; i < count.projectiles; i++, offset += PROJECTILE_FLOATS) {
    const weapon = Math.floor(data[offset + 6])
    const element = Math.floor(data[offset + 7])
    const color = colorCss(element >= 0 ? elementColor(element) : weapon >= 0 ? WEAPON_COLORS[weapon % WEAPON_COLORS.length]! : [0.24, 0.93, 1])
    const speed = Math.hypot(data[offset + 2], data[offset + 3])
    if (speed > 1 && projectileGlowContext) {
      const trailLength = Math.min(25, 5 + speed * 0.022)
      line(data[offset], data[offset + 1], data[offset] - data[offset + 2] / speed * trailLength, data[offset + 1] - data[offset + 3] / speed * trailLength, color, Math.max(1, data[offset + 4] * 0.7), 0.42, projectileGlowContext)
    }
    if (projectileGlowContext) {
      glowCircle(data[offset], data[offset + 1], Math.max(2.2, data[offset + 4] * 1.1), color, 0.88, projectileGlowContext)
    }
    context.save()
    context.globalAlpha = 0.96
    context.fillStyle = color
    context.beginPath()
    context.arc(data[offset], data[offset + 1], Math.max(2.2, data[offset + 4] * 1.1), 0, Math.PI * 2)
    context.fill()
    context.restore()
  }
  projectileGlowContext?.restore()
  for (let i = 0, offset = ENEMY_ORB_RENDER_START; i < count.enemyOrbs; i++, offset += ENEMY_ORB_FLOATS) {
    const speed = Math.hypot(data[offset + 2], data[offset + 3])
    if (speed > 1) {
      const trailLength = Math.min(22, 4 + speed * 0.02)
      line(data[offset], data[offset + 1], data[offset] - data[offset + 2] / speed * trailLength, data[offset + 1] - data[offset + 3] / speed * trailLength, '#ff4762', Math.max(1, data[offset + 4] * 0.8), 0.40)
    }
    glowCircle(data[offset], data[offset + 1], Math.max(3, data[offset + 4]), '#ff4762', 0.88)
  }
  for (let i = 0, offset = ATTACK_RENDER_START; i < count.attacks; i++, offset += ATTACK_FLOATS) {
    const shape = Math.floor(data[offset])
    const active = data[offset + 1] > 0.5
    const color = active ? '#ff4255' : '#ff9c3b'
    const x1 = data[offset + 3], y1 = data[offset + 4]
    const x2 = data[offset + 5], y2 = data[offset + 6]
    if (shape === 0 || shape === 1) line(x1, y1, x2, y2, color, Math.max(2, data[offset + 7] * 1.5), active ? 0.5 : 0.22)
    else if (shape === 5) {
      context.save()
      context.globalAlpha = 0.12
      context.strokeStyle = '#65ffbc'
      context.fillStyle = '#65ffbc'
      context.fillRect(x1 - data[offset + 8], y1 - data[offset + 9], data[offset + 8] * 2, data[offset + 9] * 2)
      context.strokeRect(x1 - data[offset + 8], y1 - data[offset + 9], data[offset + 8] * 2, data[offset + 9] * 2)
      context.restore()
    } else ring(x1, y1, data[offset + 7], shape === 4 ? '#bb70ff' : color, active ? 0.48 : 0.20)
  }
  for (let i = 0, offset = BOSS_PART_RENDER_START; i < count.bossParts; i++, offset += BOSS_PART_FLOATS) {
    if (!bossPartIsVisible(data[offset + 4]!)) continue
    const color = data[offset + 6] >= 0 ? colorCss(elementColor(data[offset + 6])) : '#ffca62'
    glowCircle(data[offset + 2], data[offset + 3], 7, color)
    ring(data[offset + 2], data[offset + 3], 12, color)
  }
  for (let i = 0, offset = CLOUD_RENDER_START; i < count.clouds; i++, offset += CLOUD_FLOATS) ring(data[offset], data[offset + 1], data[offset + 2], '#ad54db', 0.27)
  for (const particle of particles) {
    const alpha = Math.max(0, Math.min(1, particle.life / 40))
    glowCircle(particle.x, particle.y, particle.radius * alpha, colorCss(particle.color), alpha)
  }
  if (shockwave) {
    const age = 30 - shockwave.life
    ring(shockwave.x, shockwave.y, age * 8 + 8, '#f9f5ff', shockwave.strength * shockwave.life / 30)
  }
  context.restore()
  if (projectileGlowContext) {
    context.save()
    context.globalAlpha = CANVAS_PROJECTILE_GLOW_OPACITY
    context.drawImage(projectileGlowContext.canvas, 0, 0, canvas.width, canvas.height)
    context.restore()
  }
  if (presentation.flash > 0.001) {
    const flashOpacity = Math.min(CANVAS_SCREEN_FLASH_OPACITY, unitInterval(presentation.flash) * CANVAS_SCREEN_FLASH_OPACITY)
    context.fillStyle = `rgba(255, 255, 255, ${flashOpacity})`
    context.fillRect(0, 0, canvas.width, canvas.height)
  }
}

/** Gives each fifty-level campaign sector a recognizable fallback backdrop. */
function drawSectorCanvasBackdrop(context: CanvasRenderingContext2D, sector: number, tick: number, primary: Color, secondary: Color): void {
  context.save()
  context.globalCompositeOperation = 'screen'
  if (sector === 0) {
    const atmosphere = context.createLinearGradient(0, 130, 0, 225)
    atmosphere.addColorStop(0, 'rgba(39, 142, 218, 0)')
    atmosphere.addColorStop(.48, 'rgba(60, 205, 239, .16)')
    atmosphere.addColorStop(1, 'rgba(39, 142, 218, 0)')
    context.fillStyle = atmosphere
    context.fillRect(0, 125, 450, 105)
    context.strokeStyle = 'rgba(99, 215, 248, .20)'
    context.lineWidth = 1
    for (let index = 0; index < 4; index++) {
      const y = 145 + index * 24 + Math.sin(tick / 90 + index) * 4
      context.beginPath()
      context.moveTo(0, y)
      context.bezierCurveTo(120, y - 9, 310, y + 9, 450, y - 2)
      context.stroke()
    }
  } else if (sector === 1) {
    for (let index = 0; index < 7; index++) {
      const x = (index * 97 + 38) % 450
      const y = 100 + (index * 113) % 540 + Math.sin(tick / 180 + index) * 18
      const radius = 55 + (index % 3) * 22
      const haze = context.createRadialGradient(x, y, 3, x, y, radius)
      haze.addColorStop(0, index % 2 ? 'rgba(255, 105, 64, .13)' : 'rgba(194, 70, 181, .13)')
      haze.addColorStop(1, 'rgba(110, 42, 104, 0)')
      context.fillStyle = haze
      context.beginPath()
      context.ellipse(x, y, radius, radius * .55, Math.sin(index) * .35, 0, Math.PI * 2)
      context.fill()
    }
  } else if (sector === 2) {
    for (let index = 0; index < 5; index++) {
      const baseY = 180 + index * 68
      context.strokeStyle = index % 2 ? 'rgba(118, 230, 255, .12)' : 'rgba(96, 164, 255, .16)'
      context.shadowBlur = 18
      context.shadowColor = '#67dfff'
      context.lineWidth = 9 - index
      context.beginPath()
      context.moveTo(0, baseY)
      context.bezierCurveTo(95, baseY - 35 + Math.sin(tick / 140 + index) * 18, 245, baseY + 30, 450, baseY - 20)
      context.stroke()
    }
  } else if (sector === 3) {
    const drift = (tick / 9) % 480
    context.strokeStyle = 'rgba(128, 255, 114, .13)'
    context.shadowBlur = 20
    context.shadowColor = '#71ff9d'
    context.lineWidth = 17
    context.beginPath()
    context.moveTo(55 + drift * .22, 0)
    context.bezierCurveTo(340 - drift * .12, 220, 90 + drift * .25, 520, 400 - drift * .18, 800)
    context.stroke()
    for (let index = 0; index < 22; index++) {
      const seed = hash32(index * 0x9e37)
      const x = seed % 450
      const y = ((seed >>> 9) + tick * (1 + index % 3) / 7) % 800
      context.fillStyle = 'rgba(182, 255, 113, .24)'
      context.beginPath()
      context.arc(x, y, 1 + (index % 3) * .45, 0, Math.PI * 2)
      context.fill()
    }
  } else if (sector === 4) {
    const x = 360, y = 140
    const sun = context.createRadialGradient(x, y, 8, x, y, 190)
    sun.addColorStop(0, 'rgba(255, 210, 103, .20)')
    sun.addColorStop(.42, 'rgba(255, 93, 41, .10)')
    sun.addColorStop(1, 'rgba(255, 50, 31, 0)')
    context.fillStyle = sun
    context.fillRect(150, 0, 300, 360)
    context.strokeStyle = 'rgba(255, 128, 64, .18)'
    context.lineWidth = 2
    context.shadowBlur = 16
    context.shadowColor = '#ff693d'
    for (let index = 0; index < 5; index++) {
      const yOffset = 34 + index * 28 + Math.sin(tick / 75 + index) * 7
      context.beginPath()
      context.moveTo(120, yOffset)
      context.bezierCurveTo(210, yOffset + 38, 320, yOffset - 36, 450, yOffset + 10)
      context.stroke()
    }
  } else {
    const x = 225, y = 390
    const lens = context.createRadialGradient(x, y, 14, x, y, 195)
    lens.addColorStop(0, 'rgba(3, 3, 15, .70)')
    lens.addColorStop(.42, colorWithAlpha(primary, 0.14))
    lens.addColorStop(.78, colorWithAlpha(secondary, 0.08))
    lens.addColorStop(1, 'rgba(3, 3, 15, 0)')
    context.fillStyle = lens
    context.fillRect(30, 195, 390, 390)
    context.strokeStyle = colorWithAlpha(secondary, 0.24)
    context.shadowBlur = 15
    context.shadowColor = colorToCss(secondary)
    for (let index = 0; index < 4; index++) {
      context.lineWidth = 1 + index * .5
      context.beginPath()
      context.ellipse(x, y, 65 + index * 34, 22 + index * 17, tick / 220 + index * .18, 0, Math.PI * 2)
      context.stroke()
    }
  }
  context.restore()
}

function drawHud(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  data: Float32Array,
  bossCount: number,
  clear = true,
  callouts: readonly CombatCallout[] = [],
  replayGhostTrail: readonly ReplayGhostPoint[] = [],
): void {
  if (clear) context.clearRect(0, 0, width, height)
  context.save()
  context.scale(width / 450, height / 800)
  context.textBaseline = 'middle'
  context.font = '8px ui-monospace, monospace'
  drawReplayGhostTrail(context, replayGhostTrail)
  context.fillStyle = 'rgba(5, 10, 28, .62)'
  context.fillRect(8, 10, 130, 23)
  context.fillStyle = '#a6bdd7'
  context.fillText(`L${Math.floor(data[META_START + 1])} · ${Math.floor(data[0])} TICK`, 15, 19)
  context.fillStyle = '#6ff6e1'
  context.fillText(`SCORE ${Math.floor(data[META_START + 9])}`, 15, 29)
  for (let i = 0, offset = BOSS_RENDER_START; i < bossCount; i++, offset += BOSS_FLOATS) {
    const phase = Math.floor(data[offset + 5])
    const bossId = Math.floor(data[offset + 7]) + 1
    const y = 16 + i * 18
    context.fillStyle = 'rgba(6, 8, 23, .72)'
    context.fillRect(143, y - 7, 164, 15)
    context.fillStyle = '#f2e8f6'
    context.fillText(`BOSS ${String(bossId).padStart(2, '0')} · ${phase ? `PHASE ${['I', 'II', 'III'][phase - 1]}` : 'INTRO'}`, 150, y)
    context.fillStyle = `rgba(255, 88, 115, ${Math.max(0.25, data[offset + 2])})`
    context.fillText(`${Math.round(data[offset + 2] * 100)}%`, 283, y)
  }
  const charge = Math.max(0, Math.min(1, data[META_START + 8]))
  context.fillStyle = '#8fa7c7'
  context.fillText('OVERDRIVE', 15, 784)
  context.fillStyle = '#5bddea'
  context.fillRect(73, 781, 94 * charge, 4)
  context.strokeStyle = 'rgba(105, 215, 238, .48)'
  context.strokeRect(73, 781, 94, 4)
  const tick = Math.floor(data[0] ?? 0)
  for (const callout of callouts) {
    const age = tick - callout.tick
    if (age < 0 || age > CALLOUT_LIFETIME_TICKS) continue
    context.globalAlpha = 1 - age / CALLOUT_LIFETIME_TICKS
    context.textAlign = 'center'
    context.font = 'bold 12px ui-monospace, monospace'
    context.lineWidth = 3
    context.strokeStyle = 'rgba(4, 7, 18, .9)'
    const x = Math.max(24, Math.min(426, callout.x))
    const y = Math.max(42, Math.min(748, callout.y - age * 0.55))
    context.strokeText(callout.text, x, y)
    context.fillStyle = callout.color
    context.fillText(callout.text, x, y)
  }
  context.globalAlpha = 1
  context.textAlign = 'start'
  context.font = '8px ui-monospace, monospace'
  const ships = Math.max(0, Math.floor(data[2]))
  const lives = Math.max(0, Math.floor(data[15]))
  context.fillStyle = '#a6bdd7'
  context.fillText(`${ships} SHIP${ships === 1 ? '' : 'S'} · ${lives} LIVES`, 330, 784)
  context.restore()
}

function drawReplayGhostTrail(context: CanvasRenderingContext2D, points: readonly ReplayGhostPoint[]): void {
  const start = Math.max(0, points.length - MAX_REPLAY_GHOST_TRAIL)
  let previous: ReplayGhostPoint | undefined
  for (let index = start; index < points.length; index++) {
    const point = points[index]!
    if (!Number.isFinite(point.x) || !Number.isFinite(point.y)) continue
    if (previous) {
      const age = (index - start + 1) / Math.max(1, points.length - start - 1)
      context.beginPath()
      context.moveTo(previous.x, previous.y)
      context.lineTo(point.x, point.y)
      context.strokeStyle = `rgba(191, 133, 255, ${0.12 + age * 0.62})`
      context.lineWidth = 1 + age * 1.4
      context.stroke()
    }
    previous = point
  }
  if (!previous) return
  context.beginPath()
  context.arc(previous.x, previous.y, 12, 0, Math.PI * 2)
  context.strokeStyle = 'rgba(227, 196, 255, .88)'
  context.lineWidth = 1.5
  context.stroke()
  context.beginPath()
  context.arc(previous.x, previous.y, 3, 0, Math.PI * 2)
  context.fillStyle = '#e4c5ff'
  context.fill()
  context.textAlign = 'center'
  context.fillStyle = '#e4c5ff'
  context.font = '7px ui-monospace, monospace'
  context.fillText('影子', previous.x, previous.y - 18)
  context.textAlign = 'start'
}

function pruneCombatCallouts(callouts: CombatCallout[], tick: number): void {
  for (let index = callouts.length - 1; index >= 0; index--) {
    if (tick - callouts[index]!.tick > CALLOUT_LIFETIME_TICKS) callouts.splice(index, 1)
  }
}

const sceneVertexShader = `#version 300 es
  layout(location=0) in vec2 corner;
  layout(location=1) in vec2 center;
  layout(location=2) in vec2 radius;
  layout(location=3) in float angle;
  layout(location=4) in vec3 tint;
  layout(location=5) in float shape;
  layout(location=6) in float opacity;
  layout(location=7) in vec2 effects;
  out vec2 local;
  out vec3 color;
  flat out int kind;
  out float alpha;
  out vec2 virusEffects;
  void main() {
    float s = sin(angle), c = cos(angle);
    vec2 rotated = vec2(corner.x * c + corner.y * s, -corner.x * s + corner.y * c);
    vec2 px = rotated * radius;
    gl_Position = vec4(center.x * (2.0 / 450.0) - 1.0 + px.x * (2.0 / 450.0), 1.0 - center.y * (2.0 / 800.0) - px.y * (2.0 / 800.0), 0.0, 1.0);
    local = corner;
    color = tint;
    kind = int(shape + 0.5);
    alpha = opacity;
    virusEffects = effects;
  }`

const sceneFragmentShader = `#version 300 es
  precision highp float;
  uniform float uTick;
  uniform float uForeground;
  in vec2 local;
  in vec3 color;
  flat in int kind;
  in float alpha;
  in vec2 virusEffects;
  out vec4 outColor;
  float triangleDistance(vec2 p) {
    float halfWidth = max(0.0, p.y + 0.92) * 0.42;
    return max(max(-p.y - 0.92, p.y - 0.88), abs(p.x) - halfWidth);
  }
  void main() {
    float radius = length(local);
    float phase = uTick * 0.045;
    float d;
    if (kind == 0 || kind == 3) {
      d = triangleDistance(local * vec2(0.8, 1.0));
    } else if (kind == 2) {
      float a = atan(local.y, local.x);
      float sides = 7.0;
      d = length(local) * cos(floor(0.5 + a / 6.2831853 * sides) * 6.2831853 / sides - a) - 0.79;
    } else if (kind == 4) {
      vec2 q = abs(local);
      d = max(q.y - 0.12, q.x - 1.0);
    } else if (kind == 5) {
      d = max(abs(local.x) + abs(local.y) - 0.96, -0.12);
    } else if (kind == 7) {
      d = abs(local.x) + abs(local.y) - 0.82;
    } else if (kind == 9) {
      d = abs(length(local) - 0.77) - 0.085;
    } else if (kind == 10) {
      d = max(abs(local.x) - 0.85, abs(local.y) - 0.85);
    } else if (kind == 11) {
      float a = abs(atan(local.y, local.x));
      d = max(length(local) - 1.0, a - 0.72) * 0.65;
    } else if (kind == 12) {
      float flameWidth = 0.34 * max(0.04, 1.0 - abs(local.y));
      d = max(abs(local.x) - flameWidth, abs(local.y) - 1.0);
    } else {
      d = length(local) - (kind == 6 ? 0.65 : 0.75);
    }
    float edge = fwidth(d) * 1.25 + 0.014;
    float body = 1.0 - smoothstep(-edge, edge, d);
    float halo = exp(-max(d, 0.0) * 5.6) * 0.44;
    float core = exp(-dot(local, local) * 8.0) * 0.23;
    float coverage = max(body, halo + core);
    vec3 detail = vec3(0.0);
    if (kind == 1 || kind == 2) {
      float membraneRadius = 0.52 + 0.025 * sin(phase + atan(local.y, local.x) * 3.0);
      float membrane = exp(-abs(radius - membraneRadius) * 45.0);
      float cells = 0.5 + 0.5 * cos(atan(local.y, local.x) * 6.0 + phase);
      float cellGlow = exp(-abs(radius - 0.30 - cells * 0.035) * 34.0);
      detail += color * (membrane * 0.34 + cellGlow * 0.20);
      coverage = max(coverage, membrane * 0.52);
      if (kind == 2) {
        float shieldAngle = atan(local.y, local.x) * 3.0 + phase * 0.7;
        float shieldArc = exp(-abs(radius - 0.89) * 72.0) * smoothstep(-0.05, 0.18, sin(shieldAngle));
        float prism = 0.68 + 0.32 * sin(shieldAngle * 2.0 + phase);
        detail += vec3(0.22, 0.54, 1.0) * shieldArc * prism;
        coverage = max(coverage, shieldArc * 0.7);
      }
    } else if (kind == 0 || kind == 3) {
      float wingSeam = exp(-abs(local.y - 0.36 - abs(local.x) * 0.08) * 48.0) * step(abs(local.x), 0.80);
      float engineCore = exp(-dot(local - vec2(0.0, 0.48), local - vec2(0.0, 0.48)) * 55.0);
      detail += vec3(0.12, 0.38, 0.62) * wingSeam * 0.40 + vec3(0.35, 0.88, 1.0) * engineCore * 0.30;
      coverage = max(coverage, wingSeam * 0.46);
    }
    if (kind == 12) {
      float flamePulse = 0.82 + 0.18 * sin(uTick * 0.62);
      detail += vec3(1.0, 0.35 + 0.18 * flamePulse, 0.08) * flamePulse * 0.35;
    }
    float fracture = 0.0;
    float hitFlash = 0.0;
    if (kind == 1 || kind == 2) {
      float damage = clamp(virusEffects.x, 0.0, 1.0);
      hitFlash = clamp(virusEffects.y, 0.0, 1.0);
      float fractureStrength = smoothstep(0.22, 0.82, damage);
      float radial = length(local);
      float angle = atan(local.y, local.x);
      float fractureLines = smoothstep(0.88, 0.985, abs(sin(angle * 3.0 + radial * 8.0 + phase * 0.025)));
      float fractureBranches = smoothstep(0.93, 0.995, abs(sin(angle * 7.0 - radial * 5.0 - phase * 0.018)));
      float insideMembrane = smoothstep(0.10, 0.24, radial) * (1.0 - smoothstep(0.57, 0.73, radial));
      fracture = max(fractureLines, fractureBranches * 0.42) * insideMembrane * fractureStrength;
      detail += vec3(1.0, 0.12 + hitFlash * 0.32, 0.30 + hitFlash * 0.38) * fracture * 0.82;
      detail += vec3(hitFlash * 1.12);
      coverage = max(coverage, fracture * 0.22 + hitFlash * body * 0.32);
    }
    if (coverage * alpha < 0.018) discard;
    vec3 glow = color * (0.75 + halo * 1.35 + core * 1.8) + detail;
    // Bright projectile cores were the main source of bloom when bounces
    // stacked in place. Reduce both their contribution and opacity so dense
    // w1 stacks keep their color instead of building a white patch.
    if (kind == 5) {
      glow *= 0.54;
      coverage *= 0.62;
    }
    if (uForeground > 0.5 && (kind == 0 || kind == 1 || kind == 2 || kind == 3)) {
      float crispRim = 1.0 - smoothstep(edge * 0.7, edge * 2.8, abs(d));
      float outerOutline = smoothstep(0.0, edge, d) * (1.0 - smoothstep(edge, edge * 2.4, d));
      vec3 rimColor = kind == 0 || kind == 3 ? vec3(0.48, 1.0, 0.92) : vec3(1.0, 0.86, 0.68);
      glow = color * 0.62 + detail * 0.34 + rimColor * crispRim * 0.34;
      glow = mix(glow, vec3(0.018, 0.035, 0.068), outerOutline * 0.78);
      coverage = max(body, outerOutline * 0.82);
    }
    // Apply the same scene peak limit after foreground outlining so neither
    // the silhouette pass nor stacked hit effects can exceed the HDR budget.
    float peak = max(max(glow.r, glow.g), glow.b);
    glow *= min(1.0, 0.82 / max(peak, 0.0001));
    outColor = vec4(glow, coverage * alpha);
  }`

const fullscreenVertexShader = `#version 300 es
  layout(location=0) in vec2 position;
  out vec2 uv;
  void main() { uv = position * 0.5 + 0.5; gl_Position = vec4(position, 0.0, 1.0); }`

const backgroundFragmentShader = `#version 300 es
  precision highp float;
  uniform float uTick;
  uniform float uSector;
  uniform vec3 uPrimary;
  uniform vec3 uSecondary;
  in vec2 uv;
  out vec4 outColor;
  float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
  float stars(vec2 point, float scale, float speed, float size) {
    vec2 grid = point * scale + vec2(0.0, uTick * speed);
    vec2 cell = floor(grid);
    vec2 local = fract(grid) - 0.5;
    float seed = hash(cell);
    float sparkle = 0.65 + 0.35 * sin(uTick * 0.04 + seed * 20.0);
    return step(0.985, seed) * (1.0 - smoothstep(size, size + 0.025, length(local))) * sparkle;
  }
  void main() {
    float drift = uTick * 0.001;
    float nebula = 0.5 + 0.5 * sin(uv.x * 9.0 + sin(uv.y * 6.0 + drift * 2.0 + uSector));
    vec3 base = mix(vec3(0.009, 0.014, 0.045), uPrimary * (0.08 + nebula * 0.12), smoothstep(0.0, 0.95, uv.y));
    float radialGlow = pow(max(0.0, 1.0 - length((uv - vec2(0.68, 0.24)) * vec2(0.8, 1.2))), 3.0);
    base += uSecondary * radialGlow * 0.12;
    if (uSector < 0.5) {
      float atmosphere = exp(-abs(uv.y - 0.22 - sin(uv.x * 9.0 + drift) * 0.025) * 44.0);
      float radar = smoothstep(0.965, 1.0, sin(uv.y * 70.0 + uTick * 0.025) * 0.5 + 0.5);
      base += uSecondary * (atmosphere * 0.28 + radar * 0.07);
    } else if (uSector < 1.5) {
      float amberCloud = sin(uv.x * 13.0 + uv.y * 8.0 + drift * 1.5) * cos(uv.x * 4.0 - uv.y * 11.0);
      base += vec3(0.28, 0.075, 0.12) * max(0.0, amberCloud) * 0.16;
      base += uSecondary * radialGlow * 0.14;
    } else if (uSector < 2.5) {
      float ribbonA = exp(-abs(uv.y - 0.42 - sin(uv.x * 10.0 + drift * 2.0) * 0.075) * 48.0);
      float ribbonB = exp(-abs(uv.y - 0.68 - sin(uv.x * 7.0 - drift) * 0.055) * 58.0);
      base += vec3(0.04, 0.40, 0.62) * ribbonA * 0.24 + vec3(0.10, 0.26, 0.70) * ribbonB * 0.16;
    } else if (uSector < 3.5) {
      float rift = abs(uv.x - (0.25 + uv.y * 0.46 + sin(uv.y * 17.0 + drift * 2.0) * 0.025));
      float filament = exp(-rift * 110.0);
      float spores = stars(uv + vec2(drift * 0.2, 0.0), 54.0, 0.22, 0.04);
      base += vec3(0.10, 0.50, 0.18) * filament * 0.28 + vec3(0.22, 0.74, 0.27) * spores * 0.22;
    } else if (uSector < 4.5) {
      vec2 sunCenter = vec2(0.79, 0.20);
      float sunRadius = length((uv - sunCenter) * vec2(0.8, 1.0));
      float corona = exp(-abs(sunRadius - 0.28) * 27.0);
      float flare = exp(-abs(uv.y - 0.20 - sin(uv.x * 12.0 + drift * 2.0) * 0.035) * 40.0);
      base += vec3(0.78, 0.18, 0.035) * corona * 0.22 + vec3(0.80, 0.22, 0.04) * flare * 0.12;
    } else {
      vec2 lensDelta = (uv - vec2(0.5, 0.52)) * vec2(0.9, 1.0);
      float lensRadius = length(lensDelta);
      float lensRing = exp(-abs(lensRadius - 0.23 - sin(drift * 1.5) * 0.012) * 95.0);
      float warpedGrid = abs(sin((uv.x + sin(uv.y * 5.0 + drift) * 0.018) * 42.0) * sin(uv.y * 52.0));
      base += uSecondary * lensRing * 0.24 + uPrimary * (1.0 - warpedGrid) * 0.07;
    }
    float dust = stars(uv, 42.0, 0.10, 0.055) * 0.7 + stars(uv, 70.0, 0.18, 0.045) * 0.6;
    dust += stars(uv, 108.0, 0.28, 0.035) * 0.5 + stars(uv, 162.0, 0.42, 0.025) * 0.4;
    dust += stars(uv, 220.0, 0.57, 0.018) * 0.34 + stars(uv, 310.0, 0.72, 0.014) * 0.25;
    outColor = vec4(base + vec3(dust * 0.45, dust * 0.69, dust * 0.9), 1.0);
  }`

const blurFragmentShader = `#version 300 es
  precision highp float;
  uniform sampler2D uSource;
  uniform sampler2D uHigh;
  uniform vec2 uTexel;
  uniform float uExtract;
  uniform float uAdd;
  in vec2 uv;
  out vec4 outColor;
  vec3 sampleSource(vec2 offset) { return texture(uSource, uv + offset * uTexel).rgb; }
  void main() {
    vec3 color;
    if (uExtract > 0.5) {
      vec3 center = texture(uSource, uv).rgb;
      color = min(max(center - vec3(0.48), vec3(0.0)), vec3(0.54));
      vec3 diagonal = sampleSource(vec2(1.0, 1.0)) + sampleSource(vec2(-1.0, -1.0))
        + sampleSource(vec2(1.0, -1.0)) + sampleSource(vec2(-1.0, 1.0));
      color += min(max(diagonal - vec3(1.92), vec3(0.0)), vec3(0.72)) * 0.025;
    } else {
      color = (sampleSource(vec2(-1.0, -1.0)) + sampleSource(vec2(1.0, -1.0)) + sampleSource(vec2(-1.0, 1.0)) + sampleSource(vec2(1.0, 1.0))) * 0.25;
      color += (sampleSource(vec2(0.0, -2.0)) + sampleSource(vec2(0.0, 2.0)) + sampleSource(vec2(-2.0, 0.0)) + sampleSource(vec2(2.0, 0.0))) * 0.0625;
    }
    if (uAdd > 0.5) color += texture(uHigh, uv).rgb * 0.20;
    color = min(color, vec3(0.62));
    outColor = vec4(color, 1.0);
  }`

const compositeFragmentShader = `#version 300 es
  precision highp float;
  uniform sampler2D uScene;
  uniform sampler2D uBloom;
  uniform vec2 uTexel;
  uniform vec2 uShockCenter;
  uniform float uShock;
  uniform float uChromatic;
  uniform float uTick;
  uniform vec2 uCameraOffset;
  uniform float uZoom;
  uniform float uFlash;
  in vec2 uv;
  out vec4 outColor;
  vec3 toneMapAces(vec3 value) {
    value = clamp(value * 0.94, vec3(0.0), vec3(2.0));
    vec3 mapped = (value * (2.51 * value + 0.03)) / (value * (2.43 * value + 0.59) + 0.14);
    // Leave display headroom for antialiasing, browser compositing, and dense
    // stacks of saturated effects. No scene pixel should approach white.
    return clamp(mapped, vec3(0.0), vec3(0.70));
  }
  void main() {
    vec2 cameraUv = (uv - 0.5) / max(0.5, uZoom) + 0.5 - uCameraOffset;
    vec2 offset = vec2(0.0);
    float distanceToWave = length(uv - uShockCenter);
    if (uShock > 0.001) {
      float wave = sin(distanceToWave * 105.0 - uTick * 0.42) * exp(-distanceToWave * 5.0);
      offset = normalize(uv - uShockCenter + vec2(0.0001)) * wave * uShock * uTexel * 15.0;
    }
    vec2 chroma = uTexel * uChromatic * (0.4 + uShock * 1.4);
    vec3 scene;
    scene.r = texture(uScene, cameraUv + offset + chroma).r;
    scene.g = texture(uScene, cameraUv + offset).g;
    scene.b = texture(uScene, cameraUv + offset - chroma).b;
    vec3 bloom = min(texture(uBloom, cameraUv + offset).rgb, vec3(0.36));
    float vignette = 1.0 - smoothstep(0.28, 0.9, length((uv - 0.5) * vec2(0.84, 1.0)));
    float bloomWeight = 0.045 + vignette * 0.02;
    // Keep screen-hit flashes inside the same exposure and output limits as
    // the scene. Applying a white overlay after tone mapping bypasses those
    // limits and can hide the whole arena during sustained combat effects.
    float flashExposure = clamp(uFlash, 0.0, 1.0) * 0.16;
    vec3 hdrColor = (scene + bloom * bloomWeight + vec3(flashExposure)) * (0.86 + vignette * 0.14);
    outColor = vec4(toneMapAces(hdrColor), 1.0);
  }`

function createSceneVao(gl: WebGL2RenderingContext, byteLength: number): { vao: WebGLVertexArrayObject; instanceBuffer: WebGLBuffer } {
  const vao = gl.createVertexArray()
  const quad = gl.createBuffer()
  const instances = gl.createBuffer()
  const elements = gl.createBuffer()
  if (!vao || !quad || !instances || !elements) throw new Error('Unable to allocate instanced scene buffers')
  gl.bindVertexArray(vao)
  gl.bindBuffer(gl.ARRAY_BUFFER, quad)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  gl.bindBuffer(gl.ARRAY_BUFFER, instances)
  gl.bufferData(gl.ARRAY_BUFFER, byteLength, gl.DYNAMIC_DRAW)
  const stride = INSTANCE_FLOATS * Float32Array.BYTES_PER_ELEMENT
  const attributes: Array<[number, number, number]> = [[1, 2, 0], [2, 2, 8], [3, 1, 16], [4, 3, 20], [5, 1, 32], [6, 1, 36], [7, 2, 40]]
  for (const [location, size, offset] of attributes) {
    gl.enableVertexAttribArray(location)
    gl.vertexAttribPointer(location, size, gl.FLOAT, false, stride, offset)
    gl.vertexAttribDivisor(location, 1)
  }
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, elements)
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array([0, 1, 2, 2, 1, 3]), gl.STATIC_DRAW)
  gl.bindVertexArray(null)
  return { vao, instanceBuffer: instances }
}

function createFullscreenVao(gl: WebGL2RenderingContext): WebGLVertexArrayObject {
  const vao = gl.createVertexArray()
  const buffer = gl.createBuffer()
  if (!vao || !buffer) throw new Error('Unable to allocate fullscreen quad')
  gl.bindVertexArray(vao)
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, 1, 1, -1, -1, 1, 1, -1, 1]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  gl.bindVertexArray(null)
  return vao
}

function createTarget(gl: WebGL2RenderingContext, width: number, height: number): RenderTarget {
  const texture = gl.createTexture()
  const framebuffer = gl.createFramebuffer()
  if (!texture || !framebuffer) throw new Error('Unable to allocate postprocess target')
  gl.bindTexture(gl.TEXTURE_2D, texture)
  setTextureParameters(gl)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
  gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer)
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0)
  if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error('Postprocess framebuffer is incomplete')
  gl.bindFramebuffer(gl.FRAMEBUFFER, null)
  return { texture, framebuffer, width, height }
}

function resizeTarget(gl: WebGL2RenderingContext, target: RenderTarget, width: number, height: number): void {
  if (target.width === width && target.height === height) return
  gl.bindTexture(gl.TEXTURE_2D, target.texture)
  try {
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target.texture, 0)
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error('Resized postprocess framebuffer is incomplete')
    target.width = width
    target.height = height
  } finally {
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
  }
}

function setTextureParameters(gl: WebGL2RenderingContext): void {
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
}

function createProgram(gl: WebGL2RenderingContext, vertexSource: string, fragmentSource: string): WebGLProgram {
  const vertex = compileShader(gl, gl.VERTEX_SHADER, vertexSource)
  const fragment = compileShader(gl, gl.FRAGMENT_SHADER, fragmentSource)
  const program = gl.createProgram()
  if (!program) throw new Error('Unable to allocate shader program')
  gl.attachShader(program, vertex)
  gl.attachShader(program, fragment)
  gl.linkProgram(program)
  gl.deleteShader(vertex)
  gl.deleteShader(fragment)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    const error = gl.getProgramInfoLog(program) ?? 'Shader program link failed'
    gl.deleteProgram(program)
    throw new Error(error)
  }
  return program
}

function compileShader(gl: WebGL2RenderingContext, kind: number, source: string): WebGLShader {
  const shader = gl.createShader(kind)
  if (!shader) throw new Error('Unable to allocate shader')
  gl.shaderSource(shader, source)
  gl.compileShader(shader)
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const error = gl.getShaderInfoLog(shader) ?? 'Shader compile failed'
    gl.deleteShader(shader)
    throw new Error(error)
  }
  return shader
}

function uniforms(gl: WebGL2RenderingContext, program: WebGLProgram, names: readonly string[]): Record<string, WebGLUniformLocation> {
  const result: Record<string, WebGLUniformLocation> = {}
  for (const name of names) {
    const location = gl.getUniformLocation(program, name)
    if (!location) throw new Error(`Shader uniform ${name} is unavailable`)
    result[name] = location
  }
  return result
}

function elementColor(index: number): Color {
  const colors: readonly Color[] = [
    [1, 0.40, 0.15], [0.34, 0.82, 1], [0.52, 1, 0.30], [0.44, 0.94, 1], [0.76, 0.37, 1], [1, 0.87, 0.44],
  ]
  return colors[Math.max(0, Math.min(5, Math.floor(index)))]!
}

function shipBank(horizontalVelocity: number): number {
  if (!Number.isFinite(horizontalVelocity)) return 0
  return Math.max(-0.34, Math.min(0.34, horizontalVelocity / 520))
}

function virusColor(index: number): Color {
  const hue = ((index * 47) % 360) / 60
  const x = 1 - Math.abs(hue % 2 - 1)
  if (hue < 1) return [0.68, 0.30 + x * 0.38, 1]
  if (hue < 2) return [0.30, 0.62 + x * 0.27, 1]
  if (hue < 3) return [0.34, 0.88, 0.46 + x * 0.32]
  if (hue < 4) return [1, 0.40 + x * 0.42, 0.22]
  if (hue < 5) return [1, 0.27, 0.40 + x * 0.42]
  return [0.61 + x * 0.32, 0.31, 1]
}

function fxColor(kind: number, variant = 0): Color {
  if (kind === 4 || kind === 5 || kind === 8) return [0.36, 0.95, 1]
  if (kind === 9) return inspectReactionAccent(variant)
  if (kind === 23) return [0.74, 0.68, 1]
  if (kind >= 16 && kind <= 22) return [1, 0.68, 0.31]
  if (kind === 2) return [1, 0.88, 0.43]
  return [1, 0.43, 0.30]
}

function colorCss(color: Color): string {
  return `rgb(${Math.round(color[0] * 255)}, ${Math.round(color[1] * 255)}, ${Math.round(color[2] * 255)})`
}

function mixColor(base: Color, accent: Color, amount: number): Color {
  const strength = unitInterval(amount)
  return [
    base[0] + (accent[0] - base[0]) * strength,
    base[1] + (accent[1] - base[1]) * strength,
    base[2] + (accent[2] - base[2]) * strength,
  ]
}

function hash32(value: number): number {
  let x = value >>> 0
  x = Math.imul(x ^ (x >>> 16), 0x7feb352d)
  x = Math.imul(x ^ (x >>> 15), 0x846ca68b)
  return (x ^ (x >>> 16)) >>> 0
}

function boundedCount(value: number, maximum: number): number {
  return Number.isFinite(value) ? Math.max(0, Math.min(maximum, Math.floor(value))) : 0
}
