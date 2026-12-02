// Boss 遭遇战：技能世界级调度（预警→执行→恢复）、衔级技能执行与瞄准/弹幕辅助。
// 从 world.ts 拆出（纯结构重构，方法体逐字搬运，this 换为传入的 world）。
import { audio } from './audio'
import { BOSS_ENCOUNTERS } from './bosses'
import { CHARGER_BOSS_DASH_MS, CHARGER_DASH_SPEED, DEATH_SPELL_INFECTION_RANGE_MUL, FROST_FREEZE_MS, MAGNET_ACTIVE_PULL, SLOW_DURATION, SLOW_FACTOR, SLOW_RANGE_BY_RANK, splitCountOf, SPORE_CLOUD_TTL_RANK, SUMMON_CHILD_CAP, TADPOLE_CHILD_HP, TADPOLE_CHILD_SIZE_RATIO, TADPOLE_RANK_CHILDREN, VAMPIRE_DRAIN_PCT, VIRUS_DEFS, VIRUS_MIN_RADIUS } from './config'
import { VirusRank } from './types'
import { RANK_RANGE_BY_RANK } from './virusAbilities'
import { canStartBossSkill } from './levels'
import { PLAYER_R, Virus } from './worldTypes'
import type { GameWorld } from './world'

export function updateBossEncounter(world: GameWorld, v: Virus, dt: number): number {
    if (v.rank !== 'boss' && v.rank !== 'miniboss') return 1
    // 治疗病毒（A 需求）的常驻被动光环统一在 virusBehavior.applyVirusTypeBehavior 的
    // healer 分支结算（对所有衔级一视同仁，含 boss/miniboss），此处若再处理会双倍回血
    // （world.updateViruses 对 boss/miniboss 同时走本函数与 applyVirusTypeBehavior）。
    // 护盾 Boss：盾状态统一由「预警期 ∪ shieldUntil 窗口」驱动（2026-09-04 用户：
    // 护盾技能太弱、持续太短——原实现预警期开盾、执行即关，盾窗口 ≈0.8s；
    // 现 execute 后盾再持续 2s，共 ≈2.8s，弱点旋转扇区在盾窗内常驻可输出）。
    if (v.type === 'shield') {
      v.shieldOn = v.bossSkillPending || v.shieldUntil > world.now
      if (v.shieldOn) v.phaseTimer += dt
    }
    // 风扇 Boss：两段反切横扫（2026-09-04 用户点名：Boss/小Boss 旋风突进与普通精英
    // 拉开身位，改按普通/精英同构语言，miniboss 不再乘 0.72 缩速）。execute 时锁定
    // 玩家方位起扫，dash 期间先朝锁角右侧扫 520ms（+0.34 rad）再反切 460ms 扫回
    // 左侧（−0.28 rad），截断玩家的逃避方向；阶段二反切更深一档、速度再略提。
    if (v.type === 'fan' && v.dashUntil > world.now && v.fanSweepAt > 0) {
      const firstMs = 520
      const secondMs = 460
      const totalMs = firstMs + secondMs
      const activeMs = world.now - v.fanSweepAt
      const progress = Math.min(1, activeMs / totalMs)
      let sweepOffset: number
      if (progress < firstMs / totalMs) {
        sweepOffset = 0.34 * (progress / (firstMs / totalMs))
      } else {
        const p2 = (progress - firstMs / totalMs) / (secondMs / totalMs)
        sweepOffset = 0.34 - (v.bossPhaseTwo ? 0.8 : 0.62) * p2
      }
      const sweepAngle = v.fanLockAngle + sweepOffset
      const sweepSpeed = VIRUS_DEFS.fast.speed * (v.bossPhaseTwo ? 1.42 : 1.34)
      v.vx = Math.cos(sweepAngle) * sweepSpeed
      v.vy = Math.sin(sweepAngle) * sweepSpeed
    } else if (v.type === 'fan') {
      v.fanSweepAt = 0
    }
    const profile = BOSS_ENCOUNTERS[v.type]
    if (!v.bossPhaseTwo && v.hp <= v.maxHp * profile.phaseThreshold) {
      v.bossPhaseTwo = true
      world.fx.addText(v.x, v.y - v.r - 14, '阶段强化!', '#ffd54a')
    }
    // 无主动执行技能的 Boss 族（2026-09-04 用户重规整）：explode 主动技能机能破坏
    //（自爆/爆炸被动保留）、reflector 弹幕移除（保留偏转扇区 + 按衔级吸收）、
    // devourer 吞食/增长/进化与 summoner 随机召唤（至多 2 次）均由病毒行为层按衔级
    // 全量托管——遭遇战不进入预警-执行序列，技能冷却仅按节奏重置，避免"预警却无事"。
    if (v.type === 'explode' || v.type === 'reflector' || v.type === 'devourer' || v.type === 'summoner') {
      v.skillTimer = profile.cooldown * (v.bossPhaseTwo ? 0.78 : 1)
      return 1
    }
    if (v.bossRecoverUntil > world.now) {
      // 2026-09-24 用户定稿「释放技能仅提示不再减速」：预警期 0.4× / 收招期 0.28× 的
      // 铸造减速整体退役——提示（文字 + 预警环 + warning 音）保留，BOSS 移动不再受罚。
      // 风扇横扫例外保留：dash 期间横扫速度由 vx/vy 绝对值 × 本乘区合成（速度补偿，
      // 不是减速），移除收招减速后此分支仍是横扫动能的一部分，原样保留。
      if (v.type === 'fan' && v.dashUntil > world.now && v.fanSweepAt > 0) {
        return world.skillSpeedMultiplier(v, v.bossPhaseTwo ? 1.42 : 1.34)
      }
      return 1
    }
    if (v.bossSkillPending) {
      if (world.now >= v.bossWarningUntil) {
        v.bossSkillPending = false
        v.bossChargeDamage = 0
        executeBossSkill(world, v)
        v.bossRecoverUntil = world.now + (profile.recovery + profile.outputWindow * 0.25) * 1000
        v.skillTimer = profile.cooldown * (v.bossPhaseTwo ? 0.78 : 1)
      }
      // 预警期定格等到期后执行（explode 族已在上方跳过，不会到达这里）。
      // 2026-09-24：预警只提示，不再 0.4× 减速。
      return 1
    }
    v.skillTimer -= dt
    if (v.skillTimer <= 0) {
      // 多 Boss 关的机制强度不能简单相加：同一帧多个冲锋/召唤/弹幕会把可读预警
      // 变成不可反制的重叠伤害。使用 world 级调度器（bossSkillConcurrencyLimit/
      // canStartBossSkill，见 levels.ts）限制同时 active 的 Boss 技能数；
      // 被延迟的技能保留冷却，只顺延到下一个可读窗口。
      const activeBossSkills = world.viruses
        .filter(other => !other.dead && other.id !== v.id && (other.rank === 'boss' || other.rank === 'miniboss'))
        .filter(other => {
          const state = world.abilityStates.get(other.id)
          return other.bossSkillPending || state?.phase === 'telegraph' || state?.phase === 'active'
        })
        .map(other => `${other.type}`)
      if (!canStartBossSkill(world.level, activeBossSkills, v.type)) {
        // 被延迟的技能保留不取消（skillTimer 保持 ≤0，下一帧重试）；顺延事件只在
        // 首次被拦时记账一次（Phase 5 错峰口径），恢复可启动时清标记。
        if (!v.bossSkillWaiting) {
          v.bossSkillWaiting = true
          world.metrics.bossSkillDefers += 1
        }
        return 1
      }
      v.bossSkillWaiting = false
      v.bossSkillPending = true
      world.metrics.bossSkillStarts += 1
      v.bossWarningUntil = world.now + Math.max(700, profile.telegraph * 1000)
      v.bossChargeDamage = 0
      world.fx.addText(v.x, v.y - v.r - 14, profile.label, '#ffd54a')
      audio.play('warning')
      world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: v.r + 30, ttl: profile.telegraph, maxTtl: profile.telegraph, color: '#ffd54a' })
      if (v.type === 'ghost') {
        const tp = world.nearestShip(v.x, v.y)
        v.abilityTargetX = Math.max(v.r, Math.min(world.W - v.r, tp.x))
        v.abilityTargetY = Math.max(world.topPad + v.r, Math.min(world.H * 0.45 - v.r, tp.y - 130))
        world.fx.rings.push({ x: v.abilityTargetX, y: v.abilityTargetY, r: 8, maxR: v.r + 28, ttl: profile.telegraph, maxTtl: profile.telegraph, color: VIRUS_DEFS.ghost.color })
      }
    }
    return 1
  }

