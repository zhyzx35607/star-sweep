import { audio, gameplayAudioEventFromWasm, type GameplayAudioEvent } from './audio'
import { LiveShipDpsTracker, normalizeSpectatorSpeed, type SpectatorSpeed } from './ai-commander'
import { countUnlockedAchievements, filterCareerAchievements, type CareerAchievementRow } from './career-archive'
import { describeVirus, populateVirusCatalog } from './encyclopedia'
import { GamepadPilotRouter } from './gamepad-routing'
import { createArenaRenderer, inspectCockpitTelemetry, inspectShipDamageEvents, type ReplayGhostPoint } from './renderer'
import { sampleReplayGhostTrail } from './replay-ghost'
import { defaultPlayerSave, loadPlayerSave, migrateLegacySaves, savePlayerSave, type PlayerSaveV3 } from './save'
import { mountBalanceStudio, validateStudioConfig, type StudioConfig } from './studio'
import {
  PeerInputTimeline,
  type PeerInput,
  type PeerInputPacket,
  type PeerMovement,
} from './webrtc-session'
import {
  bindHangarConfigurationEvents,
  configureWasmGame,
  getStoredHangarConfig,
  hangarUpgradePreview,
  HANGAR_FUSIONS,
  HANGAR_WEAPONS,
  validateHangarConfig,
  type HangarConfig,
  type HangarPersonality,
  type HangarUpgradeLevels,
  type HangarUpgradeTrack,
} from './hangar'
import {
  bindReplayRuntimeEvents,
  loadReplayIntoWasm,
  parseReplayMetadata,
  replayCodeFromBytes,
  seekWasmReplay,
  takeOverWasmReplay,
  validateReplayCode,
  type ReplayRuntimeCommand,
  type ReplayRuntimeEventDetail,
} from './replay-theatre'

let activeSaveSlot = 1
try {
  activeSaveSlot = migrateLegacySaves(window.localStorage).activeSlot
} catch {
  // Browsers can deny storage access in private or sandboxed contexts.
}

type RustGame = {
  free(): void
  set_pointer(x: number, y: number, active: boolean): void
  set_overdrive(active: boolean): void
  set_local_pilot_input(slot: number, movement_kind: number, x: number, y: number, fire: boolean, overdrive: boolean): boolean
  local_coop_enabled(): boolean
  set_ai_commander(enabled: boolean): boolean
  set_peer_ai_takeover(slot: number, enabled: boolean): boolean
  load_progression(credits: string, campaign_level: number, main_power: number, main_rate: number, wing_power: number, wing_rate: number, tech_mask: number, prestige: number, star_core_shards: string, campaign_completed: boolean, achievements: string, encyclopedia: string): boolean
  credits(): string
  campaign_level(): number
  upgrade_level(index: number): number
  upgrade_cost(index: number): string
  purchase_upgrade(index: number): boolean
  tech_count(): number
  tech_cost(index: number): string
  tech_unlocked(index: number): boolean
  purchase_tech(index: number): boolean
  tech_mask(): number
  prestige(): number
  star_core_shards(): string
  campaign_completed(): boolean
  campaign_level_cleared(): boolean
  achievements(): string
  achievement_count(): number
  achievement_title(index: number): string
  achievement_description(index: number): string
  achievement_category(index: number): string
  achievement_shard_reward(index: number): number
  achievement_unlocked(index: number): boolean
  encyclopedia(): string
  ascend(): boolean
  set_run_mode(mode: number, level: number, seed: number, daily_seed: bigint): boolean
  set_squad_size(size: number): boolean
  configure_ship(slot: number, primary_weapon: number, support_weapon: number, primary_evolved: boolean, support_evolved: boolean, personality: number): boolean
  set_squad_command(command: number): boolean
  squad_size(): number
  audio_event_count(): number
  audio_event_code(index: number): number
  audio_event_x(index: number): number
  audio_event_variant(index: number): number
  audio_event_weapon_id(index: number): number
  audio_boss_phase(): number
  audio_director_tension(): number
  audio_overdrive_active(): boolean
  audio_combo_rank(): number
  combo_score(): number
  draft_card_count(): number
  draft_card_name(index: number): string
  draft_card_description(index: number): string
  draft_card_rarity(index: number): number
  draft_card_stat(index: number): number
  draft_card_effect_amount(index: number): number
  choose_draft_card(index: number): boolean
  replay_bytes(): Uint8Array
  replay_end_tick(): bigint
  replay_error_tick(): bigint
  replay_is_complete(): boolean
  replay_tick(): bigint
  load_replay(bytes: Uint8Array | number[]): boolean
  seek_replay(tick: bigint): boolean
  take_over_replay(): boolean
  step(): bigint
  render_data(): number
  render_data_len(): number
  render_data_ptr(): number
  tick(): bigint
  campaign_debug_snapshot(): Float64Array
  state_hash(): bigint
  spawn_demo_virus(species: number, x: number, y: number): boolean
  start_encyclopedia_sandbox(
    species: number,
    rank: number,
    boss_index: number,
    phase: number,
    primary_weapon: number,
    support_weapon: number,
    primary_evolved: boolean,
    support_evolved: boolean,
  ): boolean
  start_studio_scenario(
    scenario: number,
    level: number,
    seed: number,
    boss_index: number,
    virus_roster: number[] | Uint8Array,
    enemy_count: number,
    tier: number,
    formation_index: number,
    weapon_index: number,
  ): boolean
  set_encyclopedia_sandbox_ai(enabled: boolean): boolean
  encyclopedia_sandbox_active(): boolean
}

interface SandboxReturnState {
  game: RustGame | null
  wasRunning: boolean
  wasPaused: boolean
  replayPlayback: boolean
  activeReplayCode: string | null
  lastReplaySaveTick: bigint
  lastProgressionSaveTick: bigint
  status: string
  activeRunConfig: HangarConfig
  installedGameConfigKey: string
  aiCommanderSession: boolean
}

type WasmModule = {
  default: () => Promise<void>
  linear_memory: () => WebAssembly.Memory
  WasmGame: new (seed: number) => RustGame
}

const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
const renderer = createArenaRenderer(canvas)
const status = document.querySelector<HTMLElement>('#status')!
const score = document.querySelector<HTMLElement>('#score')!
const hudHp = document.querySelector<HTMLElement>('#hudHp')!
const hudShield = document.querySelector<HTMLElement>('#hudShield')!
const hudLevel = document.querySelector<HTMLElement>('#hudLevel')!
const hudWave = document.querySelector<HTMLElement>('#hudWave')!
const hudRemaining = document.querySelector<HTMLElement>('#hudRemaining')!
const hudPlannedRemaining = document.querySelector<HTMLElement>('#hudPlannedRemaining')!
const hudCredits = document.querySelector<HTMLElement>('#hudCredits')!
const hudWeapons = document.querySelector<HTMLElement>('#hudWeapons')!
const hudShips = document.querySelector<HTMLElement>('#hudShips')!
const hudShipsStat = document.querySelector<HTMLElement>('[data-stat="ships"]')!
const hudCombo = document.querySelector<HTMLElement>('#hudCombo')!
const hudScore = document.querySelector<HTMLElement>('#hudScore')!
const hudOverdrive = document.querySelector<HTMLElement>('#hudOverdrive')!
const hudOverdriveValue = document.querySelector<HTMLElement>('#hudOverdriveValue')!
const bossHud = document.querySelector<HTMLElement>('#bossHud')!
const bossHudPhase = document.querySelector<HTMLElement>('#bossHudPhase')!
const bossHudHealth = document.querySelector<HTMLElement>('#bossHudHealth')!
const bossHudStagger = document.querySelector<HTMLElement>('#bossHudStagger')!
const startButton = document.querySelector<HTMLButtonElement>('#start')!
const pauseButton = document.querySelector<HTMLButtonElement>('#pause')!
const mobileOverdriveButton = document.querySelector<HTMLButtonElement>('#mobileOverdrive')!
const tutorialButton = document.querySelector<HTMLButtonElement>('#tutorialReplay')!
const tutorialDialog = document.querySelector<HTMLDialogElement>('#controlsTutorial')!
const roguelikeDraft = document.querySelector<HTMLDialogElement>('#roguelikeDraft')!
const draftChoices = document.querySelector<HTMLElement>('#draftChoices')!
const tutorialTitle = document.querySelector<HTMLElement>('#tutorialTitle')!
const tutorialBody = document.querySelector<HTMLElement>('#tutorialBody')!
const tutorialStepCount = document.querySelector<HTMLElement>('#tutorialStepCount')!
const tutorialPrevious = document.querySelector<HTMLButtonElement>('#tutorialPrevious')!
const tutorialNext = document.querySelector<HTMLButtonElement>('#tutorialNext')!
const tutorialSkip = document.querySelector<HTMLButtonElement>('#tutorialSkip')!
const studio = document.querySelector<HTMLElement>('#studio')!
const virusKind = document.querySelector<HTMLSelectElement>('#virusKind')!
const virusDescription = document.querySelector<HTMLElement>('#virusDescription')!
const virusRank = document.querySelector<HTMLSelectElement>('#virusRank')!
const encyclopediaVirusField = document.querySelector<HTMLElement>('#encyclopediaVirusField')!
const encyclopediaBossField = document.querySelector<HTMLElement>('#encyclopediaBossField')!
const encyclopediaPhaseField = document.querySelector<HTMLElement>('#encyclopediaPhaseField')!
const encyclopediaBoss = document.querySelector<HTMLSelectElement>('#encyclopediaBoss')!
const encyclopediaPhase = document.querySelector<HTMLSelectElement>('#encyclopediaPhase')!
const encyclopediaPrimary = document.querySelector<HTMLSelectElement>('#encyclopediaPrimary')!
const encyclopediaSupport = document.querySelector<HTMLSelectElement>('#encyclopediaSupport')!
const encyclopediaFusion = document.querySelector<HTMLSelectElement>('#encyclopediaFusion')!
const encyclopediaPrimaryEvolved = document.querySelector<HTMLInputElement>('#encyclopediaPrimaryEvolved')!
const encyclopediaSupportEvolved = document.querySelector<HTMLInputElement>('#encyclopediaSupportEvolved')!
const encyclopediaNotice = document.querySelector<HTMLElement>('#encyclopediaNotice')!
const encyclopediaPreviewButton = document.querySelector<HTMLButtonElement>('#encyclopediaPreview')!
const encyclopediaTakeoverButton = document.querySelector<HTMLButtonElement>('#encyclopediaTakeover')!
const encyclopediaAiPreviewButton = document.querySelector<HTMLButtonElement>('#encyclopediaAiPreview')!
const encyclopediaExitButton = document.querySelector<HTMLButtonElement>('#encyclopediaExit')!
const squadSizeSelect = document.querySelector<HTMLSelectElement>('#squadSize')!
const squadReadout = document.querySelector<HTMLElement>('#squadReadout')!
const commandButtons = [...document.querySelectorAll<HTMLButtonElement>('[data-squad-command]')]
const aiCommanderPanel = document.querySelector<HTMLDetailsElement>('#aiCommanderPanel')!
const aiCommanderSpeedLabel = document.querySelector<HTMLElement>('#aiCommanderSpeedLabel')!
const aiCommanderStats = document.querySelector<HTMLElement>('#aiCommanderStats')!
const aiCommanderSpeedButtons = [...document.querySelectorAll<HTMLButtonElement>('[data-ai-speed]')]
const saveSlotSelect = document.querySelector<HTMLSelectElement>('#saveSlot')!
const saveImport = document.querySelector<HTMLInputElement>('#saveImport')!
const careerArchive = document.querySelector<HTMLDetailsElement>('#careerArchive')!
const achievementProgress = document.querySelector<HTMLElement>('#achievementProgress')!
const achievementCategory = document.querySelector<HTMLSelectElement>('#achievementCategory')!
const achievementState = document.querySelector<HTMLSelectElement>('#achievementState')!
const achievementList = document.querySelector<HTMLElement>('#achievementList')!
const progressionNotice = document.querySelector<HTMLElement>('#progressionNotice')!
const techTree = document.querySelector<HTMLElement>('#techTree')!
const gameUrl = new URL('wasm-pkg/starsweep_wasm.js', document.baseURI).href

