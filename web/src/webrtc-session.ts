export type PeerId = 0 | 1

export type PeerMovement =
  | { kind: 'hold' }
  | { kind: 'axis'; x: number; y: number }
  | { kind: 'pointer'; x: number; y: number }

export interface PeerInput {
  movement: PeerMovement
  fire: boolean
  overdrive: boolean
  paused: boolean
}

/** Wire shape shared with starsweep_replay::InputPacket. */
export interface PeerInputPacket {
  peer: PeerId
  tick: bigint
  sequence: number
  checksum: bigint
  input: PeerInput
}

export type PeerSessionState =
  | 'idle'
  | 'gathering'
  | 'waiting-answer'
  | 'connecting'
  | 'connected'
  | 'disconnected'
  | 'failed'
  | 'closed'

export interface WebRtcSessionOptions {
  onState?: (state: PeerSessionState) => void
  onInput?: (packet: PeerInputPacket) => void
  onError?: (error: Error) => void
  createPeerConnection?: (configuration: RTCConfiguration) => RTCPeerConnection
  iceServers?: RTCIceServer[]
  iceGatheringTimeoutMs?: number
}

const INPUT_PACKET_BYTES = 31
const MAX_AXIS_MAGNITUDE_SQUARED = 32_768 * 32_768
export const LOCKSTEP_INPUT_DELAY_TICKS = 3
export const LOCKSTEP_ROLLBACK_FRAMES = 12
const LOCKSTEP_HISTORY_TICKS = LOCKSTEP_INPUT_DELAY_TICKS + LOCKSTEP_ROLLBACK_FRAMES + 1
const MAX_SDP_BYTES = 128 * 1024
const MAX_BUFFERED_BYTES = 256 * 1024
const DEFAULT_ICE_GATHERING_TIMEOUT_MS = 20_000

/** Encodes the replay crate's fixed-width, little-endian 31-byte input packet. */
export function encodePeerInputPacket(packet: PeerInputPacket): ArrayBuffer {
  validatePacket(packet)
  const bytes = new ArrayBuffer(INPUT_PACKET_BYTES)
  const view = new DataView(bytes)
  view.setUint8(0, packet.peer)
  view.setBigUint64(1, packet.tick, true)
  view.setUint32(9, packet.sequence, true)
  view.setBigUint64(13, packet.checksum, true)

  const movement = packet.input.movement
  if (movement.kind === 'hold') {
    view.setUint8(21, 0)
    view.setInt32(22, 0, true)
    view.setInt32(26, 0, true)
  } else if (movement.kind === 'axis') {
    view.setUint8(21, 1)
    view.setInt32(22, movement.x, true)
    view.setInt32(26, movement.y, true)
  } else {
    view.setUint8(21, 2)
    view.setInt32(22, movement.x, true)
    view.setInt32(26, movement.y, true)
  }
  view.setUint8(30, Number(packet.input.fire) | (Number(packet.input.overdrive) << 1) | (Number(packet.input.paused) << 2))
  return bytes
}

/** Decodes and validates one binary packet received over the ordered RTC channel. */
export function decodePeerInputPacket(value: ArrayBuffer | ArrayBufferView): PeerInputPacket {
  const bytes = value instanceof ArrayBuffer
    ? new Uint8Array(value)
    : new Uint8Array(value.buffer, value.byteOffset, value.byteLength)
  if (bytes.byteLength !== INPUT_PACKET_BYTES) throw new Error('Peer input packet must contain exactly 31 bytes')
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const peer = view.getUint8(0)
  const tick = view.getBigUint64(1, true)
  const sequence = view.getUint32(9, true)
  const checksum = view.getBigUint64(13, true)
  const kind = view.getUint8(21)
  const x = view.getInt32(22, true)
  const y = view.getInt32(26, true)
  const flags = view.getUint8(30)
  if (peer > 1 || tick === 0n || sequence === 0 || (flags & ~0b111) !== 0) {
    throw new Error('Peer input packet contains invalid header fields')
  }

  let movement: PeerMovement
  if (kind === 0 && x === 0 && y === 0) movement = { kind: 'hold' }
  else if (
    kind === 1
    && x >= -32768 && x <= 32767
    && y >= -32768 && y <= 32767
    && x * x + y * y <= MAX_AXIS_MAGNITUDE_SQUARED
  ) {
    movement = { kind: 'axis', x, y }
  } else if (kind === 2) movement = { kind: 'pointer', x, y }
  else throw new Error('Peer input packet contains invalid movement data')

  return {
    peer: peer as PeerId,
    tick,
    sequence,
    checksum,
    input: {
      movement,
      fire: (flags & 1) !== 0,
      overdrive: (flags & 2) !== 0,
      paused: (flags & 4) !== 0,
    },
  }
}

