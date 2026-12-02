import { VirusRank, VirusType } from './types'
import { WeaponAIProfile, WeaponTactics } from './wingmen'
import { AILane, AIPersonality, NEUTRAL_LANE, NEUTRAL_PERSONA } from './aiPersonality'

export type AutoPilotState = 'Engage' | 'Evade' | 'Reposition' | 'Collect' | 'Rescue'

export interface AutoPilotThreat {
  id: number
  type: VirusType | 'orb'
  rank: VirusRank
  x: number
  y: number
  vx: number
  vy: number
  radius: number
  hpRatio: number
  shielded: boolean
  phased: boolean
  priming: boolean
  blastRadius: number
  dash: boolean
  lineageId?: number
  isBossClone?: boolean
  isSplitChild?: boolean
  spawnedByBoss?: boolean
  approachTime?: number
  crowdingScore?: number
  blocksEscapeRoute?: boolean
  threatRadius?: number
  abilityPhase?: 'ready' | 'telegraph' | 'active' | 'recovery'
  abilityEndsAt?: number
  abilityWarningRadius?: number
}

export interface AutoPilotDrop {
  x: number
  y: number
  priority: number
}

export interface AutoPilotSnapshot {
  width: number
  height: number
  top: number
  now: number
  playerX: number
  playerY: number
  slowed: boolean
  invincible: boolean
  invincibleMs?: number  // 剩余无敌毫秒数（受击/圣光无敌窗口；>0 期间碰撞不扣血）
  threats: AutoPilotThreat[]
  drops: AutoPilotDrop[]
  tactics: WeaponTactics | WeaponAIProfile
  weaponId?: string  // 当前副武器 id（激光利刃等需要专属节奏）
  sanctuaryReady?: boolean  // 圣光庇护充能就绪（w15 主动承受弱撞击触发反击用）
  mates?: Array<{ x: number; y: number }>  // 其他存活机体（编队站开：同一点只容纳一台）
  rescue?: { x: number; y: number; expiresAt: number }  // 被指派救援的倒地队友（世界坐标 + 窗口截止）
  // 2026-09-11 每人身份与全局协同：缺省时全部走 NEUTRAL（= 旧行为）
  persona?: AIPersonality      // 本机身份（先锋/火力/狙击/侧翼/守护/战术 → 参数乘数）
  lane?: AILane                // 站位分带（前/中/后 × 左/中/右）
  targetClaim?: number         // 协同层分配的目标 id（0/缺省 = 无占位，自由择标）
}

export interface AutoPilotDecision {
  state: AutoPilotState
  targetId: number
  x: number
  y: number
  minClearance: number
  reason: string
}

// ---- 决策节奏（ms）----
const DECIDE_INTERVAL_NORMAL = 16  // 常规决策节流：约每帧一次
const DECIDE_INTERVAL_CALM = 80    // 低威胁：降频省性能（局势静止不需要高频重算）

// ---- 安全类 ----
// 低威胁判定：当前位置静态净距下限。clearance 已包含约 0.5s 的轨迹预演，
// 净距超过该值意味着没有任何目标能在短时间内碰到玩家。
const LOW_THREAT_CLEARANCE = 70
const INTERCEPT_PATH_MIN = 0       // 拦截落点的路径净距下限（不穿越实体即可）

// ---- 进攻类 ----
const ENDGAME_COUNT = 3            // 残局定义：存活病毒 ≤ 该值
const INTERCEPT_LEAD = 0.25        // 常规输出站位的目标位置外推（s）
const INTERCEPT_LEAD_ENDGAME = 0.6 // 残局拦截外推（s）：预测目标未来位置的正下方，消除相对运动
const URGENCY_ALIGN_BONUS = 1.5    // 残局进攻对齐权重加成倍数
const URGENCY_CLEARANCE_CUT = 0.5  // 残局安全权重削减比例

// ---- 激光利刃（w16）蓄力节奏（ms）----
const BLADE_CHARGE_MS = 420        // 停积蓄力时长
const BLADE_RELEASE_MS = 260       // 移动释放窗口

// ---- 编队协作 ----
// 队内站开半径（px）：比 PLAYER_R 大不少，避免多机在同一个拦截点叠成一点。
const MATE_SPREAD_RADIUS = 64
const MATE_SPREAD_WEIGHT = 0.35 // 贴近队友的每像素惩罚（评分口径，见 decide 主评分）

// ---- 救援（第一优先级）----
// 倒地者触碰复活距离在 world 侧是 COOP_REVIVE_RANGE=60；AI 目标点放到其环上，
// 前进方向 + 侧翼多候选扫净距，避免救援机一头扎进 Boss 碰撞区送人。
const RESCUE_TOUCH_RADIUS = 36      // 围绕倒地者的目标环半径（< 60 复活判定）
const RESCUE_RING_STEPS = 8         // 环上候选数
const RESCUE_DESPERATE_MS = 1500    // 窗口剩余 <1.5s：放弃净距，直扑倒地者
const RESCUE_PATH_CLEAR = 12        // 常时非紧急救援路径净距下限（px）

export interface RescuableShip {
  id: number
  x: number
  y: number
  downed: boolean
  dead?: boolean
}

// 倒地分工：每台倒地机只指派一名"最近可用"机前往救援，其余机保持火力。
// 贪心全局最近配对（每轮取距离最小的（倒地者, 可用机）对，直到没有可用机或倒地者）。
// 返回 usable → downed 的映射（键为可用机 id，值为该机负责的倒地者 id）。
// canRescue 限定"谁来救"：手动玩家机不该被指派（它不受 AI 控制），
// 否则配对会把唯一的 AI 救援位占掉，倒地者反而没人救。
// devotionOf（2026-09-11 个体身份）：救援热忱 tie-break——距离接近的两台机，
// 热忱高的先上（等效距离减去 (devotion−1)×8 px；不传时行为与旧版完全一致）。
export function assignRescuers(
  ships: RescuableShip[],
  canRescue: (s: RescuableShip) => boolean = () => true,
  devotionOf?: (s: RescuableShip) => number,
): Map<number, number> {
  const alive = ships.filter(s => !s.dead)
  const downed: RescuableShip[] = alive.filter(s => s.downed)
  const available: RescuableShip[] = alive.filter(s => !s.downed && canRescue(s))
  const result = new Map<number, number>()
  while (downed.length && available.length) {
    let bestDist = Infinity
    let bestDowned = -1
    let bestRescuer = -1
    for (const d of downed) {
      for (const r of available) {
        const raw = Math.hypot(r.x - d.x, r.y - d.y)
        const dist = devotionOf ? raw - Math.max(0, (devotionOf(r) - 1)) * 8 : raw
        if (dist < bestDist) {
          bestDist = dist
          bestDowned = d.id
          bestRescuer = r.id
        }
      }
    }
    if (bestRescuer < 0) break
    result.set(bestRescuer, bestDowned)
    downed.splice(downed.findIndex(s => s.id === bestDowned), 1)
    available.splice(available.findIndex(s => s.id === bestRescuer), 1)
  }
  return result
}

