import {
  WebRtcPeerSession,
  type PeerInputPacket,
  type PeerSessionState,
  type WebRtcSessionOptions,
} from './webrtc-session'

export type PeerRole = 'host' | 'guest'

export interface PeerSignalingCallbacks {
  onState?: (state: PeerSessionState) => void
  onInput?: (packet: PeerInputPacket) => void
  onError?: (error: Error) => void
}

export type PeerSessionFactory = (options: WebRtcSessionOptions) => WebRtcPeerSession

/** Role-aware manual SDP workflow used by the cockpit controls and tests. */
export class PeerSignalingWorkflow {
  private session: WebRtcPeerSession | null = null

  constructor(
    readonly role: PeerRole,
    private readonly callbacks: PeerSignalingCallbacks = {},
    private readonly createSession: PeerSessionFactory = options => new WebRtcPeerSession(options),
  ) {}

  get state(): PeerSessionState {
    return this.session?.state ?? 'idle'
  }

  async createOffer(): Promise<string> {
    this.requireRole('host')
    this.replaceSession()
    this.session = this.newSession()
    return this.session.createOffer()
  }

  async createAnswer(offer: string): Promise<string> {
    this.requireRole('guest')
    this.replaceSession()
    this.session = this.newSession()
    return this.session.createAnswer(offer)
  }

  async acceptAnswer(answer: string): Promise<void> {
    this.requireRole('host')
    if (!this.session) throw new Error('Create an offer before accepting an answer')
    await this.session.acceptAnswer(answer)
  }

  send(packet: Omit<PeerInputPacket, 'sequence'>): PeerInputPacket {
    if (!this.session) throw new Error('Start WebRTC signaling before sending input')
    return this.session.send(packet)
  }

  close(): void {
    this.session?.close()
    this.session = null
  }

  private newSession(): WebRtcPeerSession {
    return this.createSession({
      onState: state => this.callbacks.onState?.(state),
      onInput: packet => this.callbacks.onInput?.(packet),
      onError: error => this.callbacks.onError?.(error),
    })
  }

  private replaceSession(): void {
    this.session?.close()
    this.session = null
  }

  private requireRole(expected: PeerRole): void {
    if (this.role !== expected) throw new Error(`This signaling action is only available to the ${expected}`)
  }
}

const stateLabels: Record<PeerSessionState, string> = {
  idle: '未连接',
  gathering: '正在收集 ICE 网络候选…',
  'waiting-answer': '邀请已生成 · 等待队友应答',
  connecting: '正在建立连接…',
  connected: '已连接 · 实时协作就绪',
  disconnected: '连接中断 · 正在等待恢复',
  failed: '连接失败',
  closed: '连接已关闭',
}

