// 副武器行为：15 种 archetype 的更新函数 + 锯位/伤害来源等共享辅助。
// （archetype 全集见 wingmen.ts `WingArchetype`：bounce/pulse/beam/missile/drone/
//  boostline/saw/field/tower/bubble/blackhole/reactive/chain/blade/nuke）
// 从 world.ts 拆出（纯结构重构，方法体逐字搬运，this 换为传入的 world）；
// GameWorld.updateWingman 只做薄调度，测试保留的同名委托在 world.ts。
import { DamageSource } from './combat'
import { BOOSTLINE_BURN_SHARE, knockbackSizeScale } from './config'
import { applyMechanic, canInterrupt, isMechanicImmune } from './mechanics'
import { Params, WingmanDef } from './wingmen'
import {
  BLACKHOLE_CORE_ARM, BLACKHOLE_CORE_ATTRACT, BLACKHOLE_CORE_SPEED, KNOCK_DURATION, NUKE_SMALL_WAVE_CAP,
  Ship, Virus, WingState,
} from './worldTypes'
import type { GameWorld } from './world'

// 副武器 → 伤害来源映射：模块级常量，不再每次调用新建 17 键对象
const WING_DAMAGE_SOURCES: Record<string, DamageSource> = {
  w1: 'energy', w2: 'flame', w3: 'laser', w4: 'missile', w5: 'floater',
  w6: 'seeker', w7: 'boostline', w8: 'saw', w9: 'acid', w10: 'field',
  w11: 'tower', w12: 'bubble', w13: 'swarm', w14: 'blackhole', w15: 'sanctuary',
  w16: 'chain', w17: 'blade', w18: 'nuke',
}

export function wingDamageSource(id: string): DamageSource {
  return WING_DAMAGE_SOURCES[id] || 'energy'
}

  // ---- 能量炮（bounce）：左右交替发射反弹弹（Phase 6 改造：场内留存） ----
  // 炮弹不再因能量耗尽消失；每次碰撞（沿用同目标 0.3s 结算间隔）均可造成伤害，单次伤害大幅降低。
  // 2026-09-24 用户定稿：「无限反弹 + **无限叠加**」——同屏叠加上限（maxAlive 满员停射，
  // 2026-09-03 旧设计）退役：冷却走完即发、永不封顶，留存弹无生命周期（长战斗伤害线性
  // 堆积 = 招牌特性）。多机各自发射互不影响。edps 预检的留存项（p.dmg×p.maxAlive×0.035）
  // 保持原参数口径不动（静态三闸门零影响），叠加交付偏差统一由 realMul 标定口径吸收。
export function updateBounceCannon(world: GameWorld, ship: Ship, ws: WingState, p: Params, def: WingmanDef, source: DamageSource): void {
    if (ws.timer > 0) return
    ws.timer = p.interval
    const count = Math.round(p.count || 1)
    for (let i = 0; i < count; i++) {
      ws.alt = !ws.alt
      const side = count === 1 ? (ws.alt ? 1 : -1) : (i === 0 ? -1 : 1)
      world.bullets.push({
        x: ship.x + side * 24, y: ship.y - 8,
        vx: side * 60, vy: -p.speed,
        r: p.radius || 10, dmg: p.dmg, homing: false, aoe: 0, color: def.color,
        bounce: true, hitAt: {}, source, baseDmg: p.dmg, age: 0, ownerShip: ship.index,
        decay: p.decay !== undefined ? p.decay : 1,
        hitFloor: Math.max(1, p.dmg * (p.hitFloorPct || 0)),
      })
    }
  }

  // ---- 火焰/酸液（pulse）：周期扇形脉冲 ----
export function updatePulse(world: GameWorld, ship: Ship, ws: WingState, p: Params, def: WingmanDef, source: DamageSource): void {
    if (ws.timer > 0) return
    ws.timer = p.interval
    pulseAttack(world, ship, ws, p, def, source)
  }

export function pulseAttack(world: GameWorld, ship: Ship, ws: WingState, p: Params, def: WingmanDef, source: DamageSource): void {
    ws.flameUntil = world.now + 220
    ws.flameLen = p.range
    ws.flameHalfW = Math.max(20, p.range * Math.tan((p.arc || 0.9) / 2))
    ws.flameColor = def.color
    const isAcid = def.sub === 'acid'
    let hit = false
    for (const v of world.viruses) {
      if (v.priming || v.dead || v.shieldOn || world.isPhased(v)) continue
      const dy = ship.y - v.y
      if (dy <= 0 || dy > p.range + v.r) continue
      const dx = Math.abs(v.x - ship.x)
      // 扇形判定：偏离正上方的角度在 arc/2 内（按目标半径放宽）
      if (Math.atan2(dx, dy) > (p.arc || 0.9) / 2 + Math.atan2(v.r, Math.max(1, dy))) continue
      world.damageVirus(v, p.dmg, source)
      if (isAcid && p.dotDps > 0) {
        // 酸液 DoT：命中刷新持续时间，不叠加倍率
        v.dotDps = p.dotDps
        v.dotUntil = world.now + (p.dotTtl || 3) * 1000
        v.dotSource = source
      }
      if (isAcid && p.shred > 0) {
        // 酸蚀减防：与酸液同期（刷新不叠加），期间该病毒受到的所有来源伤害放大
        v.shredPct = p.shred
        v.shredUntil = world.now + (p.dotTtl || 3) * 1000
      }
      hit = true
    }
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
    for (let i = 0; i < 8; i++) {
      world.fx.pushParticle({
        x: ship.x + (world.fxRandom() - 0.5) * ws.flameHalfW * (hit ? 1.6 : 1),
        y: ship.y - world.fxRandom() * p.range * 0.8,
        vx: (world.fxRandom() - 0.5) * 40,
        vy: -120 - world.fxRandom() * 80,
        r: 3 + world.fxRandom() * 4,
        color: def.color,
        ttl: 0.3 + world.fxRandom() * 0.2,
      })
    }
  }

  // ---- 激光炮（beam）：预警后多段贯穿 ----
