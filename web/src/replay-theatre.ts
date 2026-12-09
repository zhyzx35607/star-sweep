import './features.css'
import { HANGAR_FUSIONS, HANGAR_PERSONALITIES, type HangarConfig, validateHangarConfig } from './hangar'

export const REPLAY_STORAGE_KEY = 'starsweep.replays.v1'
export const MAX_SAVED_REPLAYS = 15

export interface ReplayRecord {
  id: string
  shareCode: string
  seed: string
  mode: string
  level: number
  ticks: number
  createdAt: number
  runConfig?: HangarConfig
}

interface ReplayRecordedDetail {
  shareCode: string
  seed: number | string
  mode: string
  level: number
  ticks: number
  createdAt?: number
  runConfig?: HangarConfig
}

export interface ReplayMetadata {
  replayVersion: number
  seed: string
  mode: string
  modeCode: number
  level: number
  runLevel: number
  ticks: number
  squadSize: number
  humanMask: number
  configuredMask: number
  runParameters?: string
  upgradeLevels?: [number, number, number, number]
  runConfig?: HangarConfig
}

export interface ReplayWasmGame {
  load_replay(bytes: Uint8Array | number[]): boolean
  seek_replay(tick: bigint): boolean
  take_over_replay(): boolean
}

export type ReplayRuntimeCommand = 'play' | 'pause' | 'speed' | 'seek' | 'takeover'

export interface ReplayRuntimeEventDetail {
  shareCode: string
  runConfig?: HangarConfig
  speed?: number
  tick?: number
}

interface ReplayStateDetail {
  tick: number
  totalTicks: number
  playing: boolean
  message?: string
}

export function validateReplayCode(value: string): string {
  const input = value.trim().replace(/^SSRP:/i, '').replace(/\s+/g, '').replace(/-/g, '+').replace(/_/g, '/')
  if (!input || !/^[A-Za-z0-9+/]*={0,2}$/.test(input)) {
    throw new Error('Replay code must be Base64 data')
  }
  let decoded: string
  try {
    decoded = atob(input.padEnd(Math.ceil(input.length / 4) * 4, '='))
  } catch {
    throw new Error('Replay code could not be decoded')
  }
  if (decoded.length < 22 || decoded.slice(0, 4) !== 'SSRP') {
    throw new Error('Replay code does not contain a supported SSRP recording')
  }
  const bytes = Uint8Array.from(decoded, character => character.charCodeAt(0))
  const view = new DataView(bytes.buffer)
  if (bytes[4] < 1 || bytes[4] > 5) throw new Error('Unsupported replay recording version')
  const offsetAfterHeader = replayFrameOffset(bytes)
  if (bytes[7] > 3) throw new Error('Replay recording uses an unsupported run mode')
  let offset = offsetAfterHeader
  let tick = 0n
  const frameCount = view.getUint32(18, true)
  const minimumFrameBytes = bytes[4] === 5 ? 9 : 20
  if (frameCount > (bytes.length - offsetAfterHeader) / minimumFrameBytes) throw new Error('Replay recording has an invalid frame count')
  if (bytes[4] >= 2) validateReplaySetup(bytes)
  for (let frame = 0; frame < frameCount; frame++) {
    requireBytes(bytes, offset, 8)
    const delta = view.getBigUint64(offset, true)
    if (bytes[4] === 5 && delta === 0n) throw new Error('Replay recording contains an invalid tick delta')
    tick += delta
    offset += 8
    if (bytes[4] === 5) {
      requireBytes(bytes, offset, 1)
      const flags = bytes[offset++]!
      if ((flags & ~7) !== 0) throw new Error('Replay recording contains unknown frame flags')
      if ((flags & 1) !== 0) offset = skipAndValidateReplayInput(bytes, offset)
      if ((flags & 2) !== 0) {
        requireBytes(bytes, offset, 8)
        offset += 8
      }
      if ((flags & 4) !== 0) {
        requireBytes(bytes, offset, 1)
        if (bytes[offset++]! >= 36) throw new Error('Replay recording contains an invalid card choice')
      }
    } else {
      offset = skipAndValidateReplayInput(bytes, offset)
      requireBytes(bytes, offset, 1)
      const checkpoint = bytes[offset++]!
      if (checkpoint > 1) throw new Error('Replay recording contains an invalid checkpoint flag')
      if (checkpoint === 1) {
        requireBytes(bytes, offset, 8)
        offset += 8
      }
      if (bytes[4] >= 4) {
        requireBytes(bytes, offset, 1)
        const choice = bytes[offset++]!
        if (choice !== 255 && choice >= 36) throw new Error('Replay recording contains an invalid card choice')
      }
    }
    requireBytes(bytes, offset, 0)
  }
  if (offset !== bytes.length) throw new Error('Replay recording contains trailing data')
  return btoa(decoded)
}

