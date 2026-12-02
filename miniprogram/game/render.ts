// Canvas 渲染层：背景/掉落/病毒/特效/战机/副武器/HUD 的全部绘制。
// 从 world.ts 拆出（纯结构重构，无行为变化）：renderWorld 由 GameWorld.render 委托调用，
// 仅读取世界公开状态，不改变任何数值；import type 避免运行时循环依赖。
import { bounceAlpha, ITEM_DEFS, FROST_RANGE, ItemIcon, MAGNET_RANGE_BY_RANK, RANK_MODS, TRACK_RANGE, VIRUS_DEFS } from './config'
import { fmtNum } from './format'
import { wingmanDef } from './wingmen'
import { ChainMark, COOP_REVIVE_RANGE, EXPLODE_PRIME, explodeRange, PLAYER_R, Ship, Virus } from './worldTypes'
import type { GameWorld } from './world'

// 病毒特征绘制所需的最小世界上下文：GameWorld 天然满足，演示模块（virusDemo.ts）
// 用一个轻量桩对象也能满足 —— 从而让图鉴演示与游戏内共用同一套绘制代码，零复制。
export interface VirusRenderCtx {
  now: number
  nearestShip(x: number, y: number): { x: number; y: number }
  abilityStates: { get(id: number): { phase: string } | undefined }
}

