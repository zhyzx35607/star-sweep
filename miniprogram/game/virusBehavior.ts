// 病毒类型行为：updateViruses 主循环里的"基础种类行为"分支链（track/slow/shield/fan/healer/
// tadpole/magnet/vampire/devourer/summoner/ghost/frost/charger/mid/berserk 等）。
// 从 world.ts 拆出（纯结构重构，分支体逐字搬运，this 换为传入的 world）；
// 只负责类型专属行为与 speedMul 调整，位移/边界/技能状态机仍在 world.ts 骨架。
// 2026-09-04 用户 21 条重规整：本文件为行为层事实源（一览）——
//   1) normal 群速按份数量化；4) track 侦测 160+追击按衔级；5) slow 只留预警脉冲；
//   11) max cd 2s 每窝 3/4/5 只；13) magnet 被动+主动双节奏；14) vampire 0.5s/5% 吸血；
//   15) devourer 只吃 ≤ 自身者 + 精英以上生长/进化；16) summoner 随机复制体至多 2 次；
//   18) frost 冻住 + elite+ 霜冻领域；20) charger 随机方向；22) berserk 固定狂暴速度。
import {
  BERSERK_ACTIVE_SPEED, BERSERK_RAGE_SPEED, BERSERK_RAGE_TELEGRAPH_MS,
  CHARGER_DASH_SPEED,
  DEATH_SPELL_INFECTION_RANGE_MUL,
  DEVOURER_BOSS_CAP, DEVOURER_GROW,
  FROST_AURA_RANGE, FROST_AURA_SLOW_PCT, FROST_FREEZE_MS, FROST_RANGE,
  AURA_SMALL_RANGE_BY_RANK, HEAL_AURA_CAP_PCT, HEAL_AURA_RANK_PCT,
  MAGNET_ACTIVE_PULL, MAGNET_PULL_BY_RANK, MAGNET_RANGE_BY_RANK,
  NORMAL_PACK_MIN, NORMAL_PACK_RANGE, normalPackSpeed,
  RANK_SIZE_TIER_FLOOR,
  SLOW_PULSE_SLOW, SLOW_FACTOR,
  splitCountOf,
  SPORE_CLOUD_TTL_RANK,
  SUMMONER_ALIVE_CAP_BY_RANK, SUMMONER_CHILD_HP, MAX_SUMMON_CHAIN_DEPTH,
  TADPOLE_CHILD_CAP, TADPOLE_CHILD_HP, TADPOLE_CHILD_SIZE_RATIO, TADPOLE_RANK_CHILDREN, BRED_HOMING_TURN_RATE,
  TRACK_CHASE_RATIO, TRACK_RANGE, TRACK_TURN_RATE,
  VAMPIRE_DRAIN_PCT,
  VIRUS_BASE_RADIUS, VIRUS_DEFS, VIRUS_MIN_RADIUS,
  virusRadiusForTier,
} from './config'
import { VirusRank, VirusType } from './types'
import { VirusAbilityProfile, VirusAbilityState } from './virusAbilities'
import { PLAYER_R, Virus } from './worldTypes'
import type { GameWorld } from './world'

// 不可闪避机制逐帧放行（world.updateViruses 计算）：§1.1 第 13 条同帧叠加禁令。
// 2026-09-04：slow 贴身光环移除（改脉冲），不可闪避集合 → frost 霜冻领域 + magnet 牵引。
export type UndodgeableGate = 'frost' | 'pull' | 'both'

