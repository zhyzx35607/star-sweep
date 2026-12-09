import { describe, expect, it } from 'vitest'
import {
  decodePeerInputPacket,
  encodePeerInputPacket,
  LOCKSTEP_INPUT_DELAY_TICKS,
  PeerInputTimeline,
  WebRtcPeerSession,
  type PeerInputPacket,
  type PeerSessionState,
} from '../web/src/webrtc-session'

describe('lockstep peer input packets', () => {
  it('round-trips hold, quantized axis, and fixed-point pointer inputs', () => {
    const packets: PeerInputPacket[] = [
      {
        peer: 0,
        tick: 1n,
        sequence: 1,
        checksum: 0x1234_5678_9abc_def0n,
        input: { movement: { kind: 'hold' }, fire: true, overdrive: false, paused: false },
      },
      {
        peer: 1,
        tick: 99n,
        sequence: 42,
        checksum: 7n,
        input: { movement: { kind: 'axis', x: -23170, y: 23170 }, fire: true, overdrive: true, paused: false },
      },
      {
        peer: 0,
        tick: 0xffff_ffff_ffff_ffffn,
        sequence: 0xffff_ffff,
        checksum: 0xffff_ffff_ffff_ffffn,
        input: { movement: { kind: 'pointer', x: 115_200, y: 204_800 }, fire: false, overdrive: false, paused: true },
      },
    ]

    for (const packet of packets) {
      const encoded = encodePeerInputPacket(packet)
      expect(encoded.byteLength).toBe(31)
      expect(decodePeerInputPacket(encoded)).toEqual(packet)
    }
  })

  it('rejects malformed packet lengths, headers, movement values, and flags', () => {
    const valid = encodePeerInputPacket(packet())
    expect(() => decodePeerInputPacket(valid.slice(1))).toThrow(/exactly 31 bytes/)

    const invalidPeer = valid.slice(0)
    new DataView(invalidPeer).setUint8(0, 2)
    expect(() => decodePeerInputPacket(invalidPeer)).toThrow(/header fields/)

    const invalidAxis = valid.slice(0)
    new DataView(invalidAxis).setUint8(21, 1)
    new DataView(invalidAxis).setInt32(22, 32_768, true)
    expect(() => decodePeerInputPacket(invalidAxis)).toThrow(/movement/)

    const invalidAxisMagnitude = valid.slice(0)
    new DataView(invalidAxisMagnitude).setUint8(21, 1)
    new DataView(invalidAxisMagnitude).setInt32(22, 32_767, true)
    new DataView(invalidAxisMagnitude).setInt32(26, 32_767, true)
    expect(() => decodePeerInputPacket(invalidAxisMagnitude)).toThrow(/movement/)

    const invalidFlags = valid.slice(0)
    new DataView(invalidFlags).setUint8(30, 8)
    expect(() => decodePeerInputPacket(invalidFlags)).toThrow(/header fields/)
  })

  it('validates local coordinates and packet sequence before encoding', () => {
    expect(() => encodePeerInputPacket({ ...packet(), tick: 0n })).toThrow(/tick/)
    expect(() => encodePeerInputPacket({ ...packet(), sequence: 0 })).toThrow(/sequence/)
    expect(() => encodePeerInputPacket({
      ...packet(), input: { ...packet().input, movement: { kind: 'axis', x: 32768, y: 0 } },
    })).toThrow(/16-bit/)
    expect(() => encodePeerInputPacket({
      ...packet(), input: { ...packet().input, movement: { kind: 'axis', x: 32767, y: 32767 } },
    })).toThrow(/unit circle/)
    expect(encodePeerInputPacket({
      ...packet(), input: { ...packet().input, movement: { kind: 'axis', x: -32768, y: 0 } },
    })).toBeInstanceOf(ArrayBuffer)
    expect(() => encodePeerInputPacket({
      ...packet(), input: { ...packet().input, movement: { kind: 'pointer', x: 0, y: 2 ** 31 } },
    })).toThrow(/32-bit/)
  })
})

