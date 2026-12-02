// 自动作战走位：编队共用威胁快照，各自 AutoPilotBrain 只输出目标坐标（与玩家触控同规则）。
// 从 world.ts 拆出（纯结构重构，方法体逐字搬运，this 换为传入的 world）；
// AI 决策本体在 autopilot.ts，本文件只做世界状态 → 威胁快照的装配与目标坐标回写。
// 2026-09-11 个体身份：编队（≥2 台 AI 机）下先跑 aiCoordination 协同层——目标占位
// （distributeClaims）、站位分带（laneForPosition）、救援分工（assignRescuers 的热忱
// tie-break）——再把 persona/lane/targetClaim 装进各机快照；单人模式（1 台 AI）直接
// 跳过协同层、persona=NEUTRAL，行为与旧版逐字节一致（回归安全线）。
import { assignRescuers, AutoPilotThreat } from './autopilot'
import { distributeClaims, laneForPosition } from './aiCoordination'
import { NEUTRAL_PERSONA } from './aiPersonality'
import { CHARGER_DASH_SPEED, VIRUS_DEFS } from './config'
import { abilityProfile } from './virusAbilities'
import { weaponAIProfile, wingmanDef } from './wingmen'
import { explodeBossZoneRadius, explodeRange, PLAYER_R, Ship } from './worldTypes'
import type { GameWorld } from './world'

  // ---------- 自动作战 AI ----------
  // 威胁快照两机共用一份，只换 playerX/playerY 与各机副武器 tactics；
  // 搭档机与玩家版 AI 同为 AutoPilotBrain 实例，只输出目标坐标，无任何额外能力。
