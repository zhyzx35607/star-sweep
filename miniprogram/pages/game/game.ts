// 战斗页：承载 Canvas 游戏世界与结算覆盖层
// 注意：模拟器中 canvas 会压住所有 DOM 覆盖层，因此 HUD 全部画在画布上；
// 弹窗出现时通过 hidden 隐藏 canvas，保证弹窗可见可点。
// MAX_LEVEL 不再用于夹取（301+ 无尽模式，spec 附录 C）
import { loadSave, storeSave } from '../../game/save'
import { EndResult, GameWorld } from '../../game/world'
import { WINGMAN_DEFS } from '../../game/wingmen'
import { wingDamageSource } from '../../game/weapons'
import { fmtNum } from '../../game/format'
import { audio } from '../../game/audio'

type GameState = 'playing' | 'paused' | 'won' | 'lost'

// 伤害统计行（2026-09-24 暂停页弹窗）：条宽按最大伤害归一，pct 为总占比
interface DmgRow {
  name: string
  color: string
  dmgText: string
  pct: string
  width: number
}

Page({
  data: {
    state: 'playing' as GameState,
    level: 1,
    resultCoins: 0,
    resultBonus: 0,
    isLastLevel: false,
    autoNext: false,
    autoRestart: false,
    dmgStatsOpen: false,
    dmgRows: [] as DmgRow[],
  },

  world: null as GameWorld | null,
  saveLevel: 1,

  onLoad() {
    const save = loadSave()
    this.saveLevel = save.level
    this.setData({ level: save.level, autoNext: save.autoNext, autoRestart: save.autoRestart })
  },

  onReady() {
    this.startWorld(this.saveLevel)
  },

  // 先确保 canvas 已挂载（state==='playing'），再初始化游戏世界
  startWorld(level: number) {
    if (this.data.state !== 'playing') {
      this.setData({ state: 'playing', level }, () => this.initWorld(level))
    } else {
      this.initWorld(level)
    }
  },

  // 查询当前挂载的 canvas 节点，并按 dpr 配置好绘图上下文
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  withGameCanvas(cb: (canvas: WechatMiniprogram.Canvas, ctx: any, width: number, height: number) => void) {
    wx.createSelectorQuery()
      .select('#gameCanvas')
      .fields({ node: true, size: true })
      .exec(res => {
        if (!res || !res[0] || !res[0].node) {
          console.error('[virus] canvas 初始化失败')
          return
        }
        const canvas = res[0].node as WechatMiniprogram.Canvas
        const sys = wx.getSystemInfoSync()
        const dpr = sys.pixelRatio || 1
        // Skyline 下 SelectorQuery 可能不返回 size，canvas 全屏故直接用窗口尺寸兜底
        const size = res[0].size
        const width = size && size.width ? size.width : sys.windowWidth
        const height = size && size.height ? size.height : sys.windowHeight
        canvas.width = width * dpr
        canvas.height = height * dpr
        const ctx = canvas.getContext('2d')
        ctx.scale(dpr, dpr)
        cb(canvas, ctx, width, height)
      })
  },

  // 初始化 canvas 并创建游戏世界（重开/下一关时复用）
  initWorld(level: number) {
    this.withGameCanvas((canvas, ctx, width, height) => {
      const sys = wx.getSystemInfoSync()
      // 顶部安全区：状态栏高度 + 余量，避免 HUD 被手机状态栏/刘海遮挡
      const topInset = (sys.statusBarHeight || 24) + 12

      if (this.world) {
        this.world.destroy()
        this.world = null
      }
      const save = loadSave()
      const world = new GameWorld(canvas, ctx, width, height, level, save, {
        onEnd: (result: EndResult) => this.onWorldEnd(result),
        onPauseRequest: () => {
          if (this.data.state !== 'playing') return
          if (this.world) this.world.pause()
          this.setData({ state: 'paused' })
        },
      }, topInset)
      this.world = world
      world.start()
    })
  },

  onWorldEnd(result: EndResult) {
    audio.play(result.win ? 'win' : 'lose')
    const save = loadSave()
    save.coins += result.coins + result.bonus
    if (result.win && this.saveLevel === save.level) {
      // 通关当前进度关卡，推进到下一关（301+ 进入无尽模式，spec 附录 C）
      save.level = save.level + 1
    }
    storeSave(save)
    // 无尽模式：L300 通关后不再"最后一关"，可继续 301+
    const isLast = false
    // 自动下一关：通关后无需确认，直接开始下一关
    if (result.win && save.autoNext && !isLast) {
      wx.showToast({ title: `通关！金币 +${result.coins + result.bonus}`, icon: 'none' })
      this.onNextLevel()
      return
    }
    // 自动重开：战败后无需确认，直接重打本关（金币已在上方入账，本关进度不前进）
    if (!result.win && save.autoRestart) {
      wx.showToast({ title: `战败，自动重开 第${this.saveLevel}关`, icon: 'none' })
      this.onRetry()
      return
    }
    this.setData({
      state: result.win ? 'won' : 'lost',
      resultCoins: result.coins,
      resultBonus: result.bonus,
      isLastLevel: isLast,
    })
  },

  onNextLevel() {
    this.saveLevel = this.saveLevel + 1
    this.startWorld(this.saveLevel)
  },

  onRetry() {
    // 战败页可先进「查看数据」（dmgStatsOpen）再重开：重开时复位统计弹窗标记
    this.setData({ dmgStatsOpen: false })
    this.startWorld(this.saveLevel)
  },

  // 暂停页「重新开始」（2026-09-24）：废弃当前进度重打本关。与中途退出同口径，
  // 先把本局已获金币入账（幂等），再整局重置。
  onRestart() {
    if (this.data.state !== 'paused') return
    this.bankRunCoins()
    this.setData({ dmgStatsOpen: false })
    this.startWorld(this.saveLevel)
  },

  // 伤害统计入口（2026-09-24 起暂停/战败/结算三入口）：读当前关卡累计 metrics.bySource.damage，
  // 主炮 + 已装备副武器逐把分行（多机同武器自动合并），dot/炸弹道具/敌方殉爆归「其他」。
  onShowDamageStats() {
    if ((this.data.state !== 'paused' && this.data.state !== 'lost' && this.data.state !== 'won') || !this.world) return
    const bySource = this.world.metrics.bySource
    const wingSources = new Set(WINGMAN_DEFS.map(d => wingDamageSource(d.id)))
    const rows: { name: string; color: string; dmg: number }[] = []
    const mainStat = bySource['main']
    if (mainStat && mainStat.damage > 0) {
      rows.push({ name: '主炮', color: '#5ef2e0', dmg: mainStat.damage })
    }
    for (const def of WINGMAN_DEFS) {
      const src = wingDamageSource(def.id)
      const st = bySource[src]
      if (!st || st.damage <= 0) continue
      // 多台机装同一把副武 → 同一伤害来源键，只显示一行（数值天然合并）
      if (rows.some(r => r.name === def.name)) continue
      rows.push({ name: def.name, color: def.color, dmg: st.damage })
    }
    let otherDmg = 0
    for (const [src, st] of Object.entries(bySource)) {
      if (!st || st.damage <= 0) continue
      if (src === 'main' || wingSources.has(src as keyof typeof bySource)) continue
      otherDmg += st.damage
    }
    if (otherDmg > 0) {
      rows.push({ name: '其他（DoT/道具/敌方爆炸）', color: '#9aa4c8', dmg: otherDmg })
    }
    rows.sort((a, b) => b.dmg - a.dmg)
    const total = rows.reduce((s, r) => s + r.dmg, 0)
    const maxDmg = rows.length ? rows[0].dmg : 0
    const dmgRows: DmgRow[] = rows.map(r => {
      const pct = total > 0 ? (r.dmg / total) * 100 : 0
      return {
        name: r.name,
        color: r.color,
        dmgText: fmtNum(r.dmg),   // 与病毒血量/HUD 金币同一单位体系（K/M/B…）
        pct: pct >= 10 ? pct.toFixed(1) : pct.toFixed(2),
        // 条宽按最大伤害归一（占比文字已表达真实份额，条形保留可读性）
        width: maxDmg > 0 ? Math.max(3, Math.round((r.dmg / maxDmg) * 100)) : 0,
      }
    })
    this.setData({ dmgStatsOpen: true, dmgRows })
  },

  onHideDamageStats() {
    this.setData({ dmgStatsOpen: false })
  },

  onResume() {
    if (this.data.state !== 'paused') return
    // canvas 随弹窗被 wx:if 卸载，恢复后是新节点：必须重新绑定再 resume，
    // 否则世界仍往已销毁的旧节点渲染（表现为黑屏卡死但逻辑在跑）
    this.setData({ state: 'playing' }, () => {
      this.withGameCanvas((canvas, ctx) => {
        if (this.world) {
          this.world.rebind(canvas, ctx)
          this.world.resume()
        }
      })
    })
  },

  // 自动下一关开关：打开后通关无需确认直接连打
  onToggleAutoNext() {
    const save = loadSave()
    save.autoNext = !save.autoNext
    storeSave(save)
    this.setData({ autoNext: save.autoNext })
  },

  // 自动重开开关：打开后战败无需确认直接重打本关
  onToggleAutoRestart() {
    const save = loadSave()
    save.autoRestart = !save.autoRestart
    storeSave(save)
    this.setData({ autoRestart: save.autoRestart })
  },

  // 中途退出结算（2026-09-09 用户功能）：把本局已获金币立即写入账户（与通关结算同口径，
  // 不加 1.5× 通关奖励）。settleRunCoins 幂等：onExit→onUnload 双触发只入账一次。
  bankRunCoins() {
    if (!this.world) return
    const coins = this.world.settleRunCoins()
    if (coins > 0) {
      const save = loadSave()
      save.coins += coins
      storeSave(save)
      wx.showToast({ title: `已结算本局金币 +${coins}`, icon: 'none' })
    }
  },

  onExit() {
    this.bankRunCoins()
    wx.navigateBack()
  },

  onTouchStart(e: WechatMiniprogram.TouchEvent) {
    const t = e.touches[0]
    if (t && this.world) this.world.tapAt(t.clientX, t.clientY)
  },

  onTouchMove(e: WechatMiniprogram.TouchEvent) {
    const t = e.touches[0]
    if (t && this.world) this.world.setTouch(t.clientX, t.clientY)
  },

  onUnload() {
    // 页面被系统销毁（如返回主页/切后台强杀）也要先入账，防止中途退出丢金币
    this.bankRunCoins()
    if (this.world) {
      this.world.destroy()
      this.world = null
    }
  },

  onHide() {
    if (this.data.state === 'playing' && this.world) {
      this.world.pause()
      this.setData({ state: 'paused' })
    }
  },
})