// 目标类型优先级表（导出：aiCoordination 的跨机占位评分与决策层同源）
export const TYPE_PRIORITY: Partial<Record<VirusType, number>> = {
  healer: 1.2,
  summoner: 1.1,
  spore: 0.9,
  charger: 0.85,
  fast: 0.82,
  track: 0.75,
  frost: 0.7,
  magnet: 0.65,
  tadpole: 0.55,
  devourer: 0.5,
  explode: 0.35,
}

export class AutoPilotBrain {
  private targetId = 0
  private goalX = 0
  private goalY = 0
  private decideAt = 0
  private escapeCommitUntil = 0
  private bladePhase: 'charge' | 'release' = 'charge'
  private bladePhaseUntil = 0

  // 当前锁定目标（协同层粘性用：同一目标存活就不换，防两机互抢目标抖动）
  get lockedTargetId(): number {
    return this.targetId
  }

  decide(snapshot: AutoPilotSnapshot): AutoPilotDecision {
    // 2026-09-11 个体身份：所有基线参数经 persona 乘数缩放；NEUTRAL（1.0）时与旧行为逐字节一致
    const P = snapshot.persona || NEUTRAL_PERSONA
    const lane = snapshot.lane || NEUTRAL_LANE
    // 救援第一优先级：被指派救援的机器无视攻击/拾取/站位，直奔倒地者。
    // 落点 = 倒地者周边贴点环 + 本机→倒地者连线中段候选，路径净距不足时继续环扫。
    // 窗口只剩 <RESCUE_DESPERATE_MS 时（urgent）放宽净距下限，宁可钻小风险也要先到。
    if (snapshot.rescue) return this.decideRescue(snapshot, snapshot.rescue)
    const target = this.pickTarget(snapshot)
    // 主武器子弹固定向上飞，瞄准点必须提前到“子弹抵达时”的横坐标，
    // 否则 AI 看似锁定目标，实际会持续擦着移动中的病毒空枪。
    const predictedTargetX = target ? this.predictedX(snapshot, target) : snapshot.width / 2
    const here = this.clearance(snapshot, snapshot.playerX, snapshot.playerY)
    const dashThreat = snapshot.threats.some(t => t.dash && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < 420)
    const abilityThreat = snapshot.threats.some(t => t.type !== 'mid' && (t.abilityPhase === 'telegraph' || t.abilityPhase === 'active') && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < (t.abilityWarningRadius || 0) + 80)
    const midThreat = snapshot.threats.some(t => t.type === 'mid' && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < 180)
    const trackingThreat = snapshot.threats.some(t => t.type === 'track' && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < 220)
    // riskAware > 1 的机（守护/侧翼）更早判定为紧急；< 1（先锋/狙击）更敢贴
    let emergency = here < (abilityThreat ? 40 : dashThreat ? 48 : midThreat ? 60 : trackingThreat ? 45 : 22) * P.riskAware
    // 游戏自身的无敌窗口（受击后 2s、圣光庇护等）内碰撞不扣血：
    // AI 不浪费走位去躲“本来就没有伤害”的碰撞，保持输出站位。这不是额外无敌，
    // 只是不逃避已被游戏规则免疫的伤害。留 400ms 余量防止无敌刚结束时站在病毒上。
    if (emergency && (snapshot.invincibleMs || 0) > 400) emergency = false
    // w14 圣光就绪且非无敌：与病毒的碰撞是收益（触发庇护反击+无敌窗口），不再为病毒紧急规避——
    // 否则“引诱”决策会被紧急闪避反复打断，永远撞不上。但仍规避不触发庇护的伤害源：
    // Boss 弹幕(orb)与爆炸蓄力(priming)爆风，这两类碰撞不经过 triggerSanctuary。
    if (emergency && snapshot.weaponId === 'w15' && snapshot.sanctuaryReady && !snapshot.invincible) {
      const hardDanger = snapshot.threats.some(t =>
        (t.type === 'orb' && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < 140)
        || (t.priming && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < t.blastRadius + 40))
      if (!hardDanger) emergency = false
    }
    if (snapshot.now < this.decideAt && !emergency) {
      return {
        state: target ? 'Engage' : 'Reposition', targetId: target ? target.id : 0,
        x: this.goalX, y: this.goalY, minClearance: here, reason: 'hold',
      }
    }

    // 低威胁：没有迫在眉睫的碰撞、冲锋或技能预警时，AI 切换为纯输出导向——
    // 不再为理论净距后撤，直接抢主武器射界。残局进一步外推目标未来位置，消除相对运动。
    const aliveCount = snapshot.threats.filter(t => t.type !== 'orb').length
    const threatOnlyClearance = this.clearance(snapshot, snapshot.playerX, snapshot.playerY, false)
    const lowThreat = !emergency && !abilityThreat && !dashThreat && !midThreat && !trackingThreat
      && threatOnlyClearance >= LOW_THREAT_CLEARANCE * P.riskAware
    const hasNearbyDrop = snapshot.drops.some(d => Math.hypot(d.x - snapshot.playerX, d.y - snapshot.playerY) < 280)
    // 有专属站位模式的武器（edge/orbit/line/hold）站位即输出位，拦截分支只接管默认 chase
    const earlyStationMode = (snapshot.tactics as Partial<WeaponAIProfile>).stationMode || 'chase'
    if (lowThreat && target && !hasNearbyDrop && earlyStationMode === 'chase') {
      if (snapshot.weaponId === 'w17') {
        // 激光利刃：停积蓄力 → 移动释放的居合节奏
        if (snapshot.now >= this.bladePhaseUntil) {
          this.bladePhase = this.bladePhase === 'charge' ? 'release' : 'charge'
          this.bladePhaseUntil = snapshot.now + (this.bladePhase === 'charge' ? BLADE_CHARGE_MS : BLADE_RELEASE_MS)
        }
        if (this.bladePhase === 'charge') {
          this.decideAt = snapshot.now + 40
          this.goalX = snapshot.playerX
          this.goalY = snapshot.playerY
          return {
            state: 'Reposition', targetId: target.id, x: this.goalX, y: this.goalY,
            minClearance: here, reason: 'blade-charge',
          }
        }
      }
// 距离越近外推越短：远处预测走位，近处直接对齐，避免追着过期预测点跑
      const dist = Math.hypot(target.x - snapshot.playerX, target.y - snapshot.playerY)
      const baseLead = aliveCount <= ENDGAME_COUNT ? INTERCEPT_LEAD_ENDGAME : Math.max(INTERCEPT_LEAD, 0.5)
      const lead = baseLead * Math.min(1, dist / 320)
      // 站位必须落在目标碰撞环之外：radius 已含 PLAYER_R，Boss/大体积不可按点状目标贴脸。
      // lane.xZone：偏左/偏右的机把拦截点整体横移（+36px/侧），同武器机的弹道线天然分开
      const ix = Math.max(18, Math.min(snapshot.width - 18, predictedTargetX + lane.xZone * 36 + target.vx * Math.max(0, lead - this.shotLead(snapshot, target))))
      // 站位必须落在目标碰撞环之外：radius 已含 PLAYER_R，Boss/大体积不可按点状目标贴脸
      const iy = this.desiredY(snapshot, target)
// 编队站开：拦截点若已被队友占住（贴脸叠塔），横向让一档仍保持纵向对齐。
      // 只让"一档"是为了避免两台互换抖动；队友不在该点附近时原路径不变。
      if (this.spreadPenalty(snapshot, ix, iy, P) > 4) {
        let bestCrowd = Infinity
        let letX = ix
        for (const step of [44, 88, 132]) {
          for (const side of [-1, 1]) {
            const tx = Math.max(18, Math.min(snapshot.width - 18, ix + step * side))
            const crowd = this.spreadPenalty(snapshot, tx, iy, P)
            if (crowd < bestCrowd && this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, tx, iy) >= INTERCEPT_PATH_MIN) {
              bestCrowd = crowd
              letX = tx
            }
          }
        }
        this.goalX = letX
        this.goalY = iy
        return {
          state: 'Engage', targetId: target.id, x: letX, y: iy,
          minClearance: here, reason: `spread:${target.type}`,
        }
      }
      // 静止死区：已经对准且距离合适时不再抖动（主武器对静止目标才不会空枪）。
      // cooldownDiscipline（burst/assassin 系的蓄力武器）放大死区：这类武器越"少乱动"越准。
      const cd = (snapshot.tactics as Partial<WeaponAIProfile>).cooldownDiscipline || 1
      if (Math.abs(ix - snapshot.playerX) < 12 * cd && Math.abs(iy - snapshot.playerY) < 20 * cd) {
        this.decideAt = snapshot.now + DECIDE_INTERVAL_NORMAL * P.response
        this.goalX = snapshot.playerX
        this.goalY = snapshot.playerY
        return {
          state: 'Engage', targetId: target.id, x: this.goalX, y: this.goalY,
          minClearance: here, reason: `hold-line:${target.type}`,
        }
      }
      if (this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, ix, iy) >= INTERCEPT_PATH_MIN) {
        // 拦截分支必须每帧刷新（16ms）：80ms 的低频节流会让飞机追着过期的预测点跑
        this.decideAt = snapshot.now + DECIDE_INTERVAL_NORMAL * P.response
        this.goalX = ix
        this.goalY = iy
        return {
          state: 'Engage', targetId: target.id, x: ix, y: iy,
          minClearance: here, reason: `intercept:${target.type}`,
        }
      }
    }

    // 圣光庇护（w14）：充能就绪时主动承受一次“便宜”的撞击来触发反击+弹开+无敌窗口。
    // 公平性：AI 只是选择不躲最弱目标，碰撞仍走正常 hitPlayer→triggerSanctuary 结算，
    // 不取消伤害、不获得额外无敌。紧急状态或无敌期间不引诱（无敌期碰撞不消耗庇护）。
    if (!emergency && snapshot.weaponId === 'w15' && snapshot.sanctuaryReady && !snapshot.invincible) {
      let bait: AutoPilotThreat | null = null
      let baitCost = Infinity
      for (const t of snapshot.threats) {
        if (t.type === 'orb' || t.priming || t.phased || t.shielded || t.dash) continue
        if (t.abilityPhase === 'telegraph' || t.abilityPhase === 'active') continue
        const d = Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY)
        if (d > 380) continue
        // 优先衔级低、血量比例低的撞击对象：反击更可能直接击杀，不浪费充能
        const rankCost = t.rank === 'boss' ? 1000 : t.rank === 'miniboss' ? 500 : t.rank === 'elite' ? 120 : 0
        const cost = rankCost + t.hpRatio * 60 + d
        if (cost < baitCost) {
          baitCost = cost
          bait = t
        }
      }
      if (bait) {
        this.decideAt = snapshot.now + DECIDE_INTERVAL_NORMAL * P.response
        this.goalX = bait.x
        this.goalY = bait.y
        return {
          state: 'Engage', targetId: bait.id, x: bait.x, y: bait.y,
          minClearance: here, reason: 'sanctuary-bait',
        }
      }
    }

    this.decideAt = snapshot.now + (emergency ? 0 : lowThreat ? DECIDE_INTERVAL_CALM : DECIDE_INTERVAL_NORMAL) * P.response
    const desiredY = this.desiredY(snapshot, target)
    // lane.xZone：偏左/偏右的机把「理想拦截线」整体横移（非紧急候选锚点）
    const aimX = predictedTargetX + lane.xZone * 36
    const candidates: Array<[number, number]> = []
    const xOffsets = emergency ? [-220, -140, -70, 0, 70, 140, 220] : [-90, -45, 0, 45, 90]
    const yOffsets = emergency ? [-160, -90, 0, 90, 150] : [-20, 0, 20]
    for (const dx of xOffsets) {
      for (const dy of yOffsets) candidates.push([aimX + dx, desiredY + dy])
    }
    if (emergency) {
      // Short local routes remain controllable when every long-range escape
      // candidate crosses an occupied lane.
      for (const distance of [48, 88, 132]) {
        for (let i = 0; i < 16; i++) {
          const angle = i * Math.PI * 2 / 16
          candidates.push([
            snapshot.playerX + Math.cos(angle) * distance,
            snapshot.playerY + Math.sin(angle) * distance,
          ])
        }
      }
      for (const dx of [-240, -160, 0, 160, 240]) {
        for (const dy of [-190, -110, 110, 190]) candidates.push([snapshot.playerX + dx, snapshot.playerY + dy])
      }
      this.addTrackingEscapeCandidates(snapshot, candidates)
      // Build candidate lanes between large entities instead of only testing cardinal points.
      const blockers = snapshot.threats.filter(t => t.type !== 'orb' && !t.phased && !t.priming)
      if (blockers.some(t => t.type === 'charger' || t.dash)) {
        // 冲锋转向：优先找同一高度的横向缝隙，避免在上下穿越冲锋轨迹。
        for (const dx of [-200, -140, -90, 90, 140, 200]) {
          candidates.push([snapshot.playerX + dx, snapshot.playerY])
        }
      }
      // 2026-09-07 perf：这里的「两两缝隙」候选曾是分裂树场景的帧爆炸源——blokers 仅剩
      // 255 条枝条时 C(255,2)≈3.2 万对 → 6.5 万个候选点，每个再全量扫清路，单帧可达
      // 数秒（L15 seed=1 hotspot 实测 updatePlayer≈15s/帧）。复杂度靠「封顶
      // 14 只 + 300px 近距优先」保证；但初版把缝隙配对阈值定在半径 ≥56px，会把分裂树
      // 主体枝条（普通代半径 42~51、精英 ~62）全部滤掉——AI 在 256 实体树海中被夹死
      // （2026-09-08 实测 L15 2/10，含树海期败北，见 SPLIT_BLOCK_RESURRECT 报告 §5——该系统
      // 2026-09-11 重构已整撤，此处保留作为「封顶 14 只」防 O(B²) 的历史依据）。阈值降到
      // VIRUS_MIN_RADIUS≈17 覆盖枝条，封顶 14 只（约 91 对）不重蹈 O(B²)。
      const gapPool = blockers
        .filter(b => b.radius >= 17 || b.rank === 'boss' || b.rank === 'miniboss')
        .filter(b => Math.hypot(b.x - snapshot.playerX, b.y - snapshot.playerY) <= 300)
        .sort((a, b) =>
          Math.hypot(a.x - snapshot.playerX, a.y - snapshot.playerY)
          - Math.hypot(b.x - snapshot.playerX, b.y - snapshot.playerY))
        .slice(0, 14)
      for (let i = 0; i < gapPool.length; i++) {
        for (let j = i + 1; j < gapPool.length; j++) {
          const a = gapPool[i]; const b = gapPool[j]
          const dx = b.x - a.x; const dy = b.y - a.y
          const d = Math.hypot(dx, dy) || 1
          const nx = -dy / d; const ny = dx / d
          const gap = d - a.radius - b.radius
          const mx = (a.x + b.x) * 0.5
          const my = (a.y + b.y) * 0.5
          const offset = Math.max(0, Math.min(72, gap * 0.45))
          candidates.push([mx + nx * offset, my + ny * offset], [mx - nx * offset, my - ny * offset])
        }
      }
      for (const x of [18, snapshot.width / 2, snapshot.width - 18]) {
        for (const y of [snapshot.top + 40, snapshot.height * 0.55, snapshot.height - 18]) {
          candidates.push([x, y])
        }
      }
    }
    candidates.push([snapshot.playerX, snapshot.playerY])

    let bestX = snapshot.playerX
    let bestY = snapshot.playerY
    let bestClearance = -Infinity
    let bestScore = -Infinity
    for (const [rawX, rawY] of candidates) {
      const x = Math.max(18, Math.min(snapshot.width - 18, rawX))
      const y = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, rawY))
      const clearance = emergency
        ? this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, x, y)
        : this.clearance(snapshot, x, y)
      if (clearance > bestClearance) {
        bestClearance = clearance
        bestX = x
        bestY = y
      }
      if (emergency && clearance < 0) continue
      // 非紧急追击也不能主动提交到已经重叠的落点；若全场没有安全点，
      // 上面的 bestClearance 会保留净距最大的最低风险路线。
      if (!emergency && clearance < 0) continue
      // 残局紧迫度：存活越少越偏向进攻对齐，安全权重相对削减
      const urgency = aliveCount <= ENDGAME_COUNT ? 1 : aliveCount <= ENDGAME_COUNT * 2 ? 0.5 : 0
      const move = Math.hypot(x - snapshot.playerX, y - snapshot.playerY)
      const attackAlignment = Math.abs(x - aimX)
      const escapeProgress = emergency
        ? Math.min(move, 120) * 0.055 - Math.max(0, move - 170) * 0.08
        : 0
      // retreatThreshold 兑现：边角仍有余量但不宽裕（净空 < 阈值）时，向下（远离敌阵）的
      // 位移获得加分——retreatClearance 刻意大的武器（w14 前压型反而小）少做无谓退让。
      //（retreatClearance=0 时不加分，保持旧行为。）
      const retreatBonus = !emergency && (snapshot.tactics.retreatClearance || 0) > 0 && here < snapshot.tactics.retreatClearance
        ? Math.min(Math.max(0, y - snapshot.playerY), 60) * 0.08
        : 0
      const score = Math.min(clearance, 80) * (emergency ? 3.4 : 0.12 * (1 - urgency * URGENCY_CLEARANCE_CUT))
        - attackAlignment * (emergency ? 0.04 : snapshot.tactics.alignmentWeight * (0.75 + urgency * URGENCY_ALIGN_BONUS))
        - move * (emergency ? 0.015 : 0.05)
        - Math.abs(y - desiredY) * 0.05
        + escapeProgress
        + retreatBonus
        - (emergency ? 0 : this.spreadPenalty(snapshot, x, y, P))
      if (score > bestScore) {
        bestScore = score
        bestX = x
        bestY = y
      }
    }

    let state: AutoPilotState = emergency ? 'Evade' : target ? 'Engage' : 'Reposition'
    let reason = emergency ? 'threat' : target ? `target:${target.type}` : 'idle'
    const stationMode = (snapshot.tactics as Partial<WeaponAIProfile>).stationMode || 'chase'
    if (!emergency && target && stationMode !== 'line' && stationMode !== 'hold') {
      const centerX = Math.max(18, Math.min(snapshot.width - 18, predictedTargetX))
      const centerY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, desiredY))
      const centerClearance = this.clearance(snapshot, centerX, centerY)
      const centerPath = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, centerX, centerY)
      if (centerClearance >= 34 && centerPath >= 24) {
        bestX = centerX
        bestY = centerY
        bestClearance = Math.min(centerClearance, centerPath)
        reason = `center:${target.type}`
      } else if (bestScore === -Infinity) {
        bestX = Math.max(18, Math.min(snapshot.width - 18, aimX))
        bestY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, desiredY))
        bestClearance = this.clearance(snapshot, bestX, bestY)
        reason = `attack:${target.type}`
      } else {
        reason = `pressure:${target.type}`
      }
    }
    const stationClearance = this.clearance(snapshot, snapshot.playerX, snapshot.playerY)
    if (!emergency && stationMode === 'line' && stationClearance >= 0) {
      // 增幅线/激光保持自己的横截面，不被单个远处目标拉走。
      const followTarget = (snapshot.tactics as Partial<WeaponAIProfile>).lineFollowTarget && target
      const lineX = followTarget ? predictedTargetX : snapshot.playerX
      const linePath = followTarget ? this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, lineX, desiredY) : 0
      const candidateX = followTarget && linePath < 24
        ? snapshot.playerX
        : Math.max(18, Math.min(snapshot.width - 18, lineX))
      const candidateY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, desiredY))
      const candidateClearance = this.clearance(snapshot, candidateX, candidateY)
      const candidatePath = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, candidateX, candidateY)
      if (candidateClearance >= 0 && candidatePath >= 0) {
        bestX = candidateX
        bestY = candidateY
        bestClearance = Math.min(candidateClearance, candidatePath)
        reason = target ? `station-line:${target.type}` : 'station-line'
        state = 'Reposition'
      }
    } else if (!emergency && stationMode === 'hold' && stationClearance >= 0) {
      // hold 只代表保持纵向输出距离，不代表放弃水平追瞄。
      // 旧逻辑把 x 永远写回 playerX，w1 因而可以整局对着空气开火。
      const desiredX = target ? predictedTargetX : snapshot.playerX
      const lateralStep = Math.max(54, Math.min(120, snapshot.width * 0.28))
      const candidateX = Math.max(18, Math.min(snapshot.width - 18,
        snapshot.playerX + Math.max(-lateralStep, Math.min(lateralStep, desiredX - snapshot.playerX))))
      const candidateY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, desiredY))
      const candidateClearance = this.clearance(snapshot, candidateX, candidateY)
      const candidatePath = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, candidateX, candidateY)
      if (candidateClearance >= 0 && candidatePath >= 0) {
        bestX = candidateX
        bestY = candidateY
        bestClearance = Math.min(candidateClearance, candidatePath)
        reason = target ? `station-hold:${target.type}` : 'station-hold'
        state = 'Reposition'
      }
    } else if (!emergency && stationMode === 'edge' && target && stationClearance >= 0) {
      const side = snapshot.playerX <= predictedTargetX ? -1 : 1
      const flank = target.radius + Math.max(28, snapshot.tactics.preferredRange * 0.18)
      const candidateX = Math.max(18, Math.min(snapshot.width - 18, predictedTargetX + side * flank))
      const candidateY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, desiredY))
      const candidateClearance = this.clearance(snapshot, candidateX, candidateY)
      const candidatePath = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, candidateX, candidateY)
      if (candidateClearance >= 0 && candidatePath >= 0) {
        bestX = candidateX
        bestY = candidateY
        bestClearance = Math.min(candidateClearance, candidatePath)
        reason = `station-edge:${target.type}`
        state = 'Reposition'
      }
    } else if (!emergency && stationMode === 'orbit' && stationClearance >= 0) {
      const radius = Math.max(72, Math.min(118, snapshot.tactics.preferredRange))
      let candidateX: number
      let candidateY: number
      if (target) {
        const targetX = predictedTargetX
        const dx = targetX - snapshot.playerX
        const dy = target.y - snapshot.playerY
        const d = Math.hypot(dx, dy) || 1
        const nx = dx / d; const ny = dy / d
        const px = -ny; const py = nx
        // 绕行半径以目标碰撞环为基准，避免小半径武器（w7 弹幕 ad 140 等）贴脸大目标
        const orbitRange = snapshot.tactics.preferredRange + target.radius
        const centerX = targetX - nx * orbitRange
        const centerY = target.y - ny * orbitRange
        candidateX = Math.max(18, Math.min(snapshot.width - 18, centerX + px * radius * 0.55))
        candidateY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, centerY + py * radius * 0.55))
      } else {
        const angle = -Math.PI / 2
        candidateX = Math.max(18, Math.min(snapshot.width - 18, snapshot.playerX + Math.cos(angle) * radius))
        candidateY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, snapshot.playerY + Math.sin(angle) * radius))
      }
      const candidateClearance = this.clearance(snapshot, candidateX, candidateY)
      const candidatePath = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, candidateX, candidateY)
      if (candidateClearance >= 0 && candidatePath >= 0) {
        bestX = candidateX
        bestY = candidateY
        bestClearance = Math.min(candidateClearance, candidatePath)
        reason = 'orbit-defense'
        state = 'Reposition'
      }
    }
    if (emergency && bestClearance < 0) {
      // 没有完全安全点时，不原地等待：退回到终点静态净距最大的出口。
      // Phase 8：终点净空比路径更长。路径可以穿过局部威胁，但落脚点必须尽量远离实体——
      // 路径被大体积（Boss/miniboss）挡死的候选点，routeClearance 虽高，落点却会
      // 把 AI 拖进 Boss 身体里（"瞬移到 Boss 身上送掉"的外在表现）。
      let fallback = -Infinity
      for (const [rawX, rawY] of candidates) {
        const x = Math.max(18, Math.min(snapshot.width - 18, rawX))
        const y = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, rawY))
        const routeClearance = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, x, y)
        const endpointClearance = this.clearance(snapshot, x, y)
        const move = Math.hypot(x - snapshot.playerX, y - snapshot.playerY)
        const edgePenalty = (x < 28 || x > snapshot.width - 28 ? 8 : 0)
          + (y < snapshot.top + 50 || y > snapshot.height - 28 ? 8 : 0)
        const score = endpointClearance * 2.4 + routeClearance * 1.2 - move * 0.02 - edgePenalty * 4
        if (score > fallback) {
          fallback = score
          bestX = x
          bestY = y
          bestClearance = Math.min(routeClearance, endpointClearance)
        }
      }
      // 全部候选都是负净空（巨型 Boss 占满大半场）：不原地等待——原地被 track 群咬死
      // 才是更常见死法。选"负净距最小"的点持续移动，靠受击无敌窗口或实体离场逃生。
      // 终点净距权重已保证不主动钻向 Boss 本体。
      reason = 'forced-gap'
    }
    const drop = snapshot.drops
      .filter(d => Math.hypot(d.x - snapshot.playerX, d.y - snapshot.playerY) < 280)
      .sort((a, b) => b.priority - a.priority || Math.hypot(a.x - snapshot.playerX, a.y - snapshot.playerY) - Math.hypot(b.x - snapshot.playerX, b.y - snapshot.playerY))[0]
    const dropPath = drop ? this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, drop.x, drop.y) : -Infinity
    if (!emergency && drop && this.clearance(snapshot, drop.x, drop.y) >= 0 && dropPath >= 0) {
      bestX = Math.max(18, Math.min(snapshot.width - 18, drop.x))
      bestY = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, drop.y))
      state = 'Collect'
      reason = 'pickup'
    }
    if (emergency && snapshot.now < this.escapeCommitUntil) {
      const committedDistance = Math.hypot(this.goalX - snapshot.playerX, this.goalY - snapshot.playerY)
      const committedClearance = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, this.goalX, this.goalY)
      // Keep a short-lived escape heading when it is still competitive. A
      // materially safer lane immediately breaks the commitment.
      if (committedDistance > 16 && committedClearance >= bestClearance - 10) {
        bestX = this.goalX
        bestY = this.goalY
        bestClearance = committedClearance
        reason = 'evade-commit'
      }
    }
    if (emergency && (Math.abs(bestX - this.goalX) > 8 || Math.abs(bestY - this.goalY) > 8)) {
      this.escapeCommitUntil = snapshot.now + 120
    }
    this.goalX = bestX
    this.goalY = bestY
    return { state, targetId: target ? target.id : 0, x: bestX, y: bestY, minClearance: bestClearance, reason }
  }

  // ---------- 救援决策（第一优先级）----------
  // 被指派救援时进入 'Rescue' 状态：目标点 = 倒地者周边安全落点（贴点环多候选扫净距），
  // 不参与攻击/拾取/站位评分。窗口即将到期时放宽净距下限（直扑优先于自身安全），
  // 但绝不静静站桩——救援是"运动中的第一优先级"，不是"放弃走位"。
  private decideRescue(snapshot: AutoPilotSnapshot, rescue: { x: number; y: number; expiresAt: number }): AutoPilotDecision {
    const mateX = rescue.x
    const mateY = rescue.y
    const now = snapshot.now
    const timeLeft = rescue.expiresAt - now
    const desperate = timeLeft < RESCUE_DESPERATE_MS * (snapshot.persona?.rescueDevotion || 1)
    const candidates: Array<[number, number]> = []
    const dist = Math.hypot(mateX - snapshot.playerX, mateY - snapshot.playerY)
    // 已贴脸（进入复活范围）：直接驻足不动，等待 updateRescue 触碰复活
    if (dist <= RESCUE_TOUCH_RADIUS + 24) {
      this.goalX = snapshot.playerX
      this.goalY = snapshot.playerY
      this.decideAt = now + (desperate ? 16 : 60)
      return {
        state: 'Rescue', targetId: 0, x: snapshot.playerX, y: snapshot.playerY,
        minClearance: this.clearance(snapshot, snapshot.playerX, snapshot.playerY),
        reason: desperate ? 'rescue-touch' : 'rescue-hold',
      }
    }
    // 常规：围绕倒地者生成环形候选（半径 RESCUE_TOUCH_RADIUS，落点必须 < 复活距离），
    // 每个候选评估"本机→候选点"的路径净距 + 终点净距，取最安全者。整体向队友推进。
    for (let i = 0; i < RESCUE_RING_STEPS; i++) {
      const a = (i / RESCUE_RING_STEPS) * Math.PI * 2
      candidates.push([mateX + Math.cos(a) * RESCUE_TOUCH_RADIUS, mateY + Math.sin(a) * RESCUE_TOUCH_RADIUS])
    }
    // 候选集再加一个"本机→倒地者连线的中段偏侧点"，遇到 Boss 巨型碰撞体时走弧线绕行
    const dx = mateX - snapshot.playerX
    const dy = mateY - snapshot.playerY
    const len = Math.hypot(dx, dy) || 1
    candidates.push([snapshot.playerX + dx * 0.5 - dy / len * 40, snapshot.playerY + dy * 0.5 + dx / len * 40])
    candidates.push([snapshot.playerX + dx * 0.5 + dy / len * 40, snapshot.playerY + dy * 0.5 - dx / len * 40])

    let bestX = mateX
    let bestY = mateY
    let bestScore = -Infinity
    // 救援是"完成触碰"不是"靠近就好"：只要存在安全净距达标的触碰环候选（≤TOUCH+6px），
    // 就以触碰环候选为唯一池——中段侧偏点只在环被威胁堵住时兜底（绕行），
    // 否则净距更好的侧偏点（e.g.靠墙侧 80px 外的"安全位"）会把救援机带停 80px 外，
    // 永远进不了 60px 复活圈，窗口白耗。
    let pool: Array<[number, number]> = candidates.filter(
      ([cx, cy]) => Math.hypot(cx - mateX, cy - mateY) <= RESCUE_TOUCH_RADIUS + 6)
    if (!pool.length) pool = candidates
    for (const [rawX, rawY] of pool) {
      const x = Math.max(18, Math.min(snapshot.width - 18, rawX))
      const y = Math.max(snapshot.top + 40, Math.min(snapshot.height - 18, rawY))
      const route = this.escapeClearance(snapshot, snapshot.playerX, snapshot.playerY, x, y)
      const endpoint = this.clearance(snapshot, x, y)
      const safe = Math.min(route, endpoint)
      // 非常规救援也要求基本净距；绝不走穿过爆炸炸区的黑障（避免救援者把命也送进去）
      if (!desperate && safe < RESCUE_PATH_CLEAR) continue
      // 靠近倒地者的候选略微优先（减少复活前重置时间），但安全性是第一权重
      const advance = Math.hypot(x - mateX, y - mateY)
      const score = safe * 3 - advance * 0.8
      if (score > bestScore) {
        bestScore = score
        bestX = x
        bestY = y
      }
    }
    // 绝境直扑：所有候选都不安全（Boss 挡路等），仍然向倒地者方向推进，
    // 但优先选"路径净距相对最好"的那个（拒绝走进 100% 必死点）
    if (bestScore === -Infinity) {
      bestX = mateX
      bestY = mateY
    }
    this.goalX = bestX
    this.goalY = bestY
    this.decideAt = now + (desperate ? 16 : DECIDE_INTERVAL_NORMAL)
    return {
      state: 'Rescue', targetId: 0, x: bestX, y: bestY,
      minClearance: this.clearance(snapshot, bestX, bestY),
      reason: desperate ? 'rescue-flank' : 'rescue',
    }
  }

