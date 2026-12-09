import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { PeerSignalingWorkflow } from '../web/src/webrtc-ui'
import { WebRtcPeerSession, type WebRtcSessionOptions } from '../web/src/webrtc-session'

describe('cockpit WebRTC signaling controls', () => {
  it('provides visible host and guest offer/answer fields and loads the wiring module', () => {
    const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8')
    for (const id of [
      'peerSignaling', 'peerRole', 'peerStatus', 'peerCreateOffer', 'peerOfferOutput',
      'peerAnswerInput', 'peerAcceptAnswer', 'peerOfferInput', 'peerCreateAnswer', 'peerAnswerOutput',
    ]) {
      expect(html).toContain(`id="${id}"`)
    }
    expect(html).toContain('src="/src/webrtc-ui.ts"')
    expect(html).toContain('data-copy-target="peerOfferOutput"')
    expect(html).toContain('data-copy-target="peerAnswerOutput"')
  })

  it('enforces host and guest roles while completing a manual SDP round trip', async () => {
    const connections: FakePeerConnection[] = []
    const peerFactory = () => {
      const connection = new FakePeerConnection()
      connections.push(connection)
      return connection as unknown as RTCPeerConnection
    }
    const createSession = (options: WebRtcSessionOptions): WebRtcPeerSession => new WebRtcPeerSession({
      ...options,
      createPeerConnection: peerFactory,
      iceServers: [],
    })
    const host = new PeerSignalingWorkflow('host', {}, createSession)
    const guest = new PeerSignalingWorkflow('guest', {}, createSession)

    await expect(guest.createOffer()).rejects.toThrow(/only available to the host/)
    const offer = await host.createOffer()
    expect(offer).toContain('a=offer')
    await expect(host.createAnswer(offer)).rejects.toThrow(/only available to the guest/)
    const answer = await guest.createAnswer(offer)
    expect(answer).toContain('a=answer')
    await expect(guest.acceptAnswer(answer)).rejects.toThrow(/only available to the host/)
    await host.acceptAnswer(answer)
    expect(host.state).toBe('connecting')
    expect(connections).toHaveLength(2)
    expect(connections[1]!.remoteSdp).toContain('a=offer')
    expect(connections[0]!.remoteSdp).toContain('a=answer')

    host.close()
    guest.close()
    expect(host.state).toBe('idle')
  })
})

class FakePeerConnection {
  connectionState: RTCPeerConnectionState = 'new'
  iceConnectionState: RTCIceConnectionState = 'new'
  iceGatheringState: RTCIceGatheringState = 'complete'
  localDescription: RTCSessionDescription | null = null
  remoteSdp = ''
  onconnectionstatechange: ((this: RTCPeerConnection, event: Event) => unknown) | null = null
  oniceconnectionstatechange: ((this: RTCPeerConnection, event: Event) => unknown) | null = null
  ondatachannel: ((this: RTCPeerConnection, event: RTCDataChannelEvent) => unknown) | null = null

  createDataChannel(): RTCDataChannel {
    return {
      binaryType: 'arraybuffer', readyState: 'connecting', bufferedAmount: 0,
      close() {}, send() {},
    } as unknown as RTCDataChannel
  }

  async createOffer(): Promise<RTCSessionDescriptionInit> { return { type: 'offer', sdp: 'v=0\na=offer' } }
  async createAnswer(): Promise<RTCSessionDescriptionInit> { return { type: 'answer', sdp: 'v=0\na=answer' } }
  async setLocalDescription(description?: RTCLocalSessionDescriptionInit): Promise<void> {
    this.localDescription = { type: description?.type ?? 'offer', sdp: description?.sdp ?? '' } as RTCSessionDescription
  }
  async setRemoteDescription(description: RTCSessionDescriptionInit): Promise<void> { this.remoteSdp = description.sdp ?? '' }
  addEventListener(): void {}
  removeEventListener(): void {}
  close(): void { this.connectionState = 'closed' }
}