export function replayCodeBytes(value: string): Uint8Array {
  const code = validateReplayCode(value)
  const decoded = atob(code)
  return Uint8Array.from(decoded, character => character.charCodeAt(0))
}

export function replayCodeFromBytes(bytes: Uint8Array): string {
  let binary = ''
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000))
  }
  return btoa(binary)
}

export function loadReplayIntoWasm(game: ReplayWasmGame, shareCode: string): boolean {
  return game.load_replay(replayCodeBytes(shareCode))
}

export function seekWasmReplay(game: ReplayWasmGame, tick: number): boolean {
  if (!Number.isSafeInteger(tick) || tick < 0) return false
  return game.seek_replay(BigInt(tick))
}

export function takeOverWasmReplay(game: ReplayWasmGame): boolean {
  return game.take_over_replay()
}

export function bindReplayRuntimeEvents(
  target: EventTarget,
  handle: (command: ReplayRuntimeCommand, detail: ReplayRuntimeEventDetail) => void,
): void {
  const commands: ReplayRuntimeCommand[] = ['play', 'pause', 'speed', 'seek', 'takeover']
  for (const command of commands) {
    target.addEventListener(`starsweep:replay-${command}`, event => {
      const detail = (event as CustomEvent<ReplayRuntimeEventDetail>).detail
      if (detail && typeof detail.shareCode === 'string') handle(command, detail)
    })
  }
}

function requireBytes(bytes: Uint8Array, offset: number, length: number): void {
  if (offset < 0 || length < 0 || offset + length > bytes.length) {
    throw new Error('Replay recording is truncated')
  }
}

function skipAndValidateReplayInput(bytes: Uint8Array, initialOffset: number): number {
  let offset = initialOffset
  requireBytes(bytes, offset, 1)
  if (bytes[offset++]! > 1) throw new Error('Replay recording contains an invalid pause state')
  for (let pilot = 0; pilot < 10; pilot++) {
    requireBytes(bytes, offset, 1)
    const movement = bytes[offset++]!
    if (movement > 2) throw new Error('Replay recording contains an invalid movement input')
    if (movement !== 0) {
      requireBytes(bytes, offset, 8)
      offset += 8
    }
    requireBytes(bytes, offset, 1)
    if (bytes[offset++]! > 3) throw new Error('Replay recording contains invalid input flags')
  }
  return offset
}