let game: RustGame | null = null
let encyclopediaSandboxActive = false
let encyclopediaPilotAi = true
let sandboxReturnState: SandboxReturnState | null = null
let data: Float32Array | null = null
let linearMemory: WebAssembly.Memory | null = null
let renderBufferPointer = 0
let renderBufferLength = 0
let running = false
let manuallyPaused = false
let pointer = { x: 225, y: 650 }
let pointerIsActive = false
let overdrive = false
let audioOutcomeAnnounced = false
let keyboardOverdrive = false
let touchOverdrive = false
let gamepadOverdrive = false
const pressedKeys = new Set<string>()
let selectedCommand = 0
let tickAccumulator = 0
let previousFrame = 0
let animationGeneration = 0
let wasmModulePromise: Promise<WasmModule> | null = null
let preparedGamePromise: Promise<RustGame> | null = null
let preparedConfigKey = ''
let installedGameConfigKey = ''
let pendingHangarConfig = getStoredHangarConfig()
let activeRunConfig = pendingHangarConfig
let runCreatedAt = 0
let lastReplaySaveTick = 0n
let lastProgressionSaveTick = 0n
let replayPlayback = false
let studioScenarioActive = false
let replaySpeed = 1
let spectatorSpeed: SpectatorSpeed = 1
let aiCommanderSession = false
let lastAiDpsUiTick = 0n
const aiCommanderDps = new LiveShipDpsTracker()
let activeReplayCode: string | null = null
let replayGhostGeneration = 0
let progressionSave = readProgressionSave(activeSaveSlot)
let careerAchievements: CareerAchievementRow[] = []
let tutorialIndex = 0
let resumeAfterTutorial = false
let automaticTutorialShown = false
const peerInputTimeline = new PeerInputTimeline()
const gamepadPilotRouter = new GamepadPilotRouter()
let peerInputSentForTick: bigint | null = null
let peerConnectedDuringRun = false
let peerLinkLostDuringRun = false
let peerLockstepFailed = false
let activePeerPilotSlot: 0 | 1 = 0

const tutorialSteps = [
  {
    title: '① 移动走位（全自动开火）',
    body: '在战场内滑动鼠标、拖动手指，或按 WASD / 方向键操控战机躲避病毒。主炮会自动开火，你只需要专注走位和捡能量球！',
  },
  {
    title: '② 过波三选一 & 暴走清屏',
    body: '击碎病毒后每过一波会弹出「三选一」强化（可按 1 / 2 / 3 快捷键选择副武器或遗物）。右上角「暴走充能」满了以后，按空格键 Space 即可释放清屏大招！',
  },
  {
    title: '③ 机库永久升级 & 僚机编队',
    body: '打完收集的信用点可以在「机库升级」里永久升级主炮、副武器与科技。默认驾驶 1 艘战机；想体验小队时，可展开「进阶：小队与战术」选择 2–10 艘 AI 僚机。',
  },
  {
    title: '④ 进阶功能说明（新手可先跳过）',
    body: '按 P / Esc 随时暂停。「病毒图鉴」「回放剧场」「平衡实验室」收在「更多工具」菜单中。新手从「开始玩」出击，在「机库升级」强化战机即可体验完整战役。',
  },
] as const

const TECH_LABELS = [
  '副武器槽位', '初始遗物槽位', '擦弹范围', '暴走充能效率',
  '小队槽位 03', '小队槽位 04', '小队槽位 05', '小队槽位 06',
  '小队槽位 07', '小队槽位 08', '小队槽位 09', '小队槽位 10',
  'AI 协同', '救援效率', '战斗收益', '悬赏收益',
  '连击收益', '勋章收益', '僚机火力效率', '僚机射速效率',
  '主炮火力效率', '主炮射速效率', '遗物容量', '每日奖励',
] as const

const COMMAND_LABELS = ['自由猎杀', '集火', '散开', '护航', '全力进攻'] as const
const UPGRADE_LABELS = ['主炮威力', '主炮射速', '副武器威力', '副武器射速'] as const
const UPGRADE_TRACKS: readonly HangarUpgradeTrack[] = ['mainPower', 'mainRate', 'wingPower', 'wingRate']

function localizedError(error: unknown, fallback: string): string {
  const message = error instanceof Error ? error.message : ''
  return /[\u3400-\u9fff]/u.test(message) ? message : fallback
}

function unlockHangarAudio(): void {
  audio.setScene('hangar')
  audio.unlock()
}

function renderTutorialStep(): void {
  const step = tutorialSteps[tutorialIndex]!
  tutorialTitle.textContent = step.title
  tutorialBody.textContent = step.body
  tutorialStepCount.textContent = `第 ${tutorialIndex + 1} 步 / 共 ${tutorialSteps.length} 步`
  tutorialPrevious.disabled = tutorialIndex === 0
  tutorialNext.textContent = tutorialIndex === tutorialSteps.length - 1 ? '完成' : '下一步'
}

function chooseDraftCard(index: number): void {
  if (!game || !game.choose_draft_card(index)) return
  if (roguelikeDraft.open) roguelikeDraft.close()
  refreshRenderView()
  updateCockpitTelemetry()
  status.textContent = '引擎运行中 · 60 Hz'
  beginLoop()
}

function openRoguelikeDraft(): void {
  if (!game || game.draft_card_count() === 0) return
  draftChoices.replaceChildren()
  const rarities = ['普通', '稀有', '史诗', '传说']
  for (let index = 0; index < game.draft_card_count(); index++) {
    const button = document.createElement('button')
    button.type = 'button'
    button.className = 'draft-choice'
    button.dataset.draftChoice = String(index)
    const rarity = game.draft_card_rarity(index)
    button.dataset.rarity = String(rarity)
    button.setAttribute('aria-label', `${index + 1}. ${rarities[rarity] ?? '强化'} · ${game.draft_card_name(index)} · ${game.draft_card_description(index)}`)

    const topLine = document.createElement('span')
    topLine.className = 'draft-choice-topline'
    const rarityLabel = document.createElement('span')
    rarityLabel.textContent = rarities[rarity] ?? '强化'
    const shortcut = document.createElement('kbd')
    shortcut.textContent = String(index + 1)
    topLine.append(rarityLabel, shortcut)

    const title = document.createElement('strong')
    title.textContent = game.draft_card_name(index)
    const description = document.createElement('small')
    description.textContent = game.draft_card_description(index)
    button.append(topLine, title, description)
    button.addEventListener('click', () => chooseDraftCard(index))
    draftChoices.append(button)
  }
  if (!roguelikeDraft.open) roguelikeDraft.showModal()
  draftChoices.querySelector<HTMLButtonElement>('[data-draft-choice="0"]')?.focus()
}

function selectAutomaticDraftCard(simulation: RustGame): number {
  const offensiveWeights = [8, 7, 5, 4, 5, 5, 5, 0, 0, 1, 1, 0, 1, 4, 2, 1, 2, 5, 2, 3]
  const hitPoints = inspectCockpitTelemetry(data).hitPoints
  let bestIndex = 0
  let bestScore = Number.NEGATIVE_INFINITY
  for (let index = 0; index < simulation.draft_card_count(); index++) {
    const rarity = simulation.draft_card_rarity(index)
    const stat = simulation.draft_card_stat(index)
    const amount = simulation.draft_card_effect_amount(index)
    let score = (offensiveWeights[stat] ?? 0) * amount + rarity * 15
    if (hitPoints < 0.7 && (stat === 7 || stat === 8 || stat === 13)) score += 120
    if (stat === 9 || stat === 15) score += amount * 0.5
    if (score > bestScore) {
      bestScore = score
      bestIndex = index
    }
  }
  return bestIndex
}

function openControlsTutorial(modal = true, pauseSimulation = modal): void {
  resumeAfterTutorial = pauseSimulation && running
  if (pauseSimulation && running) stopLoop()
  tutorialIndex = 0
  renderTutorialStep()
  if (!tutorialDialog.open) {
    if (modal) tutorialDialog.showModal()
    else tutorialDialog.show()
  }
}

function closeControlsTutorial(): void {
  if (tutorialDialog.open) tutorialDialog.close()
  try {
    window.localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
  } catch {
    // The guide remains available from its button when storage is unavailable.
  }
  if (resumeAfterTutorial && game) {
    resumeAfterTutorial = false
    manuallyPaused = false
    status.textContent = '引擎运行中 · 60 Hz'
    beginLoop()
  }
}

function showAutomaticTutorialOnce(): void {
  if (automaticTutorialShown) return
  automaticTutorialShown = true
  // A fixed guide obscures too much of the small battlefield on phones. Keep
  // first-run help available from 操作指南, which opens it as a modal on demand.
  if (window.matchMedia('(max-width: 760px)').matches) return
  try {
    if (window.localStorage.getItem('starsweep.controls-tutorial.v1') === 'complete') return
  } catch {
    // First-run guidance still works for sessions without browser storage.
  }
  // Keep the guide non-modal so the player can continue to inspect the cockpit.
  openControlsTutorial(false)
}

document.addEventListener('pointerdown', unlockHangarAudio, { once: true })
document.addEventListener('keydown', unlockHangarAudio, { once: true })

tutorialButton.addEventListener('click', () => openControlsTutorial())
tutorialPrevious.addEventListener('click', () => {
  tutorialIndex = Math.max(0, tutorialIndex - 1)
  renderTutorialStep()
})
tutorialNext.addEventListener('click', () => {
  if (tutorialIndex === tutorialSteps.length - 1) closeControlsTutorial()
  else {
    tutorialIndex++
    renderTutorialStep()
  }
})
tutorialSkip.addEventListener('click', closeControlsTutorial)
tutorialDialog.addEventListener('cancel', event => {
  event.preventDefault()
  closeControlsTutorial()
})
roguelikeDraft.addEventListener('cancel', event => event.preventDefault())

function resize(): void {
  const box = canvas.getBoundingClientRect()
  const ratio = Math.min(devicePixelRatio || 1, 2)
  canvas.width = Math.max(1, Math.floor(box.width * ratio))
  canvas.height = Math.max(1, Math.floor(box.height * ratio))
  renderer.resize(canvas.width, canvas.height)
  draw()
}

function draw(): void {
  renderer.draw(data)
  updateCockpitTelemetry()
}

function updateCockpitTelemetry(): void {
  const telemetry = inspectCockpitTelemetry(data)
  hudHp.textContent = `${Math.round(telemetry.hitPoints * 100)}%`
  hudShield.textContent = `${Math.round(telemetry.shield * 100)}%`
  hudLevel.textContent = String(telemetry.level).padStart(2, '0')
  hudWave.textContent = String(telemetry.wave).padStart(2, '0')
  hudRemaining.textContent = String(telemetry.remaining)
  hudPlannedRemaining.textContent = String(telemetry.plannedRemaining)
  hudShips.textContent = String(telemetry.ships)
  hudShipsStat.hidden = telemetry.ships <= 1
  const credits = game?.credits() ?? progressionSave.creditsExact
  try {
    hudCredits.textContent = BigInt(credits).toLocaleString('zh-CN')
  } catch {
    hudCredits.textContent = '0'
  }
  const pilot = activeRunConfig.ships[0]
  const mainPower = game?.upgrade_level(0) ?? progressionSave.progression.mainPower
  const wingPower = game?.upgrade_level(2) ?? progressionSave.progression.wingPower
  const mainRate = game?.upgrade_level(1) ?? progressionSave.progression.mainRate
  const wingRate = game?.upgrade_level(3) ?? progressionSave.progression.wingRate
  const primary = HANGAR_WEAPONS[pilot.primaryWeapon] ?? '主炮'
  const support = pilot.supportWeapon === null ? '无副武器' : HANGAR_WEAPONS[pilot.supportWeapon] ?? '副武器'
  hudWeapons.textContent = `${primary} · 威力等级 ${mainPower} · 射速等级 ${mainRate} / ${support} · 威力等级 ${wingPower} · 射速等级 ${wingRate}`
  hudCombo.textContent = String(game?.combo_score() ?? 0)
  hudScore.textContent = telemetry.score.toLocaleString('zh-CN')
  hudOverdrive.style.width = `${Math.round(telemetry.overdrive * 100)}%`
  hudOverdriveValue.textContent = `${Math.round(telemetry.overdrive * 100)}%`
  bossHud.hidden = telemetry.boss === null
  if (telemetry.boss) {
    const phase = telemetry.boss.phase > 0 ? ['I', 'II', 'III'][telemetry.boss.phase - 1] : '进场'
    bossHudPhase.textContent = `阶段 ${phase} · ${Math.round(telemetry.boss.hitPoints * 100)}%`
    bossHudHealth.style.width = `${Math.round(telemetry.boss.hitPoints * 100)}%`
    bossHudStagger.style.width = `${Math.round(telemetry.boss.stagger * 100)}%`
  }
}