export function autopilotMove(world: GameWorld, aiShips: Ship[]): void {
    // Build the same spatial index used by projectile/collision queries so
    // threat perception remains bounded when split trees fill the arena.
    world.rebuildVirusGrid()
    const threats: AutoPilotThreat[] = world.viruses
    .filter(v => !v.dead && v.enteringUntil <= world.now).map(v => {
      const tp = world.nearestShip(v.x, v.y) // 冲锋/突进的瞄准方向与病毒实际索敌一致（最近机体）
      const abilityState = world.abilityStates.get(v.id)
      const dashType = v.type === 'fast' || v.type === 'track' || v.type === 'fan' || v.type === 'charger'
      const bossTelegraph = (v.rank === 'boss' || v.rank === 'miniboss') && v.bossSkillPending
      const impendingDash = dashType && (
        v.dashUntil > world.now || abilityState?.phase === 'telegraph' || abilityState?.phase === 'active'
        || bossTelegraph || v.bossWarningUntil > world.now
      )
      let vx = v.vx
      let vy = v.vy
      if (impendingDash) {
        if (v.rank === 'boss' || v.rank === 'miniboss') {
          if (v.dashUntil <= world.now) {
            const dx = tp.x - v.x
            const dy = tp.y - v.y
            const distance = Math.hypot(dx, dy) || 1
            // Phase 8：AI 感知对 Boss 冲刺的速度预测从 4.8 倍降到 2.2 倍——真实
            // charger 冲锋约 1.62~1.75 倍、fast 突进约 1.1~1.75 倍，4.8 倍纯属
            // 高估，会让 AI 在 telegraph 期选错逃生方向（“防一个不存在的高速冲刺”）。
            vx = (dx / distance) * v.speed * 2.2
            vy = (dy / distance) * v.speed * 2.2
          }
        } else {
          // 2026-09-07：charger 冲刺速度改绝对速度（同衔级狂暴×0.8），AI 预测随之
          // 同源；fast/track/fan 突进仍按 fast×1.62 估计。
          const dashSpeed = v.type === 'charger' ? CHARGER_DASH_SPEED[v.rank] : VIRUS_DEFS.fast.speed * 1.62
          if (abilityState?.phase === 'active') {
            const direction = Math.hypot(vx, vy) || 1
            vx = (vx / direction) * dashSpeed
            vy = (vy / direction) * dashSpeed
          } else {
            const dx = tp.x - v.x
            const dy = tp.y - v.y
            const distance = Math.hypot(dx, dy) || 1
            vx = (dx / distance) * dashSpeed
            vy = (dy / distance) * dashSpeed
          }
        }
      }
      const nearby = world.queryViruses(v.x, v.y, v.r * 3)
      const threatAbilityPhase = bossTelegraph ? 'telegraph'
        : v.bossRecoverUntil > world.now ? 'recovery'
          : abilityState?.phase
      // Phase 5：殉爆领域的 AI 感知半径与实际爆域同源（explodeBossZoneRadius），
      // 公平性口径——AI 只读与玩家视觉预警相同的公开机制状态。
      const circularBossWarning = bossTelegraph && (v.type === 'slow' || v.type === 'frost' || v.type === 'magnet' || v.type === 'explode')
        ? (v.type === 'magnet' ? 260 : v.type === 'explode' ? explodeBossZoneRadius(v.r) : 220)
        : 0
      return {
        id: v.id, type: v.type, rank: v.rank, x: v.x, y: v.y, vx, vy,
        radius: v.r + PLAYER_R, hpRatio: v.maxHp > 0 ? v.hp / v.maxHp : 0,
        shielded: v.shieldOn, phased: world.isPhased(v), priming: v.priming,
        blastRadius: explodeRange(v.r, v.rank), dash: v.dashUntil > world.now || impendingDash,
        lineageId: v.lineageId, isBossClone: v.sterile && v.lineageId !== v.id,
        isSplitChild: v.lineageId !== v.id && !v.sterile,
        spawnedByBoss: v.sterile && v.lineageId !== v.id,
        approachTime: Math.max(0, (tp.y - v.y) / Math.max(1, Math.abs(v.vy) + 1)),
        crowdingScore: nearby.reduce((count, o) => count + (o.id !== v.id && Math.hypot(o.x - v.x, o.y - v.y) < v.r * 3 ? 1 : 0), 0),
        blocksEscapeRoute: Math.abs(v.x - tp.x) < v.r + 40,
        threatRadius: v.r + (v.priming ? explodeRange(v.r, v.rank) : 0),
        abilityPhase: threatAbilityPhase,
        abilityEndsAt: bossTelegraph ? v.bossWarningUntil / 1000 : abilityState?.endsAt,
        // 中型冲击波只推动其他病毒，不直接伤害玩家；AI 通过实体未来轨迹规避，
        // 不能把整个冲击圈误判为不可进入的致死区域。
        // Mid waves rearrange enemies and charger warnings are directional lanes;
        // neither should be treated as a circular no-go zone by the autopilot.
        // 原有逻辑对 dash 型 Boss 强制清零预警圈，AI 完全缺失对 Boss 技能范围
        // 的感知，反而更容易冲进技能圈。Phase 8：dash 型 Boss 也保留其技能预警圈
        // （fast/charger 等自身 profile 有 warningRadius；mid 冲击波仍不当作禁区）。
        abilityWarningRadius: v.type === 'mid' ? 0
          : circularBossWarning || abilityProfile(v.type, v.rank).warningRadius,
      }
    })
    for (let i = 0; i < world.orbs.length; i++) {
      const o = world.orbs[i]
      threats.push({
        id: -i - 1, type: 'orb', rank: 'normal', x: o.x, y: o.y, vx: o.vx, vy: o.vy,
        radius: o.r + PLAYER_R, hpRatio: 1, shielded: false, phased: false,
        priming: false, blastRadius: 0, dash: false,
      })
    }
    // 掉落（金币/升级/治疗）：决策层按距离与优先级竞争拾取；救援/紧急闪避优先于拾取
    const drops = world.itemDrops.map(d => ({ x: d.x, y: d.y, priority: 2 }))
    // 倒地分工（提交 D，2026-09-10 修复死代码）：aiShips 已把倒地机体过滤掉了，
    // 若用 aiShips 构造分工名单，downed 恒为 false → 救援队永远为空（AI 从不救人）。
    // 必须用「全量机体状态」构造（未过滤的 ships），并限定只有 AI 可控机（aiShips 内）
    // 可以被指派救援任务——手动玩家机不受 AI 控制，不该占救援位。
const aiSet = new Set(aiShips.map(s => s.index))
    // 救援分工（2026-09-11 热忱 tie-break）：距离接近的两台机，rescueDevotion 高的先上。
    const rescueMap = assignRescuers(world.ships.map(s => ({
      id: s.index,
      x: s.x,
      y: s.y,
      downed: s.downed,
      dead: s.dead,
    })), s => aiSet.has(s.id), s => {
      const ship = world.ships.find(ss => ss.index === s.id)
      return ship?.persona ? ship.persona.rescueDevotion : 1
    })
    // 协同层产出（仅编队 ≥2 台 AI 时启用；单人/1 台 AI 直接跳过 → 下方全部走 NEUTRAL）：
    // 每帧一次的目标占位（贪心 + 粘性 + 每目标占用上限）与结果缓存，各机共享同一份。
    const coord = aiShips.length >= 2
      ? distributeClaims(aiShips.map(s => ({
          index: s.index,
          x: s.x,
          y: s.y,
          persona: s.persona || NEUTRAL_PERSONA,
          storedTargetId: s.brain ? s.brain.lockedTargetId : 0,
        })), threats)
      : null
    for (const ship of aiShips) {
      const selected = world.save.wingUnlocked[ship.wingId] ? ship.wingId : 'w1'
      // 编队站开：把其他存活机体位置交给决策层（评分惩罚叠点，紧急/救援路径不受影响）
      const mates = aiShips.filter(o => o !== ship && !o.downed && !o.dead).map(o => ({ x: o.x, y: o.y }))
      // 救援第一优先级：本机若被分工指派，把倒地者坐标与待救截止时间交给决策层，
      // 由机内 Rescue 分支决定路径（优先于攻击/拾取/输出站位）；无指派则 undefined。
      let rescueTarget: { x: number; y: number; expiresAt: number } | undefined
      for (const [rescuerIdx, downedIdx] of rescueMap) {
        if (rescuerIdx === ship.index) {
          const mate = world.ships.find(s => s.index === downedIdx)
          if (mate) rescueTarget = { x: mate.x, y: mate.y, expiresAt: mate.rescueUntil }
          break
        }
      }
      // 身份字段装配：persona 已在 makeShip 时由 personaFor 确定（0 号玩家机未配置时
      // = NEUTRAL）；lane 只在编队时按机位轮转（ship.index−1 → 前/中/后 × 左/中/右），
      // 单机跳过协同层 → lane/targetClaim 缺省走决策层 NEUTRAL 默认值。
      const persona = ship.persona || NEUTRAL_PERSONA
      const lane = coord ? laneForPosition(ship.index - 1) : undefined
      const targetClaim = coord ? coord.claims.get(ship.index) : undefined
      const decision = ship.brain!.decide({
        width: world.W,
        height: world.H,
        top: world.topPad,
        now: world.now,
        playerX: ship.x,
        playerY: ship.y,
        slowed: world.now < ship.slowUntil,
        invincible: world.now < ship.invincibleUntil,
        invincibleMs: Math.max(0, ship.invincibleUntil - world.now),
        threats,
        drops,
        tactics: weaponAIProfile(wingmanDef(selected)),
        weaponId: selected,
        sanctuaryReady: ship.wing.sanctuaryReady,
        mates,
        rescue: rescueTarget,
        persona,
        lane,
        targetClaim,
      })
      world.metrics.aiState = decision.state
      world.metrics.aiTarget = decision.targetId
      world.metrics.aiReason = decision.reason
      world.metrics.aiMinClearance = decision.minClearance
      if (decision.state === 'Evade' && ship.lastAiState !== 'Evade') world.metrics.aiDodges += 1
      if (decision.state === 'Rescue') world.metrics.aiRescueFrames += 1
      // 编队差异化指标：本帧占用目标去重数（aiSpreadSum）与帧数（aiSpreadFrames），
      // 模拟器端输出 spread = 平均每帧不同目标数（同武器 10 机分化度的量纲之一）。
      if (coord) {
        world.metrics.aiSpreadFrames += 1
        world.metrics.aiSpreadSum += coord.distinctTargets
      }
      ship.lastAiState = decision.state
      ship.tx = Math.max(PLAYER_R, Math.min(world.W - PLAYER_R, decision.x))
      ship.ty = Math.max(world.topPad + 40, Math.min(world.H - PLAYER_R, decision.y))
    }
  }