// 2026-09-07 性能重构：大分裂树同屏实体可达数百只，逐只完整绘制会拖垮帧率，故引入
// 合批（同色一次 path）与 LOD 简化（深层被动型普通子代视觉退化）。2026-09-09 用户
// 定稿：LOD 撤销——纯色盘在树海里与弹幕/能量球分不清，深层子代必须与所有普通病毒
// 完全同规格绘制（刺球 + 种类特征 + 双眼 + 血条 + 血量数字）。性能由合批（绘制
// 调用数从「每只一组」降到「每色一组」）与分裂树同屏预算 256
// （SPLIT_TREE_ONSCREEN_BUDGET）双重兜底；合批只影响调用数量，不改变任何机制/数值。
// 有主动技能的 14 个特殊类型（mid/slow/healer/shield/fan/tadpole/magnet/vampire/
// devourer/summoner/ghost/frost/charger/berserk）的普通个体一律保持完整绘制，
// 技能可读性不受影响。
export function renderWorld(world: GameWorld, ctx: any): void {
    // 背景
    ctx.fillStyle = '#0b1026'
    ctx.fillRect(0, 0, world.W, world.H)
    world.fx.renderStars(ctx)

    // w1 能量炮反弹弹置底层（2026-09-25 用户反馈：L110 满屏黄盘把病毒/敌情全盖住）。
    // bounce 弹画在背景/星空之上、金币/病毒/机体等一切战场主体之下——病毒永远清晰可辨；
    // 其余弹种仍在原图层（病毒之上）。半透明 + 深色描边降噪策略（2026-09-09 / S5）随通道
    // 一并迁移，绘制内容/透明度/碰撞语义零变化。
    {
      let bounceCount = 0
      for (const b of world.bullets) if (b.bounce) bounceCount++
      for (const b of world.bullets) {
        if (!b.bounce) continue
        if (b.boosted) {
          const glowK = b.boostGlowUntil && b.boostGlowUntil > world.now ? 0.42 : 0.16
          ctx.globalAlpha = glowK
          ctx.fillStyle = b.boostColor || '#ffd54a'
          ctx.beginPath()
          ctx.arc(b.x, b.y, b.r + 5, 0, Math.PI * 2)
          ctx.fill()
          ctx.globalAlpha = 1
        }
        ctx.globalAlpha = bounceAlpha(bounceCount)
        ctx.fillStyle = b.color || (b.homing ? '#c0a0ff' : '#ffe66d')
        ctx.beginPath()
        ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2)
        ctx.fill()
        // 深色描边：低透明弹幕叠加后仍可辨轮廓（1px 细描边不改变体感密度）
        ctx.globalAlpha = 1
        ctx.lineWidth = 1
        ctx.strokeStyle = 'rgba(10, 40, 20, 0.9)'
        ctx.stroke()
        ctx.globalAlpha = 1
      }
    }

    // 金币
    for (const c of world.coinDrops) {
      ctx.fillStyle = '#ffd54a'
      ctx.beginPath()
      ctx.arc(c.x, c.y, 6, 0, Math.PI * 2)
      ctx.fill()
      ctx.fillStyle = '#8a6d00'
      ctx.font = '8px sans-serif'
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText('¥', c.x, c.y)
    }

    // 道具
    for (const it of world.itemDrops) {
      const def = ITEM_DEFS[it.kind]
      ctx.fillStyle = def.color
      ctx.beginPath()
      ctx.arc(it.x, it.y, 11, 0, Math.PI * 2)
      ctx.fill()
      // 外圈描边，让图标在深色背景上更清晰
      ctx.strokeStyle = 'rgba(255,255,255,0.35)'
      ctx.lineWidth = 1.5
      ctx.beginPath()
      ctx.arc(it.x, it.y, 11, 0, Math.PI * 2)
      ctx.stroke()
      renderItemIcon(ctx, def.icon, it.x, it.y)
    }

    // 吸附病毒的拉扯线 / 追踪病毒的锁定线（指向各自锁定的最近机体）
    for (const v of world.viruses) {
      if (v.type === 'magnet') {
        const tp = world.nearestShip(v.x, v.y)
        const dx = v.x - tp.x
        const dy = v.y - tp.y
        const magnetRange = MAGNET_RANGE_BY_RANK[v.rank] ?? MAGNET_RANGE_BY_RANK.normal
        if (dx * dx + dy * dy < magnetRange * magnetRange) {
          ctx.strokeStyle = 'rgba(255, 77, 166, 0.4)'
          ctx.lineWidth = 2
          ctx.beginPath()
          ctx.moveTo(v.x, v.y)
          ctx.lineTo(tp.x, tp.y)
          ctx.stroke()
        }
      } else if (v.type === 'track' && !v.priming) {
        const tp = world.nearestShip(v.x, v.y)
        const dx = v.x - tp.x
        const dy = v.y - tp.y
        if (dx * dx + dy * dy < TRACK_RANGE * TRACK_RANGE) {
          ctx.strokeStyle = 'rgba(255, 107, 107, 0.35)'
          ctx.lineWidth = 1
          ctx.beginPath()
          ctx.moveTo(v.x, v.y)
          ctx.lineTo(tp.x, tp.y)
          ctx.stroke()
        }
      }
    }

    // 病毒（2026-09-07 性能重构：同色合批；2026-09-09 撤销 LOD 视觉简化）
    // 分两级：特殊形态（蓄力/相位化/护盾/酸蚀/闪电标记/非普通衔级）逐只保持完整绘制；
    // 其余普通实体按类型颜色合并成一条 path 一次 fill，眼睛/血条/血量数字也合批，
    // 把每帧数百次的 Canvas 绘制调用压到个位数（大分裂树同屏场景收益最大）。
    // 深层子代与普通个体完全同规格：特征、双眼、血条、血量数字全部绘制。
    const specialOnes: Virus[] = []
    const simpleOnes: Virus[] = []
    for (const v of world.viruses) {
      let chained = false
      for (const ship of world.ships) {
        const m = ship.wing.chainMarks.get(v.id)
        if (m && m.until > world.now) { chained = true; break }
      }
      if (v.priming || v.shieldOn || world.isPhased(v)
        || (v.shredUntil > world.now && v.shredPct > 0) || chained || v.rank !== 'normal') {
        specialOnes.push(v)
      } else {
        simpleOnes.push(v)
      }
    }
    // 批量主体：按类型颜色分组合并路径（同色一次 fill）
    {
      const colorGroups = new Map<string, Virus[]>()
      for (const v of simpleOnes) {
        const color = VIRUS_DEFS[v.type].color
        const group = colorGroups.get(color)
        if (group) group.push(v)
        else colorGroups.set(color, [v])
      }
      for (const [color, list] of colorGroups) {
        ctx.fillStyle = color
        ctx.beginPath()
        for (const v of list) {
          // 合批后必须手动断开子路径：相邻 arc 若不被 moveTo 分隔，
          // canvas 会从上一段终点连线到下一弧起点（满屏连线 + 大色块）。
          const spikes = 10
          for (let i = 0; i < spikes; i++) {
            const a = (i / spikes) * Math.PI * 2
            ctx.moveTo(v.x + Math.cos(a) * v.r, v.y + Math.sin(a) * v.r)
            ctx.lineTo(v.x + Math.cos(a + 0.15) * (v.r + 6), v.y + Math.sin(a + 0.15) * (v.r + 6))
            ctx.lineTo(v.x + Math.cos(a + 0.3) * v.r, v.y + Math.sin(a + 0.3) * v.r)
          }
          ctx.moveTo(v.x + v.r, v.y)
          ctx.arc(v.x, v.y, v.r, 0, Math.PI * 2)
        }
        ctx.fill()
      }
    }
    // 种类特征（简单实体）
    for (const v of simpleOnes) {
      if (!v.priming) renderVirusFeature(world, ctx, v)
    }
    // 眼睛（白瞳/黑瞳各一批）
    ctx.fillStyle = '#ffffff'
    ctx.beginPath()
    for (const v of simpleOnes) {
      if (v.r < 12) continue
      const eo = v.r * 0.35
      const er = Math.max(2, v.r * 0.16)
      ctx.moveTo(v.x - eo + er, v.y - v.r * 0.2)
      ctx.arc(v.x - eo, v.y - v.r * 0.2, er, 0, Math.PI * 2)
      ctx.moveTo(v.x + eo + er, v.y - v.r * 0.2)
      ctx.arc(v.x + eo, v.y - v.r * 0.2, er, 0, Math.PI * 2)
    }
    ctx.fill()
    ctx.fillStyle = '#1a1a2e'
    ctx.beginPath()
    for (const v of simpleOnes) {
      if (v.r < 12) continue
      const eo = v.r * 0.35
      const er = Math.max(2, v.r * 0.16)
      ctx.moveTo(v.x - eo + er * 0.5, v.y - v.r * 0.2)
      ctx.arc(v.x - eo, v.y - v.r * 0.2, er * 0.5, 0, Math.PI * 2)
      ctx.moveTo(v.x + eo + er * 0.5, v.y - v.r * 0.2)
      ctx.arc(v.x + eo, v.y - v.r * 0.2, er * 0.5, 0, Math.PI * 2)
    }
    ctx.fill()
    // 血条弧（未满血实体一批）
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.75)'
    ctx.lineWidth = 2.5
    ctx.beginPath()
    for (const v of simpleOnes) {
      if (!(v.hp < v.maxHp)) continue
      ctx.moveTo(v.x, v.y - v.r - 3)
      ctx.arc(v.x, v.y, v.r + 3, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * (v.hp / v.maxHp))
    }
    ctx.stroke()
    // 血量数字（小字号/大字号按体型分两批；深层子代与其他普通个体同口径）
    ctx.fillStyle = '#ffffff'
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    ctx.font = '12px sans-serif'
    for (const v of simpleOnes) {
      if (!(v.r > 30)) ctx.fillText(fmtNum(Math.max(0, Math.ceil(v.hp))), v.x, v.y)
    }
    ctx.font = '16px sans-serif'
    for (const v of simpleOnes) {
      if (v.r > 30 && !v.priming) ctx.fillText(fmtNum(Math.max(0, Math.ceil(v.hp))), v.x, v.y)
    }

    // 特殊实体：逐只完整绘制（保持原视觉：蓄力/相位/盾/蚀/标记/衔级环）
    for (const v of specialOnes) {
      const def = VIRUS_DEFS[v.type]
      // 蓄力中的爆炸病毒：红白闪烁 + 爆炸范围预警圈
      if (v.priming) {
        const blastR = explodeRange(v.r, v.rank)
        const progress = 1 - v.primeTimer / EXPLODE_PRIME
        ctx.strokeStyle = `rgba(255, 82, 82, ${0.3 + progress * 0.5})`
        ctx.lineWidth = 2
        ctx.beginPath()
        ctx.arc(v.x, v.y, blastR * progress, 0, Math.PI * 2)
        ctx.stroke()
        ctx.strokeStyle = 'rgba(255, 82, 82, 0.25)'
        ctx.beginPath()
        ctx.arc(v.x, v.y, blastR, 0, Math.PI * 2)
        ctx.stroke()
        ctx.fillStyle = Math.floor(world.now / 100) % 2 === 0 ? '#ffffff' : '#ff5252'
      } else {
        ctx.fillStyle = def.color
      }
      // 幽灵相位化：半透明
      const phased = world.isPhased(v)
      if (phased) ctx.globalAlpha = 0.25
      ctx.beginPath()
      // 带刺圆：沿圆周画小三角
      const spikes = 10
      for (let i = 0; i < spikes; i++) {
        const a = (i / spikes) * Math.PI * 2
        ctx.moveTo(v.x + Math.cos(a) * v.r, v.y + Math.sin(a) * v.r)
        ctx.lineTo(v.x + Math.cos(a + 0.15) * (v.r + 6), v.y + Math.sin(a + 0.15) * (v.r + 6))
        ctx.lineTo(v.x + Math.cos(a + 0.3) * v.r, v.y + Math.sin(a + 0.3) * v.r)
      }
      ctx.fill()
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r, 0, Math.PI * 2)
      ctx.fill()
      if (phased) ctx.globalAlpha = 1

      // 酸蚀减防：淡绿描边（受到的所有来源伤害放大中）
      if (v.shredUntil > world.now && v.shredPct > 0) {
        ctx.strokeStyle = 'rgba(156, 204, 101, 0.8)'
        ctx.lineWidth = 2
        ctx.beginPath()
        ctx.arc(v.x, v.y, v.r + 5, 0, Math.PI * 2)
        ctx.stroke()
      }

      // 连锁闪电：闪电球标记（头顶小电光点；标记按机体分别持有）
      let chainMark: ChainMark | undefined
      for (const ship of world.ships) {
        chainMark = ship.wing.chainMarks.get(v.id)
        if (chainMark) break
      }
      if (chainMark && chainMark.until > world.now) {
        const flick = 2.5 + Math.sin(world.now / 50) * 1.2
        ctx.fillStyle = '#fff176'
        ctx.beginPath()
        ctx.arc(v.x, v.y - v.r - 8, flick + 2, 0, Math.PI * 2)
        ctx.fill()
        ctx.fillStyle = '#ffffff'
        ctx.beginPath()
        ctx.arc(v.x, v.y - v.r - 8, flick * 0.5, 0, Math.PI * 2)
        ctx.fill()
      }

      // 种类特征
      if (!v.priming) {
        renderVirusFeature(world, ctx, v)
      }

      // 眼睛（太小的省略）
      if (v.r >= 12) {
        const eo = v.r * 0.35
        const ey = v.y - v.r * 0.2
        const er = Math.max(2, v.r * 0.16)
        for (const sx of [-1, 1]) {
          ctx.fillStyle = '#ffffff'
          ctx.beginPath()
          ctx.arc(v.x + sx * eo, ey, er, 0, Math.PI * 2)
          ctx.fill()
          ctx.fillStyle = '#1a1a2e'
          ctx.beginPath()
          ctx.arc(v.x + sx * eo, ey, er * 0.5, 0, Math.PI * 2)
          ctx.fill()
        }
      }

      // 血量弧（绕体一圈显示剩余血量比例）
      if (!v.priming && v.hp < v.maxHp) {
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.75)'
        ctx.lineWidth = 2.5
        ctx.beginPath()
        ctx.arc(v.x, v.y, v.r + 3, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * (v.hp / v.maxHp))
        ctx.stroke()
      }

      // 衔级光环与标签
      const mod = RANK_MODS[v.rank]
      if (mod.ring) {
        ctx.strokeStyle = mod.ring
        ctx.lineWidth = v.rank === 'boss' ? 3 : 2
        ctx.beginPath()
        ctx.arc(v.x, v.y, v.r + 5, 0, Math.PI * 2)
        ctx.stroke()
        if (v.rank === 'miniboss' || v.rank === 'boss') {
          ctx.beginPath()
          ctx.arc(v.x, v.y, v.r + 10, 0, Math.PI * 2)
          ctx.stroke()
        }
        ctx.fillStyle = mod.ring
        ctx.font = '10px sans-serif'
        ctx.textAlign = 'center'
        ctx.textBaseline = 'middle'
        ctx.fillText(mod.label, v.x, v.y - v.r - 12)
      }
      if (v.shieldOn) {
        // 2026-09-16 用户定稿：护盾弱点扇区机制整体移除——盾开启期间为纯免疫窗口
        //（无弱点缺口可击穿），渲染为完整闭环
        ctx.strokeStyle = '#dfe4ff'
        ctx.lineWidth = 3
        ctx.beginPath()
        ctx.arc(v.x, v.y, v.r + 8, 0, Math.PI * 2)
        ctx.stroke()
      }
      // 血量数字（大数值 K/M/B 缩写）
      ctx.fillStyle = '#ffffff'
      ctx.font = `${v.r > 30 ? 16 : 12}px sans-serif`
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText(v.priming ? '!' : fmtNum(Math.max(0, Math.ceil(v.hp))), v.x, v.y)
    }

    // Boss 弹幕
    for (const o of world.orbs) {
      ctx.fillStyle = '#ff5252'
      ctx.beginPath()
      ctx.arc(o.x, o.y, o.r, 0, Math.PI * 2)
      ctx.fill()
      ctx.strokeStyle = 'rgba(255, 82, 82, 0.5)'
      ctx.lineWidth = 2
      ctx.beginPath()
      ctx.arc(o.x, o.y, o.r + 3, 0, Math.PI * 2)
      ctx.stroke()
    }

    // 激光束（宽度/颜色随武器）
    world.fx.renderBeams(ctx, world.py)

    // 火焰喷射锥（持续可见，范围随武器参数；双人每机各自的锥）
    for (const ship of world.ships) {
      const ws = ship.wing
      if (world.now >= ws.flameUntil) continue
      const fade = (ws.flameUntil - world.now) / 260
      const layers: Array<[number, number, string]> = [
        [ws.flameHalfW, ws.flameLen, ws.flameColor],
        [ws.flameHalfW * 0.7, ws.flameLen * 0.75, '#ff9248'],
        [ws.flameHalfW * 0.4, ws.flameLen * 0.5, '#ffd54a'],
      ]
      for (const [halfW, len, color] of layers) {
        ctx.globalAlpha = 0.2 * fade
        ctx.fillStyle = color
        ctx.beginPath()
        ctx.moveTo(ship.x, ship.y - 8)
        ctx.lineTo(ship.x - halfW, ship.y - len)
        ctx.lineTo(ship.x + halfW, ship.y - len)
        ctx.closePath()
        ctx.fill()
      }
      ctx.globalAlpha = 1
    }

    // 部署物与副武器特效
    renderWingmanFx(world, ctx)

    // 子弹（颜色随武器；增幅线 buff 过的子弹全程带金色高亮，不再只闪 260ms）。
    // w1 能量炮反弹弹（bounce）不在此层：2026-09-25 用户反馈满屏黄盘盖住病毒敌情，
    // 已拆到背景之后的独立置底通道（见 renderStars 之后的底层通道），
    // 半透明 + 描边降噪策略（2026-09-09 / S5）随通道一并迁移，语义零变化。
    for (const b of world.bullets) {
      if (b.bounce) continue
      if (b.boosted) {
        const glowK = b.boostGlowUntil && b.boostGlowUntil > world.now ? 0.42 : 0.16
        ctx.globalAlpha = glowK
        ctx.fillStyle = b.boostColor || '#ffd54a'
        ctx.beginPath()
        ctx.arc(b.x, b.y, b.r + 5, 0, Math.PI * 2)
        ctx.fill()
        ctx.globalAlpha = 1
      }
      ctx.globalAlpha = 1
      ctx.fillStyle = b.color || (b.homing ? '#c0a0ff' : '#ffe66d')
      ctx.beginPath()
      ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2)
      ctx.fill()
      ctx.globalAlpha = 1
    }

    // 副机与僚机（只画选用的那个）
    renderWingmen(world, ctx)

    // 战机（0 号玩家机青色 / 1 号 AI 搭档机金色；无敌时闪烁，减速时变暗；倒地画残骸与救援倒计时）
    for (const ship of world.ships) {
      renderPlayerShip(world, ctx, ship)
    }

    // 粒子
    world.fx.renderParticles(ctx)

    // 冲击环（导弹范围/爆炸范围提示）
    world.fx.renderRings(ctx)

    // 孢子云（吞噬子弹的绿色雾区）
    for (const c of world.clouds) {
      const fade = Math.min(1, (c.until - world.now) / 600)
      ctx.globalAlpha = 0.22 * fade
      ctx.fillStyle = '#7cb342'
      ctx.beginPath()
      ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2)
      ctx.fill()
      ctx.globalAlpha = 0.5 * fade
      ctx.strokeStyle = '#558b2f'
      ctx.lineWidth = 2
      ctx.beginPath()
      ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2)
      ctx.stroke()
    }
    ctx.globalAlpha = 1

    // 飘字
    world.fx.renderTexts(ctx)

    // 波次横幅
    if (world.now < world.bannerUntil) {
      ctx.globalAlpha = Math.min(1, (world.bannerUntil - world.now) / 400)
      ctx.fillStyle = '#ffffff'
      ctx.font = '22px sans-serif'
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText(world.bannerText, world.W / 2, world.H * 0.32)
      ctx.globalAlpha = 1
    }

    // 核弹：全屏白光闪
    if (world.now < world.nukeFlashUntil) {
      ctx.globalAlpha = ((world.nukeFlashUntil - world.now) / 300) * 0.85
      ctx.fillStyle = '#ffffff'
      ctx.fillRect(0, 0, world.W, world.H)
      ctx.globalAlpha = 1
    }

    renderHud(world, ctx)
  }

  // 副武器部署物与范围特效（双人：每机一套部署物，逐个机体渲染）
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
function renderWingmanFx(world: GameWorld, ctx: any): void {
    for (const ship of world.ships) {
      const ws = ship.wing
      // 增幅线
      const line = ws.boostLine
      if (line && line.until > world.now) {
        ctx.strokeStyle = 'rgba(255, 213, 74, 0.85)'
        ctx.lineWidth = 3
        ctx.beginPath()
        ctx.moveTo(line.x1, line.y)
        ctx.lineTo(line.x2, line.y)
        ctx.stroke()
        ctx.fillStyle = '#ffd54a'
        ctx.beginPath(); ctx.arc(line.x1, line.y, 6, 0, Math.PI * 2); ctx.fill()
        ctx.beginPath(); ctx.arc(line.x2, line.y, 6, 0, Math.PI * 2); ctx.fill()
      }
      // 地狱塔：塔口 → 锁定目标 的持续光束（亮度随蓄力时长递增，目标处灼烧光斑）
      if (ws.towerTargetId !== 0) {
        const tv = world.viruses.find(v => v.id === ws.towerTargetId && v.hp > 0 && !v.priming && !v.dead)
        if (tv) {
          const heat = Math.min(1, ws.towerSec / 15)
          ctx.globalAlpha = 0.35 + heat * 0.55
          ctx.strokeStyle = '#ff7043'
          ctx.lineWidth = 4 + heat * 3
          ctx.beginPath(); ctx.moveTo(ship.x, ship.y - 28); ctx.lineTo(tv.x, tv.y); ctx.stroke()
          ctx.strokeStyle = '#ffe0b2'
          ctx.lineWidth = 1.2 + heat
          ctx.beginPath(); ctx.moveTo(ship.x, ship.y - 28); ctx.lineTo(tv.x, tv.y); ctx.stroke()
          ctx.globalAlpha = 1
          ctx.fillStyle = 'rgba(255, 224, 178, 0.9)'
          ctx.beginPath(); ctx.arc(tv.x, tv.y, 4 + heat * 3, 0, Math.PI * 2); ctx.fill()
        }
      }
      // 电锯：旋转锯齿（十字刃 + 光圈）
      const saws = ws.saws
      if (saws && saws.until > world.now) {
        const positions = world.sawPositions(ship, saws.count)
        for (let i = 0; i < positions.length; i++) {
          const sx = positions[i].x
          const sy = positions[i].y
          ctx.strokeStyle = 'rgba(161, 136, 127, 0.35)'
          ctx.lineWidth = 2
          ctx.beginPath()
          ctx.arc(sx, sy, saws.radius, 0, Math.PI * 2)
          ctx.stroke()
          ctx.strokeStyle = '#a1887f'
          ctx.lineWidth = 3
          const a0 = world.now / 60 + i * 0.9
          for (let k = 0; k < 4; k++) {
            const a = a0 + (k * Math.PI) / 2
            ctx.beginPath()
            ctx.moveTo(sx + Math.cos(a) * 6, sy + Math.sin(a) * 6)
            ctx.lineTo(sx + Math.cos(a) * saws.radius, sy + Math.sin(a) * saws.radius)
            ctx.stroke()
          }
        }
      }
      // 黑洞发生器：弹射核心（紫色小球）
      for (const c of ws.bhCores) {
        ctx.fillStyle = '#7e57c2'
        ctx.beginPath()
        ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2)
        ctx.fill()
        ctx.fillStyle = '#d1c4e9'
        ctx.beginPath()
        ctx.arc(c.x, c.y, c.r * 0.4, 0, Math.PI * 2)
        ctx.fill()
      }
      // 黑洞：暗核 + 同心圆环 + 旋转螺旋弧
      for (const h of ws.holes) {
        ctx.fillStyle = 'rgba(30, 10, 60, 0.9)'
        ctx.beginPath()
        ctx.arc(h.x, h.y, 22, 0, Math.PI * 2)
        ctx.fill()
        ctx.strokeStyle = 'rgba(126, 87, 194, 0.35)'
        ctx.lineWidth = 2
        for (const rr of [h.radius, h.radius * 0.66, h.radius * 0.36]) {
          ctx.beginPath()
          ctx.arc(h.x, h.y, rr, 0, Math.PI * 2)
          ctx.stroke()
        }
        ctx.strokeStyle = '#7e57c2'
        ctx.lineWidth = 3
        const a = (world.now / 200) * h.dir
        for (let k = 0; k < 3; k++) {
          const a0 = a + (k * Math.PI * 2) / 3
          ctx.beginPath()
          ctx.arc(h.x, h.y, 34, a0, a0 + Math.PI * 0.9)
          ctx.stroke()
        }
      }
      // 缓滞场
      for (const f of ws.fieldsA) {
        ctx.globalAlpha = 0.14
        ctx.fillStyle = '#7986cb'
        ctx.beginPath()
        ctx.arc(f.x, f.y, f.radius, 0, Math.PI * 2)
        ctx.fill()
        ctx.globalAlpha = 0.6
        ctx.strokeStyle = '#7986cb'
        ctx.lineWidth = 2
        ctx.beginPath()
        ctx.arc(f.x, f.y, f.radius, 0, Math.PI * 2)
        ctx.stroke()
        ctx.globalAlpha = 1
      }
      // 泡泡：半透明圆 + 内部反光弧
      for (const b of ws.bubbles) {
        ctx.globalAlpha = 0.3
        ctx.fillStyle = '#80deea'
        ctx.beginPath()
        ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2)
        ctx.fill()
        ctx.globalAlpha = 0.85
        ctx.strokeStyle = '#b2ebf2'
        ctx.lineWidth = 2
        ctx.beginPath()
        ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2)
        ctx.stroke()
        ctx.beginPath()
        ctx.arc(b.x, b.y, b.r * 0.6, Math.PI * 1.1, Math.PI * 1.6)
        ctx.stroke()
        ctx.globalAlpha = 1
      }
    }
    // 链式闪电
    world.fx.renderLightnings(ctx)
  }

  // 道具图标：金币 / 剑 / 闪电 / 炸弹，替代原来的文字
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
function renderItemIcon(ctx: any, icon: ItemIcon, x: number, y: number): void {
    switch (icon) {
      case 'coin': {
        // 金币：金色圆 + 内圈 + 高光
        ctx.fillStyle = '#ffd54a'
        ctx.beginPath(); ctx.arc(x, y, 7, 0, Math.PI * 2); ctx.fill()
        ctx.strokeStyle = '#b8860b'
        ctx.lineWidth = 1.5
        ctx.beginPath(); ctx.arc(x, y, 5, 0, Math.PI * 2); ctx.stroke()
        ctx.fillStyle = '#fff3b0'
        ctx.beginPath(); ctx.arc(x - 2, y - 2, 1.6, 0, Math.PI * 2); ctx.fill()
        break
      }
      case 'power': {
        // 剑：竖直剑身 + 横向护手 + 剑柄（十字造型）
        ctx.fillStyle = '#ffffff'
        ctx.beginPath()
        ctx.moveTo(x, y - 8)
        ctx.lineTo(x - 2.4, y - 1)
        ctx.lineTo(x + 2.4, y - 1)
        ctx.closePath()
        ctx.fill()
        ctx.fillStyle = '#ffd54a'
        ctx.fillRect(x - 6, y - 1, 12, 2.4)
        ctx.fillStyle = '#8d6e63'
        ctx.fillRect(x - 1.6, y + 1.4, 3.2, 4.5)
        break
      }
      case 'rate': {
        // 闪电：射速
        ctx.fillStyle = '#fff59d'
        ctx.beginPath()
        ctx.moveTo(x + 1, y - 7)
        ctx.lineTo(x - 4, y + 1)
        ctx.lineTo(x - 1, y + 1)
        ctx.lineTo(x - 2, y + 7)
        ctx.lineTo(x + 4, y - 1)
        ctx.lineTo(x + 1, y - 1)
        ctx.closePath()
        ctx.fill()
        break
      }
      case 'bomb': {
        // 炸弹：黑色圆 + 引信 + 火花
        ctx.fillStyle = '#2b2b2b'
        ctx.beginPath(); ctx.arc(x, y + 1, 6, 0, Math.PI * 2); ctx.fill()
        ctx.fillStyle = '#ffffff'
        ctx.beginPath(); ctx.arc(x - 2, y - 1, 1.6, 0, Math.PI * 2); ctx.fill()
        ctx.strokeStyle = '#8d6e63'
        ctx.lineWidth = 1.6
        ctx.beginPath(); ctx.moveTo(x, y - 5); ctx.lineTo(x + 1, y - 8); ctx.stroke()
        ctx.fillStyle = '#ffd54a'
        ctx.beginPath(); ctx.arc(x + 1, y - 8, 1.6, 0, Math.PI * 2); ctx.fill()
        break
      }
    }
  }

  // 战机：参照 F-14 雄猫俯视平面图布局重绘的逐顶点战斗机
  // （双垂尾 / 宽大后掠主翼 / 机身两侧发动机鼓包・进气道 / 细长前尖机身 / 前倾座舱 / 双喷引擎），
  // 整体比例收敛在合适尺寸内（机头前凸约 1.5R、机体后到约 +0.8R、主翼外伸约 ±1.7R），更紧凑协调；
  // 但 PLAYER_R 的碰撞半径与武器判定保持不变，不影响战斗平衡。
  // 挂点与副武器真实发射/挂载坐标对应（render/weapons）：翼下炮口 ±24、僚机/浮游炮停靠机腹 y+16 等，
  // 让子弹与特效从外观可见的位置打出。保留状态分支：倒地灰色残骸+救援圈、无敌闪烁、减速变暗、
  // 双人搭档金色区分。
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
// 玩家机绘制：只依赖 world.now，故参数放宽为 { now }，供图鉴演示直接复用。
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function renderPlayerShip(world: { now: number }, ctx: any, ship: Ship): void {
    const x = ship.x
    const y = ship.y
    const R = PLAYER_R

    if (ship.downed) {
      // 待救援：灰色残骸 + 闪烁救援圈 + 倒计时
      const left = Math.max(0, ship.rescueUntil - world.now)
      ctx.globalAlpha = 0.55
      ctx.fillStyle = '#8a8f9a'
      ctx.beginPath()
      ctx.moveTo(x, y - R - 4)
      ctx.lineTo(x - R * 0.5, y + R * 0.1)
      ctx.lineTo(x - R * 0.3, y + R * 0.85)
      ctx.lineTo(x + R * 0.3, y + R * 0.85)
      ctx.lineTo(x + R * 0.5, y + R * 0.1)
      ctx.closePath()
      ctx.fill()
      ctx.globalAlpha = 0.4 + 0.3 * Math.sin(world.now / 120)
      ctx.strokeStyle = '#ff5b7f'
      ctx.lineWidth = 2.5
      ctx.beginPath()
      ctx.arc(x, y, COOP_REVIVE_RANGE, 0, Math.PI * 2)
      ctx.stroke()
      ctx.globalAlpha = 1
      ctx.fillStyle = '#ff5b7f'
      ctx.font = 'bold 12px sans-serif'
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText(`救援 ${Math.ceil(left / 1000)}s`, x, y - R - 20)
      return
    }

    const blink = world.now < ship.invincibleUntil && Math.floor(world.now / 120) % 2 === 0
    ctx.globalAlpha = blink ? 0.3 : 1
    const slowed = world.now < ship.slowUntil
    const partner = ship.index > 0
    const body = slowed ? '#3a8a80' : partner ? '#ffd54a' : '#5ef2e0'
    const dark = slowed ? '#2a6a62' : partner ? '#c9a227' : '#2f9e8f'
    const accent = slowed ? '#7fd0c4' : partner ? '#fff3b0' : '#b8fff4'

    // ---- 引擎尾焰（双喷，动态伸缩，位于机身尾部两个喷口）----
    const flameLen = R * (0.85 + 0.4 * Math.sin(world.now / 45))
    for (const fx of [-1, 1]) {
      const nx = x + fx * R * 0.30
      ctx.fillStyle = 'rgba(255, 213, 74, 0.85)'
      ctx.beginPath()
      ctx.moveTo(nx - R * 0.15, y + R * 0.78)
      ctx.lineTo(nx, y + R * 0.78 + flameLen)
      ctx.lineTo(nx + R * 0.15, y + R * 0.78)
      ctx.closePath()
      ctx.fill()
      ctx.fillStyle = 'rgba(255, 255, 255, 0.9)'
      ctx.beginPath()
      ctx.moveTo(nx - R * 0.06, y + R * 0.78)
      ctx.lineTo(nx, y + R * 0.78 + flameLen * 0.55)
      ctx.lineTo(nx + R * 0.06, y + R * 0.78)
      ctx.closePath()
      ctx.fill()
    }

    // ===== F-14 雄猫式俯视布局 =====
    // 绘制顺序：先画后方部件（双垂尾、主翼、发动机鼓包），再画机身主体，保证层叠正确。
    // 整体比例收敛（机头前凸约 1.5R、机体后到 +0.8R、主翼外伸约 ±1.7R），比上一版更紧凑协调。

    // 1) 双垂直尾翼（F-14 标志性：两片靠外侧竖立、顶部略向后退）
    ctx.fillStyle = dark
    for (const s of [-1, 1]) {
      ctx.beginPath()
      ctx.moveTo(x + s * R * 0.16, y + R * 0.05)   // 尾翼根前
      ctx.lineTo(x + s * R * 0.06, y - R * 0.52)   // 尾翼顶（内倾升高）
      ctx.lineTo(x + s * R * 0.34, y - R * 0.48)   // 尾翼后缘顶（外斜）
      ctx.lineTo(x + s * R * 0.42, y + R * 0.08)   // 尾翼根后
      ctx.closePath()
      ctx.fill()
    }

    // 2) 主翼：F- 宽大后掠三角主翼，翼根自机体中后部外伸，翼尖向后（前缘大斜角、后缘平缓）
    ctx.fillStyle = dark
    for (const s of [-1, 1]) {
      ctx.beginPath()
      ctx.moveTo(x + s * R * 0.30, y - R * 0.20)   // 翼根前缘（机体肩部）
      ctx.lineTo(x + s * R * 1.70, y + R * 0.55)   // 翼尖（平直外端）
      ctx.lineTo(x + s * R * 1.42, y + R * 0.82)   // 翼尖后角（内收）
      ctx.lineTo(x + s * R * 0.14, y + R * 0.46)   // 翼根后缘
      ctx.closePath()
      ctx.fill()
    }

    // 主翼前缘斜高光 + 翼面（用 accent 一条斜棱表现后掠转折）
    ctx.strokeStyle = accent
    ctx.lineWidth = 1.1
    for (const s of [-1, 1]) {
      ctx.beginPath()
      ctx.moveTo(x + s * R * 0.26, y - R * 0.16)
      ctx.lineTo(x + s * R * 1.58, y + R * 0.50)
      ctx.stroke()
    }
    // 翼尖航行灯（红/绿）
    ctx.fillStyle = '#ff5252'
    ctx.beginPath(); ctx.arc(x - R * 1.62, y + R * 0.55, 2.4, 0, Math.PI * 2); ctx.fill()
    ctx.fillStyle = '#69f0ae'
    ctx.beginPath(); ctx.arc(x + R * 1.62, y + R * 0.55, 2.4, 0, Math.PI * 2); ctx.fill()

    // 3) 发动机鼓包（F-14 标志性：机身两侧的进气口整流罩，覆盖主翼根至中机身）
    ctx.fillStyle = dark
    for (const s of [-1, 1]) {
      ctx.beginPath()
      ctx.moveTo(x + s * R * 0.30, y - R * 0.18)   // 鼓包前（进气道口）
      ctx.lineTo(x + s * R * 0.66, y + R * 0.30)   // 鼓包外侧
      ctx.lineTo(x + s * R * 0.30, y + R * 0.72)   // 鼓包后（与主翼根相接）
      ctx.lineTo(x + s * R * 0.09, y + R * 0.55)   // 鼓包内侧
      ctx.closePath()
      ctx.fill()
    }

    // 4) 机身（细长前尖后宽的经典战斗机轮廓，覆盖主翼前部）
    ctx.fillStyle = body
    ctx.beginPath()
    ctx.moveTo(x, y - R * 1.5)                  // 机首尖点
    ctx.lineTo(x - R * 0.34, y - R * 0.52)      // 左侧机首
    ctx.lineTo(x - R * 0.46, y + R * 0.10)      // 左机体最宽（含胸部）
    ctx.lineTo(x - R * 0.28, y + R * 0.58)      // 左机腹收
    ctx.lineTo(x - R * 0.04, y + R * 0.82)      // 左尾下部
    ctx.lineTo(x + R * 0.04, y + R * 0.82)      // 右尾下部
    ctx.lineTo(x + R * 0.28, y + R * 0.58)      // 右机腹收
    ctx.lineTo(x + R * 0.46, y + R * 0.10)      // 右机体前段
    ctx.lineTo(x + R * 0.34, y - R * 0.52)      // 右侧机首
    ctx.closePath()
    ctx.fill()
    // 机身中线高光
    ctx.strokeStyle = accent
    ctx.lineWidth = 1.4
    ctx.beginPath()
    ctx.moveTo(x, y - R * 1.42)
    ctx.lineTo(x, y + R * 0.70)
    ctx.stroke()

    // 5) 座舱（前段偏上的玻璃驾驶舱，F- 前倾座舱）
    ctx.fillStyle = 'rgba(190, 255, 250, 0.9)'
    ctx.beginPath()
    ctx.moveTo(x, y - R * 1.10)
    ctx.lineTo(x - R * 0.13, y - R * 0.70)
    ctx.lineTo(x - R * 0.22, y - R * 0.32)
    ctx.lineTo(x + R * 0.22, y - R * 0.32)
    ctx.lineTo(x + R * 0.13, y - R * 0.70)
    ctx.closePath()
    ctx.fill()
    // 座舱高光小折线
    ctx.strokeStyle = 'rgba(255,255,255,0.55)'
    ctx.lineWidth = 1
    ctx.beginPath()
    ctx.moveTo(x - R * 0.08, y - R * 0.72)
    ctx.lineTo(x + R * 0.08, y - R * 0.40)
    ctx.stroke()

    // ---- 机翼内挂点（左右主翼根下方的挂点架小方块，提示挂载位置）----
    for (const s of [-1, 1]) {
      ctx.fillStyle = accent
      ctx.fillRect(x + s * R * 1.05 - 2.5, y + R * 0.60 - 2.5, 5, 5)
      ctx.fillStyle = '#ffffff'
      ctx.globalAlpha *= 0.8
      ctx.fillRect(x + s * R * 1.05 - 1, y + R * 0.60 - 1, 2, 2)
      ctx.globalAlpha = blink ? 0.3 : 1
    }

    // ---- 机腹中置挂点（浮游炮/僚机停靠区标记，对应 dock 位置）----
    ctx.fillStyle = accent
    ctx.globalAlpha = blink ? 0.3 : 1
    ctx.fillRect(x - R * 0.4, y + R * 0.72, R * 0.8, 2.5)
    ctx.strokeStyle = 'rgba(11,16,38,0.5)'
    ctx.lineWidth = 1
    ctx.beginPath()
    ctx.moveTo(x - R * 0.4, y + R * 0.72)
    ctx.lineTo(x + R * 0.4, y + R * 0.72)
    ctx.stroke()

    ctx.globalAlpha = 1
  }

  // 各机副武器本体与挂载模型（双人：两机各自渲染）
  // 设计：不改任何发射/碰撞逻辑；只按分成特效形态，在飞机身上画出与副武器
  // 对应的「可见挂载」——两侧枪炮、机头喷口/炮口、导弹架、机腹停靠坪等。
  // 挂点点位均对齐 weapons.ts 的真实发射/挂载坐标，让子弹与特效从外观对应位置产生。
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
function renderWingmen(world: GameWorld, ctx: any): void {
    for (const ship of world.ships) {
      if (ship.downed || ship.dead) continue
      const id = ship.wingId
      if (!world.save.wingUnlocked[id]) continue
      const def = wingmanDef(id)
      const ws = ship.wing
      const x = ship.x
      const y = ship.y
      ctx.fillStyle = def.color

      // ---- 各武器的挂载模型（常驻可见，随武器随固定装备）----
      if (def.archetype === 'bounce') {
        // 能量炮：机翼两侧各一门炮塔，炮口朝上（对应发射点 ship.x±24 / y-8）
        // 挂点往内收到 ±16，贴合 F-14 主翼中段，不再突出在外
        for (const s of [-1, 1]) {
          const px = x + s * 16
          ctx.fillStyle = 'rgba(11,16,38,0.5)'
          ctx.fillRect(px - 6, y + 0, 12, 4)                                               // 翼下挂架底座
          ctx.fillStyle = def.color
          ctx.beginPath(); ctx.arc(px, y - 1, 5, 0, Math.PI * 2); ctx.fill()                // 炮座
          // 炮管：短方身，炮口朝上（对应发射点 y-8）
          ctx.fillStyle = 'rgba(11,16,38,0.65)'
          ctx.fillRect(px - 2.4, y - 10, 4.8, 9)
          ctx.fillStyle = '#ffffff'
          ctx.globalAlpha *= 0.9
          ctx.fillRect(px - 1, y - 10, 2, 3)                                                // 管内高光
          ctx.globalAlpha = blinkAt(world, ship)
        }
      } else if (def.archetype === 'pulse') {
        // 火焰/酸液喷射器：机头喷口，做成醒目的宽喇叭喷头（向前/上喷射）
        // 下宽上窄的喷口 + 外扩扩散锥 + 高亮内芯，让机头喷口一眼可见
        ctx.fillStyle = 'rgba(11,16,38,0.55)'
        ctx.beginPath()                                                                    // 颈座（连接机头）
        ctx.moveTo(x - 4, y + 2); ctx.lineTo(x - 2.5, y - 4); ctx.lineTo(x + 2.5, y - 4); ctx.lineTo(x + 4, y + 2); ctx.closePath(); ctx.fill()
        ctx.fillStyle = def.color
        ctx.beginPath()                                                                    // 宽喇叭喷口（前宽后窄）
        ctx.moveTo(x - 2.5, y - 4)
        ctx.lineTo(x - 9, y - 17)
        ctx.lineTo(x + 9, y - 17)
        ctx.lineTo(x + 2.5, y - 4)
        ctx.closePath()
        ctx.fill()
        ctx.fillStyle = def.color                                                            // 喷口外圈（更亮，突出圆形开口）
        ctx.globalAlpha *= 0.85
        ctx.beginPath(); ctx.arc(x, y - 18, 6, 0, Math.PI * 2); ctx.fill()
        ctx.globalAlpha = blinkAt(world, ship)
        ctx.fillStyle = 'rgba(11,16,38,0.6)'
        ctx.beginPath(); ctx.arc(x, y - 18, 3.4, 0, Math.PI * 2); ctx.fill()               // 喷口深色内核
        ctx.fillStyle = '#ffffff'                                                           // 高亮内芯
        ctx.globalAlpha *= 0.9
        ctx.beginPath(); ctx.arc(x, y - 18, 1.4, 0, Math.PI * 2); ctx.fill()
        ctx.globalAlpha = blinkAt(world, ship)
      } else if (def.archetype === 'beam') {
        // 激光炮：机头一枚流线型聚焦炮管（对应机心贯穿 x=ship.x）
        // 细长炮管收窄成喇叭形炮口，替代呆板的方盒
        ctx.fillStyle = 'rgba(11,16,38,0.5)'
        ctx.fillRect(x - 2.4, y - 2, 4.8, 6)                                              // 炮管根部
        ctx.fillStyle = def.color
        ctx.beginPath()                                                                      // 流线炮管（根部宽→前端窄）
        ctx.moveTo(x - 2.4, y - 2)
        ctx.lineTo(x - 4, y - 20)
        ctx.lineTo(x + 4, y - 20)
        ctx.lineTo(x + 2.4, y - 2)
        ctx.closePath()
        ctx.fill()
        ctx.fillStyle = def.color                                                            // 喇叭炮口
        ctx.globalAlpha *= 0.85
        ctx.beginPath(); ctx.moveTo(x - 4, y - 20); ctx.lineTo(x - 6.5, y - 27); ctx.lineTo(x + 6.5, y - 27); ctx.lineTo(x + 4, y - 20); ctx.closePath(); ctx.fill()
        ctx.globalAlpha = blinkAt(world, ship)
        ctx.fillStyle = 'rgba(11,16,38,0.6)'
        ctx.beginPath(); ctx.arc(x, y - 28, 3.4, 0, Math.PI * 2); ctx.fill()               // 炮口深色内核
        ctx.fillStyle = '#ffffff'
        ctx.globalAlpha *= 0.9
        ctx.beginPath(); ctx.arc(x, y - 28, 1.4, 0, Math.PI * 2); ctx.fill()                // 炮口高亮内芯
        ctx.globalAlpha = blinkAt(world, ship)
      } else if (def.archetype === 'missile') {
        // 跟踪/蜂群导弹：像真实战斗机一样「外挂于机翼下」，而不是竖在机身外
        // w4 两侧各一枚水平外挂导弹（弹头朝翼尖/机外，贴着机翼下缘，仅一根吊架连机身）
        // w12 蜂群在机头前沿排一小号弹舱，不凸出
        const nose = def.sub === 'swarm' ? '#ff7043' : '#ff5252'
        if (def.sub === 'swarm') {
          // 机头：小弹舱（横卧），贴合机鼻，不开竖管
          ctx.fillStyle = 'rgba(11,16,38,0.5)'
          ctx.fillRect(x - 6, y - 16, 12, 4)                                   // 弹舱滑轨
          ctx.fillStyle = def.color
          ctx.beginPath(); ctx.arc(x, y - 18, 3, 0, Math.PI * 2); ctx.fill()   // 小弹头
          ctx.fillStyle = '#ffffff'
          ctx.globalAlpha *= 0.8
          ctx.beginPath(); ctx.arc(x - 1, y - 19, 1.1, 0, Math.PI * 2); ctx.fill()
          ctx.globalAlpha = blinkAt(world, ship)
        } else {
          // w4：翼下外挂导弹——弹头朝前方探出机翼前缘、弹身大部分被机翼遮住
          // 渲染顺序 renderWingmen 在 renderPlayerShip 之前，主翼后绘会盖住翼下弹身，
          // 只让弹头（已在翼前缘之外）露出来，形成"挂在肋下探出头"的标准外挂感。
          for (const s of [-1, 1]) {
            // 对齐真实发射点 x±24（weapons.ts updateMissiles: side = ±24），弹头从该列探出翼前缘
            const px = x + s * 24            // 弹身纵轴位置（与发射原点一致，被主翼覆盖）
            // 弹头（伸到翼前缘线之外，探出，朝上/前）
            ctx.fillStyle = nose
            ctx.beginPath()
            ctx.moveTo(px, y - 22)
            ctx.lineTo(px + 2.6, y - 7)
            ctx.lineTo(px - 2.6, y - 7)
            ctx.closePath()
            ctx.fill()
            // 弹头白高光（使露出部分可见）
            ctx.strokeStyle = '#ffffff'
            ctx.lineWidth = 0.9
            ctx.beginPath()
            ctx.moveTo(px, y - 22); ctx.lineTo(px, y - 8)
            ctx.stroke()
            // 吊挂（弹身被翼盖住的根段 + 发射导轨，贴合主翼）
            ctx.fillStyle = 'rgba(11,16,38,0.5)'
            ctx.fillRect(px - 2.2, y - 2, 4.4, 7)                    // 露在翼根下的一小截导轨
            ctx.fillStyle = def.color
            ctx.globalAlpha *= 0.85
            ctx.fillRect(px - 1, y + 1, 2, 2)                        // 导轨信号灯
            ctx.globalAlpha = blinkAt(world, ship)
          }
        }
      } else if (def.archetype === 'boostline') {
        // 双联增幅线：机翼两端朝前的增幅器装置（装置本体贴合机身，导向前方部署线）
        // 实际部署点 line.x1/x2 = ship.x ± gap(≈±115)、y=ship.y-110（前方横线，靠下贴近机身）；
        // 这里在机翼尖端（±1.7R≈±27）画金色前向增幅器，让"从机翼引出的线"与前端特效衔接
        for (const s of [-1, 1]) {
          const ex = x + s * 26
          // 增幅器底座（贴合主翼）
          ctx.fillStyle = 'rgba(11,16,38,0.6)'
          ctx.fillRect(ex - 4.5, y - 8, 9, 12)
          // 增幅器主体（金色，朝上/前张口）
          ctx.fillStyle = def.color
          ctx.beginPath()
          ctx.moveTo(ex, y - 16)                        // 顶口
          ctx.lineTo(ex - 3.4, y - 6)
          ctx.lineTo(ex + 3.4, y - 6)
          ctx.closePath()
          ctx.fill()
          // 发射引导导轨（朝前微弱延伸，指示能量去向）
          ctx.strokeStyle = 'rgba(255, 213, 74, 0.4)'
          ctx.lineWidth = 1.4
          ctx.beginPath()
          ctx.moveTo(ex, y - 9); ctx.lineTo(ex, y - 20)
          ctx.stroke()
          // 增幅器内芯（亮）
          ctx.fillStyle = '#ffffff'
          ctx.globalAlpha *= 0.9
          ctx.beginPath(); ctx.arc(ex, y - 6, 1.4, 0, Math.PI * 2); ctx.fill()
          ctx.globalAlpha = blinkAt(world, ship)
        }
      } else if (def.archetype === 'saw') {
        // 电锯：机翼两侧伸出的锯臂（就位 point at ±2wx）
        for (const s of [-1, 1]) {
          ctx.fillStyle = def.color
          ctx.beginPath(); ctx.moveTo(x + s * 6, y - 4); ctx.lineTo(x + s * 22, y - 2); ctx.lineTo(x + s * 22, y + 3); ctx.closePath(); ctx.fill()
          ctx.strokeStyle = def.color
          ctx.lineWidth = 2
          ctx.beginPath(); ctx.moveTo(x + s * 22, y + 0); ctx.lineTo(x + s * 26, y + 0); ctx.stroke()
        }
      } else if (def.archetype === 'field') {
        // 时间缓滞场：机头发射器（前方力场场发生器）
        ctx.fillStyle = def.color
        ctx.beginPath(); ctx.moveTo(x, y - 22); ctx.lineTo(x - 7, y - 8); ctx.lineTo(x + 7, y - 8); ctx.closePath(); ctx.fill()
        ctx.fillStyle = '#ffffff'
        ctx.globalAlpha *= 0.8
        ctx.beginPath(); ctx.arc(x, y - 12, 2, 0, Math.PI * 2); ctx.fill()
        ctx.globalAlpha = blinkAt(world, ship)
      } else if (def.archetype === 'bubble') {
        // 泡泡机：机头喷嘴（对应泡口 ship.y-30）
        ctx.fillStyle = def.color
        ctx.beginPath(); ctx.arc(x, y - 31, 6, 0, Math.PI * 2); ctx.fill()
        ctx.strokeStyle = 'rgba(11,16,26,0.4)'
        ctx.lineWidth = 1.5
        ctx.beginPath(); ctx.arc(x, y - 31, 6, 0, Math.PI * 2); ctx.stroke()
        ctx.fillStyle = '#ffffff'
        ctx.globalAlpha *= 0.7
        ctx.beginPath(); ctx.arc(x - 2, y - 33, 1.6, 0, Math.PI * 2); ctx.fill()
        ctx.globalAlpha = blinkAt(world, ship)
      } else if (def.archetype === 'drone') {
        // 浮游炮/僚机：机腹停靠坪（对应 dock ship.y+16），僚机实体画在释放位置
        // 背景偏黑，给僚机做高亮：亮色外壳 + 白描边 + 深色核心舱，避免融进背景
        for (const s of [-1, 1]) {
          ctx.fillStyle = 'rgba(11,16,26,0.5)'
          ctx.fillRect(x + s * 10 - 7, y + 11, 14, 6)                          // 停靠托盘（外框）
          ctx.fillStyle = def.color
          ctx.globalAlpha *= 0.9
          ctx.fillRect(x + s * 10 - 5, y + 12, 10, 4)                          // 托盘高亮
          ctx.fillStyle = '#ffffff'
          ctx.globalAlpha *= 0.85
          ctx.fillRect(x + s * 10 - 2, y + 13, 2, 2)                            // 托盘信号灯
          ctx.globalAlpha = blinkAt(world, ship)
        }
        // w5 浮游炮(sub=floater) 保持浮游炮小舰；w6 先锋僚机狙(sub=seeker) 改为迷你战斗机
        const seeker = def.sub === 'seeker'
        for (const d of ws.drones) {
          const dx = d.x
          const dy = d.y
          if (seeker) {
            // ===== 迷你战斗机（新兵，模型精致）=====
            // 引擎尾焰
            ctx.fillStyle = 'rgba(255, 213, 74, 0.85)'
            ctx.beginPath()
            ctx.moveTo(dx - 1.4, dy + 6)
            ctx.lineTo(dx, dy + 12)
            ctx.lineTo(dx + 1.4, dy + 6)
            ctx.closePath()
            ctx.fill()
            // 垂尾（机尾小翅）
            ctx.fillStyle = 'rgba(11,16,26,0.8)'
            ctx.beginPath()
            ctx.moveTo(dx, dy + 7)
            ctx.lineTo(dx - 2.6, dy + 2.5)
            ctx.lineTo(dx + 2.6, dy + 2.5)
            ctx.closePath()
            ctx.fill()
            // 机身（细长菱形，前尖后收，带折角）
            ctx.fillStyle = def.color
            ctx.beginPath()
            ctx.moveTo(dx, dy - 12)            // 机头尖
            ctx.lineTo(dx - 3.6, dy - 1)        // 左机肩
            ctx.lineTo(dx - 2.4, dy + 6)        // 左机尾
            ctx.lineTo(dx + 2.4, dy + 6)        // 右机尾
            ctx.lineTo(dx + 3.6, dy - 1)        // 右机肩
            ctx.closePath()
            ctx.fill()
            // 机身白前缘描边（高亮，防黑背景）
            ctx.strokeStyle = '#ffffff'
            ctx.lineWidth = 0.9
            ctx.beginPath()
            ctx.moveTo(dx, dy - 12); ctx.lineTo(dx - 3.6, dy - 1)
            ctx.moveTo(dx, dy - 12); ctx.lineTo(dx + 3.6, dy - 1)
            ctx.stroke()
            // 主翼（后掠小翼，左右两头）
            for (const sd of [-1, 1]) {
              ctx.fillStyle = def.color
              ctx.beginPath()
              ctx.moveTo(dx + sd * 2.1, dy - 0.5)
              ctx.lineTo(dx + sd * 7.2, dy + 2.6)
              ctx.lineTo(dx + sd * 3.4, dy + 4)
              ctx.closePath()
              ctx.fill()
            }
            // 座舱（玻璃舱，半透）
            ctx.fillStyle = 'rgba(215, 255, 255, 0.92)'
            ctx.beginPath()
            ctx.ellipse(dx, dy - 5.5, 1.7, 3.2, 0, 0, Math.PI * 2)
            ctx.fill()
            // 翼尖航行灯（红/绿）
            ctx.fillStyle = '#ff5252'
            ctx.beginPath(); ctx.arc(dx - 7.2, dy + 2.6, 1, 0, Math.PI * 2); ctx.fill()
            ctx.fillStyle = '#69f0ae'
            ctx.beginPath(); ctx.arc(dx + 7.2, dy + 2.6, 1, 0, Math.PI * 2); ctx.fill()
          } else {
            // ===== 浮游炮小舰（w5，保持精致）=====
            // 三片外壳 + 白色描边 + 中心深色舱 + 前端亮点
            ctx.fillStyle = def.color                                             // 外壳（亮色主体）
            ctx.beginPath()
            ctx.moveTo(dx, dy - 9)                                                // 尖头（朝上）
            ctx.lineTo(dx - 7, dy + 6)
            ctx.lineTo(dx + 7, dy + 6)
            ctx.closePath()
            ctx.fill()
            ctx.strokeStyle = '#ffffff'
            ctx.lineWidth = 1
            ctx.beginPath()
            ctx.moveTo(dx, dy - 9); ctx.lineTo(dx - 7, dy + 6)
            ctx.moveTo(dx, dy - 9); ctx.lineTo(dx + 7, dy + 6)
            ctx.stroke()
            // 中心色舱体（深色，凸显层次）
            ctx.fillStyle = 'rgba(11,16,26,0.75)'
            ctx.beginPath()
            ctx.moveTo(dx, dy - 3)
            ctx.lineTo(dx - 2.4, dy + 6)
            ctx.lineTo(dx + 2.4, dy + 6)
            ctx.closePath()
            ctx.fill()
            // 前端引擎亮点
            ctx.fillStyle = '#ffffff'
            ctx.globalAlpha *= 0.9
            ctx.beginPath(); ctx.arc(dx, dy - 4, 1.4, 0, Math.PI * 2); ctx.fill()
          }
          ctx.globalAlpha = blinkAt(world, ship)
        }
      } else if (def.archetype === 'blackhole') {
        // 黑洞发生器：机翼两侧各一座科幻型发射器（贴合发射点 ship.x±24, y-10），
        // 弹射核心(紫球)从发射器唯一的发射口打出，交替从左右两座发出
        // 计入 renderWingmanFx 仍会绘制 bhCores 弹射球与黑洞本体。
        for (const s of [-1, 1]) {
          const bx = x + s * 24
          const by = y - 8
          // 发射器底座（贴合机翼下方的深色座）
          ctx.fillStyle = 'rgba(20, 8, 46, 0.85)'
          ctx.beginPath(); ctx.arc(bx, by + 1, 6.5, 0, Math.PI * 2); ctx.fill()
          // 外圈能量环（紫，微微绕转的科技感）
          ctx.strokeStyle = 'rgba(126, 87, 194, 0.9)'
          ctx.lineWidth = 1.6
          ctx.beginPath(); ctx.arc(bx, by + 1, 6.5, 0, Math.PI * 2); ctx.stroke()
          // 内层熔紫环（NASA环形，对应暗能核心发射口）
          ctx.strokeStyle = '#7e57c2'
          ctx.lineWidth = 1.2
          ctx.beginPath(); ctx.arc(bx, by + 1, 4, world.now / 260 + s * 0.6, world.now / 260 + s * 0.6 + 1.9); ctx.stroke()
          // 发射口（前上，弹射核心从这出去）——半透壳体
          ctx.fillStyle = 'rgba(126, 87, 194, 0.5)'
          ctx.beginPath(); ctx.moveTo(bx - 2, by - 1); ctx.lineTo(bx - 1.2, by - 9); ctx.lineTo(bx + 1.2, by - 9); ctx.lineTo(bx + 2, by - 1); ctx.closePath(); ctx.fill()
          // 核心内能polise 亮点（随飞行脉冲）
          const pulse = 0.7 + 0.3 * Math.sin(world.now / 280 + s)
          ctx.globalAlpha *= pulse
          ctx.fillStyle = '#e1c4ff'
          ctx.beginPath(); ctx.arc(bx, by + 1, 2.2, 0, Math.PI * 2); ctx.fill()
          ctx.globalAlpha = blinkAt(world, ship)
        }
      } else if (def.archetype === 'reactive') {
        // 圣光庇护：本机外围光罩护栏（充能就绪时亮起）
        // 半径需盖住整机（机翼外扩约 ±1.75R≈±27px、机头 -1.5R），因此用 PLAYER_R*2.5≈40px
        if (ws.sanctuaryReady) {
          const pulse = 0.55 + 0.3 * Math.sin(world.now / 300)
          const shieldR = PLAYER_R * 2.5
          // 外层虚光晕（象征庇护能量场）
          ctx.globalAlpha = pulse * 0.45
          ctx.fillStyle = '#fff9c4'
          ctx.beginPath(); ctx.arc(x, y, shieldR, 0, Math.PI * 2); ctx.fill()
          ctx.globalAlpha = pulse
          ctx.strokeStyle = '#fff9c4'
          ctx.lineWidth = 3
          ctx.beginPath(); ctx.arc(x, y, shieldR, 0, Math.PI * 2); ctx.stroke()
          // 内圈细线，强化"护罩"层次
          ctx.strokeStyle = 'rgba(255, 249, 196, 0.55)'
          ctx.lineWidth = 1.2
          ctx.beginPath(); ctx.arc(x, y, shieldR - 3, 0, Math.PI * 2); ctx.stroke()
          ctx.globalAlpha = 1
        }
      } else if (def.archetype === 'chain') {
        // 连锁闪电：机头尖端雷球发生器（对应从 ship.x, ship.y 向最大体型目标发出）
        // 造型：贴合机头的棱角底座 + 黄色充能雷球 + 向外炸开的电弧尖刺，一眼识别为"闪电装置"
        // 底座（贴合机头，深色棱角梯形）
        ctx.fillStyle = 'rgba(11, 16, 26, 0.8)'
        ctx.beginPath()
        ctx.moveTo(x - 6, y - 4); ctx.lineTo(x + 6, y - 4); ctx.lineTo(x + 4, y - 14); ctx.lineTo(x - 4, y - 14)
        ctx.closePath()
        ctx.fill()
        // 底座高光（两枚信号灯）
        ctx.fillStyle = '#fff176'
        ctx.beginPath(); ctx.arc(x - 3, y - 6, 1, 0, Math.PI * 2); ctx.fill()
        ctx.beginPath(); ctx.arc(x + 3, y - 6, 1, 0, Math.PI * 2); ctx.fill()
        // 旋转电弧（绕雷球转的三叉闪电）
        const spin = world.now / 90
        ctx.strokeStyle = '#fff176'
        ctx.lineWidth = 1.6
        for (let k = 0; k < 3; k++) {
          const a = spin + (k * Math.PI * 2) / 3
          ctx.beginPath()
          ctx.moveTo(x, y - 17)
          ctx.lineTo(x + Math.cos(a) * 7, y - 17 + Math.sin(a) * 7)
          ctx.stroke()
        }
        // 雷球本体（充能黄，渐亮）
        const gp = 0.8 + 0.2 * Math.sin(world.now / 140)
        ctx.globalAlpha *= gp
        ctx.fillStyle = '#fff176'
        ctx.beginPath(); ctx.arc(x, y - 17, 4.6, 0, Math.PI * 2); ctx.fill()
        ctx.globalAlpha = blinkAt(world, ship)
        // 雷球白色高亮核心 + 顶端闪电尖刺
        ctx.fillStyle = '#ffffff'
        ctx.beginPath(); ctx.arc(x, y - 18, 1.8, 0, Math.PI * 2); ctx.fill()
        // 顶部电弧（向上炸开的闪电叉）
        ctx.strokeStyle = '#fff9c4'
        ctx.lineWidth = 1.4
        ctx.beginPath()
        ctx.moveTo(x - 2, y - 21); ctx.lineTo(x - 1, y - 25); ctx.lineTo(x + 1.4, y - 24); ctx.lineTo(x + 1, y - 28)
        ctx.moveTo(x + 1, y - 24); ctx.lineTo(x + 3.4, y - 27)
        ctx.stroke()
      } else if (def.archetype === 'blade') {
        // 激光利刃：机头顶刃（常驻刀刃装置）。蓄力光环只收在刃尖顶部，不再绕机身成圈，
        // 与圣光护罩的全身圈区分开，一眼是"刀"而非"罩"
        const bx = x
        const bRoot = y - 10          // 刀刃根部（机头前方）
        const bTip = y - 34          // 刀刃尖端（常态）
        // 刀柄/支座（贴合机头，深色棱角）
        ctx.fillStyle = 'rgba(11, 16, 26, 0.8)'
        ctx.fillRect(bx - 3.5, y - 6, 7, 16)
        // 刀身（细长利刃，向上竖起，半透蓝白）
        ctx.fillStyle = 'rgba(224, 247, 250, 0.85)'
        ctx.beginPath()
        ctx.moveTo(bx, bTip)      // 刃尖
        ctx.lineTo(bx - 2.4, bRoot)
        ctx.lineTo(bx + 2.4, bRoot)
        ctx.closePath()
        ctx.fill()
        // 刀刃中线亮线（激光感）
        ctx.strokeStyle = '#ffffff'
        ctx.lineWidth = 1
        ctx.beginPath(); ctx.moveTo(bx, y - 32); ctx.lineTo(bx, y - 9); ctx.stroke()
        // 刃口高光（右缘）
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.5)'
        ctx.lineWidth = 1
        ctx.beginPath(); ctx.moveTo(bx + 1, y - 30); ctx.lineTo(bx + 2.4, y - 10); ctx.stroke()
        // 蓄力状态：刃尖前方收束光环（锥形能量在刀刃顶端聚集，越满越亮越收）
        if (ws.bladeP && ws.bladeStillFor >= 0.25) {
          const ratio = Math.min(1, ws.bladeCharge / (ws.bladeP.maxCharge || 1))
          const ri = 14 - ratio * 8 // 收束半径（0→14px，满蓄→6px）
          ctx.globalAlpha = 0.4 + ratio * 0.6
          ctx.strokeStyle = '#e0f7fa'
          ctx.lineWidth = 2 + ratio * 2
          ctx.beginPath(); ctx.arc(bx, bRoot - 10, ri, 0, Math.PI * 2); ctx.stroke()
          ctx.globalAlpha = 1
          ctx.fillStyle = '#ffffff'
          ctx.globalAlpha *= 0.8
          ctx.beginPath(); ctx.arc(bx, bRoot - 10, ri * 0.5, 0, Math.PI * 2); ctx.fill()
          ctx.globalAlpha = blinkAt(world, ship)
        } else if (ws.bladeP && ws.bladeActive) {
          // 移动中：正上方细刃亮线（保留原机制）
          ctx.globalAlpha = 0.35
          ctx.strokeStyle = '#e0f7fa'
          ctx.lineWidth = 6
          ctx.beginPath(); ctx.moveTo(bx, bTip); ctx.lineTo(bx, bTip - 120); ctx.stroke()
          ctx.globalAlpha = 1
          ctx.strokeStyle = '#ffffff'
          ctx.lineWidth = 2
          ctx.beginPath(); ctx.moveTo(bx, bTip); ctx.lineTo(bx, bTip - 120); ctx.stroke()
        }
        ctx.globalAlpha = blinkAt(world, ship)
      } else if (def.archetype === 'nuke') {
        // 核弹发射器：机背竖立的大型核弹 + 发射井口（警示条纹 + 放射标识，一眼"核弹"）
        // 核弹通常造型：粗圆柱弹体 + 锥形弹头 + 稳定尾翼 + 底部发射井
        const nx = x
        const nBase = y                                    // 核弹根部（贴机背）
        const nTip = y - 34                               // 核弹尖端
        // 发射井底座（贴合机身，深色圆台）
        ctx.fillStyle = 'rgba(11, 16, 26, 0.85)'
        ctx.beginPath(); ctx.arc(nx, nBase - 2, 8, 0, Math.PI * 2); ctx.fill()
        // 警示斜纹箍（黄黑相间，核警示）
        ctx.strokeStyle = '#fdd835'
        ctx.lineWidth = 2
        for (let i = -2; i <= 2; i++) {
          ctx.beginPath()
          ctx.moveTo(nx - 8, nBase - 2 + i * 1.8)
          ctx.lineTo(nx + 8, nBase - 2 - i * 0.4 + i * 1.8)
          ctx.stroke()
        }
        // 核弹弹体（粗大圆柱，尾部红，朝上）
        ctx.fillStyle = '#d32f2f'
        ctx.fillRect(nx - 3.4, nTip + 8, 6.8, 14)
        // 弹体中段高光
        ctx.fillStyle = '#f44336'
        ctx.fillRect(nx - 3.4, nTip + 8, 2.2, 14)
        // 弹头（锥形，红）
        ctx.fillStyle = '#ff5252'
        ctx.beginPath(); ctx.moveTo(nx, nTip); ctx.lineTo(nx - 3.4, nTip + 8); ctx.lineTo(nx + 3.4, nTip + 8); ctx.closePath(); ctx.fill()
        // 弹头黄线框（区分核弹头）
        ctx.strokeStyle = '#fdd835'
        ctx.lineWidth = 1.2
        ctx.beginPath(); ctx.moveTo(nx, nTip); ctx.lineTo(nx - 3.4, nTip + 8)
        ctx.moveTo(nx, nTip); ctx.lineTo(nx + 3.4, nTip + 8)
        ctx.stroke()
        // 尾翼（底部横尾）
        ctx.fillStyle = '#fdd835'
        ctx.beginPath()
        ctx.moveTo(nx - 5, nTip + 10); ctx.lineTo(nx, nTip + 18); ctx.lineTo(nx + 5, nTip + 10); ctx.closePath(); ctx.fill()
        // 白色高亮中线
        ctx.fillStyle = '#ffffff'
        ctx.globalAlpha *= 0.85
        ctx.fillRect(nx - 0.8, nTip + 8, 1.6, 4)
        ctx.globalAlpha = blinkAt(world, ship)
        // 核弹标识：放射三角（有时在弹身画个小符号，此处简化为顶部黄色警示小点）
        ctx.fillStyle = '#ffeb3b'
        ctx.beginPath(); ctx.arc(nx, nTip - 2, 1.6, 0, Math.PI * 2); ctx.fill()
      } else if (def.archetype === 'tower') {
        // 地狱塔：机顶熔炉塔（深色锥塔身 + 双圈箍环 + 塔口熔核），
        // 塔口朝上对应光束起点（ship.x / y-28），熔核随 towerSec 蓄力越烧越亮
        ctx.fillStyle = 'rgba(11, 16, 26, 0.85)'
        ctx.beginPath()
        ctx.moveTo(x - 3, y - 8); ctx.lineTo(x - 4.5, y - 24); ctx.lineTo(x + 4.5, y - 24); ctx.lineTo(x + 3, y - 8)
        ctx.closePath()
        ctx.fill()
        ctx.strokeStyle = 'rgba(255, 112, 67, 0.5)'
        ctx.lineWidth = 1.2
        ctx.beginPath(); ctx.moveTo(x - 5.4, y - 12); ctx.lineTo(x + 5.4, y - 12)
        ctx.moveTo(x - 4.8, y - 18); ctx.lineTo(x + 4.8, y - 18)
        ctx.stroke()
        const heat = Math.min(1, ws.towerSec / 15)
        ctx.fillStyle = heat > 0.85 ? '#ffeb3b' : def.color
        ctx.beginPath(); ctx.arc(x, y - 26, 2.4 + heat * 1.6, 0, Math.PI * 2); ctx.fill()
      }
    }
  }

  // 无敌/减速闪烁不透明度统一入口
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  function blinkAt(world: GameWorld, ship: Ship): number {
    return (world.now < ship.invincibleUntil && Math.floor(world.now / 120) % 2 === 0) ? 0.3 : 1
  }

  // 病毒种类特征绘制：风扇叶片/吸附吸盘/蝌蚪尾巴/吸血尖牙
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
export function renderVirusBody(ctx: any, v: Virus): void {
  // 单只病毒主体（10 齿带刺圆 + 圆身）。与 renderWorld 内 simpleOnes 合批画法完全同源，
  // 仅从「合批一次 fill」拆为「单只 fill」——路径数据一字不差，供图鉴演示复用。
  ctx.fillStyle = VIRUS_DEFS[v.type].color
  ctx.beginPath()
  const spikes = 10
  for (let i = 0; i < spikes; i++) {
    const a = (i / spikes) * Math.PI * 2
    ctx.moveTo(v.x + Math.cos(a) * v.r, v.y + Math.sin(a) * v.r)
    ctx.lineTo(v.x + Math.cos(a + 0.15) * (v.r + 6), v.y + Math.sin(a + 0.15) * (v.r + 6))
    ctx.lineTo(v.x + Math.cos(a + 0.3) * v.r, v.y + Math.sin(a + 0.3) * v.r)
  }
  ctx.moveTo(v.x + v.r, v.y)
  ctx.arc(v.x, v.y, v.r, 0, Math.PI * 2)
  ctx.fill()
}