describe('delayed WebRTC lockstep timeline', () => {
  it('primes neutral ticks and applies both peer inputs at the scheduled tick', () => {
    const timeline = new PeerInputTimeline()
    const initialChecksum = 0x1234n
    const localInput = {
      movement: { kind: 'axis' as const, x: 32_767, y: 0 },
      fire: true,
      overdrive: false,
      paused: false,
    }
    const remoteInput = {
      movement: { kind: 'axis' as const, x: -32_767, y: 0 },
      fire: true,
      overdrive: true,
      paused: false,
    }
    timeline.reset(0, 0n, initialChecksum)

    const firstScheduledInput = timeline.scheduleLocalInput(0n, localInput)
    expect(firstScheduledInput.tick).toBe(BigInt(LOCKSTEP_INPUT_DELAY_TICKS))
    expect(firstScheduledInput.checksum).toBe(initialChecksum)
    expect(timeline.frameForTick(1n)).toEqual({
      kind: 'ready',
      inputs: [neutralInput(), neutralInput()],
    })
    expect(timeline.advance(1n, 0x1111n)).toBe(true)

    timeline.scheduleLocalInput(1n, localInput)
    expect(timeline.frameForTick(2n)).toEqual({
      kind: 'ready',
      inputs: [neutralInput(), neutralInput()],
    })
    expect(timeline.advance(2n, 0x2222n)).toBe(true)
    timeline.scheduleLocalInput(2n, localInput)

    expect(timeline.frameForTick(3n)).toEqual({ kind: 'waiting', tick: 3n })
    expect(timeline.receive({
      peer: 1,
      tick: 3n,
      sequence: 1,
      checksum: initialChecksum,
      input: remoteInput,
    })).toBe('accepted')
    expect(timeline.frameForTick(3n)).toEqual({
      kind: 'ready',
      inputs: [localInput, remoteInput],
    })
  })

  it('detects checksums against the state that scheduled each delayed packet', () => {
    const timeline = new PeerInputTimeline()
    timeline.reset(0, 0n, 10n)
    timeline.scheduleLocalInput(0n, neutralInput())
    timeline.advance(1n, 11n)
    timeline.scheduleLocalInput(1n, neutralInput())
    timeline.advance(2n, 12n)
    timeline.scheduleLocalInput(2n, neutralInput())
    timeline.receive({
      peer: 1,
      tick: 3n,
      sequence: 1,
      checksum: 99n,
      input: neutralInput(),
    })

    expect(timeline.frameForTick(3n)).toEqual({ kind: 'checksum-mismatch', tick: 0n })
  })

  it('bounds queued packets to the delayed rollback window and rejects duplicate sequences', () => {
    const timeline = new PeerInputTimeline()
    timeline.reset(0, 0n, 1n)
    const first = {
      peer: 1 as const,
      tick: 16n,
      sequence: 1,
      checksum: 1n,
      input: neutralInput(),
    }
    expect(timeline.receive(first)).toBe('accepted')
    expect(timeline.receive({ ...first, tick: 17n })).toBe('duplicate')
    expect(timeline.receive({ ...first, sequence: 2, tick: 17n })).toBe('out-of-window')
    expect(timeline.bufferedInputCount).toBe(1)

    for (let tick = 1n; tick <= 16n; tick++) timeline.advance(tick, tick)
    expect(timeline.bufferedInputCount).toBe(0)
  })
})