function setSpectatorSpeed(value: number): void {
  spectatorSpeed = normalizeSpectatorSpeed(value)
  aiCommanderSpeedLabel.textContent = `${spectatorSpeed}×`
  for (const button of aiCommanderSpeedButtons) {
    button.setAttribute('aria-pressed', String(Number(button.dataset.aiSpeed) === spectatorSpeed))
  }
}

function renderAiCommanderDps(rows: readonly { slot: number; dps: number }[]): void {
  const formatter = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 0 })
  aiCommanderStats.replaceChildren(...rows.map(({ slot, dps }) => {
    const item = document.createElement('div')
    item.className = 'ai-commander-ship-stat'
    item.setAttribute('role', 'listitem')
    const name = document.createElement('span')
    name.textContent = `舰位 ${String(slot + 1).padStart(2, '0')}`
    const value = document.createElement('strong')
    const roundedDps = Math.max(0, Math.round(dps))
    value.textContent = `${formatter.format(roundedDps)} DPS`
    item.setAttribute('aria-label', `${name.textContent}，${formatter.format(roundedDps)} DPS`)
    item.append(name, value)
    return item
  }))
}

function updateAiCommanderDps(): void {
  if (!aiCommanderSession || !game || !data) return
  const tick = game.tick()
  const rows = aiCommanderDps.record(
    tick,
    activeRunConfig.squadSize,
    inspectShipDamageEvents(data),
  )
  if (tick - lastAiDpsUiTick < 15n) return
  lastAiDpsUiTick = tick
  renderAiCommanderDps(rows)
}

function frame(time: number, generation: number): void {
  if (!running || generation !== animationGeneration || !game || !data) return
  const elapsed = Math.min(100, time - previousFrame); previousFrame = time
  tickAccumulator += elapsed * (replayPlayback ? replaySpeed : aiCommanderSession ? spectatorSpeed : 1)
  while (tickAccumulator >= 1000 / 60) {
    if (!updateAccessibleInputs()) break
    game.step()
    refreshRenderView()
    updateAiCommanderDps()
    consumeGameplayAudio(game)
    if (activeRunConfig.peerCoop && !peerLinkLostDuringRun
      && !peerInputTimeline.advance(game.tick(), game.state_hash())) {
      peerLockstepFailed = true
      stopLoop()
      status.textContent = '联机帧同步状态无效 · 战斗已暂停'
      break
    }
    tickAccumulator -= 1000 / 60
    const telemetry = inspectCockpitTelemetry(data)
    score.textContent = `帧 ${game.tick().toString().padStart(6, '0')} · 编队 ${telemetry.ships} 艘 · HASH ${data[1].toString(16).padStart(8, '0')}`
    updateCockpitTelemetry()
    // The campaign browser soak observes after every fixed simulation step.
    // Sampling only after draw()/requestAnimationFrame can skip short HUD wave
    // states when the renderer or browser batches multiple ticks in one frame.
    if (new URLSearchParams(window.location.search).get('campaign-soak-debug') === '1') {
      const soakWindow = window as Window & { __campaignSoakOnTick?: () => void }
      soakWindow.__campaignSoakOnTick?.()
    }
    if (!replayPlayback && game.draft_card_count() > 0) {
      if (activeRunConfig.aiCommander) {
        game.choose_draft_card(selectAutomaticDraftCard(game))
      } else {
        status.textContent = '呼吸波 · 选择一项战术强化'
        stopLoop()
        openRoguelikeDraft()
        break
      }
    }
    if (replayPlayback) {
      const errorTick = game.replay_error_tick()
      if (errorTick > 0n) {
        stopLoop()
        publishReplayState(false, `回放校验失败 · 第 ${errorTick.toString()} 帧`)
        break
      }
      if (game.replay_is_complete()) {
        stopLoop()
        publishReplayState(false, '回放结束。')
        break
      }
      publishReplayState(true)
    } else if (!studioScenarioActive && game.tick() - lastReplaySaveTick >= 600n) {
      saveReplaySnapshot()
      lastReplaySaveTick = game.tick()
    }
    if (!replayPlayback && !studioScenarioActive && game.tick() - lastProgressionSaveTick >= 60n) {
      saveProgressionFromGame()
      lastProgressionSaveTick = game.tick()
    }
  }
  draw()
  if (running && generation === animationGeneration) requestAnimationFrame(next => frame(next, generation))
}

async function launch(): Promise<void> {
  if (encyclopediaSandboxActive) return
  if (running) return
  startButton.disabled = true
  try {
    audio.setScene('combat')
    audio.unlock()
    const config = pendingHangarConfig
    if (config.peerCoop && !peerSessionIsConnected()) {
      status.textContent = '请先建立 P2P 连接，再开始远程协作。'
      startButton.disabled = false
      return
    }
    const configKey = runtimeConfigKey(config, progressionSave)
    if (!game || installedGameConfigKey !== configKey) {
      status.textContent = '正在载入战斗引擎…'
      const pending = preparedConfigKey === configKey ? preparedGamePromise : null
      const prepared = pending ? await pending : await createConfiguredGame(config, progressionSave)
      await installGame(prepared, config, progressionSave)
      preparedConfigKey = configKey
    }
    if (!game) throw new Error('游戏引擎未能创建战机实例。')
    activeRunConfig = config
    studioScenarioActive = false
    aiCommanderSession = config.aiCommander
    aiCommanderPanel.hidden = !aiCommanderSession
    if (aiCommanderSession) {
      setSpectatorSpeed(1)
      aiCommanderPanel.open = window.matchMedia('(min-width: 761px)').matches
      aiCommanderDps.reset(game.tick())
      lastAiDpsUiTick = game.tick()
      renderAiCommanderDps(Array.from({ length: config.squadSize }, (_, slot) => ({ slot, dps: 0 })))
    }
    audioOutcomeAnnounced = false
    pointerIsActive = true
    game.set_pointer(pointer.x, pointer.y, pointerIsActive)
    status.textContent = '引擎运行中 · 60 Hz'
    squadSizeSelect.value = String(config.squadSize)
    updateSquadReadout()
    runCreatedAt = Date.now()
    lastReplaySaveTick = 0n
    lastProgressionSaveTick = game.tick()
    replayPlayback = false
    activeReplayCode = null
    peerInputSentForTick = null
    activePeerPilotSlot = peerLocalPilotSlot()
    peerInputTimeline.reset(activePeerPilotSlot, game.tick(), game.state_hash())
    peerConnectedDuringRun = config.peerCoop && peerSessionIsConnected()
    peerLinkLostDuringRun = false
    peerLockstepFailed = false
    preparedConfigKey = ''
    preparedGamePromise = null
    beginLoop()
    renderProgression()
    installedGameConfigKey = ''
    showAutomaticTutorialOnce()
  } catch (error) {
    status.textContent = `出击失败 · ${localizedError(error, '无法载入游戏引擎，请刷新页面后重试。')}`
    startButton.disabled = false
  }
}

async function launchStudioScenario(value: unknown): Promise<void> {
  let config: StudioConfig
  try {
    config = validateStudioConfig(value)
    if (config.scenario === 'campaign') throw new Error('请从自定义波次或 Boss 仿真结果进入试炼。')
  } catch (error) {
    document.querySelector<HTMLElement>('#studioConfigNotice')!.textContent = localizedError(error, '无法读取 Studio 场景配置。')
    return
  }

  let candidate: RustGame | null = null
  try {
    if (encyclopediaSandboxActive) await returnFromEncyclopediaSandbox()
    audio.setScene('combat')
    audio.unlock()
    if (running) stopLoop()
    const ships = Array.from({ length: config.squadSize }, (_, slot) => ({
      slot,
      primaryWeapon: config.weaponIndex,
      supportWeapon: null,
      evolved: [false, false] as [boolean, boolean],
      fusionId: null,
      personality: pendingHangarConfig.ships[slot]?.personality,
    }))
    const runConfig = validateHangarConfig({
      ...pendingHangarConfig,
      mode: 'campaign',
      level: config.level,
      seed: config.seed,
      squadSize: config.squadSize,
      localCoop: false,
      peerCoop: false,
      aiCommander: false,
      ships,
    })
    preparedGamePromise = null
    preparedConfigKey = ''
    const module = await getWasmModule()
    candidate = await createConfiguredGame(runConfig, progressionSave)
    const scenario = config.scenario === 'custom-wave' ? 1 : 2
    if (!candidate.start_studio_scenario(
      scenario,
      config.level,
      config.seed,
      config.bossIndex,
      config.virusRoster,
      config.enemyCount,
      config.tier,
      config.formationIndex,
      config.weaponIndex,
    )) throw new Error('Rust 核心拒绝了此 Studio 场景。')
    if (!candidate.set_squad_command(selectedCommand)) throw new Error('无法应用当前小队指令。')

    const previous = game
    await installGame(candidate, runConfig, progressionSave)
    if (previous && previous !== candidate) previous.free()
    candidate = null
    activeRunConfig = runConfig
    aiCommanderSession = false
    aiCommanderPanel.hidden = true
    studioScenarioActive = true
    installedGameConfigKey = ''
    preparedConfigKey = ''
    preparedGamePromise = null
    manuallyPaused = false
    keyboardOverdrive = false
    touchOverdrive = false
    gamepadOverdrive = false
    overdrive = false
    replayPlayback = false
    activeReplayCode = null
    runCreatedAt = Date.now()
    lastReplaySaveTick = 0n
    lastProgressionSaveTick = game?.tick() ?? 0n
    peerInputTimeline.clear()
    peerInputSentForTick = null
    peerConnectedDuringRun = false
    peerLinkLostDuringRun = false
    peerLockstepFailed = false
    pointerIsActive = true
    game?.set_pointer(pointer.x, pointer.y, true)
    status.textContent = config.scenario === 'custom-wave' ? 'Studio 自定义波次 · 60 Hz' : 'Studio Boss 试炼 · 60 Hz'
    beginLoop()
    document.querySelector<HTMLInputElement>('#tab-sortie')!.click()
  } catch (error) {
    candidate?.free()
    document.querySelector<HTMLElement>('#studioConfigNotice')!.textContent = localizedError(error, '无法进入 Studio 场景。')
    status.textContent = `Studio 出击失败 · ${localizedError(error, '场景启动失败。')}`
  }
}

async function getWasmModule(): Promise<WasmModule> {
  wasmModulePromise ??= (async () => {
    const module = await import(/* @vite-ignore */ gameUrl) as WasmModule
    await module.default()
    return module
  })()
  return wasmModulePromise
}

async function createConfiguredGame(config: HangarConfig, save = progressionSave): Promise<RustGame> {
  const module = await getWasmModule()
  const candidate = new module.WasmGame(config.seed)
  try {
    if (!candidate.load_progression(
      save.creditsExact,
      save.level,
      save.progression.mainPower,
      save.progression.mainRate,
      save.progression.wingPower,
      save.progression.wingRate,
      save.techMask,
      save.prestige,
      save.starCoreShards,
      save.campaignCompleted,
      save.achievements,
      save.encyclopedia,
    )) throw new Error('游戏引擎无法读取当前飞行员档案。')
    configureWasmGame(candidate, config)
    if (!candidate.set_squad_command(selectedCommand)) throw new Error('无法应用当前小队指令。')
    candidate.set_pointer(pointer.x, pointer.y, true)
    return candidate
  } catch (error) {
    candidate.free()
    throw error
  }
}

async function installGame(candidate: RustGame, config: HangarConfig, save = progressionSave): Promise<void> {
  const module = await getWasmModule()
  bindRuntime(candidate, module)
  activeRunConfig = config
  installedGameConfigKey = runtimeConfigKey(config, save)
  renderProgression()
}