private pickTarget(snapshot: AutoPilotSnapshot): AutoPilotThreat | null {
    const P = snapshot.persona || NEUTRAL_PERSONA
    let best: AutoPilotThreat | null = null
    let bestScore = -Infinity
    for (const t of snapshot.threats) {
      if (t.type === 'orb' || t.priming || t.phased || t.shielded) continue
      const rank = t.rank === 'boss' ? 0.35 : t.rank === 'miniboss' ? 0.25 : t.rank === 'elite' ? 0.1 : 0
      const profile = snapshot.tactics as WeaponTactics & { targetWeights?: Partial<Record<string, number>>; clusterPreference?: number }
      // 身份偏好：原型 tilt 是该类型（TYPE_PRIORITY 乘数 + 增量项）——狙击点名 healer 的
      // 加分来自 (tilt − 1)×0.15，Power 表外类型（shield/ghost 等）也能被点名偏好。
      const typeTilt = P.targetTilt[t.type] ?? 1
      const type = (TYPE_PRIORITY[t.type] || 0) * (profile.targetWeights?.[t.type] || 1) * typeTilt + (typeTilt - 1) * 0.15
      const claimed = snapshot.targetClaim === t.id ? 0.85 : 0
      const approach = Math.max(0, t.y / snapshot.height) * 0.4
      const align = Math.abs(t.x - snapshot.playerX) / snapshot.width
      const stick = t.id === this.targetId ? 0.3 : 0
      const clone = t.isBossClone || t.spawnedByBoss ? (profile.targetWeights?.isBossClone || 1) * 0.5 : 0
      const blocker = t.blocksEscapeRoute ? 0.45 : 0
      const crowd = Math.min(0.4, (t.crowdingScore || 0) * 0.08 * (profile.clusterPreference || 1))
      const score = type + rank + approach + stick + claimed + clone + blocker + crowd - align * 0.18 - t.hpRatio * 0.04
      if (score > bestScore) {
        bestScore = score
        best = t
      }
    }
    this.targetId = best ? best.id : 0
    return best
  }

  private desiredY(snapshot: AutoPilotSnapshot, target: AutoPilotThreat | null): number {
    // lane.yZone：前/中/后分带。基准位整体平移（±4.5% 屏高），
    // 追击位也按带位缩放距离（前 -18% / 后 +18%）——同武器机不会全叠在同一横线。
    const lane = snapshot.lane || NEUTRAL_LANE
    const base = snapshot.height * Math.max(0.1, Math.min(0.95, snapshot.tactics.preferredY + lane.yZone * 0.045))
    if (!target) return base
    // 站位距离 = 输出距离 + 目标碰撞环半径（radius 已含 PLAYER_R）+ 安全余量。
    // 旧公式 target.y + preferredRange 把大型目标当点处理，Boss（r≈108）会让 AI
    // 直接站进 Boss 身体被碾压——这就是"瞬移到 Boss 身上送掉"的根因之一。
    const clearanceGap = target.radius * 0.35
    const distance = (snapshot.tactics.preferredRange + target.radius + clearanceGap) * (1 + lane.yZone * 0.18)
    return Math.max(snapshot.top + 50, Math.min(snapshot.height - 30, target.y + distance))
  }

  private shotLead(snapshot: AutoPilotSnapshot, target: AutoPilotThreat): number {
    // world.ts 的主武器速度是 620 px/s；按当前纵向距离估算抵达时间，
    // 再限制上限，避免极远目标把 AI 拉到屏幕边缘。
    return Math.max(0.08, Math.min(0.72, Math.abs(snapshot.playerY - target.y) / 620))
  }

  private predictedX(snapshot: AutoPilotSnapshot, target: AutoPilotThreat): number {
    return target.x + target.vx * this.shotLead(snapshot, target)
  }

  // 队内占位冲突：越贴近活跃队友惩罚越大（MATE_SPREAD_RADIUS 内线性上升，出边界为 0）。
  // 只在非紧急评分与拦截让位中使用；紧急闪避与救援路径不受影响（救援贴脸是正常操作）。
  // packInstinct > 1（守护/战术）的机把半径与权重同步放大（更不愿叠在队友头上）。
  private spreadPenalty(snapshot: AutoPilotSnapshot, x: number, y: number, P: AIPersonality = NEUTRAL_PERSONA): number {
    if (!snapshot.mates || snapshot.mates.length === 0) return 0
    const radius = MATE_SPREAD_RADIUS * P.packInstinct
    const weight = MATE_SPREAD_WEIGHT * P.packInstinct
    let worst = 0
    for (const mate of snapshot.mates) {
      const dist = Math.hypot(mate.x - x, mate.y - y)
      if (dist < radius) worst = Math.max(worst, (radius - dist) * weight)
    }
    return worst
  }

  private addTrackingEscapeCandidates(snapshot: AutoPilotSnapshot, candidates: Array<[number, number]>): void {
    const trackers = snapshot.threats.filter(t => t.type === 'track' && !t.phased && !t.priming
      && Math.hypot(t.x - snapshot.playerX, t.y - snapshot.playerY) < 300)
    if (trackers.length < 2) return

    let centerX = 0
    let centerY = 0
    let velocityX = 0
    let velocityY = 0
    let totalWeight = 0
    for (const tracker of trackers) {
      const distance = Math.max(24, Math.hypot(tracker.x - snapshot.playerX, tracker.y - snapshot.playerY))
      const weight = 1 / distance
      centerX += tracker.x * weight
      centerY += tracker.y * weight
      velocityX += tracker.vx * weight
      velocityY += tracker.vy * weight
      totalWeight += weight
    }
    centerX /= totalWeight
    centerY /= totalWeight
    velocityX /= totalWeight
    velocityY /= totalWeight

    let radialX = snapshot.playerX - centerX
    let radialY = snapshot.playerY - centerY
    let radialLength = Math.hypot(radialX, radialY)
    if (radialLength < 1) {
      radialX = -velocityX
      radialY = -velocityY
      radialLength = Math.hypot(radialX, radialY) || 1
    }
    radialX /= radialLength
    radialY /= radialLength
    const tangentX = -radialY
    const tangentY = radialX
    for (const direction of [-1, 1]) {
      for (const distance of [72, 112, 152]) {
        candidates.push([
          snapshot.playerX + (tangentX * direction + radialX * 0.28) * distance,
          snapshot.playerY + (tangentY * direction + radialY * 0.28) * distance,
        ])
      }
    }
  }

  private escapeClearance(snapshot: AutoPilotSnapshot, sx: number, sy: number, ex: number, ey: number): number {
    let value = this.clearance(snapshot, ex, ey)
    for (let i = 2; i <= 5; i++) {
      const t = i / 5
      value = Math.min(value, this.clearance(snapshot, sx + (ex - sx) * t, sy + (ey - sy) * t))
    }
    return value
  }

  private clearance(snapshot: AutoPilotSnapshot, x: number, y: number, includeWalls = true): number {
    // includeWalls=false 时只衡量实体威胁：低威胁判定不关心贴墙（贴墙本身不致死）
    let value = includeWalls
      ? Math.min(x - 18, snapshot.width - 18 - x, y - snapshot.top - 40, snapshot.height - 18 - y)
      : Infinity
    for (const t of snapshot.threats) {
      if (t.phased) continue
      if (t.type !== 'mid' && t.type !== 'charger' && (t.abilityPhase === 'telegraph' || t.abilityPhase === 'active') && (t.abilityWarningRadius || 0) > 0) {
        value = Math.min(value, Math.hypot(x - t.x, y - t.y) - (t.abilityWarningRadius || 0) - 8)
      }
      if (t.priming) {
        value = Math.min(value, Math.hypot(x - t.x, y - t.y) - t.blastRadius - 30)
        continue
      }
      const extra = t.type === 'mid'
        ? 28
        : t.type === 'ghost' || t.type === 'frost'
        ? 18
        : t.type === 'track' || t.type === 'charger' || t.type === 'berserk' || t.dash ? 18
        // fast 常驻高速（132）+ 冲刺/分裂子体横穿：拉高一点安全净距下限，AI 站得离
        // fast 更远些，避免"急闪路径从它身边擦过"的隐蔽撞死。已验证：L5 extra10=9/12
        // 胜/22 死 → extra20=11/12 胜/16 死，胜率与存活双升、关长几乎不变。
        : t.type === 'fast' ? 20
        : 10
      const horizon = t.dash
        ? 1.05
        : t.type === 'mid' || t.type === 'healer' || t.type === 'tadpole'
        ? 0.75
        : (snapshot.slowed ? 0.6 : 0.5)
      if (t.dash) {
        const endX = t.x + t.vx * horizon
        const endY = t.y + t.vy * horizon
        value = Math.min(value, this.pointSegmentDistance(x, y, t.x, t.y, endX, endY) - t.radius - extra)
      }
      for (const future of t.dash ? [0, horizon] : [0, horizon * 0.33, horizon * 0.66, horizon]) {
        let futureX = t.x + t.vx * future
        let futureY = t.y + t.vy * future
        if (t.type === 'track' && future > 0) {
          const dx = x - t.x
          const dy = y - t.y
          const distance = Math.hypot(dx, dy) || 1
          const chaseSpeed = Math.max(145, Math.hypot(t.vx, t.vy))
          futureX = t.x + (dx / distance) * chaseSpeed * future
          futureY = t.y + (dy / distance) * chaseSpeed * future
        }
        value = Math.min(value, Math.hypot(x - futureX, y - futureY) - t.radius - extra)
      }
      if (t.type === 'magnet') value = Math.min(value, Math.hypot(x - t.x, y - t.y) - 50)
      if (t.type === 'frost') value = Math.min(value, Math.hypot(x - t.x, y - t.y) - 60)
    }
    return value
  }

  private pointSegmentDistance(px: number, py: number, ax: number, ay: number, bx: number, by: number): number {
    const dx = bx - ax
    const dy = by - ay
    const lengthSq = dx * dx + dy * dy
    if (lengthSq <= 0.0001) return Math.hypot(px - ax, py - ay)
    const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / lengthSq))
    return Math.hypot(px - (ax + dx * t), py - (ay + dy * t))
  }
}