describe('manual WebRTC peer session', () => {
  it('creates an offer, accepts an answer, and exchanges validated input over the ordered data channel', async () => {
    const connections: FakePeerConnection[] = []
    const firstStates: PeerSessionState[] = []
    const secondStates: PeerSessionState[] = []
    const received: PeerInputPacket[] = []
    const options = {
      createPeerConnection: (configuration: RTCConfiguration) => {
        const connection = new FakePeerConnection(configuration)
        connections.push(connection)
        return connection as unknown as RTCPeerConnection
      },
      iceServers: [],
    }
    const offerer = new WebRtcPeerSession({ ...options, onState: state => firstStates.push(state) })
    const offer = await offerer.createOffer()
    expect(offer).toMatch(/^v=0/)
    expect(offerer.state).toBe('waiting-answer')
    expect(connections[0]!.channelOptions).toEqual({ ordered: true })
    expect(connections[0]!.configuration).toEqual({ iceServers: [] })

    const answerer = new WebRtcPeerSession({ ...options, onInput: value => received.push(value), onState: state => secondStates.push(state) })
    const answer = await answerer.createAnswer(offer)
    expect(answer).toMatch(/^v=0/)
    await offerer.acceptAnswer(answer)
    expect(offerer.state).toBe('connected')
    expect(answerer.state).toBe('connected')

    // ICE can report a delayed transient state after the ordered channel has
    // opened. That event must not make an established peer look unconnected.
    connections[0]!.connectionState = 'connecting'
    connections[0]!.onconnectionstatechange?.call(
      connections[0] as unknown as RTCPeerConnection,
      new Event('connectionstatechange'),
    )
    expect(offerer.state).toBe('connected')

    const sent = offerer.send({
      peer: 0,
      tick: 17n,
      checksum: 0xfeedn,
      input: { movement: { kind: 'axis', x: 12_000, y: -8_000 }, fire: true, overdrive: false, paused: false },
    })
    expect(sent.sequence).toBe(1)
    expect(received).toEqual([sent])
    const next = offerer.send({ ...sent, sequence: undefined })
    expect(next.sequence).toBe(2)
    expect(received).toEqual([sent, next])
    expect(firstStates).toContain('waiting-answer')
    expect(secondStates).toContain('gathering')
    expect(secondStates).toContain('connected')

    offerer.close()
    expect(offerer.state).toBe('closed')
    expect(connections[0]!.closed).toBe(true)
  })

  it('restores the connected state after a transient ICE disconnection', async () => {
    const connection = new FakePeerConnection({ iceServers: [] })
    const states: PeerSessionState[] = []
    const session = new WebRtcPeerSession({
      createPeerConnection: () => connection as unknown as RTCPeerConnection,
      onState: state => states.push(state),
      iceServers: [],
    })

    const offer = await session.createOffer()
    const answererConnection = new FakePeerConnection({ iceServers: [] })
    const answerer = new WebRtcPeerSession({
      createPeerConnection: () => answererConnection as unknown as RTCPeerConnection,
      iceServers: [],
    })
    await answerer.createAnswer(offer)
    await session.acceptAnswer('v=0\na=answer')

    connection.connectionState = 'disconnected'
    connection.iceConnectionState = 'disconnected'
    connection.onconnectionstatechange?.call(
      connection as unknown as RTCPeerConnection,
      new Event('connectionstatechange'),
    )
    expect(session.state).toBe('disconnected')
    expect(() => session.send({ peer: 0, tick: 1n, checksum: 0n, input: neutralInput() })).toThrow(/not connected/)

    connection.connectionState = 'connected'
    connection.iceConnectionState = 'connected'
    connection.onconnectionstatechange?.call(
      connection as unknown as RTCPeerConnection,
      new Event('connectionstatechange'),
    )
    expect(session.state).toBe('connected')
    expect(states).toContain('disconnected')
    expect(states.at(-1)).toBe('connected')
    expect(session.send({ peer: 0, tick: 1n, checksum: 0n, input: neutralInput() }).sequence).toBe(1)

    session.close()
    answerer.close()
  })

  it('ignores queued channel events after the session closes', async () => {
    const errors: Error[] = []
    const received: PeerInputPacket[] = []
    const connection = new FakePeerConnection({ iceServers: [] })
    const session = new WebRtcPeerSession({
      createPeerConnection: () => connection as unknown as RTCPeerConnection,
      onError: error => errors.push(error),
      onInput: value => received.push(value),
      iceServers: [],
    })
    await session.createOffer()
    const channel = connection.createdChannel!
    session.close()

    channel.open()
    channel.onerror?.call(channel as unknown as RTCDataChannel, new Event('error'))
    channel.receive(encodePeerInputPacket(packet()))

    expect(session.state).toBe('closed')
    expect(errors).toEqual([])
    expect(received).toEqual([])
  })

  it('rejects invalid SDP and input messages and reports malformed channel data', async () => {
    const errors: Error[] = []
    const connection = new FakePeerConnection({ iceServers: [] })
    const session = new WebRtcPeerSession({
      createPeerConnection: () => connection as unknown as RTCPeerConnection,
      onError: error => errors.push(error),
      iceServers: [],
    })
    await expect(session.createAnswer('not sdp')).rejects.toThrow(/valid WebRTC SDP/)
    expect(session.state).toBe('idle')
    expect(() => session.send({ peer: 0, tick: 1n, checksum: 0n, input: packet().input })).toThrow(/not connected/)

    await session.createOffer()
    const channel = connection.createdChannel!
    expect(channel.onmessage).toBeTypeOf('function')
    channel.open()
    channel.receive(new ArrayBuffer(3))
    expect(errors.map(error => error.message)).toEqual(['Peer input packet must contain exactly 31 bytes'])
    expect(session.state).toBe('connected')
    channel.bufferedAmount = 256 * 1024 + 1
    expect(() => session.send({ peer: 0, tick: 1n, checksum: 0n, input: packet().input })).toThrow(/congested/)
    session.close()
  })

  it('bounds SDP payload size and rejects reuse of an initialized signaling session', async () => {
    const connection = new FakePeerConnection({ iceServers: [] })
    const session = new WebRtcPeerSession({
      createPeerConnection: () => connection as unknown as RTCPeerConnection,
      iceServers: [],
    })
    await session.createOffer()
    await expect(session.createOffer()).rejects.toThrow(/initialized once/)
    await expect(session.acceptAnswer(`v=0${'x'.repeat(128 * 1024)}`)).rejects.toThrow(/valid WebRTC SDP/)
    session.close()
  })
})

