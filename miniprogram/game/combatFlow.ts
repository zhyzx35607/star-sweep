// 投射物与命中管线：主武器/副武器子弹与 Boss 弹幕的推进、子弹命中结算（AoE/反弹/穿透/
// 增幅线）、玩家碰撞（病毒/弹幕）。从 world.ts 拆出（纯结构重构，方法体逐字搬运）。
import { sourceMetrics } from './combat'
import { BoostLine, Bullet, PLAYER_R, Virus } from './worldTypes'
import type { GameWorld } from './world'

export function updateBullets(world: GameWorld, dt: number): void {
    // 增幅线：任一机体部署的有效线体都能增强穿线的主武器子弹。
    // 倒地/阵亡机的部署物停摆（2026-09-28 修复 P2：与"倒地=退出战斗"语义一致）。
    let line: BoostLine | null = null
    for (const ship of world.ships) {
      if (ship.downed || ship.dead) continue
      const l = ship.wing.boostLine
      if (l && l.until > world.now) {
        line = l
        break
      }
    }
    for (const b of world.bullets) {
      b.age = (b.age || 0) + dt
      if (b.homing) {
        // 导弹尾迹
        world.fx.pushParticle({
          x: b.x, y: b.y, vx: 0, vy: 40, r: 2.5, color: b.color || '#c0a0ff', ttl: 0.22,
        })
        // 锁定目标：丢失后按武器定位重选（跟踪导弹锁血牛，蜂群/浮游锁最近）
        let target: Virus | null = null
        if (b.targetId) {
          target = world.viruses.find(v => v.id === b.targetId && !v.dead && !v.priming && !world.isPhased(v)) || null
        }
        if (!target) {
          target = b.lockMode === 'maxHp' ? world.highestHpVirus() : world.nearestVirus(b.x, b.y)
          b.targetId = target ? target.id : 0
        }
        if (target) {
          // 惯性转向：角速度受限，速度逐渐提到上限
          const desired = Math.atan2(target.y - b.y, target.x - b.x)
          const cur = Math.atan2(b.vy, b.vx)
          let diff = desired - cur
          while (diff > Math.PI) diff -= Math.PI * 2
          while (diff < -Math.PI) diff += Math.PI * 2
          const maxTurn = (b.turn || 6) * dt
          const next = cur + Math.max(-maxTurn, Math.min(maxTurn, diff))
          const speed = Math.min(460, Math.hypot(b.vx, b.vy) + 300 * dt)
          b.vx = Math.cos(next) * speed
          b.vy = Math.sin(next) * speed
        } else if (b.swarm) {
          // 蜂群导弹：场上没有目标时原地盘旋，等待新目标出现；超龄自然消失，防止无目标场景堆积
          if ((b.age || 0) > 12) {
            b.y = -999
            continue
          }
          const t = (b.age || 0) * 6
          b.vx = Math.cos(t) * 80
          b.vy = Math.sin(t) * 80
        }
      }
      const prevY = b.y
      b.x += b.vx * dt
      b.y += b.vy * dt
      if (b.bounce) {
        // 能量炮（Phase 6 改造）：触及屏幕边缘反弹；炮弹不再因能量耗尽/超龄消失，
        // 场内留存（生命周期由发射端 maxAlive FIFO 硬上限接管，见 weapons.updateBounceCannon）。
        // 每次触边反弹单次伤害按 decay 衰减，不低于出膛时锁定的 hitFloor（伤害地板）。
        let bounced = false
        if (b.x < b.r) { b.x = b.r; b.vx = Math.abs(b.vx); bounced = true }
        else if (b.x > world.W - b.r) { b.x = world.W - b.r; b.vx = -Math.abs(b.vx); bounced = true }
        if (b.y < world.topPad + b.r) { b.y = world.topPad + b.r; b.vy = Math.abs(b.vy); bounced = true }
        else if (b.y > world.H - b.r) { b.y = world.H - b.r; b.vy = -Math.abs(b.vy); bounced = true }
        if (bounced && b.decay !== undefined && b.decay < 1) {
          b.dmg = Math.max(b.hitFloor ?? 1, b.dmg * b.decay)
        }
      }
      // 增幅线：穿过的主武器子弹火力增强。buff 是子弹生命周期内的永久属性
      // （boostDmg/dmg/color 一旦写入就不再随时间回退），boostGlowUntil 只负责
      // 穿线瞬间的短促高亮（视觉），不是 buff 的持续时间。
      if (line && b.source === 'main' && prevY > line.y && b.y <= line.y && b.x > line.x1 && b.x < line.x2 && !b.boosted) {
        b.boosted = true
        b.boostColor = '#ffd54a'
        b.boostGlowUntil = world.now + 260
        b.baseDmg = b.baseDmg || b.dmg
        b.boostDmg = b.baseDmg * line.boostPct
        b.dmg += b.boostDmg
        b.color = b.boostColor
        world.metrics.boostlineTriggers += 1
        world.metrics.boostedBullets += 1
      }
    }
    world.bullets = world.bullets.filter(b => b.y > -20 && b.y < world.H + 20 && b.x > -20 && b.x < world.W + 20)
  }

  // Boss 弹幕：缓慢飞向玩家，可被子弹击碎