export function aimBoss(world: GameWorld, v: Virus, speed: number): void {
    const tp = world.nearestShip(v.x, v.y)
    aimBossAt(world, v, tp.x, tp.y, speed)
  }

export function aimBossAt(_world: GameWorld, v: Virus, targetX: number, targetY: number, speed: number): void {
    const dx = targetX - v.x
    const dy = targetY - v.y
    const d = Math.sqrt(dx * dx + dy * dy) || 1
    v.vx = (dx / d) * speed
    v.vy = (dy / d) * speed
  }

export function fireBossBurst(world: GameWorld, v: Virus, count: number, speed: number, gapAngle?: number): void {
    for (let i = 0; i < count; i++) {
      const a = (i / count) * Math.PI * 2
      if (gapAngle !== undefined) {
        const delta = Math.atan2(Math.sin(a - gapAngle), Math.cos(a - gapAngle))
        if (Math.abs(delta) < 0.34) continue
      }
      world.orbs.push({ x: v.x, y: v.y, vx: Math.cos(a) * speed, vy: Math.sin(a) * speed, r: 6, reason: `boss:${v.type}` })
    }
  }

export function executeBossSkill(world: GameWorld, v: Virus): void {
    const phase = v.bossPhaseTwo ? 1.3 : 1
    const rankScale = v.rank === 'boss' ? 1 : 0.72
    const tp = world.nearestShip(v.x, v.y) // 瞄准/冲撞类技能锁最近机体
    const dx = tp.x - v.x
    const dy = tp.y - v.y
    const distance = Math.sqrt(dx * dx + dy * dy) || 1
    switch (v.type) {
      case 'fast':
        aimBoss(world, v, VIRUS_DEFS.fast.speed * (v.bossPhaseTwo ? 1.25 : 1.1) * rankScale)
        v.dashUntil = world.now + (v.bossPhaseTwo ? 820 : 650)
        break
      case 'track': {
        const predictX = tp.x + (tp.tx - tp.x) * (v.bossPhaseTwo ? 0.7 : 0.45)
        const predictY = tp.y + (tp.ty - tp.y) * (v.bossPhaseTwo ? 0.7 : 0.45)
        aimBossAt(world, v, predictX, predictY, VIRUS_DEFS.fast.speed * (v.bossPhaseTwo ? 1.18 : 1.05) * rankScale)
        v.dashUntil = world.now + 700
        break
      }
      case 'fan': {
        // 2026-09-04 用户：风扇 Boss/小Boss 技能要接近普通精英（两段反切横扫），
        // CD 更短——execute 锁角后从锁角起扫：先 +0.34 rad 探右侧，再反切 −0.62
        // 截左侧（与 VIRUS_ABILITY_PROFILES.fan 同构：svg 两段 520/460ms，总 980ms）。
        // 与普通/精英同速（去掉 0.72 miniboss 缩速），阶段二反切加深 + 提速。
        v.fanLockAngle = Math.atan2(dy, dx)
        v.fanSweepAt = world.now
        const sweepSpeed = VIRUS_DEFS.fast.speed * (v.bossPhaseTwo ? 1.42 : 1.34)
        v.vx = Math.cos(v.fanLockAngle) * sweepSpeed
        v.vy = Math.sin(v.fanLockAngle) * sweepSpeed
        v.dashUntil = world.now + 980
        break
      }
      case 'charger': {
        // 无瞄准冲锋（2026-09-04 用户重规整）：与普通/精英同口径，预警后随机取方向
        // 冲出；玩家无法背身预判，靠读帧与走位空间反制。2026-09-07 用户定稿：
        // 冲刺 5s（CHARGER_BOSS_DASH_MS）、速度 = 同衔级狂暴×0.8（小Boss 148 /
        // Boss 160 px/s），阶段二不额外提速、二阶段一致。
        const charAngle = world.random() * Math.PI * 2
        const charSpeed = CHARGER_DASH_SPEED[v.rank]
        v.vx = Math.cos(charAngle) * charSpeed
        v.vy = Math.sin(charAngle) * charSpeed
        v.dashUntil = world.now + CHARGER_BOSS_DASH_MS
        break
      }
      case 'normal':
        fireBossBurst(world, v, Math.round(10 * phase * rankScale), 105 * phase)
        break
      case 'mid': {
        // 重压冲击波只改变阵形和移动方向，给玩家留下输出窗口。
        // 2026-09-15 批 C：范围改读 RANK_RANGE_BY_RANK.mid（240 全衔级）——原
        // 230×rankScale 硬编码（miniboss 165.6）与规格表 240 长期双口径，与普通
        // mid 统一后，Boss/小Boss 冲击波半径 = 普通同种 = 240 单一事实源。
        const range = RANK_RANGE_BY_RANK.mid?.[v.rank] ?? 240
        world.fx.rings.push({ x: v.x, y: v.y, r: 20, maxR: range, ttl: 0.55, maxTtl: 0.55, color: '#3ba55d' })
        for (const other of world.viruses) {
          if (other.id === v.id || other.dead) continue
          const ox = other.x - v.x
          const oy = other.y - v.y
          const d = Math.hypot(ox, oy) || 1
          if (d < range) {
            const push = 170 * (1 - d / range)
            other.vx += (ox / d) * push
            other.vy += (oy / d) * push
          }
        }
        break
      }
      case 'split': {
        // 分裂震荡 + 亡语感染（2026-09-24 用户定稿）：震荡环之外，永久改变范围
        //（自身体型半径 ×1.5）内其他类型病毒的亡语为与自身相同（精英档同款，见
        // virusBehavior split 分支；死亡分裂结算在 world.killVirus deathSpellType）。
        const range = v.r * DEATH_SPELL_INFECTION_RANGE_MUL
        world.fx.rings.push({ x: v.x, y: v.y, r: 12, maxR: Math.max(v.r * 2.2, range), ttl: 0.45, maxTtl: 0.45, color: '#b565d8' })
        // 低衔技能不替换高衔技能（2026-09-24 用户定稿）；仅作用「这一代」，子代不继承
        const ORDER: Record<VirusRank, number> = { normal: 0, elite: 1, miniboss: 2, boss: 3 }
        let infected = 0
        for (const other of world.viruses) {
          if (other.id === v.id || other.dead || other.priming || other.type === v.type) continue
          if (Math.hypot(other.x - v.x, other.y - v.y) > range + other.r * 0.4) continue
          const prev = other.deathSpell
          if (prev && ORDER[prev.rank] > ORDER[v.rank]) continue
          other.deathSpell = { count: splitCountOf('split', v.rank), rank: v.rank }
          infected += 1
          world.fx.addText(other.x, other.y - other.r - 10, '亡语感染!', '#b565d8')
        }
        if (infected > 0) world.metrics.abilityReleases.splitInfect = (world.metrics.abilityReleases.splitInfect || 0) + infected
        break
      }
case 'slow': {
        // 迟滞领域：减速脉冲（与普通 slow 同口径：SLOW_FACTOR 移速系数、SLOW_DURATION
        // 时长），不再是贴身光环——玩家读环后仍可走位，减速不叠加冻结。
        // 2026-09-15 批 B：范围改读 SLOW_RANGE_BY_RANK 档位表（miniboss 250 / boss 300）
        // ——规格表与 spec notes 都已按衔级声明 250/300，遭遇战却一直用 220×rankScale
        // 硬编码（miniboss 仅 158），档位表中高衔档被跳过，属声明未消费死键。
        const range = SLOW_RANGE_BY_RANK[v.rank]
        world.fx.rings.push({ x: v.x, y: v.y, r: 20, maxR: range, ttl: 0.45, maxTtl: 0.45, color: '#4fc3f7' })
        for (const ship of world.ships) {
          if (ship.downed || ship.dead) continue
          if (Math.hypot(ship.x - v.x, ship.y - v.y) < range) {
            ship.slowUntil = world.now + SLOW_DURATION * phase
            ship.slowPct = SLOW_FACTOR
            ship.slowAppliedAt = world.now   // HUD 负面条：记录本次施加时刻（剩余/时长百分比）
          }
        }
        break
      }
      case 'frost': {
        // 寒霜扇区：命中即"冻住"（不能移动，FROST_FREEZE_MS），与普通 frost 同一
        // 不可闪避语义；减速不再有意义（冻结优先级更高）。
        const range = 220 * rankScale
        world.fx.rings.push({ x: v.x, y: v.y, r: 20, maxR: range, ttl: 0.45, maxTtl: 0.45, color: '#81d4fa' })
        for (const ship of world.ships) {
          if (ship.downed || ship.dead) continue
          if (Math.hypot(ship.x - v.x, ship.y - v.y) < range) {
            ship.frozenUntil = world.now + FROST_FREEZE_MS * phase
            ship.frozenAppliedAt = world.now   // HUD 负面条：记录本次施加时刻
          }
        }
        break
      }
      case 'shield':
        // 2026-09-16 用户重定稿：Boss/小Boss 护盾弱点扇区机制整体移除——盾开启期间为
        // 纯免疫窗口（全额格挡所有伤害来源），持续时间 2.5s→3.0s（盾窗 ≈3.8s），
        // 反制 = 转火其他目标/等盾结束。恢复期减速由 bossRecoverUntil 统一管理。
        v.shieldUntil = world.now + 3000
        v.shieldOn = true
        v.bossRecoverUntil = world.now + 1800
        break
      case 'tadpole': {
        // 2026-09-04/2026-09-16 用户重规整：Boss 级一窝数量按 TADPOLE_RANK_CHILDREN
        //（miniboss 4 / boss 5），子代血量 = 自身 20%（TADPOLE_CHILD_HP），子体体型 =
        // 母体半径 ×0.5（TADPOLE_CHILD_SIZE_RATIO，2026-09-16 用户定稿：子体 = 母体一半）。
        // summoner 不再走遭遇战技能（迁移到行为层随机召唤，个体同屏上限，见 §召唤）。
        // 同类型同屏上限 SUMMON_CHILD_CAP（超过 10 只到顶停止，缺额记入 deferredSpawns）。
        const count = TADPOLE_RANK_CHILDREN[v.rank] ?? 4
        const room = Math.max(0, SUMMON_CHILD_CAP - world.aliveOffspring(v))
        const spawn = Math.min(count, room)
        for (let i = 0; i < spawn; i++) {
          world.spawnOrDefer('normal', 'normal', {
            x: v.x + (i - (count - 1) / 2) * VIRUS_MIN_RADIUS * 2,
            y: v.y + v.r,
            hp: Math.max(1, Math.round(v.maxHp * TADPOLE_CHILD_HP)),
            r: Math.max(VIRUS_MIN_RADIUS, Math.round(v.r * TADPOLE_CHILD_SIZE_RATIO)),
            split: 0, sterile: true, coinBudget: 0,
            lineageId: v.lineageId,
          })
        }
        if (spawn < count) world.metrics.deferredSpawns += count - spawn
        break
      }
      case 'magnet':
        // 磁吸脉冲：主动强制拉拽 100px（2026-09-04 用户：cd 5s、可预警反制）。
        tp.x += (dx / distance) * MAGNET_ACTIVE_PULL
        tp.y += (dy / distance) * MAGNET_ACTIVE_PULL
        tp.x = Math.max(PLAYER_R, Math.min(world.W - PLAYER_R, tp.x))
        tp.y = Math.max(PLAYER_R, Math.min(world.H - PLAYER_R, tp.y))
        world.fx.rings.push({ x: v.x, y: v.y, r: v.r, maxR: 260, ttl: 0.45, maxTtl: 0.45, color: '#ff4da6' })
        break
      case 'vampire':
        // Phase 4 吸血改造 + 2026-09-16 用户重定稿（吸血无任何血量上限）：供体不按
        // 16% 封顶、不要求已受伤，范围血量最高者被抽到 1 点；连线回复不再按「自身
        // maxHp」封顶——v.hp 可越过 maxHp 持续堆血（旧 Boss 12% 速率闸整体撤销，
        // 秒级限伤令牌桶仍对 boss 全额生效，是唯一真实上限）。
        for (let i = 0; i < (v.bossPhaseTwo ? 2 : 1); i++) {
          const donor = world.drainDonor(v, 260)
          if (!donor) break
          const amount = Math.max(1, Math.min(Math.max(0, donor.hp - 1), Math.ceil(v.maxHp * VAMPIRE_DRAIN_PCT)))
          donor.hp -= amount
          v.hp += amount
          world.fx.rings.push({ x: donor.x, y: donor.y, r: 8, maxR: donor.r + 18, ttl: 0.45, maxTtl: 0.45, color: VIRUS_DEFS.vampire.color })
        }
        break
      case 'devourer': {
        // 用户定稿：吞噬 = 转化传染（目标变为 devourer 不消失）；体型 ×1.05
        // 增长、衔级进化、boss ×1.75 封顶全部由病毒行为层按 2s 节拍统一托管，这里
        // 只在技能帧补一次捕食动作（同一 prey 由 devourTarget 保证是「次一级」单位：
        // boss→miniboss / miniboss→elite / elite→normal，普通个体额外要求分裂级数严格高于目标）。
        const prey = world.devourTarget(v)
        if (prey) world.devourConvert(v, prey)
        world.fx.rings.push({ x: v.x, y: v.y, r: v.r * 0.7, maxR: v.r * 2.2, ttl: 0.6, maxTtl: 0.6, color: '#9c27b0' })
        break
      }
      case 'ghost':
        v.x = v.abilityTargetX || Math.max(v.r, Math.min(world.W - v.r, tp.x))
        v.y = v.abilityTargetY || Math.max(world.topPad + v.r, Math.min(world.H * 0.4, tp.y - 180))
        aimBoss(world, v, v.speed * 2.8 * phase)
        break
      case 'spore':
        // 2026-09-16 用户重定稿：孢子由死亡触发升级为主动技能——周期性主动释放一朵
        // 半径 = 自身体积（≤ 自身半径）的孢子云于本体中心（原「玩家高度两颗 ×2.6 云」
        // 的旧风格撤销，Boss 与普通/精英同一口径）；死亡孢云保留在 killVirus 结算，
        // 主动云与死亡云并存。预警圈统一画在 Boss 本体（line 108 通用预警环），口径自洽。
        world.clouds.push({
          x: v.x,
          y: v.y,
          r: Math.max(VIRUS_MIN_RADIUS, Math.round(v.r)),
          until: world.now + SPORE_CLOUD_TTL_RANK[v.rank],
        })
        break
      case 'berserk':
        aimBoss(world, v, VIRUS_DEFS.fast.speed * (v.bossPhaseTwo ? 1.45 : 1.3) * rankScale)
        v.dashUntil = world.now + 900
        v.bossRecoverUntil = world.now + 1500
        break
    }
  }