// 病毒双眼（白瞳 + 深瞳）。与 renderWorld 内眼睛合批画法同源（阈值 r>=12）。
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function renderVirusEyes(ctx: any, v: Virus): void {
  if (v.r < 12) return
  const eo = v.r * 0.35
  const er = Math.max(2, v.r * 0.16)
  const ey = v.y - v.r * 0.2
  ctx.fillStyle = '#ffffff'
  for (const sx of [-1, 1]) {
    ctx.beginPath(); ctx.arc(v.x + sx * eo, ey, er, 0, Math.PI * 2); ctx.fill()
  }
  ctx.fillStyle = '#1a1a2e'
  for (const sx of [-1, 1]) {
    ctx.beginPath(); ctx.arc(v.x + sx * eo, ey, er * 0.5, 0, Math.PI * 2); ctx.fill()
  }
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function renderVirusFeature(world: VirusRenderCtx, ctx: any, v: Virus): void {
    if (v.type === 'track') {
      // 剪影：尖头箭头，始终指向锁定的机体（高危突袭信号）
      const tp = world.nearestShip(v.x, v.y)
      const a = Math.atan2(tp.y - v.y, tp.x - v.x)
      ctx.fillStyle = 'rgba(11, 16, 38, 0.8)'
      ctx.beginPath()
      ctx.moveTo(v.x + Math.cos(a) * v.r * 0.95, v.y + Math.sin(a) * v.r * 0.95)
      ctx.lineTo(v.x + Math.cos(a + 2.45) * v.r * 0.5, v.y + Math.sin(a + 2.45) * v.r * 0.5)
      ctx.lineTo(v.x + Math.cos(a - 2.45) * v.r * 0.5, v.y + Math.sin(a - 2.45) * v.r * 0.5)
      ctx.closePath()
      ctx.fill()
    } else if (v.type === 'healer') {
      // 剪影：脉动白十字（优先击杀信号）
      const pulse = 0.65 + 0.35 * Math.sin(world.now / 260)
      ctx.globalAlpha = pulse
      ctx.fillStyle = '#ffffff'
      const w = v.r * 0.22
      const l = v.r * 0.58
      ctx.fillRect(v.x - w / 2, v.y - l, w, l * 2)
      ctx.fillRect(v.x - l, v.y - w / 2, l * 2, w)
      ctx.globalAlpha = 1
    } else if (v.type === 'explode') {
      // 剪影：闪烁内核（远离信号）
      ctx.globalAlpha = Math.floor(world.now / 140) % 2 === 0 ? 0.85 : 0.3
      ctx.fillStyle = '#fff3e0'
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r * 0.32, 0, Math.PI * 2)
      ctx.fill()
      ctx.globalAlpha = 1
    } else if (v.type === 'shield') {
      // 剪影：旋转六边形外壳
      ctx.strokeStyle = 'rgba(154, 165, 255, 0.9)'
      ctx.lineWidth = 2.5
      ctx.beginPath()
      for (let i = 0; i < 6; i++) {
        const a = (i / 6) * Math.PI * 2 + v.phaseTimer * 0.4
        const hx = v.x + Math.cos(a) * (v.r + 4)
        const hy = v.y + Math.sin(a) * (v.r + 4)
        if (i === 0) ctx.moveTo(hx, hy)
        else ctx.lineTo(hx, hy)
      }
      ctx.closePath()
      ctx.stroke()
    } else if (v.type === 'fast') {
      // 剪影：背向运动方向的流线尾鳍
      const m = Math.hypot(v.vx, v.vy) || 1
      const bx = -v.vx / m
      const by = -v.vy / m
      ctx.strokeStyle = 'rgba(11, 16, 38, 0.7)'
      ctx.lineWidth = Math.max(2, v.r * 0.14)
      for (const side of [-0.35, 0.35]) {
        ctx.beginPath()
        ctx.moveTo(v.x + bx * v.r * 0.5 - by * side * v.r, v.y + by * v.r * 0.5 + bx * side * v.r)
        ctx.lineTo(v.x + bx * v.r * 1.5 - by * side * v.r * 1.6, v.y + by * v.r * 1.5 + bx * side * v.r * 1.6)
        ctx.stroke()
      }
    } else if (v.type === 'mid') {
      // 剪影：厚重双层壳
      ctx.strokeStyle = 'rgba(11, 16, 38, 0.55)'
      ctx.lineWidth = Math.max(2, v.r * 0.12)
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r * 0.7, 0, Math.PI * 2)
      ctx.stroke()
    } else if (v.type === 'split') {
      // 剪影：表面三段裂痕（会再分裂的预告）
      ctx.strokeStyle = 'rgba(11, 16, 38, 0.7)'
      ctx.lineWidth = Math.max(1.5, v.r * 0.09)
      for (let i = 0; i < 3; i++) {
        const a = (i / 3) * Math.PI * 2 + 0.5
        ctx.beginPath()
        ctx.moveTo(v.x + Math.cos(a) * v.r * 0.15, v.y + Math.sin(a) * v.r * 0.15)
        ctx.lineTo(v.x + Math.cos(a) * v.r * 0.85, v.y + Math.sin(a) * v.r * 0.85)
        ctx.stroke()
      }
    } else if (v.type === 'slow') {
      // 剪影：虚线冰晶环
      ctx.strokeStyle = 'rgba(121, 134, 203, 0.85)'
      ctx.lineWidth = 2
      ctx.setLineDash([5, 5])
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r * 0.78, 0, Math.PI * 2)
      ctx.stroke()
      ctx.setLineDash([])
    } else if (v.type === 'ghost') {
      // 剪影：半透明虚影描边
      ctx.globalAlpha = 0.45
      ctx.strokeStyle = '#eceff1'
      ctx.lineWidth = 2
      ctx.setLineDash([7, 6])
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r * 0.92, 0, Math.PI * 2)
      ctx.stroke()
      ctx.setLineDash([])
      ctx.globalAlpha = 1
    } else if (v.type === 'frost') {
      // 剪影：六枚霜刺 + 保留常驻范围圈
      ctx.strokeStyle = 'rgba(79, 195, 247, 0.9)'
      ctx.lineWidth = Math.max(2, v.r * 0.1)
      for (let i = 0; i < 6; i++) {
        const a = (i / 6) * Math.PI * 2 + v.phaseTimer * 0.2
        ctx.beginPath()
        ctx.moveTo(v.x + Math.cos(a) * v.r * 0.75, v.y + Math.sin(a) * v.r * 0.75)
        ctx.lineTo(v.x + Math.cos(a) * v.r * 1.22, v.y + Math.sin(a) * v.r * 1.22)
        ctx.stroke()
      }
      // 寒霜范围圈（常驻淡蓝）
      ctx.strokeStyle = 'rgba(79, 195, 247, 0.15)'
      ctx.lineWidth = 2
      ctx.beginPath()
      ctx.arc(v.x, v.y, FROST_RANGE, 0, Math.PI * 2)
      ctx.stroke()
    } else if (v.type === 'fan') {
      // 旋转叶片
      ctx.strokeStyle = 'rgba(11, 16, 38, 0.8)'
      ctx.lineWidth = Math.max(2, v.r * 0.18)
      for (let i = 0; i < 3; i++) {
        const a = v.phaseTimer * 6 + (i * Math.PI * 2) / 3
        ctx.beginPath()
        ctx.moveTo(v.x, v.y)
        ctx.lineTo(v.x + Math.cos(a) * v.r * 0.85, v.y + Math.sin(a) * v.r * 0.85)
        ctx.stroke()
      }
      // 弧线横扫预警：telegraph 阶段画"当前锁角 ± 扫掠方向"的扇形轨迹弧，
      // 让玩家看清横扫将扫过的方向（区别于 charger 的直线车道、track 的无预警追踪）
      const fanState = world.abilityStates.get(v.id)
      if (fanState && fanState.phase === 'telegraph' && v.fanSweepAt === 0) {
        const twoStages = v.rank === 'elite' || v.rank === 'miniboss'
        const arc = 260
        const from = v.fanLockAngle - 0.12
        const to = v.fanLockAngle + (twoStages ? 0.3 : 0.32)
        ctx.strokeStyle = 'rgba(11, 16, 38, 0.55)'
        ctx.lineWidth = Math.max(2, v.r * 0.12)
        ctx.setLineDash([6, 5])
        ctx.beginPath()
        ctx.arc(v.x, v.y, arc, Math.min(from, to), Math.max(from, to))
        ctx.stroke()
        ctx.setLineDash([])
        // 横扫终点标记
        ctx.fillStyle = 'rgba(11, 16, 38, 0.5)'
        ctx.beginPath()
        ctx.arc(v.x + Math.cos(to) * arc, v.y + Math.sin(to) * arc, 5, 0, Math.PI * 2)
        ctx.fill()
      }
    } else if (v.type === 'magnet') {
      // 吸盘圈
      ctx.fillStyle = 'rgba(11, 16, 38, 0.6)'
      for (let i = 0; i < 5; i++) {
        const a = (i / 5) * Math.PI * 2 - Math.PI / 2
        ctx.beginPath()
        ctx.arc(v.x + Math.cos(a) * v.r * 0.62, v.y + Math.sin(a) * v.r * 0.62, Math.max(1.5, v.r * 0.1), 0, Math.PI * 2)
        ctx.fill()
      }
    } else if (v.type === 'tadpole') {
      // 尾巴
      ctx.fillStyle = VIRUS_DEFS.tadpole.color
      ctx.beginPath()
      ctx.moveTo(v.x - v.r * 0.4, v.y + v.r * 0.7)
      ctx.lineTo(v.x + v.r * 0.4, v.y + v.r * 0.7)
      ctx.lineTo(v.x, v.y + v.r + 10)
      ctx.closePath()
      ctx.fill()
    } else if (v.type === 'vampire') {
      // 尖牙
      ctx.fillStyle = '#ffffff'
      for (const sx of [-1, 1]) {
        ctx.beginPath()
        ctx.moveTo(v.x + sx * v.r * 0.28 - 3, v.y + v.r * 0.35)
        ctx.lineTo(v.x + sx * v.r * 0.28 + 3, v.y + v.r * 0.35)
        ctx.lineTo(v.x + sx * v.r * 0.28, v.y + v.r * 0.35 + 7)
        ctx.closePath()
        ctx.fill()
      }
    } else if (v.type === 'devourer') {
      // 吞噬巨口（黑色扇形）
      ctx.fillStyle = 'rgba(11, 16, 38, 0.85)'
      ctx.beginPath()
      ctx.moveTo(v.x, v.y)
      ctx.arc(v.x, v.y, v.r * 0.7, Math.PI * 0.15, Math.PI * 0.85)
      ctx.closePath()
      ctx.fill()
    } else if (v.type === 'summoner') {
      // 召唤传送门（旋转四弧）
      ctx.strokeStyle = 'rgba(255, 204, 51, 0.9)'
      ctx.lineWidth = 2
      for (let i = 0; i < 4; i++) {
        const a = world.now / 400 + (i * Math.PI) / 2
        ctx.beginPath()
        ctx.arc(v.x, v.y, v.r + 4, a, a + Math.PI / 3)
        ctx.stroke()
      }
    } else if (v.type === 'spore') {
      // 孢子斑点
      ctx.fillStyle = 'rgba(11, 16, 38, 0.55)'
      for (let i = 0; i < 4; i++) {
        const a = (i / 4) * Math.PI * 2 + 0.6
        ctx.beginPath()
        ctx.arc(v.x + Math.cos(a) * v.r * 0.5, v.y + Math.sin(a) * v.r * 0.5, Math.max(1.5, v.r * 0.12), 0, Math.PI * 2)
        ctx.fill()
      }
    } else if (v.type === 'charger') {
      if (world.now < v.dashUntil) {
        // 冲锋尾迹线
        ctx.strokeStyle = 'rgba(255, 87, 34, 0.7)'
        ctx.lineWidth = 3
        const m = Math.sqrt(v.vx * v.vx + v.vy * v.vy) || 1
        ctx.beginPath()
        ctx.moveTo(v.x, v.y)
        ctx.lineTo(v.x - (v.vx / m) * v.r * 2, v.y - (v.vy / m) * v.r * 2)
        ctx.stroke()
      } else if (v.actionTimer < 0.5) {
        // 冲锋前白光预警
        ctx.globalAlpha = Math.floor(world.now / 90) % 2 === 0 ? 0.55 : 0.2
        ctx.fillStyle = '#ffffff'
        ctx.beginPath()
        ctx.arc(v.x, v.y, v.r + 3, 0, Math.PI * 2)
        ctx.fill()
        ctx.globalAlpha = 1
      }
    } else if (v.type === 'reflector') {
      // 可见旋转偏转扇区；仅扇区覆盖方向的投射物会被挡下。
      const angle = v.phaseTimer * 1.25
      ctx.fillStyle = 'rgba(207, 216, 220, 0.22)'
      ctx.beginPath()
      ctx.moveTo(v.x, v.y)
      ctx.arc(v.x, v.y, v.r + 10, angle - 0.75, angle + 0.75)
      ctx.closePath()
      ctx.fill()
      ctx.strokeStyle = 'rgba(255, 255, 255, 0.9)'
      ctx.lineWidth = 3
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r + 10, angle - 0.75, angle + 0.75)
      ctx.stroke()
    } else if (v.type === 'berserk' && v.hp < v.maxHp / 2) {
      // 狂暴红色脉动
      ctx.globalAlpha = 0.25 + 0.15 * Math.sin(world.now / 90)
      ctx.fillStyle = '#ff1744'
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r * 1.15, 0, Math.PI * 2)
      ctx.fill()
      ctx.globalAlpha = 1
    }
  }

  // 画布内 HUD：关卡/金币/生命/波次/暂停按钮/buff 倒计时条
  // （模拟器中 canvas 会压住一切 DOM 覆盖层，HUD 必须画在画布上）
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
function renderHud(world: GameWorld, ctx: any): void {
    const top = world.topInset
    // 顶部半透明条，保证文字可读
    ctx.fillStyle = 'rgba(4, 8, 20, 0.55)'
    ctx.fillRect(0, 0, world.W, world.topPad)

    ctx.textBaseline = 'middle'
    ctx.textAlign = 'left'
    ctx.font = 'bold 15px sans-serif'
    ctx.fillStyle = '#5ef2e0'
    ctx.fillText(`第 ${world.level} 关`, 12, top + 10)
    if (world.save.autopilot) {
      // AUTO 标记移到右上、微信胶囊按钮左侧（2026-09-24 用户建议：右侧排版，左上留给关卡信息）
      ctx.fillStyle = '#ffd54a'
      ctx.font = 'bold 11px sans-serif'
      ctx.textAlign = 'right'
      ctx.fillText('AUTO', world.W - 100, top + 10)
      ctx.textAlign = 'left'
    }

    ctx.fillStyle = '#ffd54a'
    ctx.font = '14px sans-serif'
    // 爽玩模式使用独立钱包，升级仍会真实扣款。
    const wallet = world.save.cheat ? world.save.cheatCoins : world.save.coins
    ctx.fillText(`金币 ${fmtNum(wallet + (world.save.cheat ? 0 : world.runCoins))}`, 12, top + 32)
    if (!world.save.cheat && world.runCoins > 0) {
      ctx.fillStyle = '#8be04e'
      ctx.font = '11px sans-serif'
      ctx.fillText(`本局 +${fmtNum(world.runCoins)}`, 12, top + 50)
    }

    // 生命圆点（0 号玩家机红色；AI 搭档机金色，倒地/阵亡画空心）。2026-09-24 二次重排：
    // 去 P# 标签；起始 y=top+8、行距 12 → 5 行末行 y=top+56 完整收进 HUD 深色条
    // （topPad=topInset+64），不再溢出到游戏区；右上让位给 AUTO 标记与微信胶囊按钮。
    // 生命上限 UPGRADE_MAX.life=3，每机 3 点，列宽很窄。
    const livesCols = [104, 186]
    for (let i = 0; i < world.ships.length; i++) {
      const ship = world.ships[i]
      const dotX = livesCols[Math.floor(i / 5) >= 1 ? 1 : 0]
      const rowY = top + 8 + (i % 5) * 12
      const color = ship.index === 0 ? '#ff5b7f' : '#ffd54a'
      for (let li = 0; li < ship.maxLives; li++) {
        const cx = dotX + li * 16
        if (ship.downed || ship.dead) {
          ctx.strokeStyle = color
          ctx.lineWidth = 1.5
          ctx.beginPath()
          ctx.arc(cx, rowY, 4.5, 0, Math.PI * 2)
          ctx.stroke()
        } else {
          ctx.fillStyle = li < ship.lives ? color : 'rgba(255, 255, 255, 0.25)'
          ctx.beginPath()
          ctx.arc(cx, rowY, 4.5, 0, Math.PI * 2)
          ctx.fill()
        }
      }
    }

    // 波次进度显示已移除（2026-09-28 用户定稿）：脚本化相位图上线后 waves 只是
    // 相位的静态投影，Director 响应式激活 + deadline 兜底下「当前波序号/剩余」
    // 不再对应任何实际节奏，显示恒与实际对不上，整体淘汰。

    // 暂停按钮（右上角圆形双竖杠）：下移到 topInset+46——原 topInset+26 的上半圆
    // 被微信胶囊按钮（紧贴状态栏下方）盖住，观感和点按都受影响
    const cy = world.topInset + 46
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.7)'
    ctx.lineWidth = 2
    ctx.beginPath()
    ctx.arc(world.W - 28, cy, 16, 0, Math.PI * 2)
    ctx.stroke()
    ctx.fillStyle = 'rgba(255, 255, 255, 0.85)'
    ctx.fillRect(world.W - 33, cy - 7, 4, 14)
    ctx.fillRect(world.W - 25, cy - 7, 4, 14)

    // buff 倒计时条（右上角竖排，位于病毒活动区上边界之下）
    const buffs = world.activeBuffs()
    let by = world.topPad + 16
    ctx.textAlign = 'left'
    for (const b of buffs) {
      const bw = 96
      const bx = world.W - 12 - bw
      ctx.fillStyle = 'rgba(0, 0, 0, 0.5)'
      ctx.fillRect(bx - 6, by - 10, bw + 12, 34)
      ctx.fillStyle = b.color
      ctx.font = '11px sans-serif'
      ctx.fillText(b.name, bx, by)
      ctx.fillStyle = 'rgba(255, 255, 255, 0.2)'
      ctx.fillRect(bx, by + 8, bw, 5)
      ctx.fillStyle = b.color
      ctx.fillRect(bx, by + 8, (bw * b.percent) / 100, 5)
      by += 42
    }

    // 负面状态条（2026-09-24 用户功能）：主机（0 号机）冻结/减速/磁吸牵引，
    // 与增益条同款样式续排在下，红色警示描边区分敌方施加的负面效果。
    const debuffs = world.activeDebuffs()
    for (const d of debuffs) {
      const bw = 96
      const bx = world.W - 12 - bw
      ctx.fillStyle = 'rgba(0, 0, 0, 0.5)'
      ctx.fillRect(bx - 6, by - 10, bw + 12, 34)
      ctx.strokeStyle = 'rgba(255, 91, 127, 0.6)'
      ctx.lineWidth = 1
      ctx.strokeRect(bx - 6, by - 10, bw + 12, 34)
      ctx.fillStyle = d.color
      ctx.font = '11px sans-serif'
      ctx.fillText(d.name, bx, by)
      ctx.fillStyle = 'rgba(255, 255, 255, 0.2)'
      ctx.fillRect(bx, by + 8, bw, 5)
      ctx.fillStyle = d.color
      ctx.fillRect(bx, by + 8, (bw * d.percent) / 100, 5)
      by += 42
    }
  }