/** Wires the manual offer/answer exchange into the visible hangar controls. */
export function mountPeerSignaling(root: ParentNode = document): void {
  const enabled = required<HTMLInputElement>(root, '#peerCoop')
  const panel = required<HTMLDetailsElement>(root, '#peerSignaling')
  const roleInput = required<HTMLSelectElement>(root, '#peerRole')
  const hostControls = required<HTMLElement>(root, '#peerHostControls')
  const guestControls = required<HTMLElement>(root, '#peerGuestControls')
  const status = required<HTMLElement>(root, '#peerStatus')
  const notice = required<HTMLElement>(root, '#peerNotice')
  const offerOutput = required<HTMLTextAreaElement>(root, '#peerOfferOutput')
  const answerInput = required<HTMLTextAreaElement>(root, '#peerAnswerInput')
  const offerInput = required<HTMLTextAreaElement>(root, '#peerOfferInput')
  const answerOutput = required<HTMLTextAreaElement>(root, '#peerAnswerOutput')
  const createOffer = required<HTMLButtonElement>(root, '#peerCreateOffer')
  const acceptAnswer = required<HTMLButtonElement>(root, '#peerAcceptAnswer')
  const createAnswer = required<HTMLButtonElement>(root, '#peerCreateAnswer')
  const close = required<HTMLButtonElement>(root, '#peerClose')

  let workflow: PeerSignalingWorkflow | null = null
  const setNotice = (message: string): void => { notice.textContent = message }
  const role = (): PeerRole => roleInput.value === 'guest' ? 'guest' : 'host'
  const updateRole = (): void => {
    const guest = role() === 'guest'
    hostControls.hidden = guest
    guestControls.hidden = !guest
    workflow?.close()
    workflow = null
    status.textContent = stateLabels.idle
    offerOutput.value = ''
    answerInput.value = ''
    offerInput.value = ''
    answerOutput.value = ''
    setNotice(guest
      ? '队友模式：粘贴房主邀请，生成应答后将代码发回房主。'
      : '房主模式：生成邀请，发给队友，再粘贴队友返回的应答。')
  }

  const getWorkflow = (): PeerSignalingWorkflow => {
    if (!workflow) {
      workflow = new PeerSignalingWorkflow(role(), {
        onState: state => { status.textContent = stateLabels[state] },
        onInput: packet => {
          window.dispatchEvent(new CustomEvent<PeerInputPacket>('starsweep:peer-input', { detail: packet }))
        },
        onError: error => setNotice(error.message),
      })
    }
    return workflow
  }

  enabled.addEventListener('change', () => {
    panel.hidden = !enabled.checked
    panel.open = enabled.checked
    if (!enabled.checked) {
      workflow?.close()
      workflow = null
      status.textContent = stateLabels.closed
      setNotice('P2P 协作已关闭。')
    } else {
      status.textContent = stateLabels.idle
      setNotice('选择房主或队友角色，然后按步骤交换连接代码。')
    }
  })
  roleInput.addEventListener('change', updateRole)
  createOffer.addEventListener('click', () => {
    void getWorkflow().createOffer().then(offer => {
      offerOutput.value = offer
      setNotice('邀请已生成。复制完整代码发送给队友，并等待对方返回应答。')
    }).catch(error => setNotice(errorMessage(error)))
  })
  acceptAnswer.addEventListener('click', () => {
    void getWorkflow().acceptAnswer(answerInput.value).then(() => {
      setNotice('应答已提交。等待数据通道连接后即可开始远程协作。')
    }).catch(error => setNotice(errorMessage(error)))
  })
  createAnswer.addEventListener('click', () => {
    void getWorkflow().createAnswer(offerInput.value).then(answer => {
      answerOutput.value = answer
      setNotice('应答已生成。复制完整代码发回房主，并等待连接完成。')
    }).catch(error => setNotice(errorMessage(error)))
  })
  close.addEventListener('click', () => {
    workflow?.close()
    workflow = null
    status.textContent = stateLabels.closed
    setNotice('连接已关闭。重新生成邀请或切换角色即可再次连接。')
  })
  for (const button of root.querySelectorAll<HTMLButtonElement>('[data-copy-target]')) {
    button.addEventListener('click', () => {
      const targetId = button.dataset.copyTarget
      const target = targetId ? root.querySelector<HTMLTextAreaElement>(`#${targetId}`) : null
      if (!target?.value) {
        setNotice('当前没有可复制的连接代码。')
        return
      }
      void copyText(target.value).then(copied => {
        if (!copied) {
          target.focus()
          target.select()
        }
        setNotice(copied ? '连接代码已复制。' : '已选中连接代码，请复制并发送给队友。')
      })
    })
  }

  // The gameplay loop can publish local frame inputs through this event; remote
  // packets return through `starsweep:peer-input` for deterministic scheduling.
  window.addEventListener('starsweep:peer-send-input', event => {
    if (!workflow || workflow.state !== 'connected') return
    const packet = (event as CustomEvent<Omit<PeerInputPacket, 'sequence'>>).detail
    if (!packet) return
    try {
      workflow.send(packet)
    } catch (error) {
      setNotice(errorMessage(error))
    }
  })

  panel.hidden = !enabled.checked
  panel.open = enabled.checked
  updateRole()
}

async function copyText(value: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(value)
    return true
  } catch {
    return false
  }
}

function required<T extends Element>(root: ParentNode, selector: string): T {
  const element = root.querySelector<T>(selector)
  if (!element) throw new Error(`Missing WebRTC signaling control: ${selector}`)
  return element
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

if (typeof document !== 'undefined') mountPeerSignaling(document)