export function updateOrbs(world: GameWorld, dt: number): void {
    for (const o of world.orbs) {
      o.x += o.vx * dt
      o.y += o.vy * dt
    }
    world.orbs = world.orbs.filter(o => o.y > -20 && o.y < world.H + 20 && o.x > -20 && o.x < world.W + 20)
  }

export function handleBulletHits(world: GameWorld, ): void {
    world.rebuildVirusGrid()
    const deadBullets = new Set<Bullet>()
    for (const b of world.bullets) {
      if (deadBullets.has(b)) continue
      // 孢子云吞噬子弹
      let absorbed = false
      for (const c of world.clouds) {
        const cdx = b.x - c.x
        const cdy = b.y - c.y
        if (cdx * cdx + cdy * cdy < c.r * c.r) {
          absorbed = true
          break
        }
      }
      if (absorbed) {
        deadBullets.add(b)
        world.fx.pushParticle({ x: b.x, y: b.y, vx: 0, vy: 20, r: 2.5, color: '#7cb342', ttl: 0.25 })
        continue
      }
      // 子弹可击碎 Boss 弹幕
      let blocked = false
      for (const o of world.orbs) {
        const dx = o.x - b.x
        const dy = o.y - b.y
        const rr = o.r + b.r
        if (dx * dx + dy * dy < rr * rr) {
          o.y = world.H + 999
          deadBullets.add(b)
          world.fx.boom(b.x, b.y, '#ff8a80', 5)
          blocked = true
          break
        }
      }
      if (blocked) continue
      world.orbs = world.orbs.filter(o => o.y < world.H + 20)

      for (const v of world.queryViruses(b.x, b.y, Math.max(180, b.aoe + 180))) {
        if (v.priming || v.dead) continue // 蓄力中的爆炸病毒与尸体不再被子弹命中
        if (world.isPhased(v)) continue // 幽灵相位化：子弹直接穿过
        if (b.hitIds && b.hitIds.indexOf(v.id) >= 0) continue // 穿透弹不重复结算
        const dx = v.x - b.x
        const dy = v.y - b.y
        const rr = v.r + b.r
        if (dx * dx + dy * dy > rr * rr) continue
        if (b.aoe > 0) {
          // 导弹：范围伤害 + 范围冲击环提示
          deadBullets.add(b)
          world.fx.boom(b.x, b.y, b.color || '#c0a0ff', 12)
          world.fx.rings.push({ x: b.x, y: b.y, r: 8, maxR: b.aoe, ttl: 0.25, maxTtl: 0.25, color: b.color || '#c0a0ff' })
          for (const other of world.queryViruses(b.x, b.y, b.aoe + 180)) {
            if (world.isPhased(other)) continue
            const ox = other.x - b.x
            const oy = other.y - b.y
            if (ox * ox + oy * oy < (b.aoe + other.r) * (b.aoe + other.r)) {
              if (other.id === v.id) damageBulletTarget(world, other, b, false)
              else world.damageVirus(other, b.dmg * (b.splashPct || 0.55), b.source, { projectile: false })
            }
          }
          break
        }
        if (b.bounce) {
          // 能量炮（Phase 6 改造）：同一目标 0.3s 内不重复结算；命中不再消耗能量，
          // 炮弹继续留存（每次碰撞均可造成伤害）。对 Boss 级巨体拉长到 0.6s（弹开巨体需要重新加速）
          const rehitGap = v.rank === 'boss' || v.rank === 'miniboss' ? 600 : 300
          // ?? 而非 ||：hitAt 记录值 0（时间原点首帧命中）是有效时间戳，不能被当成"未命中过"
          if (b.hitAt && world.now - (b.hitAt[v.id] ?? -1000) < rehitGap) continue
          if (b.hitAt) b.hitAt[v.id] = world.now
          damageBulletTarget(world, v, b, true)
          continue
        }
        const applied = damageBulletTarget(world, v, b, true)
        // 命中附加：减速/中毒
        if (applied && b.slowPct) {
          v.slowUntil = world.now + (b.slowTtl || 1.5) * 1000
          v.slowPct = b.slowPct
          sourceMetrics(world.metrics, b.source).controlSeconds += b.slowTtl || 1.5
        }
        if (applied && b.dotDps) {
          v.dotDps = b.dotDps
          v.dotUntil = world.now + (b.dotTtl || 3) * 1000
          v.dotSource = b.source
        }
        // 穿透弹：命中不消失
        if (b.pierce && b.pierce > 0) {
          b.pierce--
          if (b.hitIds) b.hitIds.push(v.id)
        } else {
          deadBullets.add(b)
          break
        }
      }
    }
    if (deadBullets.size > 0) {
      world.bullets = world.bullets.filter(b => !deadBullets.has(b))
    }
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

export function damageBulletTarget(world: GameWorld, v: Virus, b: Bullet, projectile: boolean): boolean {
    const boost = b.boostDmg || 0
    const behaviorMul = b.source === 'energy' && v.type === 'berserk' ? 0.65 : 1
    const missileMul = b.source === 'missile' && v.rank === 'boss' ? 2
      : b.source === 'missile' && v.rank === 'miniboss' ? 1.3 : 1
    const floaterMul = b.source === 'floater' && v.splitCount === 3 ? 1.5 : 1
    const applied = world.damageVirus(v, Math.max(0, b.dmg - boost) * behaviorMul * missileMul * floaterMul, b.source, {
      projectile, projectileX: b.x, projectileY: b.y,
    })
    if (applied && boost > 0) {
      const metric = sourceMetrics(world.metrics, 'boostline')
      const before = metric.damage
      const boostRankMul = v.rank === 'boss' ? 0.45 : v.rank === 'miniboss' ? 0.7 : 1
      if (world.damageVirus(v, boost * boostRankMul, 'boostline', { projectile, projectileX: b.x, projectileY: b.y })) {
        const actual = metric.damage - before
        world.metrics.boostlineExtraDamage += actual
        world.metrics.boostlineLinkValue += actual
        world.metrics.boostlineTargetHits += 1
      }
    }
    return applied
  }

export function handlePlayerHits(world: GameWorld, ): void {
    if (world.ended) return
    world.rebuildVirusGrid()
    for (const ship of world.ships) {
      if (ship.downed || ship.dead || world.now < ship.invincibleUntil) continue
      // 病毒碰撞（蓄力中的爆炸病毒、相位化的幽灵、未清理的尸体无碰撞）
      let hit = false
      for (const v of world.queryViruses(ship.x, ship.y, 220)) {
        if (v.priming || v.dead || world.isPhased(v) || v.enteringUntil > world.now) continue
        const dx = v.x - ship.x
        const dy = v.y - ship.y
        const rr = v.r + PLAYER_R - 4
        if (dx * dx + dy * dy >= rr * rr) continue
        world.hitPlayer(ship, `virus:${v.type}:${v.rank}`, v)
        hit = true
        break
      }
      if (hit || world.ended) continue
      // Boss 弹幕碰撞
      for (const o of world.orbs) {
        const dx = o.x - ship.x
        const dy = o.y - ship.y
        const rr = o.r + PLAYER_R - 4
        if (dx * dx + dy * dy < rr * rr) {
          world.hitPlayer(ship, o.reason || 'boss-orb')
          break
        }
      }
    }
  }