/** Manual SDP signaling and ordered reliable input transport for browser P2P co-op. */
export class WebRtcPeerSession {
  private peerConnection: RTCPeerConnection | null = null
  private dataChannel: RTCDataChannel | null = null
  private readonly onStateChanged?: WebRtcSessionOptions['onState']
  private readonly onInputReceived?: WebRtcSessionOptions['onInput']
  private readonly onError?: WebRtcSessionOptions['onError']
  private readonly createPeerConnection: NonNullable<WebRtcSessionOptions['createPeerConnection']>
  private readonly iceServers: RTCIceServer[]
  private readonly iceGatheringTimeoutMs: number
  private stateValue: PeerSessionState = 'idle'
  private sequence = 0

  constructor(options: WebRtcSessionOptions = {}) {
    this.onStateChanged = options.onState
    this.onInputReceived = options.onInput
    this.onError = options.onError
    this.createPeerConnection = options.createPeerConnection
      ?? (configuration => new RTCPeerConnection(configuration))
    this.iceServers = options.iceServers ?? [{ urls: 'stun:stun.l.google.com:19302' }]
    this.iceGatheringTimeoutMs = options.iceGatheringTimeoutMs ?? DEFAULT_ICE_GATHERING_TIMEOUT_MS
  }

  get state(): PeerSessionState {
    return this.stateValue
  }

  /** Creates a reliable ordered DataChannel and returns a fully gathered SDP offer. */
  async createOffer(): Promise<string> {
    this.requireIdle()
    const connection = this.createConnection()
    const channel = connection.createDataChannel('starsweep-lockstep', { ordered: true })
    this.attachChannel(channel)
    this.setState('gathering')
    const offer = await connection.createOffer()
    await connection.setLocalDescription(offer)
    const sdp = await this.waitForGatheredSdp(connection)
    this.setState('waiting-answer')
    return sdp
  }

  /** Accepts a pasted SDP offer and returns a fully gathered SDP answer. */
  async createAnswer(offerSdp: string): Promise<string> {
    this.requireIdle()
    const sdp = validateSdp(offerSdp)
    const connection = this.createConnection()
    connection.ondatachannel = event => this.attachChannel(event.channel)
    this.setState('connecting')
    await connection.setRemoteDescription({ type: 'offer', sdp })
    const answer = await connection.createAnswer()
    this.setState('gathering')
    await connection.setLocalDescription(answer)
    return this.waitForGatheredSdp(connection)
  }

  /** Completes an offerer's setup with the answer copied by its peer. */
  async acceptAnswer(answerSdp: string): Promise<void> {
    const connection = this.requireConnection('waiting-answer')
    await connection.setRemoteDescription({ type: 'answer', sdp: validateSdp(answerSdp) })
    if (this.stateValue !== 'connected') this.setState('connecting')
  }

  send(packet: Omit<PeerInputPacket, 'sequence'>): PeerInputPacket {
    const channel = this.dataChannel
    if (this.stateValue !== 'connected' || !channel || channel.readyState !== 'open') {
      throw new Error('Peer data channel is not connected')
    }
    if (channel.bufferedAmount > MAX_BUFFERED_BYTES) throw new Error('Peer input channel is congested')
    const completePacket: PeerInputPacket = { ...packet, sequence: this.nextSequence() }
    channel.send(encodePeerInputPacket(completePacket))
    return completePacket
  }