export function updateBeamCannon(world: GameWorld, ship: Ship, ws: WingState, p: Params, def: WingmanDef, source: DamageSource): void {
    if (ws.timer <= 0) {
      ws.timer = p.interval
      ws.beamCharges.push({
        x: ship.x, fireAt: world.now + (p.telegraph || 0.5) * 1000,
        width: p.width, ticksLeft: Math.max(1, Math.round(p.hits || 1)), tickDmg: p.dmg, color: def.color, source,
      })
    }
    if (!ws.beamCharges.length) return
    for (const c of ws.beamCharges) {
      if (world.now < c.fireAt) continue
      c.ticksLeft -= 1
      c.fireAt = world.now + 120
      world.fx.beams.push({ x: c.x, ttl: 0.16, w: c.width, color: c.color, y: ship.y })
      for (const v of world.viruses) {
        if (v.priming || v.dead || v.shieldOn || world.isPhased(v)) continue
        if (v.y >= ship.y) continue
        if (Math.abs(v.x - c.x) > c.width + v.r * 0.5) continue
        world.damageVirus(v, c.tickDmg, c.source)
      }
    }
    ws.beamCharges = ws.beamCharges.filter(c => c.ticksLeft > 0)
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // ---- 跟踪导弹/蜂群导弹（missile）：惯性追踪，丢失重选/盘旋 ----
export function updateMissiles(world: GameWorld, ship: Ship, ws: WingState, p: Params, def: WingmanDef, source: DamageSource): void {
    if (ws.timer > 0) return
    ws.timer = p.interval
    const count = Math.round(p.count)
    const swarm = def.sub === 'swarm'
    // 蜂群：发射时按距离排序把导弹轮流预锁到不同目标，避免全部挤向同一最近目标
    // （定位是“稳定覆盖”，堆叠单点既浪费覆盖又拉高过量伤害）；丢失后仍按 nearest 重选
    const swarmTargets = swarm
      ? world.viruses.filter(v => !v.dead && !v.priming && !world.isPhased(v))
        .sort((a, b) => Math.hypot(a.x - ship.x, a.y - ship.y) - Math.hypot(b.x - ship.x, b.y - ship.y))
      : []
    for (let i = 0; i < count; i++) {
      const a = -Math.PI / 2 + (i - (count - 1) / 2) * (swarm ? 0.5 : 0.3)
      const side = i % 2 === 0 ? -24 : 24
      world.bullets.push({
        x: ship.x + (swarm ? 0 : side), y: ship.y - 10,
        vx: Math.cos(a) * 360, vy: Math.sin(a) * 360,
        r: swarm ? 4 : 6, dmg: p.dmg, homing: true, aoe: p.aoe, splashPct: 0.55,
        color: def.color, source, baseDmg: p.dmg,
        targetId: swarm && swarmTargets.length ? swarmTargets[i % swarmTargets.length].id : 0,
        turn: p.turn || 3.2, lockMode: swarm ? 'nearest' : 'maxHp', swarm,
      })
    }
  }

  // 双联增幅线：冷却部署双装置连线，线体把「总灼烧预算池」均分烧给本帧接触者（主武器子弹穿线增伤在 updateBullets）
  // 2026-09-05 用户反馈「灼烧伤害太离谱」重构：旧实现按每接触者单独结算 lineDps × 密度系数(0.9~1.25)
  // × 机制系数(2.5/0.34)——接触越多总输出越大，弱小怪群在线内一两秒全部被蒸发；
  // 改为每帧预算池 = lineDps × BOOSTLINE_BURN_SHARE × dt，按接触数均分：
  // 灼烧总量不随目标数量膨胀，机制类型不再有特殊倍率（w7 的 edps 预检同源口径，见 wingmen.ts）。
export function updateBoostline(world: GameWorld, ship: Ship, ws: WingState, dt: number, p: Params, source: DamageSource): void {
    if (ws.timer <= 0) {
      ws.timer = p.cooldown
      ws.boostLine = {
        y: Math.max(world.topInset + 90, ship.y - 110), x1: ship.x - p.gap, x2: ship.x + p.gap,
        until: world.now + p.duration * 1000, boostPct: p.boostPct, lineDps: p.lineDps, source,
      }
    }
    // 预算池均分：本帧预算 = lineDps × BURN_SHARE × dt，接触者平分
    const line = ws.boostLine
    if (line && line.until > world.now) {
      const contacts = world.viruses.filter(v => !v.priming && !v.dead && !world.isPhased(v)
        && Math.abs(v.y - line.y) < 100 && v.x > line.x1 && v.x < line.x2)
      if (contacts.length > 0) {
        const burn = line.lineDps * BOOSTLINE_BURN_SHARE * dt
        for (const v of contacts) {
          // 连续流口径（与电锯同 idiom）：先入 0.1s tick 缓冲，flush 时按浮点原值结算——
          // 直击口径会把均分后的分片四舍五入到 ≥1，预算池语义被 1 点舍入打破。
          world.damageVirus(v, burn / contacts.length, line.source, { continuous: true })
        }
      }
      world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
    }
  }

  // 电锯切割器：左右前方放出旋转电锯，持续切割接触病毒后回充
  // 锯位跟随：锚点从主机前方 30px 起向最近活病毒方向前压（上限 150px），
  // 修复锯位固定 px±40/py-30 时 AI 后撤或站桩导致锯子打空的定位缺陷；
  // 多锯沿垂直于前压方向排开。攻击与渲染共用本函数，保证视觉与碰撞一致。
export function sawPositions(world: GameWorld, ship: Ship, count: number): Array<{ x: number; y: number }> {
    let dirX = 0
    let dirY = -1
    let nearest = Infinity
    for (const v of world.viruses) {
      if (v.priming || v.dead || world.isPhased(v)) continue
      const dx = v.x - ship.x
      const dy = v.y - ship.y
      const d = Math.hypot(dx, dy)
      if (d < nearest) {
        nearest = d
        dirX = d > 0 ? dx / d : 0
        dirY = d > 0 ? dy / d : -1
      }
    }
    const reach = nearest === Infinity ? 30 : Math.max(30, Math.min(150, nearest * 0.6))
    const ax = ship.x + dirX * reach
    const ay = ship.y + dirY * reach
    const perpX = -dirY
    const perpY = dirX
    const out: Array<{ x: number; y: number }> = []
    for (let i = 0; i < count; i++) {
      const off = (i - (count - 1) / 2) * 80
      out.push({
        x: Math.max(8, Math.min(world.W - 8, ax + perpX * off)),
        y: Math.max(world.topPad + 8, Math.min(world.H - 8, ay + perpY * off)),
      })
    }
    return out
  }

export function updateSaws(world: GameWorld, ship: Ship, ws: WingState, dt: number, p: Params, source: DamageSource): void {
    if (!ws.saws && ws.timer <= 0) {
      ws.saws = {
        until: world.now + p.duration * 1000, radius: p.radius, dps: p.dps,
        count: Math.max(1, Math.round(p.count || 2)), source,
      }
    }
    const s = ws.saws
    if (!s) return
    if (world.now >= s.until) {
      // 收回充能，冷却结束再次放出
      ws.saws = null
      ws.timer = p.cooldown
      return
    }
    for (const pos of sawPositions(world, ship, s.count)) {
      for (const v of world.viruses) {
        if (v.priming || v.dead || world.isPhased(v)) continue
        const dx = v.x - pos.x
        const dy = v.y - pos.y
        if (dx * dx + dy * dy < (v.r + s.radius) * (v.r + s.radius)) {
          world.damageVirus(v, s.dps * dt, s.source, { continuous: true })
        }
      }
    }
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // 时间缓滞场（field）：前方部署力场，范围内持续减速 + 灼烧
export function updateSlowfield(world: GameWorld, ship: Ship, ws: WingState, p: Params, source: DamageSource): void {
    if (ws.timer <= 0) {
      ws.timer = p.cooldown
      ws.fieldsA.push({ x: ship.x, y: ship.y - 160, until: world.now + p.duration * 1000, radius: p.radius, slowPct: p.slowPct, dps: p.dps, source })
    }
  }

  // ---- 黑洞发生器（blackhole）：周期交替发射弹射核心，两核心相遇湮灭成型 ----
export function updateBlackholes(world: GameWorld, ship: Ship, ws: WingState, dt: number, p: Params, def: WingmanDef, source: DamageSource): void {
    // 左右交替发射核心（场上最多 2 颗，发新的替换最旧）。
    // 成对快节奏发射：场上无核心时发出首颗后只隔 0.4s 就补第二颗，随后进入正常冷却——
    // 否则相遇要等到下个冷却周期，3-10s 的实战窗口内黑洞根本来不及成型。
    if (ws.timer <= 0) {
      const hasPartner = ws.bhCores.length > 0
      ws.timer = hasPartner ? p.cooldown : Math.min(0.4, p.cooldown)
      ws.alt = !ws.alt
      const side = ws.alt ? 1 : -1
      const ox = ship.x + side * 24
      const oy = ship.y - 10
      // 两颗核心都朝当前血量最高目标的方向发射（带散布），配合互相引导，
      // 让相遇成型点落在敌群附近而非屏幕底部；没有目标时随机方向前进
      const partner = ws.bhCores[0]
      const anchor = world.highestHpVirus()
      let a: number
      if (anchor) {
        const spread = partner ? 0.4 : 0.7
        a = Math.atan2(anchor.y - oy, anchor.x - ox) + (world.random() - 0.5) * spread
      } else {
        a = -Math.PI / 2 + (world.random() - 0.5) * 1.6
      }
      ws.bhCores.push({
        x: ox, y: oy,
        vx: Math.cos(a) * BLACKHOLE_CORE_SPEED, vy: Math.sin(a) * BLACKHOLE_CORE_SPEED,
        r: 10, dmg: p.coreDmg, hitCd: 0, source,
      })
      if (ws.bhCores.length > 2) ws.bhCores.shift()
    }
    // 双核心互相引导：彼此施加向心加速度并限速回标准速度，保证有限时间内相遇成型。
    // 修复纯随机弹射下两核心难以相遇、黑洞成型率过低的问题；成型位置仍由轨迹决定。
    // 武装延迟：两颗都飞过 BLACKHOLE_CORE_ARM 后才互相吸引，否则刚离机 48px 间距
    // 会立刻在玩家头顶相遇，成型点永远够不到上方敌群。
    const armed = ws.bhCores.length === 2
      && (ws.bhCores[0].age || 0) >= BLACKHOLE_CORE_ARM
      && (ws.bhCores[1].age || 0) >= BLACKHOLE_CORE_ARM
    if (armed) {
      const ca = ws.bhCores[0]
      const cb = ws.bhCores[1]
      const adx = cb.x - ca.x
      const ady = cb.y - ca.y
      const ad = Math.hypot(adx, ady) || 1
      const accel = BLACKHOLE_CORE_ATTRACT * dt
      ca.vx += (adx / ad) * accel
      ca.vy += (ady / ad) * accel
      cb.vx -= (adx / ad) * accel
      cb.vy -= (ady / ad) * accel
      // 轮 8（用户「每次它后退，黑洞也跟着往下」）：成型点锚定敌群——双核武装后
      // 整体向当前最高血目标缓移（0.6× 互相引导加速度），让湮灭成型点落在敌群
      // 附近而不是随发射者后退一路下坠；无目标时保持原轨迹。速度仍受上限钳制。
      const drift = world.highestHpVirus()
      if (drift) {
        for (const c of ws.bhCores) {
          const ddx = drift.x - c.x
          const ddy = drift.y - c.y
          const dd = Math.hypot(ddx, ddy) || 1
          const pullAcc = BLACKHOLE_CORE_ATTRACT * 0.6 * dt
          c.vx += (ddx / dd) * pullAcc
          c.vy += (ddy / dd) * pullAcc
        }
      }
      for (const c of ws.bhCores) {
        const sp = Math.hypot(c.vx, c.vy)
        if (sp > BLACKHOLE_CORE_SPEED) {
          c.vx = (c.vx / sp) * BLACKHOLE_CORE_SPEED
          c.vy = (c.vy / sp) * BLACKHOLE_CORE_SPEED
        }
      }
    }
    for (const c of ws.bhCores) {
      c.hitCd -= dt
      c.age = (c.age || 0) + dt
      c.x += c.vx * dt
      c.y += c.vy * dt
      // 碰屏幕边缘反弹
      if (c.x < c.r) { c.x = c.r; c.vx = Math.abs(c.vx) }
      else if (c.x > world.W - c.r) { c.x = world.W - c.r; c.vx = -Math.abs(c.vx) }
      if (c.y < world.topPad + c.r) { c.y = world.topPad + c.r; c.vy = Math.abs(c.vy) }
      else if (c.y > world.H - c.r) { c.y = world.H - c.r; c.vy = -Math.abs(c.vy) }
      // 碰病毒：造成伤害并向其他方向反弹
      if (c.hitCd <= 0) {
        for (const v of world.viruses) {
          if (v.priming || v.dead || world.isPhased(v)) continue
          const dx = c.x - v.x
          const dy = c.y - v.y
          const rr = c.r + v.r
          if (dx * dx + dy * dy >= rr * rr) continue
          world.damageVirus(v, c.dmg, c.source)
          c.hitCd = 0.15
          const away = Math.atan2(dy, dx) + (world.random() - 0.5) * 1.2
          const sp = Math.hypot(c.vx, c.vy) || BLACKHOLE_CORE_SPEED
          c.vx = Math.cos(away) * sp
          c.vy = Math.sin(away) * sp
          break
        }
      }
    }
    // 两核心相遇湮灭：在相遇点生成黑洞区域（同样受武装延迟约束，见上）
    if (armed) {
      const a = ws.bhCores[0]
      const b = ws.bhCores[1]
      const dx = a.x - b.x
      const dy = a.y - b.y
      if (dx * dx + dy * dy < (a.r + b.r) * (a.r + b.r)) {
        const hx = (a.x + b.x) / 2
        const hy = (a.y + b.y) / 2
        ws.bhCores = []
        ws.holes.push({
          x: hx, y: hy, until: world.now + p.duration * 1000,
          radius: p.radius, pull: p.pull, dps: p.dps, source,
          dir: world.random() < 0.5 ? -1 : 1,
        })
        world.fx.boom(hx, hy, def.color, 16)
        world.fx.rings.push({ x: hx, y: hy, r: 12, maxR: p.radius, ttl: 0.4, maxTtl: 0.4, color: def.color })
      }
    }
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // ---- 泡泡机（bubble）：主机前方发射缓升泡泡，粘连途经病毒，到达顶端爆炸 ----
export function updateBubbles(world: GameWorld, ship: Ship, ws: WingState, dt: number, p: Params, source: DamageSource): void {
    if (ws.timer <= 0) {
      ws.timer = p.interval
      ws.bubbles.push({
        x: ship.x, y: ship.y - 30, r: p.radius || 34, speed: p.speed || 90,
        caught: [], dmg: p.dmg, aoe: p.aoe || 130, maxCatch: Math.max(1, Math.round(p.maxCatch || 4)), source,
      })
    }
    for (const b of ws.bubbles) {
      b.y -= b.speed * dt
      // 上升途中粘连接触到的病毒（Boss 级免疫定身，跳过不捕获）
      for (const v of world.viruses) {
        if (v.priming || v.dead || v.shieldOn || world.isPhased(v)) continue
        if (b.caught.length >= b.maxCatch || b.caught.some(c => c.id === v.id)) continue
        if (isMechanicImmune(v.rank, 'root')) continue
        // 冲锋中的病毒冲破泡泡：惯性太大粘不住（克制泡泡对冲锋场景的绝对压制）
        if (v.dashUntil > world.now) continue
        const cdx = v.x - b.x
        const cdy = v.y - b.y
        if (cdx * cdx + cdy * cdy < (v.r + b.r) * (v.r + b.r)) b.caught.push({ id: v.id, at: world.now })
      }
      // 被粘连的病毒跟随泡泡（按序号错开避免完全重叠），并持续刷新定身；
      // 粘连最多持续 1.2s——病毒会挣脱泡泡，控制有明确窗口而不是近乎永久禁锢
      b.caught = b.caught.filter(c => world.now - c.at <= 1200)
      for (let i = 0; i < b.caught.length; i++) {
        const v = world.viruses.find(e => e.id === b.caught[i].id)
        if (!v || v.dead || v.priming) continue
        const a = (i / Math.max(1, b.maxCatch)) * Math.PI * 2
        v.x = b.x + Math.cos(a) * b.r * 0.4
        v.y = b.y + Math.sin(a) * b.r * 0.4
        v.rootedUntil = world.now + applyMechanic(v.rank, 'root', 250)
      }
      // Boss 级（免疫定身）撞上泡泡：泡泡直接在其位置引爆，避免对 Boss 完全无效
      let burst: { x: number; y: number } | null = null
      for (const v of world.viruses) {
        if (v.priming || v.dead || v.shieldOn || world.isPhased(v)) continue
        if (!isMechanicImmune(v.rank, 'root')) continue
        const cdx = v.x - b.x
        const cdy = v.y - b.y
        if (cdx * cdx + cdy * cdy < (v.r + b.r) * (v.r + b.r)) {
          burst = { x: b.x, y: b.y }
          break
        }
      }
      // 到达屏幕顶部：爆炸，结算捕获体与范围内病毒
      // 2026-09-07 修复：原实现对每个命中目标结算全额 b.dmg——aoe 半径（130+目标
      // 半径）覆盖几乎整个屏幕，同屏 20+ 目标时爆炸总输出 ≈ 面板 × 命中数，实测
      // L110 一发≈429 只普通病毒当量（5.11e8 vs 关总预算 1.55e7）→「一炮全灭」。
      // 新口径：捕获目标（≤maxCatch 只）各吃全额（泡泡的抓取爆破核心玩法）；
      // 其余仅被溅射波及的真空目标共享 50% 总伤害预算，按命中数均摊——总伤
      // 不再随屏幕密度乘法爆炸，单发总输出有明确上限（≤ b.dmg × (maxCatch+0.5)）。
      if (burst || b.y < world.topPad + b.r) {
        const ey = burst ? burst.y : world.topPad + b.r
        b.y = -9999
        world.fx.boom(b.x, ey, '#80deea', 20)
        world.fx.rings.push({ x: b.x, y: ey, r: 10, maxR: b.aoe, ttl: 0.3, maxTtl: 0.3, color: '#80deea' })
        const splash: Virus[] = []
        for (const v of world.viruses) {
          if (v.priming || v.dead || world.isPhased(v)) continue
          if (b.caught.some(c => c.id === v.id)) {
            world.damageVirus(v, b.dmg, source) // 捕获体：全额
            continue
          }
          const edx = v.x - b.x
          const edy = v.y - ey
          if (edx * edx + edy * edy < (b.aoe + v.r) * (b.aoe + v.r)) splash.push(v)
        }
        if (splash.length) {
          const share = Math.max(1, Math.floor((b.dmg * 0.5) / splash.length))
          for (const v of splash) world.damageVirus(v, share, source)
        }
      }
    }
    ws.bubbles = ws.bubbles.filter(b => b.y > -1000)
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // 僚机：浮游炮（守家弹幕打最近）/ 先锋僚机狙（离机猎杀高威胁），同为放出-回充节奏
export function updateDrones(world: GameWorld, ship: Ship, ws: WingState, dt: number, sub: string, p: Params, color: string, source: DamageSource): void {
    const count = Math.round(p.count)
    while (ws.drones.length < count) {
      ws.drones.push({ x: ship.x, y: ship.y, state: 'hunt', energy: p.energy, fireTimer: 0, rechargeUntil: 0, targetId: 0 })
    }
    if (ws.drones.length > count) ws.drones.length = count
    ws.orbitAngle += 1.5 * dt
    for (let i = 0; i < ws.drones.length; i++) {
      const d = ws.drones[i]
      if (d.state === 'return') {
        // 返航充能：贴近主机挂点，充能结束再次出动
        if (d.rechargeUntil === 0) d.rechargeUntil = world.now + p.recharge * 1000
        const dockX = ship.x + (i - (ws.drones.length - 1) / 2) * 14
        const dockY = ship.y + 16
        const dx = dockX - d.x
        const dy = dockY - d.y
        const m = Math.sqrt(dx * dx + dy * dy) || 1
        d.x += (dx / m) * 420 * dt
        d.y += (dy / m) * 420 * dt
        if (world.now >= d.rechargeUntil) {
          d.state = 'hunt'
          d.energy = p.energy
          d.rechargeUntil = 0
        }
        continue
      }
      d.energy -= dt
      if (d.energy <= 0) {
        d.state = 'return'
        continue
      }
      if (sub === 'floater') {
        // 浮游炮：环绕主机，高速追踪弹幕攻击全屏最近目标（2026-09-07：索敌范围
        // 改为全屏，不再受 p.range 限制）；弹速 500→700 px/s
        const a = ws.orbitAngle + (i * Math.PI * 2) / count
        d.x = ship.x + Math.cos(a) * 44
        d.y = ship.y + Math.sin(a) * 44
        d.fireTimer -= dt
        if (d.fireTimer <= 0) {
          const target = world.nearestVirus(ship.x, ship.y)
          if (target) {
            d.fireTimer = p.interval
            const dx = target.x - d.x
            const dy = target.y - d.y
            const m = Math.sqrt(dx * dx + dy * dy) || 1
            world.bullets.push({
              x: d.x, y: d.y, vx: (dx / m) * 700, vy: (dy / m) * 700,
              r: 3, dmg: p.dmg, homing: true, aoe: 0, color, source,
              targetId: target.id, turn: 8, lockMode: 'nearest',
            })
          }
        }
      } else {
        // 先锋僚机狙：粘性锁定（2026-09-07 用户定稿）——锁定后直到目标死亡才转移
        // 目标，不再每帧按威胁分重算（频繁折返浪费输出）；目标死亡当帧即重锁场上
        // 最高威胁目标。
        // 2026-09-24 用户定稿：接敌**近乎瞬移**——460 px/s 追击的位移时间全是浪费
        // 的输出窗口，改为直接吸附到目标身侧（停靠距离 = 目标半径 + 30），开火节奏
        // 仍由 fireTimer/interval 把关；大跨步跳转时补一个小特效标记位移。充能往返
        // （return 420 px/s）保持原速：回充期本来就不输出，不是损耗窗口。
        let target: Virus | null = null
        if (d.targetId !== 0) {
          target = world.viruses.find(v => v.id === d.targetId && v.hp > 0 && !v.priming && !v.dead) ?? null
        }
        if (!target) {
          target = world.highestThreatVirus()
          if (target) d.targetId = target.id
        }
        if (target) {
          // 2026-09-24 二次定稿：吸附点 = **敌人中心**（此前停靠在半径+30 外沿，
          // 视觉上偏离敌体）。开火节奏仍由 fireTimer/interval 把关；大跨步跳转
          //（>80px）补一个小特效标记位移。充能往返（return 420 px/s）保持原速：
          // 回充期本来就不输出，不是损耗窗口。
          if ((target.x - d.x) * (target.x - d.x) + (target.y - d.y) * (target.y - d.y) > 80 * 80) world.fx.boom(d.x, d.y, color, 4)
          d.x = target.x
          d.y = target.y
          d.fireTimer -= dt
          if (d.fireTimer <= 0) {
            d.fireTimer = p.interval
            const roleMul = target.type === 'healer' || target.type === 'summoner' || target.type === 'devourer' || target.type === 'shield' ? 1.45 : 1
            world.damageVirus(target, p.dmg * roleMul, source)
            world.fx.boom(d.x, d.y, color, 3)
          }
        }
      }
    }
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

// ---- 地狱塔（tower）：粘性锁定最高血目标，持续灼烧、蓄力叠加 ----
  // 2026-09-08 用户定稿（reports/HELLTOWER_20260908.md）：锁定「场上当前剩余血量
  // 最高」的目标（world.highestHpVirus），目标存活期间不转火；目标死亡/消失当帧
  // 重锁并归零蓄力。持续伤害：dps(t) = p.dps × (1 + p.ramp·t + p.grow·t^1.5)，
  // t = 对当前目标连续灼烧秒数，换目标必重置。
  // 2026-09-10 用户二次定稿（reports/HELLTOWER_20260908.md §5/§9）：恢复**无限叠加**
  // （删除 TOWER_RAMP_CAP_S 满蓄恒温——「我要的是跟能量炮类似：启动慢、伤害可以叠加，
  // 只不过地狱塔是单体+无限叠加」）；同时把绝对量级收敛到与 w1 能量炮同档（base 重定，
  // 消除 L110 经济档解算后 t0≈1M/s 的面板怪物——原「封顶后基地微调」被证明无效，因为
  // Boss 战瓶颈在令牌桶，必须从 base+级联曲线层面把绝对本体压到 w1 同阶，见 §5）。
  // 伤害走 {continuous:true} 0.1s tick 缓冲（全库持续武器统一口径；单次限伤/Boss 秒
  // 级令牌桶是全局规则，它才是无限增长的真实上限——机制无封顶、伤害有天花板）。
export function updateTower(world: GameWorld, ws: WingState, dt: number, p: Params, source: DamageSource): void {
  let target: Virus | null = null
  if (ws.towerTargetId !== 0) {
    target = world.viruses.find(v => v.id === ws.towerTargetId && v.hp > 0 && !v.priming && !v.dead && !world.isPhased(v)) ?? null
  }
  if (!target) {
    target = world.highestHpVirus()
    ws.towerTargetId = target ? target.id : 0
    ws.towerSec = 0
  }
  if (!target) return
  const prevSec = ws.towerSec
  ws.towerSec += dt
  const dps = p.dps * (1 + (p.ramp || 0) * ws.towerSec + (p.grow || 0) * Math.pow(ws.towerSec, 1.5))
  world.damageVirus(target, dps * dt, source, { continuous: true })
  // 熔蚀（2026-09-28 轮 10 用户定稿）：每 2s 对当前灼烧目标按其最大生命 searPct
  // 结算一次直伤——走 damageVirus 全口径（单次限伤 5%/秒级令牌桶/护盾/相位照常，
  // 无任何豁免）。searPct 随强度线幂成长（用户点名「跟强度有关」，机制键族先例
  // = w15 无敌 perRate）。定位：前期灼烧蓄力低时承担主要增量（修「启动慢」），
  // 对 Boss 的总输出仍被 12%/s 秒级桶封顶（时长地板不变）；对薄血小怪跳伤极小，
  // 「锁定单体撞薄血弱群」的结构性登记维持。edps 静态公式不含熔蚀（档内机制增强）。
  const SEAR_EVERY = 2
  const ticks = Math.floor(ws.towerSec / SEAR_EVERY) - Math.floor(prevSec / SEAR_EVERY)
  if (ticks > 0 && (p.searPct || 0) > 0) {
    world.damageVirus(target, target.maxHp * p.searPct, source)
    world.fx.rings.push({ x: target.x, y: target.y, r: target.r, maxR: target.r + 26, ttl: 0.35, maxTtl: 0.35, color: '#ff7043' })
  }
}

  // ---- 圣光庇护（reactive）：充能就绪时挡下病毒碰撞并反击弹开 ----
export function updateSanctuary(world: GameWorld, ship: Ship, ws: WingState, p: Params, color: string, source: DamageSource): void {
    // 记录参数供受击触发（hitPlayer）使用
    ws.sanctuaryP = p
    ws.sanctuarySource = source
    if (!ws.sanctuaryReady && world.now >= ws.sanctuaryRechargeAt) {
      ws.sanctuaryReady = true
      world.fx.rings.push({ x: ship.x, y: ship.y, r: 10, maxR: 40, ttl: 0.4, maxTtl: 0.4, color })
      world.fx.addText(ship.x, ship.y - 34, '圣光就绪', color)
    }
  }

  // 圣光庇护触发：挡下本次碰撞，反击撞击者并向上弹开，该机短暂无敌
export function triggerSanctuary(world: GameWorld, ship: Ship, ws: WingState, attacker: Virus, p: Params): void {
    ws.sanctuaryReady = false
    ws.sanctuaryRechargeAt = world.now + p.recharge * 1000
    world.metrics.shieldBlocks += 1
    world.fx.boom(ship.x, ship.y, '#fff9c4', 16)
    world.fx.addText(ship.x, ship.y - 30, '圣光庇护!', '#fff9c4')
    ship.invincibleUntil = world.now + p.invincible * 1000
    // 反击：大量单体伤害（吃限伤）；未击杀则向上弹开。
    // 圣光同时灼伤周围 90px 内的其他病毒（40% 反击伤害）——防御武器在密集场景的
    // 主要有效输出来源，否则反击被单体过量伤害吃掉（对分裂群几乎零贡献）。
    world.damageVirus(attacker, p.dmg, ws.sanctuarySource)
    for (const v of world.viruses) {
      if (v === attacker || v.priming || v.dead || world.isPhased(v)) continue
      const dx = v.x - ship.x
      const dy = v.y - ship.y
      if (dx * dx + dy * dy < 90 * 90) world.damageVirus(v, p.dmg * 0.4, ws.sanctuarySource)
    }
    if (!attacker.dead && attacker.hp > 0) knockUpVirus(world, attacker, p.knockback)
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // 弹开：向上大速度进入弹飞状态（牵引机制衰减，Boss 只有 20% 幅度）
  // 2026-09-23 轮 7（用户「击退要跟强度挂钩，也要跟体型挂钩，体型大击退就弱」）：
  // ① 强度挂钩 = p.knockback 随强度线（perRate.knockback）成长 + 里程碑 L32 神圣新星 ×1.3；
  // ② 体型挂钩 = 再乘 knockbackSizeScale(v.sizeTier)（config，tier3 为不动点：
  //    普通标准怪 1.00、tier4 精英 0.84、tier6 Boss 0.62、tier1 小体 1.36）。
  //    与衔级抗性正交叠乘（Boss = pull 0.2 × 体型 0.62 ≈ 12.5% 力度，「巨体推不动」）。
  //    传递继承（world.updateViruses 撞人弹飞）同样经此入口，故继承速度自带受体体型系数。
export function knockUpVirus(world: GameWorld, v: Virus, power: number): void {
    const eff = applyMechanic(v.rank, 'pull', power) * knockbackSizeScale(v.sizeTier)
    if (eff <= 0) return
    v.vx = 0
    v.vy = -eff
    v.knockUntil = world.now + KNOCK_DURATION * 1000
    world.fx.addText(v.x, v.y - v.r - 8, '弹开!', '#fff9c4')
  }

  // ---- 核弹发射器（nuke）：长周期全屏打击，小怪百分比+多段固定，Boss 只吃固定段伤 ----
export function updateNuke(world: GameWorld, _ship: Ship, ws: WingState, p: Params, source: DamageSource): void {
    // 排程波次：每 0.15s 一段固定伤害
    for (const w of ws.nukeWaves) {
      if (world.now < w.at) continue
      w.at = world.now + 150
      w.wavesLeft -= 1
      nukeFixedWave(world, w.dmg, w.source)
    }
    ws.nukeWaves = ws.nukeWaves.filter(w => w.wavesLeft > 0)
    if (ws.timer > 0) return
    // 场上没有可打击目标时不空放（长周期武器，短延迟后重试）
    const hasTarget = world.viruses.some(v => !v.dead && !v.priming && !world.isPhased(v))
    if (!hasTarget) {
      ws.timer = 0.5
      return
    }
    ws.timer = p.interval
    // 屏幕中央引爆：全屏白光闪 + 蘑菇云冲击环
    world.nukeFlashUntil = world.now + 300
    world.fx.boom(world.W / 2, world.H / 2, '#ffffff', 40)
    world.fx.rings.push({ x: world.W / 2, y: world.H / 2, r: 20, maxR: Math.max(world.W, world.H) * 0.55, ttl: 0.6, maxTtl: 0.6, color: '#ff5252' })
    world.fx.rings.push({ x: world.W / 2, y: world.H / 2, r: 10, maxR: Math.max(world.W, world.H) * 0.3, ttl: 0.45, maxTtl: 0.45, color: '#ffd54a' })
    for (const v of world.viruses) {
      if (v.dead || v.priming || world.isPhased(v)) continue
      // 小怪（normal/elite）先吃最大血量百分比伤害；Boss 级不吃百分比。
      // 2026-09-10 用户定稿：不再禁亡语——被核弹击杀的小怪照常触发分裂/自爆/孢子云。
      if (v.rank === 'normal' || v.rank === 'elite') {
        world.damageVirus(v, v.maxHp * p.pct, source)
      }
      // 沉默：期间不能释放技能（机制抗性衰减，Boss 25%）
      if (!v.dead) {
        v.silenceUntil = Math.max(v.silenceUntil, world.now + applyMechanic(v.rank, 'silence', p.silence) * 1000)
      }
    }
    // 排程固定段伤（每段吃限伤截断）
    ws.nukeWaves.push({ at: world.now + 150, wavesLeft: Math.max(1, Math.round(p.waves)), dmg: p.dmg, source })
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // 核弹固定段伤：命中全场存活病毒（2026-09-10 起不再禁亡语，死亡效果照常结算）
  export function nukeFixedWave(world: GameWorld, dmg: number, source: DamageSource): void {
    for (const v of world.viruses) {
      if (v.dead || v.priming || world.isPhased(v)) continue
      // 固定段伤对普通/精英按 18% maxHp 截断：与 Boss 5% 限伤同理——
      // 固定段经养成放大后会越过“小怪吃百分比”的设计直接秒杀高血普通目标，
      // 截断后百分比才是对群主手段，固定段主要服务 Boss 级（仍吃 5% 限伤）。
      const capped = v.rank === 'normal' || v.rank === 'elite' ? Math.min(dmg, v.maxHp * NUKE_SMALL_WAVE_CAP) : dmg
      world.damageVirus(v, capped, source)
    }
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }

  // ---- 激光利刃（blade）：移动细刃 / 静止蓄力 / 再移动释放（妖梦居合）----
export function updateBlade(world: GameWorld, ship: Ship, ws: WingState, dt: number, p: Params, def: WingmanDef, source: DamageSource): void {
    ws.bladeP = p
    if (ws.bladePrevX < 0) {
      ws.bladePrevX = ship.x
      ws.bladePrevY = ship.y
    }
    // 位移 < 1px 视为静止
    const moved = Math.hypot(ship.x - ws.bladePrevX, ship.y - ws.bladePrevY) >= 1
    ws.bladePrevX = ship.x
    ws.bladePrevY = ship.y
    ws.bladeActive = moved
    if (moved) {
      // 蓄力后再次移动：释放宽幅光柱（宽度与伤害随蓄力成长）
      if (ws.bladeStillFor >= 0.25 && ws.bladeCharge > 0) {
        const width = p.width + (ws.bladeCharge / p.maxCharge) * (p.maxWidth - p.width)
        const dmg = p.dmg * ws.bladeCharge
        ws.bladeCharge = 0
        world.fx.beams.push({ x: ship.x, ttl: 0.25, w: width, color: def.color, y: ship.y })
        for (const v of world.viruses) {
          if (v.priming || v.dead || world.isPhased(v)) continue
          if (v.y >= ship.y) continue
          if (Math.abs(v.x - ship.x) > width / 2 + v.r * 0.5) continue
          world.damageVirus(v, dmg, source)
        }
      }
      ws.bladeStillFor = 0
      // 移动中：正上方细光刃持续伤害
      for (const v of world.viruses) {
        if (v.priming || v.dead || world.isPhased(v)) continue
        if (v.y >= ship.y) continue
        if (Math.abs(v.x - ship.x) > p.width / 2 + v.r * 0.5) continue
        world.damageVirus(v, p.dps * dt, source, { continuous: true })
      }
      world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
    } else {
      // 停止移动 ≥0.25s：进入蓄力
      ws.bladeStillFor += dt
      if (ws.bladeStillFor >= 0.25) {
        ws.bladeCharge = Math.min(p.maxCharge, ws.bladeCharge + p.chargeRate * dt)
      }
    }
  }

  // 连锁闪电：主机身上的雷球持续灼烧强度（每秒伤害率 = 单发直击 DPS × 该系数）。
  // 轮 9（2026-09-23）：弥补 w16「本质单体」——Boss 无更小目标可传导时雷球全力灼烧主机，
  // 给单体/Boss 真实 DPS 地板；灼烧随「孤立度」缩放（见 fireChain 内 burnScale），群战链满时归零。
  const CHAIN_HOST_BURN = 1.0

  // ---- 连锁闪电（chain）：锁最大体型留闪电球，向更小体型传导（打断/停滞/死亡引爆/持续灼烧）----
export function fireChain(world: GameWorld, ship: Ship, ws: WingState, p: Params, color: string, source: DamageSource): void {
    // 锁定场上体型最大的病毒作为主目标
    let main: Virus | null = null
    for (const v of world.viruses) {
      if (v.priming || v.dead || world.isPhased(v)) continue
      if (!main || v.r > main.r) main = v
    }
    if (!main) return
    // 传导链：只向不大于当前体型的病毒传导（同体型可传——分裂群/同名怪群是闪电
    // 的克制目标，旧「严格更小」在第 2 跳必断，链条对同半径群完全失效），
    // 每传导一次伤害衰减（轮 8：0.5→0.7——旧半衰在第 3 跳后只剩 25%/12%/6%，
    // 实战「链条尾巴蒸发」，闪电退化成纯单体；0.7 下 5 跳总量 +43%）。
    // 注：静态 edps 预检公式（wingmen.ts w16）仍按 0.5 系数书写——它是档位锚的
    // 定义式，改动会破坏全档单标量 K 重锚；真实 +43% 由本轮登记为「档内机制增强」。
    const pts: number[] = [ship.x, ship.y, main.x, main.y]
    const visited = new Set<number>([main.id])
    const targets: Virus[] = [main]
    let cur: Virus = main
    let jumps = Math.round(p.jumps)
    const totalJumps = Math.max(1, jumps)
    const CHAIN_FALLOFF = 0.7
    while (jumps > 0) {
      let next: Virus | null = null
      let bestD = p.range * p.range
      for (const v of world.viruses) {
        if (visited.has(v.id) || v.priming || v.dead || world.isPhased(v)) continue
        if (v.r > cur.r) continue
        const dx = v.x - cur.x
        const dy = v.y - cur.y
        const d = dx * dx + dy * dy
        if (d < bestD) {
          bestD = d
          next = v
        }
      }
      if (!next) break
      visited.add(next.id)
      targets.push(next)
      pts.push(next.x, next.y)
      cur = next
      jumps--
    }
    // 雷球灼烧（轮 9）：主机持续受到灼烧，强度随「孤立度」缩放——
    // 已传导跳数越少（Boss 独身、无更小目标可传 → usedJumps=0）灼烧越满；
    // 链满（usedJumps=total）时归零，不重复放大既有的「对群溢出」口径。
    const usedJumps = Math.max(0, totalJumps - jumps)
    const burnScale = 1 - usedJumps / totalJumps
    const burn = (p.dmg / p.interval) * CHAIN_HOST_BURN * burnScale
    // 闪电球标记：持续到目标死亡或 6 秒，死亡时引爆范围伤害 + 持续灼烧主机
    ws.chainMarks.set(main.id, { until: world.now + 6000, dmg: p.dmg, radius: p.blast, source, burn })
    let dmg = p.dmg
    for (const t of targets) {
      world.damageVirus(t, dmg, source)
      dmg *= CHAIN_FALLOFF
      if (t.dead || t.hp <= 0) continue
      // 停滞：定身（机制抗性衰减，Boss 免疫）
      const rootMs = applyMechanic(t.rank, 'root', p.stun * 1000)
      if (rootMs > 0) t.rootedUntil = Math.max(t.rootedUntil, world.now + rootMs)
      // 打断：技能状态机处于 telegraph/active 时重置回 ready 重新计冷却（Boss 免疫）
      if (canInterrupt(t.rank)) {
        const st = world.abilityStates.get(t.id)
        if (st && (st.phase === 'telegraph' || st.phase === 'active')) {
          world.abilityStates.set(t.id, { ...st, phase: 'ready', endsAt: world.now / 1000 })
          world.fx.addText(t.x, t.y - t.r - 8, '打断!', color)
        }
      }
    }
    world.fx.lightnings.push({ pts, ttl: 0.18, color })
    world.viruses = world.viruses.filter(v => v.hp > 0 || v.priming)
  }