export function parseReplayMetadata(shareCode: string): ReplayMetadata {
  const bytes = replayCodeBytes(shareCode)
  const view = new DataView(bytes.buffer)
  const modeCode = bytes[7]
  const mode = modeNameForCode(modeCode)
  const encodedLevel = view.getUint16(8, true)
  const seed = view.getBigUint64(10, true).toString()
  const replayVersion = bytes[4]!
  const level = modeCode === 1
    ? Math.max(1, Math.floor((encodedLevel - 301) / 25) + 1)
    : modeCode === 2 ? 1 : encodedLevel
  let offset = replayFrameOffset(bytes)
  let tick = 0n
  for (let frame = 0, count = view.getUint32(18, true); frame < count; frame++) {
    tick += view.getBigUint64(offset, true)
    offset += 8
    if (replayVersion === 5) {
      const flags = bytes[offset++]!
      if ((flags & 1) !== 0) offset = skipAndValidateReplayInput(bytes, offset)
      if ((flags & 2) !== 0) offset += 8
      if ((flags & 4) !== 0) offset += 1
    } else {
      offset = skipAndValidateReplayInput(bytes, offset)
      if (bytes[offset++] === 1) offset += 8
      // SSRP v4 appends one roguelike choice byte to every frame.
      if (replayVersion >= 4) offset += 1
    }
  }
  if (tick > BigInt(Number.MAX_SAFE_INTEGER)) {
    throw new Error('Replay duration exceeds the browser playback range')
  }
  return {
    replayVersion,
    seed,
    mode,
    modeCode,
    level,
    runLevel: encodedLevel,
    ticks: Number(tick),
    squadSize: replaySquadSize(bytes),
    humanMask: replayHumanMask(bytes),
    configuredMask: replayConfiguredMask(bytes),
    ...(replayVersion >= 3 ? { runParameters: view.getBigUint64(27, true).toString(), upgradeLevels: replayUpgradeLevels(bytes) } : {}),
    runConfig: replayRunConfig(bytes, modeCode, level, seed),
  }
}

function replayFrameOffset(bytes: Uint8Array): number {
  if (bytes[4] === 2) {
    const setupLength = 1 + 10 * 4
    requireBytes(bytes, 22, setupLength)
    return 22 + setupLength
  }
  if (bytes[4]! >= 3) {
    const setupLength = 1 + 2 + 2 + 8 + 10 * 4 + 4 * 2
    requireBytes(bytes, 22, setupLength)
    return 22 + setupLength
  }
  return 22
}

function validateReplaySetup(bytes: Uint8Array): void {
  const squadSize = bytes[22]
  if (squadSize < 1 || squadSize > 10) throw new Error('Replay recording has an invalid squad size')
  const version = bytes[4]!
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const rowStart = version >= 3 ? 35 : 23
  const configuredMask = version >= 3 ? view.getUint16(25, true) : (1 << squadSize) - 1
  const humanMask = version >= 3 ? view.getUint16(23, true) : 1
  const validSlots = (1 << squadSize) - 1
  if ((humanMask & ~validSlots) !== 0 || (humanMask & 1) === 0) throw new Error('Replay recording has an invalid human pilot mask')
  if ((configuredMask & ~validSlots) !== 0 || (configuredMask & 1) === 0) throw new Error('Replay recording has an invalid configured ship mask')
  for (let slot = 0, offset = rowStart; slot < 10; slot++, offset += 4) {
    const primary = bytes[offset]
    const support = bytes[offset + 1]
    const evolutions = bytes[offset + 2]
    const personality = bytes[offset + 3]
    if ((configuredMask & (1 << slot)) !== 0 && (primary >= 18 || (support !== 255 && (support >= 18 || support === primary))
      || (evolutions & ~3) !== 0 || (version >= 3
        ? (humanMask & (1 << slot)) !== 0 ? personality !== 255 : personality > 5
        : personality > 5))) {
      throw new Error(`Replay recording has an invalid ship ${slot + 1} setup`)
    }
  }
  if (version >= 3) {
    const upgrades = replayUpgradeLevels(bytes)
    if (upgrades[0] < 1 || upgrades[0] > 2_700 || upgrades[1] < 1 || upgrades[1] > 120
      || upgrades[2] < 1 || upgrades[2] > 2_700 || upgrades[3] < 1 || upgrades[3] > 36) {
      throw new Error('Replay recording has invalid progression levels')
    }
  }
}

function replaySquadSize(bytes: Uint8Array): number {
  return bytes[4]! >= 2 ? bytes[22]! : 1
}