function bindRuntime(candidate: RustGame, module: WasmModule): void {
  game = candidate
  const debugWindow = window as Window & { __campaignSoakSnapshot?: () => number[] }
  if (new URLSearchParams(window.location.search).get('campaign-soak-debug') === '1') {
    debugWindow.__campaignSoakSnapshot = () => Array.from(candidate.campaign_debug_snapshot())
  } else {
    delete debugWindow.__campaignSoakSnapshot
  }
  const w01DebugWindow = window as Window & { __w01ProjectileCount?: () => number }
  if (new URLSearchParams(window.location.search).get('w01-render-debug') === '1') {
    // This test-only readout inspects the packed render snapshot, so the E2E
    // check proves W01 projectiles are present when it samples the pixels.
    // Keep the offsets aligned with the renderer's packed snapshot ABI.
    w01DebugWindow.__w01ProjectileCount = () => {
      if (!data) return 0
      const projectileCount = Math.min(4_096, Math.max(0, Math.floor(data[7] ?? 0)))
      const projectileRenderStart = 8 + 8 + 512 * 10 + 9 * 12 + 16
      let count = 0
      for (let index = 0; index < projectileCount; index++) {
        if (Math.floor(data[projectileRenderStart + index * 8 + 6] ?? -1) === 0) count++
      }
      return count
    }
  } else {
    delete w01DebugWindow.__w01ProjectileCount
  }
  audioOutcomeAnnounced = false
  linearMemory = module.linear_memory()
  renderBufferPointer = candidate.render_data_ptr()
  renderBufferLength = candidate.render_data_len()
  data = null
  refreshRenderView()
  draw()
}

async function startEncyclopediaSandbox(): Promise<void> {
  const module = await getWasmModule()
  const candidate = new module.WasmGame(pendingHangarConfig.seed)
  const started = candidate.start_encyclopedia_sandbox(
    Number(virusKind.value),
    Number(virusRank.value),
    Number(encyclopediaBoss.value || 0),
    Number(encyclopediaPhase.value),
    Number(encyclopediaPrimary.value),
    encyclopediaSupport.value === '' ? 255 : Number(encyclopediaSupport.value),
    encyclopediaPrimaryEvolved.checked,
    encyclopediaSupportEvolved.checked,
  )
  if (!started) {
    candidate.free()
    throw new Error('无法创建所选图鉴沙盒，请检查物种、阶段与武器组合。')
  }

  const previousRunning = running
  if (running) stopLoop()
  if (!encyclopediaSandboxActive) {
    sandboxReturnState = {
      game,
      wasRunning: previousRunning,
      wasPaused: manuallyPaused,
      replayPlayback,
      activeReplayCode,
      lastReplaySaveTick,
      lastProgressionSaveTick,
      status: status.textContent ?? '等待出击',
      activeRunConfig,
      installedGameConfigKey,
      aiCommanderSession,
    }
  } else {
    game?.free()
  }

  aiCommanderSession = false
  aiCommanderPanel.hidden = true
  encyclopediaSandboxActive = true
  studioScenarioActive = false
  encyclopediaPilotAi = true
  replayPlayback = false
  manuallyPaused = false
  activeReplayCode = null
  bindRuntime(candidate, module)
  updateEncyclopediaSandboxControls()
  encyclopediaNotice.textContent = `正在以 AI 试打 · ${encyclopediaTargetLabel()} · ${selectedFusionLabel()}`
  status.textContent = `图鉴沙盒 · ${encyclopediaTargetLabel()} · AI 演示`
  beginLoop()
  document.querySelector<HTMLInputElement>('#tab-sortie')!.click()
}

async function returnFromEncyclopediaSandbox(): Promise<void> {
  if (!encyclopediaSandboxActive) return
  const module = await getWasmModule()
  const sandbox = game
  const previous = sandboxReturnState
  stopLoop()
  if (sandbox && sandbox !== previous?.game) sandbox.free()
  encyclopediaSandboxActive = false
  encyclopediaPilotAi = true
  sandboxReturnState = null
  replayPlayback = false
  if (previous) {
    activeRunConfig = previous.activeRunConfig
    installedGameConfigKey = previous.installedGameConfigKey
    aiCommanderSession = previous.aiCommanderSession
    aiCommanderPanel.hidden = !aiCommanderSession
    replayPlayback = previous.replayPlayback
    activeReplayCode = previous.activeReplayCode
    lastReplaySaveTick = previous.lastReplaySaveTick
    lastProgressionSaveTick = previous.lastProgressionSaveTick
    if (previous.game) bindRuntime(previous.game, module)
    else {
      game = null
      data = null
    }
    status.textContent = previous.status
    manuallyPaused = previous.wasPaused
    if (previous.wasRunning && game) {
      manuallyPaused = false
      beginLoop()
      status.textContent = '引擎运行中 · 60 Hz'
    } else if (previous.wasPaused && game) {
      startButton.disabled = true
      pauseButton.disabled = false
      pauseButton.textContent = '继续'
      pauseButton.setAttribute('aria-pressed', 'true')
      status.textContent = '已暂停 · 按 P / Esc 继续'
    } else {
      startButton.disabled = false
      pauseButton.disabled = true
    }
  }
  if (!previous?.game) prepareInitialGame()
  encyclopediaNotice.textContent = '试炼已结束，返回原出击状态。'
  updateEncyclopediaSandboxControls()
  document.querySelector<HTMLInputElement>('#tab-sortie')!.click()
  draw()
}

function setEncyclopediaPilotAi(enabled: boolean): void {
  if (!game || !encyclopediaSandboxActive || !game.set_encyclopedia_sandbox_ai(enabled)) return
  encyclopediaPilotAi = enabled
  updateEncyclopediaSandboxControls()
  const mode = enabled ? 'AI 演示' : '玩家驾驶'
  status.textContent = `图鉴沙盒 · ${encyclopediaTargetLabel()} · ${mode}`
  encyclopediaNotice.textContent = enabled
    ? 'AI 正在使用当前武器构筑演示物种行为。'
    : '已交由玩家驾驶，可使用指针、键盘、手柄或触控操作。'
  if (!enabled) document.querySelector<HTMLInputElement>('#tab-sortie')!.click()
}

function updateEncyclopediaForm(): void {
  const isBoss = virusRank.value === '3'
  setControlVisibility(encyclopediaVirusField, isBoss)
  setControlVisibility(encyclopediaBossField, !isBoss)
  setControlVisibility(encyclopediaPhaseField, !isBoss)
  virusDescription.textContent = isBoss
    ? `${encyclopediaBoss.selectedOptions[0]?.textContent ?? 'Boss'} · 阶段 ${['I', 'II', 'III'][Number(encyclopediaPhase.value) - 1] ?? 'I'}`
    : describeVirus(Number(virusKind.value))
}

function populateEncyclopediaControls(): void {
  populateVirusCatalog(virusKind)
  const studioBoss = document.querySelector<HTMLSelectElement>('#studioBoss')!
  encyclopediaBoss.replaceChildren(...Array.from(studioBoss.options, option => new Option(option.textContent, option.value)))
  encyclopediaPrimary.replaceChildren(...HANGAR_WEAPONS.map((weapon, index) =>
    new Option(`W${String(index + 1).padStart(2, '0')} · ${weapon}`, String(index)),
  ))
  encyclopediaSupport.replaceChildren(
    new Option('无副武器', ''),
    ...HANGAR_WEAPONS.map((weapon, index) =>
      new Option(`W${String(index + 1).padStart(2, '0')} · ${weapon}`, String(index)),
    ),
  )
  encyclopediaFusion.replaceChildren(
    new Option('无融合', ''),
    ...HANGAR_FUSIONS.map(([name], index) => new Option(name, String(index))),
  )
  encyclopediaPrimary.value = '0'
  encyclopediaSupport.value = ''
  updateEncyclopediaForm()
  syncEncyclopediaFusion()
}

function syncEncyclopediaFusion(): void {
  if (encyclopediaSupport.value !== '' && encyclopediaSupport.value === encyclopediaPrimary.value) {
    encyclopediaSupport.value = ''
  }
  if (encyclopediaSupport.value === '') {
    encyclopediaFusion.value = ''
    encyclopediaSupportEvolved.checked = false
    encyclopediaSupportEvolved.disabled = true
    return
  }
  encyclopediaSupportEvolved.disabled = false
  const primary = Number(encyclopediaPrimary.value)
  const support = Number(encyclopediaSupport.value)
  const fusionIndex = HANGAR_FUSIONS.findIndex(([, first, second]) =>
    first === primary && second === support || first === support && second === primary,
  )
  encyclopediaFusion.value = fusionIndex < 0 ? '' : String(fusionIndex)
}

function applyEncyclopediaFusion(): void {
  if (encyclopediaFusion.value === '') return
  const fusion = HANGAR_FUSIONS[Number(encyclopediaFusion.value)]
  if (!fusion) return
  encyclopediaPrimary.value = String(fusion[1])
  encyclopediaSupport.value = String(fusion[2])
}

function setControlVisibility(control: HTMLElement, hidden: boolean): void {
  control.hidden = hidden
  control.style.display = hidden ? 'none' : ''
}

function updateEncyclopediaSandboxControls(): void {
  encyclopediaPreviewButton.textContent = encyclopediaSandboxActive ? '重新预览 ↗' : '放招预览 ↗'
  encyclopediaTakeoverButton.hidden = !encyclopediaSandboxActive || !encyclopediaPilotAi
  encyclopediaAiPreviewButton.hidden = !encyclopediaSandboxActive || encyclopediaPilotAi
  encyclopediaExitButton.hidden = !encyclopediaSandboxActive
}

function encyclopediaTargetLabel(): string {
  if (virusRank.value === '3') {
    const boss = encyclopediaBoss.selectedOptions[0]?.textContent ?? 'Boss'
    const phase = ['I', 'II', 'III'][Number(encyclopediaPhase.value) - 1] ?? 'I'
    return `${boss} · 阶段 ${phase}`
  }
  const form = ['普通', '精英', '小 Boss'][Number(virusRank.value)] ?? '普通'
  const species = virusKind.selectedOptions[0]?.textContent?.split(' · ')[1] ?? '病毒'
  return `${form} · ${species}`
}

function selectedFusionLabel(): string {
  if (encyclopediaFusion.value === '') return '无融合技'
  return HANGAR_FUSIONS[Number(encyclopediaFusion.value)]?.[0] ?? '无融合技'
}

function beginLoop(): void {
  if (!game || !data) return
  running = true
  manuallyPaused = false
  startButton.disabled = true
  squadSizeSelect.disabled = true
  saveSlotSelect.disabled = true
  pauseButton.disabled = false
  pauseButton.textContent = '暂停'
  pauseButton.setAttribute('aria-pressed', 'false')
  tickAccumulator = 0
  previousFrame = performance.now()
  const generation = ++animationGeneration
  requestAnimationFrame(time => frame(time, generation))
}

function stopLoop(): void {
  running = false
  animationGeneration++
  tickAccumulator = 0
  startButton.disabled = false
  squadSizeSelect.disabled = false
  saveSlotSelect.disabled = false
  pauseButton.disabled = true
  pauseButton.textContent = '暂停'
  pauseButton.setAttribute('aria-pressed', 'false')
}

function togglePause(): void {
  if (running) {
    stopLoop()
    manuallyPaused = true
    startButton.disabled = true
    pauseButton.disabled = false
    pauseButton.textContent = '继续'
    pauseButton.setAttribute('aria-pressed', 'true')
    status.textContent = '已暂停 · 按 P / Esc 继续'
  } else if (manuallyPaused && game) {
    status.textContent = '引擎运行中 · 60 Hz'
    beginLoop()
    if (replayPlayback) publishReplayState(true, '回放继续播放。')
  }
}

function syncOverdrive(): void {
  const active = keyboardOverdrive || touchOverdrive || gamepadOverdrive
  if (active === overdrive) return
  overdrive = active
  game?.set_overdrive(active)
}