export function applyVirusTypeBehavior(
  world: GameWorld, v: Virus, dt: number, ability: VirusAbilityProfile, abilityState: VirusAbilityState, speedMul: number,
  undodgeable: UndodgeableGate = 'both',
): number {
  // ---- 基础种类行为 ----
  // 全屏智能追踪（2026-09-22：蝌蚪繁殖子代专属 homing 标记）：以普通病毒速度
  // VIRUS_DEFS.normal.speed 全屏锁定最近玩家，像跟踪导弹一样转向逼近（无 TRACK_RANGE
  // 160px 侦测距离限制）。只改 vx/vy 方向，碰撞/边界/无敌仍在 world 骨架统一结算；
  // 同帧返回，不与其他种类行为叠加（homing 子代均为 normal 型，无额外机制冲突）。
  if (v.homing) {
    const tp = world.nearestShip(v.x, v.y)
    const dx = tp.x - v.x
    const dy = tp.y - v.y
    const d = Math.sqrt(dx * dx + dy * dy) || 1
    const chase = VIRUS_DEFS.normal.speed
    const turn = BRED_HOMING_TURN_RATE
    v.vx += ((dx / d) * chase - v.vx) * Math.min(1, dt * turn)
    v.vy += ((dy / d) * chase - v.vy) * Math.min(1, dt * turn)
    if (!v.alerted) {
      v.alerted = true
      world.fx.addText(v.x, v.y - v.r - 8, '追踪!', '#7e57c2')
    }
    return speedMul
  }
  // 普通病毒群速（2026-09-04 用户重规整）：150px 内 ≥2 只同类时，整群按同类只数
  // 获得 [12×(x−1)]% 额外移速（x = 含自身）。抱团越密越快（群体压迫可读、可分割）。
  if (v.type === 'normal') {
    let sameType = 1 // 含自身
    for (const other of world.queryViruses(v.x, v.y, NORMAL_PACK_RANGE)) {
      if (other.id !== v.id && !other.dead && other.type === 'normal') sameType += 1
      if (sameType >= 5) break
    }
    const packSpeed = normalPackSpeed(sameType)
    if (sameType >= NORMAL_PACK_MIN) speedMul = Math.max(speedMul, packSpeed)
  }
  // ---- 中型病毒：范围冲击波（推挤友军，制造阵形缺口）----
  if (v.type === 'mid' && abilityState.phase === 'active' && v.actionTimer === 0) {
    // 2026-09-15 批 C：统一按 ability.range（= RANK_RANGE_BY_RANK.mid 240，全衔级）。
    // 2026-09-16 用户定稿：冲击力随体型增加——基数 155 ×（本体半径/42 基准），
    // 普通 42px = 155（与旧值逐点一致）、Boss 92.4px = 341（大体积 = 强推排）。
    const range = ability.range
    world.fx.rings.push({ x: v.x, y: v.y, r: 20, maxR: range, ttl: 0.55, maxTtl: 0.55, color: VIRUS_DEFS.mid.color })
    for (const other of world.viruses) {
      if (other.id === v.id || other.dead) continue
      const ox = other.x - v.x
      const oy = other.y - v.y
      const d = Math.hypot(ox, oy) || 1
      if (d < range) {
        const push = 155 * (v.r / VIRUS_BASE_RADIUS) * (1 - d / range)
        other.vx += (ox / d) * push
        other.vy += (oy / d) * push
      }
    }
    v.actionTimer = 9999
  } else if (v.type === 'track') {
    // 追踪：侦察到玩家后锁定追击（侦测 160px、追击速度 fast×{0.7,0.8,0.9,1.0}）
    const tp = world.nearestShip(v.x, v.y)
    const dx = tp.x - v.x
    const dy = tp.y - v.y
    const d = Math.sqrt(dx * dx + dy * dy) || 1
    if (d < TRACK_RANGE) {
      if (!v.alerted) {
        v.alerted = true
        world.fx.addText(v.x, v.y - v.r - 8, '追踪!', '#ff6b6b')
      }
      const chaseRatio = TRACK_CHASE_RATIO[v.rank]
      const turnRate = TRACK_TURN_RATE[v.rank]
      const chase = VIRUS_DEFS.fast.speed * chaseRatio
      v.vx += ((dx / d) * chase - v.vx) * Math.min(1, dt * turnRate)
      v.vy += ((dy / d) * chase - v.vy) * Math.min(1, dt * turnRate)
    }
  } else if (v.type === 'slow') {
    // 2026-09-04 用户重规整：移除无预警贴身减速光环，仅保留可预警范围脉冲
    // （抬手可见、可走位反制）；命中 2s ×0.4（SLOW_PULSE_SLOW 时长 / SLOW_FACTOR
    // 移速乘数，与 Boss 迟滞领域同口径——slowPct 语义 = 速度乘数，越小越慢）。
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      const range = ability.range
      world.fx.rings.push({ x: v.x, y: v.y, r: 20, maxR: range, ttl: 0.35, maxTtl: 0.35, color: VIRUS_DEFS.slow.color })
      for (const ship of world.ships) {
        if (ship.downed || ship.dead) continue
        const distance = Math.hypot(ship.x - v.x, ship.y - v.y)
        if (distance < range) {
          ship.slowUntil = Math.max(ship.slowUntil, world.now + SLOW_PULSE_SLOW)
          ship.slowPct = SLOW_FACTOR
          ship.slowAppliedAt = world.now   // HUD 负面条：记录本次施加时刻
          world.fx.addText(ship.x, ship.y - 30, '迟滞!', VIRUS_DEFS.slow.color)
        }
      }
    }
  } else if (v.type === 'shield') {
    // 2026-09-04：光环（SHIELD_AURA 作废）——护盾是纯本体格挡，出现在主动窗口。
    if (v.rank !== 'boss' && v.rank !== 'miniboss') {
      v.shieldOn = abilityState.phase === 'active'
    }
  } else if (v.type === 'fan' && v.rank !== 'boss' && v.rank !== 'miniboss') {
    // 弧线横扫（Phase 9 重做 + 2026-09-04 全分裂体可扫）：预警锁角 → 主动两段扫 → 恢复。
    v.phaseTimer += dt
    if (abilityState.phase === 'telegraph' && v.actionTimer === 0) {
      const tp = world.nearestShip(v.x, v.y)
      const dx = tp.x - v.x
      const dy = tp.y - v.y
      v.fanLockAngle = Math.atan2(dy, dx)
      v.fanSweepAt = 0
      v.vx = Math.cos(v.fanLockAngle) * v.speed
      v.vy = Math.sin(v.fanLockAngle) * v.speed
      v.actionTimer = 9999
    }
    if (abilityState.phase === 'active') {
      const rank = v.rank as VirusRank
      const twoStages = rank === 'elite' || rank === 'miniboss'
      const firstMs = 520
      const secondMs = 460
      if (v.fanSweepAt === 0) v.fanSweepAt = world.now
      const activeMs = world.now - v.fanSweepAt
      const totalMs = twoStages ? firstMs + secondMs : firstMs
      const progress = Math.min(1, activeMs / totalMs)
      let sweepOffset: number
      if (!twoStages) {
        sweepOffset = 0.34 * progress
      } else if (progress < firstMs / totalMs) {
        const p1 = progress / (firstMs / totalMs)
        sweepOffset = 0.34 * p1
      } else {
        const p2 = (progress - firstMs / totalMs) / (secondMs / totalMs)
        sweepOffset = 0.34 - 0.62 * p2
      }
      const sweepAngle = v.fanLockAngle + sweepOffset
      const speed = VIRUS_DEFS.fast.speed * (twoStages ? 1.34 : 1.24)
      v.vx = Math.cos(sweepAngle) * speed
      v.vy = Math.sin(sweepAngle) * speed
      speedMul = world.skillSpeedMultiplier(v, twoStages ? 1.34 : 1.24)
    } else if (abilityState.phase === 'recovery') {
      v.vx = v.vx * 0.6
      v.vy = v.vy * 0.6 + 20 * dt
      v.fanLockAngle = 0
      v.fanSweepAt = 0
    }
  } else if (v.type === 'healer') {
    // 被动光环（A 需求）：常驻、不依赖技能状态机；影响范围随体型（AURA_SMALL_RANGE_BY_RANK）。
    // 每秒给范围内（含自身）未满血友军回血 HEAL_AURA_RANK_PCT[自身衔级]（BOSS 4% / 小Boss
    // 3% / 精英 2% / 普通 1%），单只回血上限比限伤低 2%（HEAL_AURA_CAP_PCT[目标衔级]），
    // 经 world.healVirus 单入口（治疗总量闸仍生效）。范围小档，与孢子/爆炸超大档拉齐。
    const auraPct = HEAL_AURA_RANK_PCT[v.rank]
    const range = AURA_SMALL_RANGE_BY_RANK[v.rank] ?? AURA_SMALL_RANGE_BY_RANK.normal
    const r2 = range * range
    for (const other of world.viruses) {
      if (other.dead) continue
      const dx = other.x - v.x
      const dy = other.y - v.y
      if (dx * dx + dy * dy > r2) continue
      if (other.hp >= other.maxHp) continue
      const rate = Math.min(auraPct, HEAL_AURA_CAP_PCT(other.rank))
      if (rate <= 0) continue
      const healed = world.healVirus(other, other.maxHp * rate * dt)
      if (healed > 0 && other.id !== v.id) world.fx.addText(other.x, other.y - other.r - 6, '+', '#4dd0e1')
    }
  } else if (v.type === 'tadpole' && v.rank !== 'boss' && v.rank !== 'miniboss') {
    // 蝌蚪繁殖（2026-09-04 用户重规整）：普通 2s 一窝 1 只；精英 5s 一窝 3 只
    // （TADPOLE_RANK_CHILDREN；boss/miniboss 由遭遇战技能托管）。
    // 2026-09-22 增强：繁殖出的个体病毒获得"全屏智能追踪"特殊技能——以普通病毒速度
    // 似跟踪导弹锁定最近玩家（homing:true，见顶层全屏转向块），组合压力显著提升。
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      const children = TADPOLE_RANK_CHILDREN[v.rank] ?? 1
      if (world.aliveOffspring(v) >= TADPOLE_CHILD_CAP) {
        world.metrics.deferredSpawns += 1
      } else {
        const childHp = Math.max(1, Math.round(v.maxHp * TADPOLE_CHILD_HP))
        for (let i = 0; i < children; i++) {
          world.spawnOrDefer('normal', 'normal', {
            x: v.x + (i - (children - 1) / 2) * (VIRUS_MIN_RADIUS * 1.2),
            y: v.y + v.r + 8,
            hp: childHp, r: Math.max(VIRUS_MIN_RADIUS, v.r * TADPOLE_CHILD_SIZE_RATIO), split: 0, lineageId: v.lineageId,
            homing: true,
          })
        }
        world.fx.addText(v.x, v.y - v.r - 6, `繁殖×${children}·追踪`, '#26a69a')
      }
    }
  } else if (v.type === 'magnet') {
    // 吸附（2026-09-04 重规整 + 2026-09-16 全面强化 + 2026-09-17 用户定稿）：
    // 被动牵引力按衔级（config MAGNET_PULL_BY_RANK 70/95/110/130）：
    // · 机体吸附**无上限**——范围内所有存活玩家机（含 AI/搭档）都被拖向本体，
    //   旧实现只拉最近一艘；
    // · **全衔级**群体吸附——范围内每个其他病毒个体（含其它吸附病毒：互吸成立，
    //   普通级不再独占机体吸附）都被拽向本体，与袭扰阵形配套；
    //   磁吸体同屏个体上限（5/6/7/10 按衔）在 spawning 入口闸（同衔存活到顶
    //   顺延 defer）。主动「磁吸脉冲」（cd 5s 预警 0.5s，释放强制拉 100px）保留。
    if (undodgeable === 'both' || undodgeable === 'pull') {
      const pullRate = MAGNET_PULL_BY_RANK[v.rank] ?? MAGNET_PULL_BY_RANK.normal
      const range = MAGNET_RANGE_BY_RANK[v.rank] ?? MAGNET_RANGE_BY_RANK.normal
      // 机体吸附（无上限）：范围内全部存活玩家机均被拖向本体（走位反制 = 拉出范围）
      for (const ship of world.ships) {
        if (ship.downed || ship.dead) continue
        const dx = v.x - ship.x
        const dy = v.y - ship.y
        const d = Math.sqrt(dx * dx + dy * dy) || 1
        if (d < range && d > v.r + PLAYER_R) {
          ship.x += (dx / d) * pullRate * dt
          ship.y += (dy / d) * pullRate * dt
          ship.x = Math.max(PLAYER_R, Math.min(world.W - PLAYER_R, ship.x))
          ship.y = Math.max(PLAYER_R, Math.min(world.H - PLAYER_R, ship.y))
          ship.pulledUntil = world.now + 200   // HUD 负面条：被磁吸牵引中（刷新式标记）
        }
      }
      // 群体吸附（全衔级）：范围内每个其他病毒（含其他吸附病毒，互相吸引）以
      // 0.8 系数拖向本体——蓄力自爆体/爆炸体/护卫被聚拢，群体效果 = 把敌方阵形
      // 拧成团（可预警、可反制）
      for (const other of world.viruses) {
        if (other.id === v.id || other.dead || other.priming) continue
        const odx = v.x - other.x
        const ody = v.y - other.y
        const od = Math.hypot(odx, ody) || 1
        if (od < range && od > v.r + other.r * 0.4) {
          const g = pullRate * 0.8 * dt
          other.vx += (odx / od) * g
          other.vy += (ody / od) * g
        }
      }
    }
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      // 磁吸脉冲（同机制广播）：范围内全部存活玩家机强制位移 MAGNET_ACTIVE_PULL
      for (const ship of world.ships) {
        if (ship.downed || ship.dead) continue
        const dx = v.x - ship.x
        const dy = v.y - ship.y
        const d = Math.sqrt(dx * dx + dy * dy) || 1
        if (d < ability.range && d > v.r + PLAYER_R) {
          ship.x += (dx / d) * MAGNET_ACTIVE_PULL
          ship.y += (dy / d) * MAGNET_ACTIVE_PULL
          ship.x = Math.max(PLAYER_R, Math.min(world.W - PLAYER_R, ship.x))
          ship.y = Math.max(PLAYER_R, Math.min(world.H - PLAYER_R, ship.y))
          ship.pulledUntil = world.now + 600   // HUD 负面条：磁吸脉冲强制位移后短暂显示
        }
      }
      world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: ability.range, ttl: 0.4, maxTtl: 0.4, color: VIRUS_DEFS.magnet.color })
    }
  } else if (v.type === 'vampire' && v.rank !== 'boss' && v.rank !== 'miniboss') {
    // 吸血节拍（2026-09-04 用户定稿）：0.5s 冷却、每次抽供体 5% 自身 maxHp
    // （不要求供体受伤、不按供体比例封顶——只受"供体保持 1 血"下限约束）。
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      const donor = world.drainDonor(v, AURA_SMALL_RANGE_BY_RANK[v.rank] ?? AURA_SMALL_RANGE_BY_RANK.normal)
      if (donor) {
        const amount = Math.max(1, Math.min(Math.max(0, donor.hp - 1), Math.ceil(v.maxHp * VAMPIRE_DRAIN_PCT)))
        // 2026-09-16 用户定稿：吸血无血量上限——不再按「自身 maxHp」封顶（v.hp 可越过
        // maxHp 继续堆血，直到供体不足），Boss 连线技能同口径（见 bossBehavior）。
        donor.hp -= amount
        v.hp += amount
        // 2026-09-24 用户定稿：同类互吸的超出部分**永久抬高上限**——v.hp 越过 maxHp
        // 的溢出直接并入 maxHp（分裂子体血量按父代 maxHp 结算，随之上探）；
        // 吸普通怪仍维持「hp 可超上限、上限不动」的旧口径。
        if (donor.type === 'vampire' && v.hp > v.maxHp) v.maxHp = v.hp
        world.fx.addText(donor.x, donor.y - donor.r - 6, `-${Math.round(amount)}`, '#c2185b')
        world.fx.addText(v.x, v.y - v.r - 6, `+${Math.round(amount)}`, '#ef9a9a')
      }
    }
  } else if (v.type === 'devourer') {
    // 吞噬（用户定稿——恢复"转化传染"语义，替代 09-04 的"吞没消失"口径）：
    // 主动每 2s（ability profile 周期）先转化射程内最近的合法目标（world.devourTarget
    // 保证 target 是「次一级」单位：boss→miniboss、miniboss→elite、elite→normal，
    // 普通个体额外要求分裂级数严格高于目标），转化后目标保留存活、变为与本体完全一致的
    // devourer（type/rank/体型/分裂等级由 devourConvert 统一结算，不是击杀）；精英+
    // 同一节拍附带体型成长：每次释放后真实半径 ×1.05（DEVOURER_GROW）。
    // 进化阈（2026-09-24 用户定稿）：升小Boss 阈 = **Boss 分裂子代体型**（tier5 =
    // 71.4px），升 Boss 阈 = **Boss 默认体型**（tier6 = 92.4px）。旧口径（2026-09-11
    // v2 §1）固定精英档 tier4 = 56.7px 且 Math.min 钳制——elite 涛死在阈值、miniboss
    // 因 before < threshold 永假彻底卡死（只有 boss 分支能长），已作废。boss 不进化、
    // 只允许膨胀到自身基准半径 ×1.75（DEVOURER_BOSS_CAP）。体型 = 真实半径 r：
    // 转化判定、碰撞、渲染、阈值同源。
    v.shieldOn = false
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      if (v.rank !== 'normal') {
        // 精英+ 生长节拍先于转化结算：转化目标以吞噬者「本次释放后的体型」为准
        // （目标与本体完全同 body，包括本次 ×1.05 增长）。
        v.r = Math.max(v.r, VIRUS_MIN_RADIUS)
        if (v.rank === 'boss') {
          v.r = Math.min(v.baseRadius * DEVOURER_BOSS_CAP, v.r * DEVOURER_GROW)
        } else {
          const next: Record<VirusRank, VirusRank> = { normal: 'elite', elite: 'miniboss', miniboss: 'boss', boss: 'boss' }
          const evolved = next[v.rank]
          // 阈 = 下一衔的公开体型基准（RANK_SIZE_TIER_FLOOR：miniboss tier5 / boss tier6）
          const threshold = virusRadiusForTier(world.W, RANK_SIZE_TIER_FLOOR[evolved])
          const before = v.r
          v.r = v.r * DEVOURER_GROW
          // 单向晋升：只有从阈值下方「本次释放」跨过标准才 +1 衔。
          if (v.r >= threshold && before < threshold && evolved !== v.rank) {
            v.rank = evolved
            v.splitLevel = Math.min(5, v.splitLevel + 1)
            // 体型状态同步进化（2026-09-28 用户实测 bug「进化到 Boss 后体型不增长」）：
            // sizeTier 旧值停在出生档（elite = tier4），① 死亡分裂子体按 tier−1 查表
            // 会远小于新衔级树（boss 树应为 tier5）；② baseRadius 不更新时 boss 膨胀
            // 上限 DEVOURER_BOSS_CAP = 56.7×1.75 ≈ 99px，进化完成当帧 r 已 ≈100，
            // 下一拍反被钳缩——视觉上「进化到 Boss 后不再长大」。转化路径
            // （world.devourConvert）本就整组同步，进化路径必须同口径。
            v.sizeTier = RANK_SIZE_TIER_FLOOR[evolved]
            v.baseRadius = virusRadiusForTier(world.W, RANK_SIZE_TIER_FLOOR[evolved])
            world.fx.addText(v.x, v.y - v.r - 14, '进化!', '#9c27b0')
          }
        }
        world.fx.rings.push({ x: v.x, y: v.y, r: v.r / 2, maxR: v.r + 40, ttl: 0.5, maxTtl: 0.5, color: '#9c27b0' })
      }
      const prey = world.devourTarget(v)
      if (prey) {
        // 生长节拍已先行结算，转化复制的是 devourer 本次释放后的当前体型。
        world.devourConvert(v, prey)
        world.fx.rings.push({ x: prey.x, y: prey.y, r: prey.r / 2, maxR: prey.r + 40, ttl: 0.45, maxTtl: 0.45, color: '#9c27b0' })
      }
    }
  } else if (v.type === 'split') {
    // 亡语感染（2026-09-24 用户定稿，**全衔级**，含普通个体）：
    // 主动释放后永久改变范围（自身体型半径 ×1.5）内**其他类型**病毒的本代分裂——
    // 份数 = 施放者衔级口径、血池 ×1.5 均分（world.killVirus deathSpell 结算；
    // 数量非级数，splitLevel 0 强制赋予一次分裂）。Boss/小Boss 走 executeBossSkill。
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      const range = v.r * DEATH_SPELL_INFECTION_RANGE_MUL
      // 低衔技能不替换高衔技能（2026-09-24 用户定稿）：已有更高衔感染时本次跳过
      const ORDER: Record<VirusRank, number> = { normal: 0, elite: 1, miniboss: 2, boss: 3 }
      let infected = 0
      for (const other of world.viruses) {
        if (other.id === v.id || other.dead || other.priming || other.type === v.type) continue
        if (Math.hypot(other.x - v.x, other.y - v.y) > range + other.r * 0.4) continue
        const prev = other.deathSpell
        if (prev && ORDER[prev.rank] > ORDER[v.rank]) continue
        // 仅作用「这一代」：份数 = 施放者衔级口径（normal 3/elite 4/miniboss 5/boss 6）；
        // 子代不继承（killVirus 消费后不留存）
        other.deathSpell = { count: splitCountOf('split', v.rank), rank: v.rank }
        infected += 1
        world.fx.addText(other.x, other.y - other.r - 10, '亡语感染!', '#b565d8')
      }
      world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: range, ttl: 0.5, maxTtl: 0.5, color: '#b565d8' })
      if (infected > 0) world.metrics.abilityReleases.splitInfect = (world.metrics.abilityReleases.splitInfect || 0) + infected
    }
  } else if (v.type === 'summoner') {
    // 召唤（2026-09-04 重规整 + 2026-09-16 用户重定稿 + 2026-09-22 自我复制）：
    // 随机新类型复制体（同体型/衔级/分裂深度），子代血量 = 自身 50%；每个召唤者个体独立的
    // 同屏存活上限 SUMMONER_ALIVE_CAP_BY_RANK（boss/miniboss ≤2、elite ≤3、normal ≤5），
    // 按 summonerId 精确归属计数（后代死亡即释放额度，cd 走完可再召）。
    // 2026-09-22：召唤池重新纳入「召唤者自身」——召唤病毒可召唤出另一只召唤病毒，
    // 实现自我复制链；代际用 summonerDepth 约束：原生 depth=0 召出 depth=1（非 sterile，
    // 可继续召），depth>=MAX_SUMMON_CHAIN_DEPTH 的召唤子代转为 sterile，链长封顶防爆炸。
    if (!v.sterile && abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      const cap = SUMMONER_ALIVE_CAP_BY_RANK[v.rank] ?? 2
      if (world.aliveSummonsOf(v) >= cap) {
        world.metrics.deferredSpawns += 1
      } else {
        // 召唤池（2026-09-22 起）：除「普通病毒」外的全部类型（含 summoner 自身），
        // 19 种随机取一（含磁吸/幽灵/狂暴等重机制，同体型/同衔级/同分裂深度）。
        const pool: VirusType[] = (Object.keys(VIRUS_DEFS) as VirusType[]).filter(t => t !== 'normal')
        const childType = pool[Math.floor(world.random() * pool.length)]
        const childSterile = childType === 'summoner'
          ? v.summonerDepth >= MAX_SUMMON_CHAIN_DEPTH
          : true
        const childDepth = v.summonerDepth + (childType === 'summoner' ? 1 : 0)
        world.spawnOrDefer(childType, v.rank, {
          x: v.x, y: v.y + v.r + 6,
          hp: Math.max(1, Math.round(v.maxHp * SUMMONER_CHILD_HP)),
          r: v.r, split: v.splitLevel, sterile: childSterile, lineageId: v.lineageId, summonerId: v.id,
          summonerDepth: childDepth,
        })
        world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: v.r + 24, ttl: 0.3, maxTtl: 0.3, color: '#ffcc33' })
        world.fx.addText(v.x, v.y - v.r - 8, `召唤×${abilityState.releases + 1}`, '#ffcc33')
      }
    }
  } else if (v.type === 'spore') {
    // 孢子（2026-09-16 用户重定稿：由被动死亡云升级为主动技能）：telegraph 阶段画预警
    // 圈（可读、可走位），active 瞬间放出一朵与本体同半径的孢子云（r = v.r、中心 =
    // 本体中心，clouds 吞噬穿过它的玩家子弹）。死亡孢云仍保留在 killVirus 结算，主动
    // 云与死亡云并存；boss/miniboss 走遭遇战技能（executeBossSkill case 'spore' 同口径）
    if (abilityState.phase === 'telegraph') {
      world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: v.r + 14, ttl: 0.08, maxTtl: 0.6, color: '#a5d6a7' })
    } else if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.actionTimer = 9999
      world.clouds.push({
        x: v.x, y: v.y,
        r: Math.max(VIRUS_MIN_RADIUS, Math.round(v.r)),
        until: world.now + SPORE_CLOUD_TTL_RANK[v.rank],
      })
      world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: v.r * 2, ttl: 0.3, maxTtl: 0.3, color: '#a5d6a7' })
    }
  } else if (v.type === 'ghost') {
    if (abilityState.phase === 'active' && v.actionTimer === 0) {
      v.x = v.abilityTargetX
      v.y = v.abilityTargetY
      const tp = world.nearestShip(v.x, v.y)
      const dx = tp.x - v.x
      const dy = tp.y - v.y
      const distance = Math.hypot(dx, dy) || 1
      const ambushSpeed = VIRUS_DEFS.fast.speed * 1.02
      v.vx = (dx / distance) * ambushSpeed
      v.vy = (dy / distance) * ambushSpeed
      v.actionTimer = 9999
    }
  } else if (v.type === 'frost' && v.rank !== 'boss' && v.rank !== 'miniboss') {
    // 冻住（2026-09-04 用户重规整）：命中机体"冻住"（root，不可移动）持续 FROST_FREEZE_MS，
    // 不再是减速；附带霜冻领域（精英+，aura 30% 减速不可闪避）。
    const auraR = FROST_AURA_RANGE[v.rank] ?? 0
    if (auraR > 0 && (undodgeable === 'both' || undodgeable === 'frost')) {
      for (const ship of world.ships) {
        if (ship.downed || ship.dead) continue
        const distance = Math.hypot(ship.x - v.x, ship.y - v.y)
        if (distance < auraR) {
          // aura 持续减速 30%（仅当不在冻住状态时生效，冻结优先级更高）
          if (ship.frozenUntil <= world.now) {
            ship.slowUntil = Math.max(ship.slowUntil, world.now + 90)
            ship.slowPct = Math.min(ship.slowPct, FROST_AURA_SLOW_PCT)
            ship.slowAppliedAt = world.now   // HUD 负面条：持续刷新型，条恒接近满
          }
        }
      }
    }
    if (abilityState.phase === 'active' && v.actionTimer === 0
      && Math.hypot(world.nearestShip(v.x, v.y).x - v.x, world.nearestShip(v.x, v.y).y - v.y) < FROST_RANGE) {
      v.actionTimer = 9999
      const tp = world.nearestShip(v.x, v.y)
      tp.frozenUntil = world.now + FROST_FREEZE_MS
      world.fx.rings.push({ x: v.x, y: v.y, r: 20, maxR: FROST_RANGE, ttl: 0.4, maxTtl: 0.4, color: '#4fc3f7' })
      world.fx.addText(tp.x, tp.y - 30, '冻结!', '#4fc3f7')
    }
  } else if (v.type === 'charger' && v.rank !== 'boss' && v.rank !== 'miniboss') {
    // 无瞄准（2026-09-04 用户定稿）：预警阶段即随机取一个方向（无法预测、无法背身
    // 躲避），主动阶段沿该方向冲出。2026-09-07 用户定稿：冲刺 3s（duration，
    // dashUntil = telegraph+duration）、CD 5s；速度为绝对速度 = 同衔级狂暴×0.8
    // （CHARGER_DASH_SPEED，不再乘 1.62 通用倍率）。
    if (abilityState.phase === 'telegraph' && v.actionTimer === 0) {
      const a = world.random() * Math.PI * 2
      v.vx = Math.cos(a) * v.speed
      v.vy = Math.sin(a) * v.speed
      v.dashUntil = world.now + (ability.telegraph + ability.duration) * 1000
      v.actionTimer = 9999
    }
    if (abilityState.phase === 'active') speedMul = Math.max(speedMul, CHARGER_DASH_SPEED[v.rank] / Math.max(1, v.speed))
  } else if (v.type === 'reflector') {
    v.phaseTimer += dt // 投影扇区偏转仍是核心生存机制；吸收在 damageVirus 结算
  }

  // 狂暴（2026-09-04 用户定稿 + 2026-09-16 重定稿）：跌破 50% 血立即进入狂暴——不再有
  // 蓄力硬直（BERSERK_RAGE_TELEGRAPH_MS = 0），常驻固定 224px/s（= 快速病毒 ×1.7）。
  // elite+ 另有主动爆发（cd 4s / duration 1.5s / 速度按 BERSERK_ACTIVE_SPEED）。
  if (v.type === 'berserk' && v.hp < v.maxHp / 2) {
    if (!v.alerted) {
      v.alerted = true
      v.actionTimer = world.now + BERSERK_RAGE_TELEGRAPH_MS
      if (BERSERK_RAGE_TELEGRAPH_MS > 0) {
        world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: v.r + 26, ttl: BERSERK_RAGE_TELEGRAPH_MS / 1000, maxTtl: BERSERK_RAGE_TELEGRAPH_MS / 1000, color: VIRUS_DEFS.berserk.color })
      }
      world.fx.addText(v.x, v.y - v.r - 10, '狂暴!', VIRUS_DEFS.berserk.color)
    }
    if (v.actionTimer > world.now) {
      speedMul = Math.min(speedMul, 0.3)
    } else {
      // 常驻固定速度（绝对 px/s）：狂暴速度与自身原生速度的比 = RAGE / v.speed
      const rageSpeed = BERSERK_RAGE_SPEED
      const activeBonus = abilityState.phase === 'active' ? BERSERK_ACTIVE_SPEED[v.rank] : rageSpeed
      speedMul = Math.max(speedMul, activeBonus / Math.max(1, v.speed))
    }
  }
  return speedMul
}