  close(): void {
    if (this.stateValue === 'closed') return
    this.setState('closed')
    this.dataChannel?.close()
    this.peerConnection?.close()
    this.dataChannel = null
    this.peerConnection = null
  }

  private createConnection(): RTCPeerConnection {
    const connection = this.createPeerConnection({ iceServers: this.iceServers })
    this.peerConnection = connection
    connection.onconnectionstatechange = () => this.readConnectionState(connection)
    connection.oniceconnectionstatechange = () => this.readConnectionState(connection)
    return connection
  }

  private attachChannel(channel: RTCDataChannel): void {
    channel.binaryType = 'arraybuffer'
    this.dataChannel = channel
    channel.onopen = () => {
      if (this.dataChannel === channel && this.stateValue !== 'closed') this.setState('connected')
    }
    channel.onclose = () => {
      if (this.dataChannel === channel && this.stateValue !== 'closed') this.setState('disconnected')
    }
    channel.onerror = event => {
      if (this.dataChannel !== channel || this.stateValue === 'closed') return
      this.setState('failed')
      this.reportError(new Error(`Peer data channel failed: ${event.type}`))
    }
    channel.onmessage = event => {
      if (this.dataChannel !== channel || this.stateValue === 'closed') return
      try {
        if (!(event.data instanceof ArrayBuffer) && !ArrayBuffer.isView(event.data)) {
          throw new Error('Peer sent a non-binary input packet')
        }
        const packet = decodePeerInputPacket(event.data)
        this.onInputReceived?.(packet)
      } catch (error) {
        this.reportError(toError(error))
      }
    }
  }

  private readConnectionState(connection: RTCPeerConnection): void {
    if (connection !== this.peerConnection || this.stateValue === 'closed') return
    if (connection.connectionState === 'failed' || connection.iceConnectionState === 'failed') {
      this.setState('failed')
      this.reportError(new Error('Peer connection failed'))
      return
    }
    if (connection.connectionState === 'disconnected' || connection.iceConnectionState === 'disconnected') {
      this.setState('disconnected')
      return
    }
    // A data channel can open before RTCPeerConnection reports its final
    // aggregate state. Once it is open, a late "connecting" event must not
    // downgrade the session back to a setup state.
    if (this.dataChannel?.readyState === 'open') {
      this.setState('connected')
      return
    }
    if (connection.connectionState === 'connecting' || connection.iceConnectionState === 'checking') {
      this.setState('connecting')
    }
  }

  private async waitForGatheredSdp(connection: RTCPeerConnection): Promise<string> {
    if (connection.iceGatheringState !== 'complete') {
      this.setState('gathering')
      await new Promise<void>((resolve, reject) => {
        const timeout = globalThis.setTimeout(() => {
          connection.removeEventListener('icegatheringstatechange', onGatheringChange)
          const sdp = connection.localDescription?.sdp
          if (sdp && /a=candidate:[^\r\n]+ typ host(?:\s|$)/m.test(sdp)) {
            resolve()
          } else {
            reject(new Error('ICE candidate gathering timed out before a host candidate was available'))
          }
        }, this.iceGatheringTimeoutMs)
        const onGatheringChange = (): void => {
          if (connection.iceGatheringState !== 'complete') return
          globalThis.clearTimeout(timeout)
          connection.removeEventListener('icegatheringstatechange', onGatheringChange)
          resolve()
        }
        connection.addEventListener('icegatheringstatechange', onGatheringChange)
        onGatheringChange()
      })
    }
    const sdp = connection.localDescription?.sdp
    if (!sdp) throw new Error('Peer connection did not produce a local SDP description')
    return sdp
  }

  private requireIdle(): void {
    if (this.stateValue !== 'idle') throw new Error('Peer session can only be initialized once')
  }

  private requireConnection(expected: PeerSessionState): RTCPeerConnection {
    if (this.stateValue !== expected || !this.peerConnection) {
      throw new Error(`Peer session must be in the ${expected} state`)
    }
    return this.peerConnection
  }

  private nextSequence(): number {
    if (this.sequence >= 0xffff_ffff) throw new Error('Peer input sequence space is exhausted')
    this.sequence++
    return this.sequence
  }