function updateAccessibleInputs(): boolean {
  if (!game || replayPlayback) return true
  const pilotGamepads = connectedPilotGamepads()
  if (activeRunConfig.peerCoop && game.local_coop_enabled()) return updatePeerInputs(pilotGamepads)
  if (activeRunConfig.localCoop && game.local_coop_enabled()) {
    let firstX = Number(pressedKeys.has('KeyD')) - Number(pressedKeys.has('KeyA'))
    let firstY = Number(pressedKeys.has('KeyS')) - Number(pressedKeys.has('KeyW'))
    const firstPad = pilotGamepads[0]
    const firstStick = gamepadStick(firstPad)
    firstX += firstStick.x
    firstY += firstStick.y
    gamepadOverdrive = gamepadOverdrivePressed(firstPad)
    syncOverdrive()

    const firstMagnitude = Math.hypot(firstX, firstY)
    if (firstMagnitude > 0.08) {
      game.set_local_pilot_input(0, 1, firstX, firstY, true, overdrive)
    } else if (pointerIsActive) {
      game.set_local_pilot_input(0, 2, pointer.x, pointer.y, true, overdrive)
    } else {
      game.set_local_pilot_input(0, 0, 0, 0, true, overdrive)
    }

    let secondX = Number(pressedKeys.has('ArrowRight')) - Number(pressedKeys.has('ArrowLeft'))
    let secondY = Number(pressedKeys.has('ArrowDown')) - Number(pressedKeys.has('ArrowUp'))
    const secondPad = pilotGamepads[1]
    const secondStick = gamepadStick(secondPad)
    secondX += secondStick.x
    secondY += secondStick.y
    game.set_local_pilot_input(
      1,
      1,
      secondX,
      secondY,
      true,
      pressedKeys.has('ShiftRight') || gamepadOverdrivePressed(secondPad),
    )
    return true
  }

  let x = Number(pressedKeys.has('KeyD') || pressedKeys.has('ArrowRight'))
    - Number(pressedKeys.has('KeyA') || pressedKeys.has('ArrowLeft'))
  let y = Number(pressedKeys.has('KeyS') || pressedKeys.has('ArrowDown'))
    - Number(pressedKeys.has('KeyW') || pressedKeys.has('ArrowUp'))
  const pad = pilotGamepads[0]
  if (pad) {
    const stick = gamepadStick(pad)
    x += stick.x
    y += stick.y
    gamepadOverdrive = gamepadOverdrivePressed(pad)
  } else {
    gamepadOverdrive = false
  }
  syncOverdrive()
  const magnitude = Math.hypot(x, y)
  if (magnitude > 0.08) {
    const scale = Math.min(1, magnitude)
    pointer.x = Math.max(0, Math.min(450, pointer.x + (x / magnitude) * scale * 6))
    pointer.y = Math.max(0, Math.min(800, pointer.y + (y / magnitude) * scale * 6))
    pointerIsActive = true
  }
  if (pointerIsActive) game.set_pointer(pointer.x, pointer.y, true)
  return true
}

function connectedPilotGamepads(): [Gamepad | null, Gamepad | null] {
  const peerPilotSlot = activeRunConfig.peerCoop && game?.local_coop_enabled()
    ? activePeerPilotSlot
    : undefined
  return gamepadPilotRouter.route(navigator.getGamepads?.() ?? [], peerPilotSlot)
}

function gamepadStick(gamepad: Gamepad | null): { x: number; y: number } {
  if (!gamepad) return { x: 0, y: 0 }
  const x = Number(gamepad.axes[0] ?? 0)
  const y = Number(gamepad.axes[1] ?? 0)
  return Math.hypot(x, y) > 0.18 ? { x, y } : { x: 0, y: 0 }
}

function gamepadOverdrivePressed(gamepad: Gamepad | null): boolean {
  return Boolean(gamepad?.buttons[0]?.pressed || gamepad?.buttons[7]?.pressed)
}

function updatePeerInputs(pilotGamepads: readonly [Gamepad | null, Gamepad | null]): boolean {
  if (!game || peerLockstepFailed) return false
  const localSlot = peerLocalPilotSlot()
  const remoteSlot = localSlot === 0 ? 1 : 0
  const nextTick = game.tick() + 1n
  const connected = peerSessionIsConnected() && !peerLinkLostDuringRun
  if (peerConnectedDuringRun && !connected) peerLinkLostDuringRun = true
  const lockstepConnected = peerSessionIsConnected() && !peerLinkLostDuringRun
  const localInput = readPeerPilotInput(localSlot, pilotGamepads)

  if (!lockstepConnected) {
    peerInputTimeline.clear()
    peerInputSentForTick = null
    game.set_peer_ai_takeover(remoteSlot, true)
    return applyPeerPilotInput(localSlot, localInput)
  }

  game.set_peer_ai_takeover(remoteSlot, false)
  const scheduledPacket = peerInputTimeline.scheduleLocalInput(game.tick(), localInput)
  if (peerInputSentForTick !== scheduledPacket.tick) {
    window.dispatchEvent(new CustomEvent<Omit<PeerInputPacket, 'sequence'>>('starsweep:peer-send-input', {
      detail: scheduledPacket,
    }))
    peerInputSentForTick = scheduledPacket.tick
  }

  const frame = peerInputTimeline.frameForTick(nextTick)
  if (frame.kind === 'waiting') return false
  if (frame.kind === 'history-missing') {
    peerLockstepFailed = true
    stopLoop()
    status.textContent = `联机校验历史不可用 · 第 ${frame.tick.toString()} 帧已暂停`
    return false
  }
  if (frame.kind === 'checksum-mismatch') {
    peerLockstepFailed = true
    stopLoop()
    status.textContent = `联机校验失败 · 第 ${frame.tick.toString()} 帧状态不一致`
    return false
  }

  peerInputSentForTick = null
  if (!applyPeerPilotInput(localSlot, frame.inputs[localSlot])
    || !applyPeerPilotInput(remoteSlot, frame.inputs[remoteSlot])) {
    peerLockstepFailed = true
    stopLoop()
    status.textContent = `联机输入无效 · 第 ${nextTick.toString()} 帧已暂停`
    return false
  }
  return true
}

function peerSessionIsConnected(): boolean {
  return document.querySelector<HTMLElement>('#peerStatus')?.textContent?.trim().startsWith('已连接') ?? false
}

function peerLocalPilotSlot(): 0 | 1 {
  if (running && activeRunConfig.peerCoop) return activePeerPilotSlot
  return document.querySelector<HTMLSelectElement>('#peerRole')?.value === 'guest' ? 1 : 0
}

function readPeerPilotInput(
  slot: 0 | 1,
  pilotGamepads: readonly [Gamepad | null, Gamepad | null],
): PeerInput {
  let x = slot === 0
    ? Number(pressedKeys.has('KeyD')) - Number(pressedKeys.has('KeyA'))
    : Number(pressedKeys.has('ArrowRight')) - Number(pressedKeys.has('ArrowLeft'))
  let y = slot === 0
    ? Number(pressedKeys.has('KeyS')) - Number(pressedKeys.has('KeyW'))
    : Number(pressedKeys.has('ArrowDown')) - Number(pressedKeys.has('ArrowUp'))
  const pad = pilotGamepads[slot]
  if (pad) {
    const stick = gamepadStick(pad)
    x += stick.x
    y += stick.y
  }
  const padOverdrive = gamepadOverdrivePressed(pad)
  if (slot === 0) {
    gamepadOverdrive = padOverdrive
    syncOverdrive()
  }

  const magnitude = Math.hypot(x, y)
  let movement: PeerMovement
  if (magnitude > 0.08) {
    const scale = Math.min(1, magnitude) / magnitude
    movement = {
      kind: 'axis',
      x: Math.round(x * scale * 32_767),
      y: Math.round(y * scale * 32_767),
    }
  } else if (slot === 0 && pointerIsActive) {
    movement = { kind: 'pointer', x: Math.round(pointer.x * 256), y: Math.round(pointer.y * 256) }
  } else {
    movement = { kind: 'hold' }
  }
  return {
    movement,
    fire: true,
    overdrive: slot === 0 ? overdrive : pressedKeys.has('ShiftRight') || padOverdrive,
    paused: false,
  }
}

function applyPeerPilotInput(slot: 0 | 1, input: PeerInput): boolean {
  if (!game) return false
  switch (input.movement.kind) {
    case 'hold': return game.set_local_pilot_input(slot, 0, 0, 0, input.fire, input.overdrive)
    case 'axis': return game.set_local_pilot_input(slot, 1, input.movement.x / 32_767, input.movement.y / 32_767, input.fire, input.overdrive)
    case 'pointer': return game.set_local_pilot_input(slot, 2, input.movement.x / 256, input.movement.y / 256, input.fire, input.overdrive)
  }
}

window.addEventListener('starsweep:peer-input', event => {
  const packet = (event as CustomEvent<PeerInputPacket>).detail
  if (!packet || !activeRunConfig.peerCoop || !game || !game.local_coop_enabled()) return
  const localSlot = peerLocalPilotSlot()
  const remoteSlot = localSlot === 0 ? 1 : 0
  if (packet.peer !== remoteSlot) return
  const result = peerInputTimeline.receive(packet)
  if (result === 'duplicate') return
  if (result !== 'accepted') {
    peerLockstepFailed = true
    stopLoop()
    status.textContent = result === 'stale'
      ? `联机输入延迟超限 · 第 ${packet.tick.toString()} 帧已错过`
      : `联机校验失败 · ${packet.tick.toString()} 帧超出同步窗口`
  }
})

function refreshRenderView(): void {
  if (!linearMemory || !game) return
  if (!data || data.buffer !== linearMemory.buffer) {
    data = new Float32Array(linearMemory.buffer, renderBufferPointer, renderBufferLength)
  }
}

function consumeGameplayAudio(simulation: RustGame): void {
  if (audioOutcomeAnnounced) return

  const events: GameplayAudioEvent[] = []
  for (let index = 0; index < simulation.audio_event_count(); index++) {
    const event = gameplayAudioEventFromWasm({
      kind: simulation.audio_event_code(index),
      x: simulation.audio_event_x(index),
      variant: simulation.audio_event_variant(index),
      weaponId: simulation.audio_event_weapon_id(index),
    })
    if (event) events.push(event)
  }
  const phaseCode = simulation.audio_boss_phase()
  const bossPhase = phaseCode >= 1 && phaseCode <= 3 ? phaseCode as 1 | 2 | 3 : null
  const comboRank = (['D', 'C', 'B', 'A', 'S', 'SS', 'SSS'] as const)[simulation.audio_combo_rank()] ?? 'D'
  const telemetry = inspectCockpitTelemetry(data)
  const outcome = !studioScenarioActive && simulation.campaign_level_cleared()
    ? 'victory'
    : telemetry.ships === 0 ? 'defeat' : null
  if (outcome) events.push({ type: 'outcome', outcome, x: 225 })
  audio.consumeGameplayFrame({
    active: outcome === null,
    bossPhase,
    comboRank,
    directorTension: simulation.audio_director_tension(),
    overdrive: simulation.audio_overdrive_active(),
  }, events)
  if (outcome) {
    audioOutcomeAnnounced = true
    status.textContent = outcome === 'victory' ? '战役通关 · 出击记录已归档' : '编队全灭 · 出击结束'
  }
}

function updatePointerFromEvent(event: PointerEvent): void {
  const box = canvas.getBoundingClientRect()
  pointer = { x: (event.clientX - box.left) * 450 / box.width, y: (event.clientY - box.top) * 800 / box.height }
  pointerIsActive = true
  if (!activeRunConfig.localCoop) game?.set_pointer(pointer.x, pointer.y, true)
}

canvas.addEventListener('pointerdown', event => {
  if (event.pointerType !== 'mouse') updatePointerFromEvent(event)
})
canvas.addEventListener('pointermove', updatePointerFromEvent)
canvas.addEventListener('pointerleave', event => {
  // Touch pointers leave the canvas as soon as a finger lifts. Keep their last
  // destination active so a tap remains a usable move command after pointerup.
  if (event.pointerType !== 'mouse') return
  pointerIsActive = false
  if (!activeRunConfig.localCoop && pressedKeys.size === 0) game?.set_pointer(pointer.x, pointer.y, false)
})
document.addEventListener('keydown', event => {
  if (event.target instanceof HTMLElement && event.target.matches('input, select, textarea, [contenteditable="true"]')) return
  if (roguelikeDraft.open) {
    const choice = Number(event.key) - 1
    if (game && Number.isInteger(choice) && choice >= 0 && choice < game.draft_card_count()) {
      event.preventDefault()
      chooseDraftCard(choice)
    }
    return
  }
  if (tutorialDialog.open) return
  if (event.code === 'Tab') {
    event.preventDefault()
    if (!event.repeat) {
      const tacticalOverlay = document.querySelector<HTMLInputElement>('#tacticalOverlay')
      if (tacticalOverlay) {
        tacticalOverlay.checked = !tacticalOverlay.checked
        tacticalOverlay.dispatchEvent(new Event('change', { bubbles: true }))
      }
    }
    return
  }
  if (event.code === 'Space') {
    event.preventDefault()
    keyboardOverdrive = true
    syncOverdrive()
    return
  }
  if (activeRunConfig.localCoop && event.code === 'ShiftRight') {
    event.preventDefault()
    pressedKeys.add(event.code)
    return
  }
  const movementKeys = ['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowLeft', 'ArrowDown', 'ArrowRight']
  if (movementKeys.includes(event.code)) {
    event.preventDefault()
    pressedKeys.add(event.code)
    return
  }
  if ((event.key.toLowerCase() === 'p' || event.key === 'Escape') && !event.repeat) {
    event.preventDefault()
    togglePause()
    return
  }
  const command = ({ q: 1, e: 2, r: 3, f: 0, g: 4 } as Record<string, number>)[event.key.toLowerCase()]
  if (command !== undefined && !event.repeat) setSquadCommand(command)
})
document.addEventListener('keyup', event => {
  pressedKeys.delete(event.code)
  if (event.code === 'Space') {
    keyboardOverdrive = false
    syncOverdrive()
  }
})
window.addEventListener('blur', () => {
  pressedKeys.clear()
  keyboardOverdrive = false
  touchOverdrive = false
  gamepadOverdrive = false
  syncOverdrive()
})
mobileOverdriveButton.addEventListener('pointerdown', event => {
  event.preventDefault()
  touchOverdrive = true
  syncOverdrive()
})
window.addEventListener('pointerup', () => {
  if (!touchOverdrive) return
  touchOverdrive = false
  syncOverdrive()
})
window.addEventListener('pointercancel', () => {
  touchOverdrive = false
  syncOverdrive()
})
for (const button of aiCommanderSpeedButtons) {
  button.addEventListener('click', () => setSpectatorSpeed(Number(button.dataset.aiSpeed)))
}
pauseButton.addEventListener('click', togglePause)