function replayHumanMask(bytes: Uint8Array): number {
  if (bytes[4] === 1) return 1
  if (bytes[4] === 2) return 1
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint16(23, true)
}

function replayConfiguredMask(bytes: Uint8Array): number {
  if (bytes[4] === 1) return 1
  if (bytes[4] === 2) return (1 << replaySquadSize(bytes)) - 1
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint16(25, true)
}

function replayUpgradeLevels(bytes: Uint8Array): [number, number, number, number] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const offset = 75
  return [view.getUint16(offset, true), view.getUint16(offset + 2, true), view.getUint16(offset + 4, true), view.getUint16(offset + 6, true)]
}

function replayRunConfig(bytes: Uint8Array, modeCode: number, level: number, rawSeed: string): HangarConfig | undefined {
  const seed = Number(rawSeed)
  if (!Number.isSafeInteger(seed) || seed < 0 || seed > 0xffff_ffff) return undefined
  const mode = modeNameForCode(modeCode)
  if (mode === 'unknown') return undefined
  const squadSize = replaySquadSize(bytes)
  const rowStart = bytes[4]! >= 3 ? 35 : 23
  const ships = Array.from({ length: squadSize }, (_, slot) => {
    if (bytes[4] < 2) {
      return { primaryWeapon: 0, supportWeapon: null, evolved: [false, false], personality: 'vanguard' }
    }
    const offset = rowStart + slot * 4
    const primaryWeapon = bytes[offset]
    const support = bytes[offset + 1]
    const evolutions = bytes[offset + 2]
    const personality = HANGAR_PERSONALITIES[bytes[offset + 3]]?.[0] ?? 'vanguard'
    const supportWeapon = support === 255 ? null : support
    const fusionId = supportWeapon === null ? null : HANGAR_FUSIONS.findIndex(([, first, second]) =>
      (first === primaryWeapon && second === supportWeapon)
      || (second === primaryWeapon && first === supportWeapon))
    return {
      primaryWeapon,
      supportWeapon,
      evolved: [(evolutions & 1) !== 0, (evolutions & 2) !== 0],
      fusionId: fusionId !== null && fusionId >= 0 ? fusionId : null,
      personality,
    }
  })
  try {
    return validateHangarConfig({ mode, level, seed, squadSize, ships })
  } catch {
    return undefined
  }
}

function modeNameForCode(code: number): HangarConfig['mode'] | 'unknown' {
  switch (code) {
    case 0: return 'campaign'
    case 1: return 'endless'
    case 2: return 'boss-rush'
    case 3: return 'daily'
    default: return 'unknown'
  }
}

export function loadReplayRecords(raw: string | null): ReplayRecord[] {
  if (!raw) return []
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.flatMap(value => {
      try {
        return [validateReplayRecord(value)]
      } catch {
        return []
      }
    }).slice(0, MAX_SAVED_REPLAYS)
  } catch {
    return []
  }
}

function validateReplayRecord(value: unknown): ReplayRecord {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new Error('Replay record must be an object')
  }
  const record = value as Record<string, unknown>
  const shareCode = validateReplayCode(String(record.shareCode ?? ''))
  const seed = normalizeSeed(record.seed)
  const level = integer(record.level, 1, 65_535, 'level')
  const ticks = integer(record.ticks, 0, 10_000_000, 'duration')
  const createdAt = integer(record.createdAt, 0, Number.MAX_SAFE_INTEGER, 'creation time')
  const mode = typeof record.mode === 'string' && record.mode.length <= 32 ? record.mode : 'campaign'
  const id = typeof record.id === 'string' && record.id.length <= 100
    ? record.id
    : `${createdAt}-${seed}-${level}`
  let runConfig: HangarConfig | undefined
  try {
    if (record.runConfig !== undefined) runConfig = validateHangarConfig(record.runConfig)
  } catch {
    // The replay bytes remain usable when optional browser-only run metadata is stale.
  }
  return { id, shareCode, seed, mode, level, ticks, createdAt, runConfig }
}