  private setState(state: PeerSessionState): void {
    if (this.stateValue === 'closed') return
    if (this.stateValue === state) return
    this.stateValue = state
    this.onStateChanged?.(state)
  }

  private reportError(error: Error): void {
    this.onError?.(error)
  }
}

export type PeerFrameResult =
  | { kind: 'ready'; inputs: readonly [PeerInput, PeerInput] }
  | { kind: 'waiting'; tick: bigint }
  | { kind: 'checksum-mismatch'; tick: bigint }
  | { kind: 'history-missing'; tick: bigint }

export type PeerPacketResult = 'accepted' | 'duplicate' | 'stale' | 'out-of-window' | 'sequence'

/**
 * Bounded input-delay timeline matching the Rust lockstep default of three
 * frames. Missing input stops advancement, so no simulated frame needs rollback.
 */
export class PeerInputTimeline {
  private localPeer: PeerId | null = null
  private initialTick = 0n
  private currentTick = 0n
  private lastRemoteSequence = 0
  private readonly localInputs = new Map<bigint, PeerInput>()
  private readonly remoteInputs = new Map<bigint, PeerInputPacket>()
  private readonly checksums = new Map<bigint, bigint>()

  reset(localPeer: PeerId, tick: bigint, checksum: bigint): void {
    this.localPeer = localPeer
    this.initialTick = tick
    this.currentTick = tick
    this.lastRemoteSequence = 0
    this.localInputs.clear()
    this.remoteInputs.clear()
    this.checksums.clear()
    this.checksums.set(tick, checksum)
  }

  clear(): void {
    this.localPeer = null
    this.initialTick = 0n
    this.currentTick = 0n
    this.lastRemoteSequence = 0
    this.localInputs.clear()
    this.remoteInputs.clear()
    this.checksums.clear()
  }

  scheduleLocalInput(tick: bigint, input: PeerInput): Omit<PeerInputPacket, 'sequence'> {
    const peer = this.localPeer
    if (peer === null) throw new Error('Peer input timeline has not been initialized')
    if (tick !== this.currentTick) throw new Error('Local input must be scheduled from the current simulation tick')
    const targetTick = tick + BigInt(LOCKSTEP_INPUT_DELAY_TICKS)
    const scheduled = this.localInputs.get(targetTick)
    if (scheduled) {
      return { peer, tick: targetTick, checksum: this.checksums.get(tick) ?? 0n, input: scheduled }
    }
    const checksum = this.checksums.get(tick)
    if (checksum === undefined) throw new Error(`State checksum for tick ${tick.toString()} is unavailable`)
    this.localInputs.set(targetTick, input)
    return { peer, tick: targetTick, checksum, input }
  }

  receive(packet: PeerInputPacket): PeerPacketResult {
    if (this.localPeer === null) return 'out-of-window'
    if (packet.peer === this.localPeer) return 'sequence'
    if (packet.sequence <= this.lastRemoteSequence) return 'duplicate'
    if (this.remoteInputs.has(packet.tick)) return 'duplicate'
    if (packet.tick <= this.currentTick) return 'stale'

    const earliestUsefulTick = this.initialTick + BigInt(LOCKSTEP_INPUT_DELAY_TICKS)
    const latestAllowedTick = this.currentTick + BigInt(LOCKSTEP_HISTORY_TICKS)
    if (packet.tick < earliestUsefulTick || packet.tick > latestAllowedTick) return 'out-of-window'

    this.lastRemoteSequence = packet.sequence
    this.remoteInputs.set(packet.tick, packet)
    return 'accepted'
  }