function updateSquadReadout(): void {
  const config = running ? activeRunConfig : pendingHangarConfig
  const size = running ? config.squadSize : Number(squadSizeSelect.value)
  const humanPilots = config.localCoop ? 2 : 1
  const aiWingmen = Math.max(0, size - humanPilots)
  squadReadout.textContent = `${size} 艘战机 · ${humanPilots} 名人类 · ${aiWingmen} 架 AI 僚机 · ${COMMAND_LABELS[selectedCommand] ?? COMMAND_LABELS[0]}`
}

function setSquadCommand(command: number): void {
  if (command < 0 || command > 4 || !Number.isInteger(command)) return
  if (game && !game.set_squad_command(command)) return
  selectedCommand = command
  for (const button of commandButtons) {
    button.setAttribute('aria-pressed', String(Number(button.dataset.squadCommand) === command))
  }
  updateSquadReadout()
}

bindHangarConfigurationEvents(window, async config => {
  if (running) throw new Error('请先暂停当前出击，再应用机库配置。')
  pendingHangarConfig = config
  const save = progressionSave
  const configKey = runtimeConfigKey(config, save)
  const preparation = createConfiguredGame(config, save)
  preparedGamePromise = preparation
  preparedConfigKey = configKey
  try {
    const candidate = await preparation
    if (preparedGamePromise !== preparation || runtimeConfigKey(pendingHangarConfig, progressionSave) !== configKey) {
      candidate.free()
      throw new Error('机库配置在载入期间发生变化，请重新点击「应用本次出击配置」。')
    }
    if (running) {
      candidate.free()
      throw new Error('出击已启动，机库配置将在下一次出击前应用。')
    }
    await installGame(candidate, config, save)
  } catch (error) {
    if (preparedGamePromise === preparation) {
      preparedGamePromise = null
      preparedConfigKey = ''
    }
    throw new Error(localizedError(error, '出击配置载入失败，请检查引擎资源后重试。'))
  }
  return '出击配置已载入，点击「开始出击」启动战斗。'
})

window.addEventListener('starsweep:replay-ghost', event => {
  const generation = ++replayGhostGeneration
  renderer.setReplayGhostTrail([])
  draw()

  const detail = (event as CustomEvent<{ shareCode?: unknown; runConfig?: HangarConfig }>).detail
  if (typeof detail?.shareCode !== 'string' || detail.shareCode.length === 0) return
  void prepareReplayGhostTrail(detail.shareCode, detail.runConfig, generation)
})

async function prepareReplayGhostTrail(
  shareCode: string,
  runConfig: HangarConfig | undefined,
  generation: number,
): Promise<void> {
  let candidate: RustGame | null = null
  try {
    const metadata = parseReplayMetadata(shareCode)
    const config = replayConfig({ shareCode, ...(runConfig ? { runConfig } : {}) }, metadata)
    if (!replayRunMatches(config, metadata)) return

    candidate = await createConfiguredGame(config)
    if (generation !== replayGhostGeneration) return
    if (!loadReplayIntoWasm(candidate, shareCode)) return

    const module = await getWasmModule()
    const isolatedGame = candidate
    candidate = null
    const points = await sampleReplayGhostTrail(isolatedGame, () => {
      const memory = module.linear_memory()
      const pointer = isolatedGame.render_data_ptr()
      const length = isolatedGame.render_data_len()
      if (length < 10 || pointer + length * Float32Array.BYTES_PER_ELEMENT > memory.buffer.byteLength) {
        throw new Error('Replay ghost render buffer is unavailable')
      }
      const renderData = new Float32Array(memory.buffer, pointer, length)
      return { x: renderData[8]!, y: renderData[9]! }
    }, { isCancelled: () => generation !== replayGhostGeneration })

    if (points && generation === replayGhostGeneration) {
      renderer.setReplayGhostTrail(points)
      draw()
    }
  } catch {
    // A malformed or incompatible saved replay should not interrupt the active game.
  } finally {
    candidate?.free()
  }
}

bindReplayRuntimeEvents(window, handleReplayCommand)

function handleReplayCommand(command: ReplayRuntimeCommand, detail: ReplayRuntimeEventDetail): void {
  if (encyclopediaSandboxActive) return
  try {
    const code = validateReplayCode(detail.shareCode)
    if (command !== 'play' && activeReplayCode !== code) {
      if (command !== 'seek' && command !== 'takeover') return
    }
    switch (command) {
      case 'play': void playReplay({ ...detail, shareCode: code }); break
      case 'pause':
        if (replayPlayback && game) {
          stopLoop()
          publishReplayState(false, '回放已暂停。')
        }
        break
      case 'speed':
        replaySpeed = validReplaySpeed(detail.speed)
        if (game && replayPlayback) publishReplayState(running, `回放速度：${replaySpeed}×`)
        break
      case 'seek': void seekReplay({ ...detail, shareCode: code }); break
      case 'takeover': void takeOverReplay({ ...detail, shareCode: code }); break
    }
  } catch (error) {
    reportReplayError(error)
  }
}

async function playReplay(detail: ReplayRuntimeEventDetail): Promise<void> {
  try {
    aiCommanderSession = false
    aiCommanderPanel.hidden = true
    const code = validateReplayCode(detail.shareCode)
    if (activeReplayCode !== code || !game || game.replay_is_complete() || game.replay_error_tick() > 0n) {
      await prepareReplayGame({ ...detail, shareCode: code })
    }
    replayPlayback = true
    replaySpeed = validReplaySpeed(detail.speed)
    beginLoop()
    renderProgression()
    publishReplayState(true)
  } catch (error) {
    reportReplayError(error)
  }
}

async function prepareReplayGame(detail: ReplayRuntimeEventDetail): Promise<void> {
  if (running) stopLoop()
  const metadata = parseReplayMetadata(detail.shareCode)
  const config = replayConfig(detail, metadata)
  if (!replayRunMatches(config, metadata)) {
    throw new Error('录像数据与机库配置不一致。')
  }
  const candidate = await createConfiguredGame(config)
  if (!loadReplayIntoWasm(candidate, detail.shareCode)) {
    throw new Error('引擎无法读取此录像；录像版本可能与当前引擎不兼容。')
  }
  await installGame(candidate, config)
  preparedConfigKey = ''
  preparedGamePromise = null
  installedGameConfigKey = ''
  activeReplayCode = validateReplayCode(detail.shareCode)
  replayPlayback = true
  activeRunConfig = config
  studioScenarioActive = false
  renderProgression()
}

async function seekReplay(detail: ReplayRuntimeEventDetail): Promise<void> {
  try {
    const code = validateReplayCode(detail.shareCode)
    if (activeReplayCode !== code || !game) await prepareReplayGame({ ...detail, shareCode: code })
    if (!game || !seekWasmReplay(game, Number(detail.tick))) {
      throw new Error('无法跳转到指定回放帧。')
    }
    refreshRenderView()
    draw()
    publishReplayState(running, '回放位置已更新。')
  } catch (error) {
    reportReplayError(error)
  }
}

async function takeOverReplay(detail: ReplayRuntimeEventDetail): Promise<void> {
  try {
    const code = validateReplayCode(detail.shareCode)
    if (activeReplayCode !== code || !game) await prepareReplayGame({ ...detail, shareCode: code })
    if (!game) throw new Error('回放引擎尚未就绪。')
    if (detail.tick !== undefined && !seekWasmReplay(game, Number(detail.tick))) {
      throw new Error('无法跳转到指定接管帧。')
    }
    if (!takeOverWasmReplay(game)) throw new Error('引擎无法接管此回放。')
    replayPlayback = false
    activeReplayCode = null
    refreshRenderView()
    draw()
    beginLoop()
    saveProgressionFromGame()
    renderProgression()
    publishReplayState(true, '已从所选回放帧接管战斗。')
  } catch (error) {
    reportReplayError(error)
  }
}

function replayConfig(detail: ReplayRuntimeEventDetail, metadata: ReturnType<typeof parseReplayMetadata>): HangarConfig {
  const source = detail.runConfig ?? metadata.runConfig ?? getStoredHangarConfig()
  const config = validateHangarConfig({
    ...source,
    localCoop: (metadata.humanMask & (1 << 1)) !== 0,
  })
  const seed = Number(metadata.seed)
  if (!Number.isSafeInteger(seed) || seed < 0 || seed > 0xffff_ffff) {
    throw new Error('录像随机种子超出引擎范围。')
  }
  if (config.seed !== seed) throw new Error('录像随机种子与已保存的机库配置不一致。')
  return config
}

function replayRunMatches(config: HangarConfig, metadata: ReturnType<typeof parseReplayMetadata>): boolean {
  const mode = ({ campaign: 0, endless: 1, 'boss-rush': 2, daily: 3 } as const)[config.mode]
  const level = config.mode === 'campaign'
    ? config.level
    : config.mode === 'endless'
      ? Math.min(65_535, 301 + (config.level - 1) * 25)
      : config.mode === 'boss-rush'
        ? 300
        : Number((BigInt(config.seed) % 300n) + 1n)
  return mode === metadata.modeCode && level === metadata.runLevel && String(config.seed) === metadata.seed
}

function validReplaySpeed(value: number | undefined): number {
  return value === 0.25 || value === 0.5 || value === 1 || value === 2 || value === 4 || value === 8 ? value : 1
}

function publishReplayState(playing: boolean, message?: string): void {
  if (!game) return
  window.dispatchEvent(new CustomEvent('starsweep:replay-state', {
    detail: {
      tick: Number(game.replay_tick()),
      totalTicks: Number(game.replay_end_tick()),
      playing,
      ...(message ? { message } : {}),
    },
  }))
}

function reportReplayError(error: unknown): void {
  const message = localizedError(error, '回放操作失败，请检查录像数据后重试。')
  status.textContent = `回放错误 · ${message}`
  publishReplayState(false, message)
}

function saveReplaySnapshot(): void {
  if (encyclopediaSandboxActive || studioScenarioActive || !game || replayPlayback || runCreatedAt === 0) return
  const shareCode = replayCodeFromBytes(game.replay_bytes())
  const metadata = parseReplayMetadata(shareCode)
  window.dispatchEvent(new CustomEvent('starsweep:replay-recorded', {
    detail: {
      shareCode,
      seed: metadata.seed,
      mode: metadata.mode,
      level: metadata.level,
      ticks: metadata.ticks,
      createdAt: runCreatedAt,
      runConfig: activeRunConfig,
    },
  }))
}

function readProgressionSave(slot: number): PlayerSaveV3 {
  try {
    return loadPlayerSave(window.localStorage, slot)
  } catch {
    return defaultPlayerSave(slot)
  }
}

function runtimeConfigKey(config: HangarConfig, save: PlayerSaveV3): string {
  return JSON.stringify({
    config,
    slot: save.slot,
    credits: save.creditsExact,
    level: save.level,
    progression: save.progression,
    techMask: save.techMask,
    prestige: save.prestige,
    shards: save.starCoreShards,
    campaignCompleted: save.campaignCompleted,
    achievements: save.achievements,
    encyclopedia: save.encyclopedia,
  })
}

