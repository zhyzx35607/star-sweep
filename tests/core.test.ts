import { describe, expect, it } from 'vitest'
import {
  VIRUS_DEFS,
  coinSpendRamp,
  coinValueOf,
  levelBonus,
  mainDpsAt,
  playerStats,
  upgradeCost,
  virusRadiusForTier,
  wingTrackCost,
  wingRateTrackCost,
} from '../miniprogram/game/config'
import { SeededRandom } from '../miniprogram/game/random'
import { genLevel, genLevelTotalHp, levelHp } from '../miniprogram/game/levels'
import { WINGMAN_DEFS, resolveWingman } from '../miniprogram/game/wingmen'
import { applyRefundUpgrades, defaultSave } from '../miniprogram/game/save'
import { GameWorld } from '../miniprogram/game/world'
import { simulate } from '../tools/sim'

const fakeCanvas = {
  requestAnimationFrame: () => 0,
  cancelAnimationFrame: () => undefined,
} as unknown as WechatMiniprogram.Canvas

const ctxStub = new Proxy(
  {},
  {
    get(_t, prop) {
      if (prop === 'canvas') return fakeCanvas
      return () => undefined
    },
    set() {
      return true
    },
  },
)

describe('StarSweep 核心数值、生成与碰撞测试', () => {
  it('1. SeededRandom 同种子产生完全一致的确定性随机序列', () => {
    const a = new SeededRandom(123456)
    const b = new SeededRandom(123456)
    const seqA = Array.from({ length: 20 }, () => a.next())
    const seqB = Array.from({ length: 20 }, () => b.next())
    expect(seqA).toEqual(seqB)
    expect(seqA.every(v => v >= 0 && v < 1)).toBe(true)
  })

  it('2. 关卡生成器在同一关卡与种子下波次编排完全确定性', () => {
    const cfg1 = genLevel(25, 9981)
    const cfg2 = genLevel(25, 9981)
    expect(cfg1.waves.length).toBe(cfg2.waves.length)
    expect(cfg1.waves).toEqual(cfg2.waves)
    expect(genLevelTotalHp(cfg1)).toBeCloseTo(genLevelTotalHp(cfg2), 4)
  })

  it('3. 关卡总血量预算随关卡推进单调递增（L1 -> L50 -> L150 -> L300）', () => {
    const h1 = levelHp(1)
    const h50 = levelHp(50)
    const h150 = levelHp(150)
    const h300 = levelHp(300)
    expect(h1).toBeGreaterThan(0)
    expect(h50).toBeGreaterThan(h1)
    expect(h150).toBeGreaterThan(h50)
    expect(h300).toBeGreaterThan(h150)
  })

  it('4. 主武器 DPS 成长曲线在火力与射速升级后严格提升', () => {
    const dps1 = mainDpsAt(1, 1)
    const dps20 = mainDpsAt(20, 20)
    const dps100 = mainDpsAt(100, 100)
    const dps360 = mainDpsAt(360, 360)
    expect(dps20).toBeGreaterThan(dps1)
    expect(dps100).toBeGreaterThan(dps20)
    expect(dps360).toBeGreaterThan(dps100)
  })

  it('5. playerStats 返回正伤害、合理射速间隔与有效弹道数', () => {
    const save = defaultSave()
    save.power = 45
    save.rate = 30
    save.life = 3
    const stats = playerStats(save)
    expect(stats.damage).toBeGreaterThan(0)
    expect(stats.interval).toBeGreaterThanOrEqual(4)
    expect(stats.bullets).toBeGreaterThanOrEqual(1)
    expect(stats.lives).toBe(3)
  })

  it('6. 全部 18 把副武器在各等级下均能解析出有限非负的 eDPS', () => {
    expect(WINGMAN_DEFS.length).toBe(18)
    for (const def of WINGMAN_DEFS) {
      for (const lv of [1, 10, 36, 100]) {
        const p = resolveWingman(def, lv, Math.min(36, lv))
        const edps = def.edps(p)
        expect(Number.isFinite(edps)).toBe(true)
        expect(edps).toBeGreaterThan(0)
      }
    }
  })

  it('7. 副武器伤害线升级后所有攻击型副武器的 eDPS 均单调提升', () => {
    for (const def of WINGMAN_DEFS) {
      const e1 = def.edps(resolveWingman(def, 1, 1))
      const e50 = def.edps(resolveWingman(def, 50, 1))
      expect(e50).toBeGreaterThan(e1)
    }
  })

  it('8. 21 种机制病毒定义完整且均具备正基础速度与正分裂数', () => {
    const keys = Object.keys(VIRUS_DEFS)
    expect(keys.length).toBe(21)
    for (const key of keys) {
      const def = VIRUS_DEFS[key as keyof typeof VIRUS_DEFS]
      expect(def.speed).toBeGreaterThan(0)
      expect(def.splitCount).toBeGreaterThanOrEqual(2)
      expect(def.hpMul).toBeGreaterThanOrEqual(1)
    }
  })

  it('9. 体型层级半径严格递增（tier1 < tier3 < tier6）', () => {
    const r1 = virusRadiusForTier(375, 1)
    const r3 = virusRadiusForTier(375, 3)
    const r6 = virusRadiusForTier(375, 6)
    expect(r1).toBeLessThan(r3)
    expect(r3).toBeLessThan(r6)
  })

  it('10. 金币曲线与通关 1.5x 奖励公式正确', () => {
    const c1 = coinValueOf(1)
    const c150 = coinValueOf(150)
    expect(coinSpendRamp(1)).toBe(1)
    expect(coinSpendRamp(150)).toBe(3)
    expect(c150).toBeGreaterThan(c1 * 3 * 0.5)
    expect(levelBonus(10, 1000)).toBe(1500)
  })

  it('11. 升级退款 applyRefundUpgrades 全额返还已投入金币并归零等级', () => {
    const save = defaultSave()
    save.power = 8
    save.rate = 6
    save.life = 2
    save.wingPower = 4
    save.wingRate = 3
    const refunded = applyRefundUpgrades(save)
    expect(refunded).toBeGreaterThan(0)
    expect(save.coins).toBe(refunded)
    expect(save.power).toBe(1)
    expect(save.rate).toBe(1)
    expect(save.life).toBe(1)
    expect(save.wingPower).toBe(1)
    expect(save.wingRate).toBe(1)
    expect(upgradeCost('power', 1)).toBeGreaterThan(0)
    expect(wingTrackCost(1)).toBeGreaterThan(0)
    expect(wingRateTrackCost(1)).toBeGreaterThan(0)
  })

  it('12. GameWorld 无头模式下子弹命中病毒能够正确扣血并统计来源伤害', () => {
    const save = defaultSave()
    save.power = 10
    const world = new GameWorld(fakeCanvas, ctxStub, 375, 700, 1, save, {
      onEnd: () => undefined,
      onPauseRequest: () => undefined,
    }, 44, 42, { headless: true })

    expect(world.spawnVirus('normal', 'normal', { x: 180, y: 200, hp: 500 })).toBe(true)
    const v = world.viruses[0]
    v.enteringUntil = 0
    world.bullets.push({
      x: v.x,
      y: v.y,
      vx: 0,
      vy: -600,
      r: 6,
      dmg: 120,
      aoe: 0,
      source: 'main',
    })
    // 调用内部碰撞管线验证真实命中结算
    ;(world as unknown as { handleBulletHits: () => void }).handleBulletHits()
    expect(v.hp).toBeLessThan(500)
    expect(world.metrics.bySource.main?.damage).toBeGreaterThan(0)
  })

  it('13. 病毒击杀后触发分裂并保留总子体数量契约', () => {
    const save = defaultSave()
    const world = new GameWorld(fakeCanvas, ctxStub, 375, 700, 15, save, {
      onEnd: () => undefined,
      onPauseRequest: () => undefined,
    }, 44, 77, { headless: true })

    expect(world.spawnVirus('split', 'normal', { x: 180, y: 220, hp: 100, split: 1 })).toBe(true)
    const parent = world.viruses[0]
    world.damageVirus(parent, 500, 'main')
    expect(parent.dead).toBe(true)
    // split 病毒分裂产生 3 个子体（进入 viruses 或 deferredSpawns）
    const spawnedOrQueued = world.viruses.filter(v => !v.dead).length + world.deferredSpawns.length
    expect(spawnedOrQueued).toBe(3)
  })

  it('14. 触屏边界夹取 setTouch 始终将目标坐标限制在安全区内', () => {
    const save = defaultSave()
    const world = new GameWorld(fakeCanvas, ctxStub, 375, 700, 1, save, {
      onEnd: () => undefined,
      onPauseRequest: () => undefined,
    }, 44, 1, { headless: true })

    world.setTouch(-100, -50)
    expect(world.tx).toBeGreaterThanOrEqual(16)
    expect(world.ty).toBeGreaterThanOrEqual(16)
    world.setTouch(999, 1200)
    expect(world.tx).toBeLessThanOrEqual(375 - 16)
    expect(world.ty).toBeLessThanOrEqual(700 - 16)
  })

  it('15. 无头战斗模拟器 simulate 可稳定跑完 L1 并产出合法胜负与指标', () => {
    const res = simulate(1, 202609, 'w1', 5, 5)
    expect(res.level).toBe(1)
    expect(['win', 'lose', 'timeout']).toContain(res.outcome)
    expect(res.seconds).toBeGreaterThan(0)
    expect(res.coins).toBeGreaterThanOrEqual(0)
  })
})

describe('逐武器逐等级的实战数值回归', () => {
  const checkpoints = [1, 5, 10, 20, 36]
  const cases = WINGMAN_DEFS.flatMap(def => checkpoints.map(level => [def, level] as const))

  it.each(cases)('%s remains finite and damaging at level %i', (def, level) => {
    const params = resolveWingman(def, level, Math.min(level, 36))
    const damage = def.edps(params)
    expect(Number.isFinite(damage)).toBe(true)
    expect(damage).toBeGreaterThan(0)
    expect(Object.values(params).every(Number.isFinite)).toBe(true)
  })
})