  frameForTick(tick: bigint): PeerFrameResult {
    const localPeer = this.localPeer
    if (localPeer === null) return { kind: 'waiting', tick }
    if (tick < this.initialTick + BigInt(LOCKSTEP_INPUT_DELAY_TICKS)) {
      return { kind: 'ready', inputs: [neutralPeerInput(), neutralPeerInput()] }
    }

    const localInput = this.localInputs.get(tick)
    const remotePacket = this.remoteInputs.get(tick)
    if (!localInput || !remotePacket) return { kind: 'waiting', tick }

    const checksumTick = tick - BigInt(LOCKSTEP_INPUT_DELAY_TICKS)
    const expectedChecksum = this.checksums.get(checksumTick)
    if (expectedChecksum === undefined) return { kind: 'history-missing', tick: checksumTick }
    if (remotePacket.checksum !== expectedChecksum) return { kind: 'checksum-mismatch', tick: checksumTick }

    this.localInputs.delete(tick)
    this.remoteInputs.delete(tick)
    const inputs: [PeerInput, PeerInput] = [neutralPeerInput(), neutralPeerInput()]
    inputs[localPeer] = localInput
    inputs[localPeer === 0 ? 1 : 0] = remotePacket.input
    return { kind: 'ready', inputs }
  }

  advance(tick: bigint, checksum: bigint): boolean {
    if (this.localPeer === null || tick !== this.currentTick + 1n) return false
    this.currentTick = tick
    this.checksums.set(tick, checksum)
    this.prune()
    return true
  }

  get bufferedInputCount(): number {
    return this.localInputs.size + this.remoteInputs.size
  }

  private prune(): void {
    const oldestTick = this.currentTick - BigInt(LOCKSTEP_HISTORY_TICKS)
    for (const tick of this.checksums.keys()) {
      if (tick < oldestTick) this.checksums.delete(tick)
    }
    for (const tick of this.localInputs.keys()) {
      if (tick <= this.currentTick || tick > this.currentTick + BigInt(LOCKSTEP_HISTORY_TICKS)) {
        this.localInputs.delete(tick)
      }
    }
    for (const tick of this.remoteInputs.keys()) {
      if (tick <= this.currentTick || tick > this.currentTick + BigInt(LOCKSTEP_HISTORY_TICKS)) {
        this.remoteInputs.delete(tick)
      }
    }
  }
}

function neutralPeerInput(): PeerInput {
  return { movement: { kind: 'hold' }, fire: false, overdrive: false, paused: false }
}

function validateSdp(value: string): string {
  if (typeof value !== 'string' || value.length === 0 || value.length > MAX_SDP_BYTES || !value.startsWith('v=0')) {
    throw new Error('Paste a valid WebRTC SDP offer or answer')
  }
  return value
}

function validatePacket(packet: PeerInputPacket): void {
  if (packet.peer !== 0 && packet.peer !== 1) throw new Error('Peer id must be 0 or 1')
  if (packet.tick < 1n || packet.tick > 0xffff_ffff_ffff_ffffn) throw new Error('Peer input tick is out of range')
  if (!Number.isInteger(packet.sequence) || packet.sequence < 1 || packet.sequence > 0xffff_ffff) {
    throw new Error('Peer input sequence is out of range')
  }
  if (packet.checksum < 0n || packet.checksum > 0xffff_ffff_ffff_ffffn) throw new Error('Peer input checksum is out of range')
  const movement = packet.input.movement
  if (movement.kind === 'axis') {
    for (const coordinate of [movement.x, movement.y]) {
      if (!Number.isInteger(coordinate) || coordinate < -32768 || coordinate > 32767) {
        throw new Error('Peer axis input must use signed 16-bit coordinates')
      }
    }
    if (movement.x * movement.x + movement.y * movement.y > MAX_AXIS_MAGNITUDE_SQUARED) {
      throw new Error('Peer axis input must lie within the unit circle')
    }
  } else if (movement.kind === 'pointer') {
    for (const coordinate of [movement.x, movement.y]) {
      if (!Number.isInteger(coordinate) || coordinate < -2147483648 || coordinate > 2147483647) {
        throw new Error('Peer pointer input must use signed 32-bit coordinates')
      }
    }
  } else if (movement.kind !== 'hold') {
    throw new Error('Peer input contains an unsupported movement type')
  }
  for (const flag of [packet.input.fire, packet.input.overdrive, packet.input.paused]) {
    if (typeof flag !== 'boolean') throw new Error('Peer input flags must be boolean values')
  }
}

function toError(value: unknown): Error {
  return value instanceof Error ? value : new Error(String(value))
}