function saveProgressionFromGame(): void {
  if (encyclopediaSandboxActive || studioScenarioActive || !game || replayPlayback) return
  const creditsExact = game.credits()
  progressionSave = {
    ...progressionSave,
    slot: activeSaveSlot,
    level: game.campaign_level(),
    credits: numericSaveValue(creditsExact),
    creditsExact,
    progression: {
      mainPower: game.upgrade_level(0),
      mainRate: game.upgrade_level(1),
      wingPower: game.upgrade_level(2),
      wingRate: game.upgrade_level(3),
    },
    techMask: game.tech_mask(),
    prestige: game.prestige(),
    starCoreShards: game.star_core_shards(),
    campaignCompleted: game.campaign_completed(),
    achievements: game.achievements(),
    encyclopedia: game.encyclopedia(),
  }
  try {
    progressionSave = savePlayerSave(window.localStorage, progressionSave)
    progressionNotice.textContent = `飞行员档案已保存 · 槽位 ${activeSaveSlot}。`
  } catch {
    progressionNotice.textContent = '浏览器存储不可用；本次进度仅保留到关闭页面。'
  }
  renderProgression()
}

function numericSaveValue(value: string): number {
  const numeric = Number(value)
  return Number.isSafeInteger(numeric) && numeric >= 0 ? numeric : Number.MAX_SAFE_INTEGER
}

function formatCredits(value: string): string {
  try {
    return BigInt(value).toLocaleString()
  } catch {
    return value
  }
}

function renderProgression(): void {
  const runtime = game && !replayPlayback ? game : null
  const credits = runtime?.credits() ?? progressionSave.creditsExact
  const campaignLevel = runtime?.campaign_level() ?? progressionSave.level
  document.querySelector<HTMLElement>('#progressCampaign')!.textContent = `第 ${campaignLevel} 关${progressionSave.campaignCompleted ? ' · 已通关' : ''}`
  document.querySelector<HTMLElement>('#progressCredits')!.textContent = formatCredits(credits)
  document.querySelector<HTMLElement>('#progressPrestige')!.textContent = String(runtime?.prestige() ?? progressionSave.prestige)
  document.querySelector<HTMLElement>('#progressShards')!.textContent = formatCredits(runtime?.star_core_shards() ?? progressionSave.starCoreShards)

  for (let index = 0; index < UPGRADE_LABELS.length; index++) {
    const level = runtime?.upgrade_level(index) ?? Object.values(progressionSave.progression)[index]!
    const cost = runtime?.upgrade_cost(index) ?? '—'
    const levelLabel = document.querySelector<HTMLElement>(`#upgradeLevel${index}`)!
    const costLabel = document.querySelector<HTMLElement>(`#upgradeCost${index}`)!
    const button = document.querySelector<HTMLButtonElement>(`[data-upgrade="${index}"]`)!
    levelLabel.textContent = `等级 ${level}`
    costLabel.textContent = cost === '0' ? '已达上限' : `${formatCredits(cost)} 信用点`
    button.setAttribute('aria-label', `${UPGRADE_LABELS[index]} · 等级 ${level} · ${cost === '0' ? '已达上限' : `${formatCredits(cost)} 信用点`}`)
    button.disabled = running
  }
  renderUpgradePreviews()

  techTree.replaceChildren()
  const count = runtime?.tech_count() ?? TECH_LABELS.length
  for (let index = 0; index < count; index++) {
    const button = document.createElement('button')
    button.className = 'tech-node'
    button.type = 'button'
    const unlocked = runtime?.tech_unlocked(index) ?? (progressionSave.techMask & (1 << index)) !== 0
    const cost = runtime?.tech_cost(index)
    const title = document.createElement('span')
    title.textContent = TECH_LABELS[index] ?? `科技 ${String(index + 1).padStart(2, '0')}`
    const state = document.createElement('strong')
    state.textContent = unlocked ? '已解锁' : '可解锁'
    const price = document.createElement('small')
    price.textContent = unlocked ? '已安装' : cost === undefined ? '应用出击配置后可购买' : `${formatCredits(String(cost))} 信用点`
    button.setAttribute('aria-pressed', String(unlocked))
    button.setAttribute('aria-label', `${title.textContent} · ${state.textContent} · ${price.textContent}`)
    button.disabled = running || unlocked
    button.append(title, state, price)
    button.addEventListener('click', () => void purchaseTechnology(index))
    techTree.append(button)
  }
  saveSlotSelect.disabled = running
  if (careerArchive.open && runtime) renderCareerAchievementRows(runtime)
}

function renderUpgradePreviews(): void {
  const runtime = game && !replayPlayback ? game : null
  const levels: HangarUpgradeLevels = {
    mainPower: runtime?.upgrade_level(0) ?? progressionSave.progression.mainPower,
    mainRate: runtime?.upgrade_level(1) ?? progressionSave.progression.mainRate,
    wingPower: runtime?.upgrade_level(2) ?? progressionSave.progression.wingPower,
    wingRate: runtime?.upgrade_level(3) ?? progressionSave.progression.wingRate,
  }
  const pilot = pendingHangarConfig.ships[0]!
  const mainRatePreview = hangarUpgradePreview('mainRate', levels, pilot)
  const milestone = mainRatePreview.nextMainRateMilestone
  const milestoneSummary = document.querySelector<HTMLElement>('#upgradeMilestoneSummary')!
  milestoneSummary.textContent = milestone
    ? `主炮射速下一里程碑：L${milestone.level} · ${milestone.name} · 还需 ${milestone.levelsRemaining} 级。`
    : '主炮射速已达到最高里程碑 · 超频光束。'

  for (let index = 0; index < UPGRADE_TRACKS.length; index++) {
    const track = UPGRADE_TRACKS[index]!
    const preview = hangarUpgradePreview(track, levels, pilot)
    const previewNode = document.querySelector<HTMLElement>(`#upgradePreview${index}`)!
    const nextLevel = preview.nextLevel === null ? '上限' : `L${preview.nextLevel}`
    const details = preview.weapons.map(weapon =>
      `W${String(weapon.weaponIndex + 1).padStart(2, '0')} ${weapon.name}：伤害 ${formatTheoretical(weapon.currentDamage)}→${formatTheoretical(weapon.nextDamage)} · DPS ${formatTheoretical(weapon.currentDps)}→${formatTheoretical(weapon.nextDps)}`,
    )
    const milestoneHint = milestone
      ? `主炮射速节点 L${milestone.level} ${milestone.name}（还需 ${milestone.levelsRemaining} 级）`
      : '主炮射速节点已满级'
    previewNode.textContent = [
      `L${preview.level}→${nextLevel} · 理论伤害 ${formatTheoretical(preview.currentDamage)}→${formatTheoretical(preview.nextDamage)}`,
      `理论 DPS ${formatTheoretical(preview.currentDps)}→${formatTheoretical(preview.nextDps)}`,
      ...details,
      milestoneHint,
    ].join('\n')
    const button = document.querySelector<HTMLButtonElement>(`[data-upgrade="${index}"]`)!
    button.setAttribute('aria-label', `${UPGRADE_LABELS[index]} · ${previewNode.textContent}`)
  }
}

function formatTheoretical(value: number): string {
  return Number.isFinite(value)
    ? value.toLocaleString('zh-CN', { maximumSignificantDigits: 4 })
    : '—'
}

function renderCareerAchievementRows(runtime: RustGame): void {
  const count = runtime.achievement_count()
  careerAchievements = Array.from({ length: count }, (_, id) => ({
    id,
    category: runtime.achievement_category(id),
    title: runtime.achievement_title(id),
    description: runtime.achievement_description(id),
    shardReward: runtime.achievement_shard_reward(id),
    unlocked: runtime.achievement_unlocked(id),
  }))
  achievementProgress.textContent = `${countUnlockedAchievements(runtime.achievements(), count)} / ${count} 已解锁`

  const selectedCategory = achievementCategory.value
  const categories = [...new Set(careerAchievements.map(achievement => achievement.category))]
  achievementCategory.replaceChildren(new Option('全部', 'all'))
  for (const category of categories) achievementCategory.add(new Option(category, category))
  achievementCategory.value = categories.includes(selectedCategory) ? selectedCategory : 'all'
  drawCareerAchievementRows()
}

function drawCareerAchievementRows(): void {
  const visibleAchievements = filterCareerAchievements(
    careerAchievements,
    achievementCategory.value,
    achievementState.value as 'all' | 'unlocked' | 'locked',
  )
  achievementList.replaceChildren()
  if (visibleAchievements.length === 0) {
    const empty = document.createElement('p')
    empty.className = 'achievement-empty'
    empty.textContent = '此筛选条件下暂无成就。'
    achievementList.append(empty)
    return
  }

  for (const achievement of visibleAchievements) {
    const card = document.createElement('article')
    card.className = 'achievement-card'
    card.setAttribute('role', 'listitem')
    card.dataset.unlocked = String(achievement.unlocked)
    const category = document.createElement('span')
    category.className = 'achievement-category'
    category.textContent = achievement.category
    const title = document.createElement('h4')
    title.textContent = achievement.title
    const description = document.createElement('p')
    description.textContent = achievement.description
    const reward = document.createElement('small')
    reward.textContent = `${achievement.unlocked ? '已解锁' : '未解锁'} · ${achievement.unlocked ? '已获得' : '奖励'} ${achievement.shardReward} 星核碎片`
    card.append(category, title, description, reward)
    achievementList.append(card)
  }
}

async function refreshCareerAchievementArchive(): Promise<void> {
  try {
    const runtime = game && !replayPlayback ? game : await createConfiguredGame(pendingHangarConfig, progressionSave)
    renderCareerAchievementRows(runtime)
  } catch (error) {
    achievementProgress.textContent = localizedError(error, '无法载入成就档案。')
  }
}

async function ensureProgressionRuntime(): Promise<RustGame> {
  if (running) throw new Error('请先暂停出击，再购买永久升级。')
  if (replayPlayback) throw new Error('请先接管回放，再调整飞行员成长。')
  const expectedKey = runtimeConfigKey(pendingHangarConfig, progressionSave)
  if (!game || game.tick() !== 0n || installedGameConfigKey !== expectedKey) {
    const candidate = await createConfiguredGame(pendingHangarConfig, progressionSave)
    await installGame(candidate, pendingHangarConfig, progressionSave)
    preparedConfigKey = ''
    preparedGamePromise = null
  }
  if (!game) throw new Error('成长系统尚未就绪。')
  return game
}

async function purchaseUpgrade(index: number): Promise<void> {
  try {
    const runtime = await ensureProgressionRuntime()
    if (!runtime.purchase_upgrade(index)) {
      progressionNotice.textContent = '信用点不足或已达等级上限，无法购买此升级。'
      renderProgression()
      return
    }
    saveProgressionFromGame()
    progressionNotice.textContent = `${UPGRADE_LABELS[index] ?? '升级'}已提升。`
    installedGameConfigKey = runtimeConfigKey(pendingHangarConfig, progressionSave)
    renderProgression()
  } catch (error) {
    progressionNotice.textContent = localizedError(error, '升级失败，请稍后重试。')
  }
}

async function purchaseTechnology(index: number): Promise<void> {
  try {
    const runtime = await ensureProgressionRuntime()
    if (!runtime.purchase_tech(index)) {
      progressionNotice.textContent = '前置科技未满足或信用点不足，无法解锁。'
      renderProgression()
      return
    }
    saveProgressionFromGame()
    progressionNotice.textContent = `${TECH_LABELS[index] ?? '科技'}已解锁，将于下次出击生效。`
    installedGameConfigKey = runtimeConfigKey(pendingHangarConfig, progressionSave)
    renderProgression()
  } catch (error) {
    progressionNotice.textContent = localizedError(error, '科技解锁失败，请稍后重试。')
  }
}

async function ascendPrestige(): Promise<void> {
  try {
    const runtime = await ensureProgressionRuntime()
    if (!runtime.ascend()) {
      progressionNotice.textContent = '升阶条件未满足：请先完成战役并达到星核碎片要求。'
      return
    }
    saveProgressionFromGame()
    progressionNotice.textContent = '声望升阶完成，飞行员档案已保存。'
    installedGameConfigKey = runtimeConfigKey(pendingHangarConfig, progressionSave)
    renderProgression()
  } catch (error) {
    progressionNotice.textContent = localizedError(error, '声望升阶失败，请稍后重试。')
  }
}