function packet(): PeerInputPacket {
  return {
    peer: 0,
    tick: 1n,
    sequence: 1,
    checksum: 0n,
    input: { movement: { kind: 'hold' }, fire: false, overdrive: false, paused: false },
  }
}

function neutralInput(): PeerInputPacket['input'] {
  return { movement: { kind: 'hold' }, fire: false, overdrive: false, paused: false }
}

class FakeDataChannel {
  readyState: RTCDataChannelState = 'connecting'
  bufferedAmount = 0
  binaryType: BinaryType = 'blob'
  onopen: ((this: RTCDataChannel, event: Event) => unknown) | null = null
  onclose: ((this: RTCDataChannel, event: Event) => unknown) | null = null
  onerror: ((this: RTCDataChannel, event: Event) => unknown) | null = null
  onmessage: ((this: RTCDataChannel, event: MessageEvent) => unknown) | null = null
  partner: FakeDataChannel | null = null

  send(data: ArrayBuffer): void {
    if (this.readyState !== 'open') throw new Error('channel not open')
    this.partner?.onmessage?.call(this.partner as unknown as RTCDataChannel, { data } as MessageEvent)
  }

  close(): void {
    this.readyState = 'closed'
    this.onclose?.call(this as unknown as RTCDataChannel, new Event('close'))
  }

  open(): void {
    if (this.readyState === 'open') return
    this.readyState = 'open'
    this.onopen?.call(this as unknown as RTCDataChannel, new Event('open'))
    this.partner?.open()
  }

  receive(data: ArrayBuffer): void {
    this.onmessage?.call(this as unknown as RTCDataChannel, { data } as MessageEvent)
  }
}

class FakePeerConnection {
  static pendingChannel: FakeDataChannel | null = null

  connectionState: RTCPeerConnectionState = 'new'
  iceConnectionState: RTCIceConnectionState = 'new'
  iceGatheringState: RTCIceGatheringState = 'complete'
  localDescription: RTCSessionDescription | null = null
  configuration: RTCConfiguration
  channelOptions: RTCDataChannelInit | undefined
  createdChannel: FakeDataChannel | null = null
  closed = false
  onconnectionstatechange: ((this: RTCPeerConnection, event: Event) => unknown) | null = null
  oniceconnectionstatechange: ((this: RTCPeerConnection, event: Event) => unknown) | null = null
  ondatachannel: ((this: RTCPeerConnection, event: RTCDataChannelEvent) => unknown) | null = null

  constructor(configuration: RTCConfiguration) {
    this.configuration = configuration
  }

  createDataChannel(_label: string, options?: RTCDataChannelInit): RTCDataChannel {
    const channel = new FakeDataChannel()
    this.createdChannel = channel
    this.channelOptions = options
    FakePeerConnection.pendingChannel = channel
    return channel as unknown as RTCDataChannel
  }

  async createOffer(): Promise<RTCSessionDescriptionInit> {
    return { type: 'offer', sdp: 'v=0\no=starsweep-offer' }
  }

  async createAnswer(): Promise<RTCSessionDescriptionInit> {
    return { type: 'answer', sdp: 'v=0\no=starsweep-answer' }
  }

  async setLocalDescription(description?: RTCSessionDescriptionInit): Promise<void> {
    this.localDescription = description as RTCSessionDescription
  }

  async setRemoteDescription(description: RTCSessionDescriptionInit): Promise<void> {
    if (description.type === 'offer') {
      const remote = new FakeDataChannel()
      remote.partner = FakePeerConnection.pendingChannel
      if (FakePeerConnection.pendingChannel) FakePeerConnection.pendingChannel.partner = remote
      this.createdChannel = remote
      this.ondatachannel?.call(this as unknown as RTCPeerConnection, { channel: remote } as RTCDataChannelEvent)
    } else {
      this.connectionState = 'connected'
      this.iceConnectionState = 'connected'
      FakePeerConnection.pendingChannel?.open()
      this.createdChannel?.open()
      this.onconnectionstatechange?.call(this as unknown as RTCPeerConnection, new Event('connectionstatechange'))
    }
  }

  close(): void {
    this.closed = true
    this.connectionState = 'closed'
  }

  addEventListener(): void {}
  removeEventListener(): void {}
}