function integer(value: unknown, minimum: number, maximum: number, label: string): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < minimum || value > maximum) {
    throw new Error(`Replay ${label} is invalid`)
  }
  return value
}

function normalizeSeed(value: unknown): string {
  if (typeof value === 'number' && Number.isSafeInteger(value) && value >= 0) return String(value)
  if (typeof value === 'string' && /^\d{1,20}$/.test(value)) return BigInt(value).toString()
  throw new Error('Replay seed is invalid')
}

export function mountReplayTheatre(root: ParentNode = document): void {
  const list = required<HTMLOListElement>(root, '#replayList')
  const count = required<HTMLElement>(root, '#replayCount')
  const selection = required<HTMLElement>(root, '#replaySelection')
  const seek = required<HTMLInputElement>(root, '#replaySeek')
  const tickReadout = required<HTMLElement>(root, '#replayTick')
  const speed = required<HTMLSelectElement>(root, '#replaySpeed')
  const importCode = required<HTMLTextAreaElement>(root, '#replayImportCode')
  const shareCode = required<HTMLTextAreaElement>(root, '#replayShareCode')
  const importButton = required<HTMLButtonElement>(root, '#replayImport')
  const exportButton = required<HTMLButtonElement>(root, '#replayExport')
  const playButton = required<HTMLButtonElement>(root, '#replayPlay')
  const pauseButton = required<HTMLButtonElement>(root, '#replayPause')
  const ghostButton = required<HTMLButtonElement>(root, '#replayGhost')
  const takeoverButton = required<HTMLButtonElement>(root, '#replayTakeover')
  const notice = required<HTMLElement>(root, '#replayNotice')
  let records = readStoredRecords() ?? []
  let selected: ReplayRecord | null = null
  let ghostEnabled = false

  const sendGhostSelection = (record: ReplayRecord | null): void => {
    window.dispatchEvent(new CustomEvent('starsweep:replay-ghost', {
      detail: record
        ? { shareCode: record.shareCode, runConfig: record.runConfig }
        : { shareCode: '' },
    }))
  }

  const save = (): boolean => {
    try {
      window.localStorage.setItem(REPLAY_STORAGE_KEY, JSON.stringify(records))
      return true
    } catch {
      notice.textContent = 'Browser storage is unavailable. The current replay remains available until this page closes.'
      return false
    }
  }

  const render = (): void => {
    list.replaceChildren()
    count.textContent = `${records.length} / ${MAX_SAVED_REPLAYS}`
    for (const record of records) {
      const item = document.createElement('li')
      const button = document.createElement('button')
      button.type = 'button'
      button.className = 'replay-entry'
      button.setAttribute('aria-pressed', String(selected?.id === record.id))
      const title = document.createElement('strong')
      title.textContent = `${modeName(record.mode)} · L${record.level}`
      const detail = document.createElement('span')
      detail.textContent = `${formatDuration(record.ticks)} · seed ${record.seed}`
      button.append(title, detail)
      button.addEventListener('click', () => select(record))
      item.append(button)
      list.append(item)
    }
    const hasSelection = selected !== null
    selection.textContent = selected ? `${modeName(selected.mode)} · LEVEL ${selected.level} · SEED ${selected.seed}` : 'No replay selected'
    shareCode.value = selected?.shareCode ?? ''
    exportButton.disabled = !hasSelection
    playButton.disabled = !hasSelection
    pauseButton.disabled = !hasSelection
    ghostButton.disabled = !hasSelection
    ghostButton.setAttribute('aria-pressed', String(ghostEnabled && hasSelection))
    ghostButton.textContent = ghostEnabled ? '隐藏轨迹幽灵' : '显示轨迹幽灵'
    seek.disabled = !hasSelection
    takeoverButton.disabled = !hasSelection
    if (!hasSelection) {
      seek.max = '0'
      seek.value = '0'
      tickReadout.textContent = '0 / 0'
      notice.textContent = records.length === 0 ? 'No recorded runs yet.' : 'Choose a run to load its replay controls.'
    }
  }

  const select = (record: ReplayRecord): void => {
    selected = record
    seek.min = '0'
    seek.max = String(record.ticks)
    seek.value = '0'
    tickReadout.textContent = `0 / ${record.ticks}`
    notice.textContent = 'Replay loaded. Start playback to inspect the recording.'
    render()
    window.dispatchEvent(new CustomEvent<ReplayRecord>('starsweep:replay-selected', { detail: record }))
    if (ghostEnabled) sendGhostSelection(record)
  }

  const refreshStoredRecords = (): void => {
    const stored = readStoredRecords()
    // Preserve in-memory recordings only when storage access fails. An empty
    // stored list is a real update when another tab clears the replay archive.
    if (stored === null) return
    records = stored
    if (selected) {
      const previous = selected
      selected = records.find(record => record.id === previous.id) ?? null
      if (!selected) {
        ghostEnabled = false
        sendGhostSelection(null)
      }
    }
    render()
  }

  const add = (detail: ReplayRecordedDetail, selectAfterAdd = true): { record: ReplayRecord; persisted: boolean } => {
    const createdAt = detail.createdAt ?? Date.now()
    const code = validateReplayCode(detail.shareCode)
    const metadata = parseReplayMetadata(code)
    const level = detail.runConfig?.level ?? metadata.level
    const candidate = validateReplayRecord({
      id: `${createdAt}-${metadata.seed}-${level}`,
      shareCode: code,
      seed: metadata.seed,
      mode: typeof detail.mode === 'string' && detail.mode.length <= 32 ? detail.mode : metadata.mode,
      level,
      ticks: metadata.ticks,
      createdAt,
      runConfig: detail.runConfig ?? metadata.runConfig,
    })
    records = [candidate, ...records.filter(record => record.id !== candidate.id)].slice(0, MAX_SAVED_REPLAYS)
    const persisted = save()
    // Live snapshots belong in the archive, but they are not a request to
    // switch the player's active cockpit into replay mode. Explicit imports
    // and clicks still select a replay through the normal `select` path.
    if (selectAfterAdd) {
      select(candidate)
    } else {
      if (selected?.id === candidate.id) selected = candidate
      render()
    }
    notice.textContent = persisted
      ? 'Replay saved to this browser.'
      : 'Replay is available until this page closes; browser storage is unavailable.'
    return { record: candidate, persisted }
  }

  const request = (type: string, detail: Record<string, unknown>): void => {
    if (!selected) {
      notice.textContent = 'Select a recorded run first.'
      return
    }
    notice.textContent = 'Replay command sent to the Rust runtime.'
    window.dispatchEvent(new CustomEvent(type, {
      detail: { shareCode: selected.shareCode, runConfig: selected.runConfig, ...detail },
      cancelable: true,
    }))
  }

  importButton.addEventListener('click', () => {
    try {
      const code = validateReplayCode(importCode.value)
      const metadata = parseReplayMetadata(code)
      const { record, persisted } = add({ shareCode: code, ...metadata, runConfig: metadata.runConfig })
      importCode.value = ''
      notice.textContent = persisted
        ? `Imported replay ${record.id}. Runtime metadata will be used during playback.`
        : `Imported replay ${record.id} for this page only; browser storage is unavailable.`
    } catch (error) {
      notice.textContent = error instanceof Error ? error.message : 'Replay import failed.'
    }
  })

  exportButton.addEventListener('click', () => {
    if (!selected) return
    const download = document.createElement('a')
    const objectUrl = URL.createObjectURL(new Blob([selected.shareCode], { type: 'text/plain' }))
    download.href = objectUrl
    download.download = `starsweep-replay-${selected.seed}-${selected.level}.ssrp.txt`
    download.click()
    window.setTimeout(() => URL.revokeObjectURL(objectUrl), 1_000)
    notice.textContent = 'Replay share code exported.'
  })

  playButton.addEventListener('click', () => request('starsweep:replay-play', { speed: Number(speed.value) }))
  pauseButton.addEventListener('click', () => request('starsweep:replay-pause', {}))
  ghostButton.addEventListener('click', () => {
    if (!selected) return
    ghostEnabled = !ghostEnabled
    sendGhostSelection(ghostEnabled ? selected : null)
    ghostButton.setAttribute('aria-pressed', String(ghostEnabled))
    ghostButton.textContent = ghostEnabled ? '隐藏轨迹幽灵' : '显示轨迹幽灵'
    notice.textContent = ghostEnabled ? '已显示录像轨迹幽灵。' : '已隐藏录像轨迹幽灵。'
  })
  takeoverButton.addEventListener('click', () => request('starsweep:replay-takeover', { tick: Number(seek.value) }))
  seek.addEventListener('change', () => {
    if (!selected) return
    tickReadout.textContent = `${seek.value} / ${selected.ticks}`
    request('starsweep:replay-seek', { tick: Number(seek.value) })
  })
  speed.addEventListener('change', () => request('starsweep:replay-speed', { speed: Number(speed.value) }))

  window.addEventListener('starsweep:replay-recorded', event => {
    try {
      add((event as CustomEvent<ReplayRecordedDetail>).detail, false)
    } catch (error) {
      notice.textContent = error instanceof Error ? error.message : 'Runtime replay could not be saved.'
    }
  })
  window.addEventListener('starsweep:replay-state', event => {
    const state = (event as CustomEvent<ReplayStateDetail>).detail
    if (!state || !selected) return
    const currentTick = Math.max(0, Math.min(selected.ticks, Math.floor(state.tick)))
    const totalTicks = Math.max(0, Math.floor(state.totalTicks))
    seek.max = String(totalTicks)
    seek.value = String(currentTick)
    tickReadout.textContent = `${currentTick} / ${totalTicks}`
    if (state.message) notice.textContent = state.message
    else notice.textContent = state.playing ? 'Replay is playing in the simulation.' : 'Replay is paused.'
  })

  // A pagehide handler can finish persisting the latest snapshot as a
  // navigation starts. Re-read on pageshow (and on another tab's storage
  // update) so the theatre never stays on the stale first-rendered list.
  window.addEventListener('pageshow', refreshStoredRecords)
  window.addEventListener('storage', event => {
    if (event.key === REPLAY_STORAGE_KEY || event.key === null) refreshStoredRecords()
  })

  render()
  if (records.length > 0) notice.textContent = 'Choose a run to load its replay controls.'
}

function readStoredRecords(): ReplayRecord[] | null {
  try {
    return loadReplayRecords(window.localStorage.getItem(REPLAY_STORAGE_KEY))
  } catch {
    return null
  }
}

function modeName(mode: string): string {
  switch (mode) {
    case 'campaign': return 'CAMPAIGN'
    case 'endless': return 'ENDLESS'
    case 'boss-rush': return 'BOSS RUSH'
    case 'daily': return 'DAILY'
    case 'imported': return 'IMPORTED'
    default: return mode.toUpperCase()
  }
}

function formatDuration(ticks: number): string {
  const totalSeconds = Math.floor(ticks / 60)
  const minutes = Math.floor(totalSeconds / 60)
  return `${minutes}:${String(totalSeconds % 60).padStart(2, '0')}`
}

function required<T extends Element>(root: ParentNode, selector: string): T {
  const element = root.querySelector<T>(selector)
  if (!element) throw new Error(`Missing Replay Theatre element ${selector}`)
  return element
}

if (typeof document !== 'undefined') mountReplayTheatre()