startButton.addEventListener('click', () => void launch())
for (const button of document.querySelectorAll<HTMLButtonElement>('[data-upgrade]')) {
  button.addEventListener('click', () => void purchaseUpgrade(Number(button.dataset.upgrade)))
}
document.querySelector<HTMLButtonElement>('#prestigeButton')!.addEventListener('click', () => void ascendPrestige())
document.querySelector<HTMLButtonElement>('#saveExport')!.addEventListener('click', () => {
  const blob = new Blob([JSON.stringify(progressionSave, null, 2)], { type: 'application/json' })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = `starsweep-pilot-slot-${activeSaveSlot}.json`
  link.click()
  URL.revokeObjectURL(url)
  progressionNotice.textContent = `已导出槽位 ${activeSaveSlot} 的飞行员档案。`
})
saveImport.addEventListener('change', () => {
  const file = saveImport.files?.[0]
  if (!file) return
  void file.text().then(text => {
    const parsed: unknown = JSON.parse(text)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed) || (parsed as Record<string, unknown>).schema !== 3) {
      throw new Error('请选择有效的 StarSweep v3 飞行员档案。')
    }
    progressionSave = savePlayerSave(window.localStorage, {
      ...(parsed as PlayerSaveV3),
      slot: activeSaveSlot,
    })
    installedGameConfigKey = ''
    preparedConfigKey = ''
    preparedGamePromise = null
    progressionNotice.textContent = `飞行员档案已导入槽位 ${activeSaveSlot}；应用出击配置后生效。`
    renderProgression()
  }).catch(error => {
    progressionNotice.textContent = localizedError(error, '档案导入失败，请确认文件格式正确。')
  }).finally(() => {
    saveImport.value = ''
  })
})
saveSlotSelect.value = String(activeSaveSlot)
saveSlotSelect.addEventListener('change', () => {
  const slot = Number(saveSlotSelect.value)
  if (!Number.isInteger(slot) || slot < 1 || slot > 3) return
  activeSaveSlot = slot
  progressionSave = readProgressionSave(slot)
  try {
    progressionSave = savePlayerSave(window.localStorage, progressionSave)
  } catch {
    // Keep the selected slot in memory if browser storage is unavailable.
  }
  installedGameConfigKey = ''
  preparedConfigKey = ''
  preparedGamePromise = null
  progressionNotice.textContent = `已载入槽位 ${slot}；下次出击前请应用配置。`
  renderProgression()
})
window.addEventListener('starsweep:hangar-changed', event => {
  const config = (event as CustomEvent<HangarConfig>).detail
  if (!config) return
  pendingHangarConfig = config
  preparedConfigKey = ''
  preparedGamePromise = null
  updateSquadReadout()
  renderUpgradePreviews()
})
document.querySelectorAll<HTMLInputElement>('[name="cockpit-view"]').forEach(tab => {
  tab.addEventListener('change', () => {
    if (!tab.checked) return
    const toolsMenu = document.querySelector<HTMLDetailsElement>('.cockpit-tools-menu')
    if (toolsMenu) toolsMenu.open = false
    if (tab.id === 'tab-sortie') {
      document.querySelector<HTMLElement>('#sortieView')!.focus({ preventScroll: true })
      return
    }
    if (tab.id === 'tab-encyclopedia' || tab.id === 'tab-laboratory') {
      studio.hidden = false
      return
    }
    studio.hidden = true
  })
})
careerArchive.addEventListener('toggle', () => {
  if (careerArchive.open) void refreshCareerAchievementArchive()
})
achievementCategory.addEventListener('change', drawCareerAchievementRows)
achievementState.addEventListener('change', drawCareerAchievementRows)
for (const button of commandButtons) {
  button.addEventListener('click', () => setSquadCommand(Number(button.dataset.squadCommand)))
}
squadSizeSelect.addEventListener('change', updateSquadReadout)
squadSizeSelect.addEventListener('starsweep:squad-preset-applied', updateSquadReadout)
window.addEventListener('starsweep:squad-command-request', event => {
  const command = (event as CustomEvent<number>).detail
  setSquadCommand(command)
})
updateSquadReadout()
renderProgression()
populateEncyclopediaControls()
mountBalanceStudio(document.querySelector<HTMLElement>('#balanceStudio')!)
window.addEventListener('starsweep:studio-launch', event => {
  void launchStudioScenario((event as CustomEvent<unknown>).detail)
})
virusKind.addEventListener('change', updateEncyclopediaForm)
virusRank.addEventListener('change', updateEncyclopediaForm)
encyclopediaBoss.addEventListener('change', updateEncyclopediaForm)
encyclopediaPhase.addEventListener('change', updateEncyclopediaForm)
encyclopediaPrimary.addEventListener('change', syncEncyclopediaFusion)
encyclopediaSupport.addEventListener('change', syncEncyclopediaFusion)
encyclopediaFusion.addEventListener('change', () => {
  applyEncyclopediaFusion()
  syncEncyclopediaFusion()
})
encyclopediaPreviewButton.addEventListener('click', () => {
  void startEncyclopediaSandbox().catch(error => {
    const message = localizedError(error, '无法启动图鉴沙盒。')
    encyclopediaNotice.textContent = message
    status.textContent = `图鉴沙盒错误 · ${message}`
  })
})
encyclopediaTakeoverButton.addEventListener('click', () => setEncyclopediaPilotAi(false))
encyclopediaAiPreviewButton.addEventListener('click', () => setEncyclopediaPilotAi(true))
encyclopediaExitButton.addEventListener('click', () => void returnFromEncyclopediaSandbox())
updateEncyclopediaSandboxControls()
virusDescription.textContent = describeVirus(Number(virusKind.value))
document.querySelector<HTMLButtonElement>('#addVirus')!.addEventListener('click', () => {
  const species = Number(virusKind.value)
  const spawnX = 80 + (species % 21) * 14
  if (game?.spawn_demo_virus(species, spawnX, 90)) {
    refreshRenderView()
    draw()
    const speciesName = virusKind.selectedOptions[0]?.textContent?.split(' · ')[1] ?? '病毒'
    status.textContent = `图鉴演示 · ${speciesName} 已加入当前战场`
  } else {
    status.textContent = '请先开始出击，再将病毒加入战场'
  }
})
document.querySelector<HTMLInputElement>('#volume')!.addEventListener('input', event => audio.setVolume(Number((event.target as HTMLInputElement).value) / 100))
document.querySelector<HTMLInputElement>('#musicVolume')!.addEventListener('input', event => audio.setMusicVolume(Number((event.target as HTMLInputElement).value) / 100))
document.querySelector<HTMLInputElement>('#effectsVolume')!.addEventListener('input', event => audio.setEffectsVolume(Number((event.target as HTMLInputElement).value) / 100))
document.querySelector<HTMLButtonElement>('#mute')!.addEventListener('click', event => {
  const button = event.currentTarget as HTMLButtonElement
  const muted = button.getAttribute('aria-pressed') !== 'true'
  button.setAttribute('aria-pressed', String(muted))
  audio.setMuted(muted)
})
window.addEventListener('resize', resize)
window.addEventListener('pagehide', () => {
  if (encyclopediaSandboxActive || studioScenarioActive) return
  saveProgressionFromGame()
  saveReplaySnapshot()
})
resize()
prepareInitialGame()

function prepareInitialGame(): void {
  // Fetch and compile WASM while the player configures the cockpit. The first
  // sortie can then enter the fixed-step loop without doing a cold module load
  // on the click path, especially on mobile CPUs.
  void getWasmModule().then(() => {
    if (preparedGamePromise || running) return
    const config = pendingHangarConfig
    const save = progressionSave
    const key = runtimeConfigKey(config, save)
    const preparation = createConfiguredGame(config, save)
    preparedGamePromise = preparation
    preparedConfigKey = key
    void preparation.then(candidate => {
      if (preparedGamePromise !== preparation || runtimeConfigKey(pendingHangarConfig, progressionSave) !== key) {
        candidate.free()
        return
      }
      if (!running) void installGame(candidate, config, save).catch(() => {
        if (preparedGamePromise === preparation) {
          preparedGamePromise = null
          preparedConfigKey = ''
        }
      })
    }).catch(() => {
      if (preparedGamePromise === preparation) {
        preparedGamePromise = null
        preparedConfigKey = ''
      }
    })
  }).catch(() => {
    // launch() reports the actionable error if the player starts before the
    // module can be loaded.
  })
}

// === WEB WELCOME OVERLAY & LIVE BEGINNER COACH ===
{
  const welcomeOverlay = document.querySelector<HTMLElement>('#stageWelcomeOverlay')
  const heroPlayNow = document.querySelector<HTMLButtonElement>('#heroPlayNow')
  const heroGuideBtn = document.querySelector<HTMLButtonElement>('#heroGuideBtn')
  const coachBox = document.querySelector<HTMLElement>('#beginnerCoach')
  const coachStep = document.querySelector<HTMLElement>('#beginnerCoachStep')
  const coachText = document.querySelector<HTMLElement>('#beginnerCoachText')
  const coachClose = document.querySelector<HTMLButtonElement>('#beginnerCoachClose')

  let coachDismissed = false
  let coachStage = 0
  let coachMoved = false
  let coachFadeTimer: number | null = null
  try {
    coachDismissed = window.localStorage.getItem('starsweep.beginner-coach.v1') === 'done'
  } catch {
    coachDismissed = false
  }

  heroPlayNow?.addEventListener('click', () => {
    if (welcomeOverlay) welcomeOverlay.hidden = true
    startButton.click()
  })

  heroGuideBtn?.addEventListener('click', () => {
    openControlsTutorial(true, false)
  })

  const hideWelcome = (): void => {
    if (welcomeOverlay) welcomeOverlay.hidden = true
  }

  const dismissCoach = (): void => {
    coachDismissed = true
    if (coachBox) coachBox.hidden = true
    try {
      window.localStorage.setItem('starsweep.beginner-coach.v1', 'done')
    } catch {
      // ignore storage errors
    }
  }

  coachClose?.addEventListener('click', dismissCoach)

  // Reset live coach when user explicitly clicks the guide button
  tutorialButton.addEventListener('click', () => {
    coachDismissed = false
    coachStage = 0
    coachMoved = false
  })

  let coachStartedAt = 0
  const markCoachStart = (): void => {
    coachStartedAt = performance.now()
  }

  // Detect player movement for Step 1 of live coach (ignore initial click jitter)
  canvas.addEventListener('pointermove', () => {
    if (running && performance.now() - coachStartedAt > 400) coachMoved = true
  }, { passive: true })
  window.addEventListener('keydown', event => {
    if (!running) return
    if (['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.code)) {
      coachMoved = true
    }
    if (event.code === 'Space' && coachStage === 2) {
      coachStage = 3
    }
  })

  const refreshOverlayAndCoach = (): void => {
    if (running || manuallyPaused) hideWelcome()
    if (!coachBox || !coachStep || !coachText) return
    if (!running || coachDismissed || replayPlayback || aiCommanderSession) {
      coachBox.hidden = true
      return
    }
    if (coachStartedAt === 0) coachStartedAt = performance.now()
    const scoreVal = Number((document.querySelector('#hudScore')?.textContent ?? '0').replace(/[^0-9]/g, '')) || 0
    const waveVal = Number((document.querySelector('#hudWave')?.textContent ?? '1').replace(/[^0-9]/g, '')) || 1
    if (coachStage === 0 && coachMoved) coachStage = 1
    if (coachStage === 1 && scoreVal > 0) coachStage = 2
    if (coachStage === 2 && (overdrive || waveVal >= 2)) coachStage = 3

    coachBox.hidden = false
    if (coachStage === 0) {
      coachStep.textContent = '新手引导 1/3'
      coachText.textContent = '滑动鼠标或按 WASD 移动战机躲避病毒（主炮全自动射击）'
    } else if (coachStage === 1) {
      coachStep.textContent = '新手引导 2/3'
      coachText.textContent = '干得漂亮！击碎病毒并拾取能量球攒分数与充能'
    } else if (coachStage === 2) {
      coachStep.textContent = '新手引导 3/3'
      coachText.textContent = '右上「暴走充能」满格后按 空格键(Space) 释放清屏大招！'
    } else {
      coachStep.textContent = '🎉 上手完成'
      coachText.textContent = '每过一波可按 1/2/3 三选一强化，打完去「机库整备」永久升级！'
      if (coachFadeTimer === null) {
        coachFadeTimer = window.setTimeout(() => {
          dismissCoach()
          coachFadeTimer = null
        }, 5500)
      }
    }
  }

  startButton.addEventListener('click', () => { hideWelcome(); markCoachStart() })
  window.setInterval(refreshOverlayAndCoach, 250)
}

