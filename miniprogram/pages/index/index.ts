// 主页：主菜单 + 局外升级 + 存档管理
import {
  UPGRADE_MAX, WING_RATE_FULL, WING_TRACK_MAX,
  cheatWalletSize, lifeCost, playerStats, upgradeCost, wingRateTrackCost, wingTrackCost, wingTracksOf,
} from '../../game/config'
import { fmtNum } from '../../game/format'
import { MAX_LEVEL } from '../../game/levels'
import { ENCYCLOPEDIA_ORDER } from '../../game/encyclopedia'
import { VirusDemo } from '../../game/virusDemo'
import type { VirusType } from '../../game/types'
import { WingmanDef, WINGMAN_DEFS, roleLabel } from '../../game/wingmen'
import {
  SlotInfo, applyRefundUpgrades, getCurrentSlot, listSlots, loadSave, nukeLimitedRoster, refundUpgradeValue, resetSlot, setCurrentSlot, storeSave, WING_NUKE_ID,
} from '../../game/save'
import { audio } from '../../game/audio'
import { rampCompensation } from '../../game/rampComp'
import {
  AIPersona, PERSONA_DISPLAY, PERSONA_IDS, RANDOM_PERSONA_TAG, personaPreview,
} from '../../game/aiPersonality'

interface WingmanView {
  id: string
  name: string
  desc: string
  unlocked: boolean
  unlockLevel: number
  role: string
  strengths: string
  weakness: string
  nextMilestone: string
  selected: boolean
}

interface RosterView {
  index: number
  wingId: string
  name: string
  role: string
  unlocked: boolean
  unlockLevel: number
  persona: string // 2026-09-11：该席位性格展示名（未配置 = 自动分配结果）
}

interface PersonaOption {
  value: string
  name: string
}

// 2026-09-17 病毒图鉴：卡片视图（unlocked = 当前关卡已解锁该病毒）
interface EncyView {
  type: string
  name: string
  color: string
  unlockL: number
  tagline: string
  desc: string
  threat: number
  unlocked: boolean
  cur: boolean // 本期新解锁（unlockL === 当前关卡，用于角标提示）
  img: string
}

Page({
  data: {
    coinText: '0',
    cheat: false,
    autopilot: false,
    muted: false,
    level: 1,
    levelText: '第 1 关',
    power: 1,
    powerCost: '0',
    powerMax: false,
    rate: 1,
    rateCost: '0',
    rateMax: false,
    life: 1,
    lifeCost: '0',
    lifeMax: false,
    damage: 0,
    interval: 0,
    bullets: 1,
    wingPower: 1,
    wingRate: 1,
    wingPowerCost: '0',
    wingRateCost: '0',
    wingPowerMax: false,
    wingRateMax: false,
    wingName: '',
    wingLocked: false,
    wingmen: [] as WingmanView[],
    unlockedWingCount: 0,
    coop: false,
    squadSize: 2,
    roster: [] as RosterView[],
    editingSlot: -1,
    editingWingId: '',
    editingWingName: '',
    editingPersonaValue: '', // 2026-09-11：当前编辑席位的性格配置（'auto' = 未配置走自动分配）
    editingPersonaName: '',
    personaOptions: [] as PersonaOption[],
    currentSlot: 1, // 顶部进度行「存档 X」展示用（存档管理面板已迁至「我的」）
    // Phase 7（V4FLASH 附录 C）：批量升级步长 1/5/10/25；软增长段永远可升（收益递减）
    batch: 1,
    batchOptions: [1, 5, 10, 25],
    softHint: false,
    // 2026-09-10 体验优化：副武器 18 卡片列表一键收起/展开（默认展开，避免遮挡常用升级行）
    wingsCollapsed: false,
    // 2026-09-17 自绘 tabBar：当前激活 tab（0=首页 1=图鉴 2=我的）；切 tab 只改此字段，DOM 常驻
    activeTab: 0,
    // 2026-09-17 「我的」迁入：存档管理列表（从原 pages/profile 并入）
    slots: [] as Array<SlotInfo & { coinText: string }>,
    // 2026-09-17 病毒图鉴：网格卡片列表（随 refresh 按进度更新解锁态，每页 4 个）
    encyPage: 0,          // 图鉴当前页（0 起）
    encyPages: 1,         // 图鉴总页数（每页 4 个，2×2）
    encyTotal: 0,         // 图鉴收录总数（非病毒：21）
    encyPageItems: [] as EncyView[], // 当前页的 4 个卡片
    // 2026-09-18 病毒详情弹窗：encyShow 控制显隐，encyModal 为当前选中病毒详情视图
    encyShow: false,
    encyModal: null as EncyView | null,
    encyUnlockedCount: 0,
    encyNextLevel: 0, // 下一只未解锁病毒的关卡（无则 0）
    // 2026-09-17 经济补偿：弹窗进行中标记（防 onShow 重复触发）
    _rampPromptBusy: false,
  },

  // 图鉴演示动画实例（非 data：仅驱动 canvas，不参与渲染层 diff）
  encyDemo: null as VirusDemo | null,

  onShow() {
    this.refresh()
    this.maybeGrantRampBonus()
    // 从后台返回时若图鉴弹窗仍开着（encyModal 有值），重新启动演示动画
    if (this.data.encyShow && this.data.encyModal) {
      this.startEncyDemo(this.data.encyModal.type as VirusType)
    }
  },

  // 页面切后台/跳走：停掉图鉴演示动画，避免后台空跑耗电；返回后再点卡片会重新启动
  onHide() {
    this.stopEncyDemo()
  },

  // 经济乘区补偿（2026-09-17，v1→v2）：乘区 ×3 锚点从 L200 提前到 L150 后，
  // 101~200 段历次通关按旧乘区（v1）结算的收入低于现行（v2）口径。老档
  // （saveVersion < 16 / 无标记）按「101+ 已通关关卡每关至少通关一次」的差额
  // 一次性补发进当前生效钱包（爽玩模式 → cheatCoins，与重置金钱同一钱包语义），
  // 领取后 rampBonusPaid 置位幂等；金额口径与 tools/econModel 同源
  // （击杀 + 命中节流 + 通关 ×1.5，见 rampComp.ts）。
  maybeGrantRampBonus() {
    if (this.data._rampPromptBusy) return
    const save = loadSave()
    if (save.rampBonusPaid) return
    const amount = rampCompensation(save.level)
    if (amount <= 0) {
      // 未打过 101+（或差额为 0）：标记已处理，避免每次进主页重算
      save.rampBonusPaid = true
      storeSave(save)
      return
    }
    this.setData({ _rampPromptBusy: true })
    wx.showModal({
      title: '经济补偿',
      content: `检测到你曾在旧版经济乘区下通关 101 关以上关卡。按「每关至少通关一次」的差额口径，本次补发 ${fmtNum(amount)} 金币（与当前经济一致）。`,
      confirmColor: '#4caf50',
      success: res => {
        this.setData({ _rampPromptBusy: false })
        if (!res.confirm) return
        if (save.cheat) save.cheatCoins += amount
        else save.coins += amount
        save.rampBonusPaid = true
        storeSave(save)
        this.refresh()
        wx.showToast({ title: `已补发 ${fmtNum(amount)} 金币`, icon: 'none' })
      },
      fail: () => this.setData({ _rampPromptBusy: false }),
    })
  },

  // 2026-09-17 自绘 tabBar：切 tab 只把 activeTab 换掉——三个视图 DOM 常驻，
  // 仅通过 CSS display 控制显隐，不重建页面、不触发 refresh → 彻底消除切换卡顿。
  onTabToggle(e: WechatMiniprogram.TouchEvent) {
    const tab = Number((e.currentTarget.dataset as { tab: number }).tab)
    if (tab === this.data.activeTab || tab < 0 || tab > 2) return
    this.setData({ activeTab: tab })
  },

  // 2026-09-17 病毒图鉴：上一页 / 下一页（每页 4 个）。仅改页码后 refresh 重切片。
  onEncyPage(e: WechatMiniprogram.TouchEvent) {
    const dir = Number((e.currentTarget.dataset as { dir: number }).dir)
    const max = Math.max(0, this.data.encyPages - 1)
    const next = Math.max(0, Math.min((this.data.encyPage || 0) + dir, max))
    if (next === this.data.encyPage || this.data.encyPages <= 1) return
    this.setData({ encyPage: next })
    this.refresh()
  },

  // 2026-09-18 病毒详情弹窗：点击已解锁卡片打开，展示完整解释 + 启动演示动画
  onEncyTap(e: WechatMiniprogram.TouchEvent) {
    const type = (e.currentTarget.dataset as { type: string }).type
    const found = this.data.encyPageItems.find(it => it.type === type)
    if (!found || !found.unlocked) return
    this.setData({ encyShow: true, encyModal: found }, () => {
      // canvas 随弹窗一起挂载：等一帧确保节点完成布局后再查询，否则 size 可能为 0
      wx.nextTick(() => this.startEncyDemo(found.type as VirusType))
    })
  },

  // 2026-09-18 关闭病毒详情弹窗：同时停止演示动画，释放 rAF
  onEncyClose() {
    this.stopEncyDemo()
    this.setData({ encyShow: false })
  },

  // 弹窗内容区空操作：catchtap 阻止点击内容时冒泡到遮罩导致误关
  onEncyInner() {},

  // 启动图鉴演示动画：查询弹窗内 canvas 节点 → 按 dpr 配置 → 交给 VirusDemo 驱动
  startEncyDemo(type: VirusType) {
    this.stopEncyDemo()
    wx.createSelectorQuery()
      .in(this)
      .select('#encyDemoCanvas')
      .fields({ node: true, size: true })
      .exec(res => {
        if (!res || !res[0] || !res[0].node) {
          console.error('[encyDemo] canvas node 未找到', res)
          return
        }
        const canvas = res[0].node as WechatMiniprogram.Canvas
        const sys = wx.getSystemInfoSync()
        const dpr = sys.pixelRatio || 1
        const size = res[0].size
        let W = (size && size.width) || 0
        let H = (size && size.height) || 0
        // skyline/WebView 下 size 可能为 0：按弹窗宽度 84% 与视频区高度兜底
        if (!W) W = sys.windowWidth * 0.84 - 34
        if (!H) H = 520 / 2
        canvas.width = W * dpr
        canvas.height = H * dpr
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const ctx = canvas.getContext('2d') as any
        ctx.scale(dpr, dpr)
        const demo = new VirusDemo(ctx, { W, H }, type)
        demo.bindCanvas(canvas)
        demo.start()
        this.encyDemo = demo
      })
  },

  stopEncyDemo() {
    if (this.encyDemo) {
      this.encyDemo.stop()
      this.encyDemo = null
    }
  },

  // 2026-09-17 「我的」迁入：切换当前存档
  onSelectSlot(e: WechatMiniprogram.TouchEvent) {
    const slot = Number((e.currentTarget.dataset as { slot: number }).slot)
    if (slot === getCurrentSlot()) return
    setCurrentSlot(slot)
    this.refresh()
    wx.showToast({ title: `已切换到存档 ${slot}`, icon: 'none' })
  },

  // 2026-09-17 「我的」迁入：重置指定存档
  onResetSlot(e: WechatMiniprogram.TouchEvent) {
    const slot = Number((e.currentTarget.dataset as { slot: number }).slot)
    wx.showModal({
      title: '重置存档',
      content: `确定要清空存档 ${slot} 的全部进度吗？`,
      confirmColor: '#ff6b6b',
      success: res => {
        if (res.confirm) {
          resetSlot(slot)
          this.refresh()
        }
      },
    })
  },

  refresh() {
    const save = loadSave()
    if (!save.wingUnlocked) return // 防御：异常存档结构不崩页面
    // 按进度自动解锁副武器
    let changed = false
    for (const def of WINGMAN_DEFS) {
      if (!save.wingUnlocked[def.id] && save.level >= def.unlockLevel) {
        save.wingUnlocked[def.id] = true
        changed = true
      }
    }
    if (changed) storeSave(save)

    const stats = playerStats(save)
    // 批量步长（1/5/10/25）下的本批总价；不足一批时按剩余可升级数计价
    const batch = Math.max(1, this.data.batch || 1)
    const batchCost = (cur: number, max: number, costOf: (lv: number) => number): string => {
      let total = 0
      const steps = Math.min(batch, max - cur)
      for (let i = 0; i < steps; i++) total += costOf(cur + i)
      return steps > 0 ? fmtNum(total) : ''
    }
    const powerMax = save.power >= UPGRADE_MAX.power
    const rateMax = save.rate >= UPGRADE_MAX.rate
    // v14：副武器共享双线（全库 18 把同一等级，一次升级 = 全库 +1，价格 ×WING_SHARE_COST_MUL）
    const activeWingId = save.wingSelected || 'w1'
    const activeTracks = wingTracksOf(save, activeWingId)
    const wingLocked = !save.wingUnlocked[activeWingId]
    const wingPowerMax = activeTracks.dmg >= WING_TRACK_MAX
    // 强度线 2026-09-04 起直接对齐原版：满级 = WING_RATE_FULL（36，原版 fu_num 最后数据行）
    const wingRateMax = activeTracks.rate >= WING_RATE_FULL
    const softHint = save.power > 100 || save.rate > 100
      || activeTracks.dmg > 100
    const wingmen: WingmanView[] = WINGMAN_DEFS.slice().sort((a, b) => a.unlockLevel - b.unlockLevel).map((def: WingmanDef) => ({
      id: def.id,
      name: def.name,
      desc: def.desc,
      unlocked: !!save.wingUnlocked[def.id],
      unlockLevel: def.unlockLevel,
      role: roleLabel(def.role || def.archetype),
      strengths: def.strengths || def.desc,
      weakness: def.weakness || '暂无明显短板',
      nextMilestone: (() => {
        const next = (def.milestones || []).find(m => activeTracks.rate < m.level)
        return next ? `Lv.${next.level}：${next.label}` : '阶段效果已全部解锁'
      })(),
      // selected 视图语义：只有"已解锁且当前选中"才算出战中；锁定中的武器显示其解锁关卡，
      // 避免默认存档 wingSelected='w1'（w1 第 10 关才解锁）在新档上显示"已装备"的假象。
      selected: !!save.wingUnlocked[def.id] && save.wingSelected === def.id,
    }))
    const nameOf = (id: string): string => {
      const def = WINGMAN_DEFS.find(d => d.id === id)
      return def ? def.name : id
    }
    const roleOf = (id: string): string => {
      const def = WINGMAN_DEFS.find(d => d.id === id)
      return def ? roleLabel(def.role || def.archetype) : ''
    }
    // v11：编队全员配置视图（roster 由 loadSave 的 normalizeCoop 保证合法，长度 = squadSize）
    const rosterRaw = Array.isArray(save.squadRoster) && save.squadRoster.length
      ? save.squadRoster
      : [save.wingSelected, save.wingPartner || save.wingSelected]
    const rosterSize = Math.max(2, Math.min(10, Math.round(save.squadSize || 2)))
    const roster: RosterView[] = rosterRaw.slice(0, rosterSize).map((wingId, i) => {
      const def = WINGMAN_DEFS.find(d => d.id === wingId)
      return {
        index: i, wingId, name: nameOf(wingId), role: roleOf(wingId),
        unlocked: !!save.wingUnlocked[wingId],
        unlockLevel: def ? def.unlockLevel : 0,
        persona: personaPreview(save, i),
      }
    })
    const editingWingId = this.data.editingSlot >= 0 && this.data.editingSlot < roster.length
      ? roster[this.data.editingSlot].wingId : ''
    // 2026-09-11 性格配置：lead 席（slot 0 = 玩家机）不可配性格；
    // AI 席位未配置（'auto' / 缺失索引）时按机位确定性自动分配。
    const editingPersonaValue = this.data.editingSlot > 0 && this.data.editingSlot < roster.length
      ? (save.squadPersonas && save.squadPersonas[this.data.editingSlot]) || 'auto'
      : ''
    const personaOptions: PersonaOption[] = [
      { value: 'auto', name: '自动分配' },
      ...PERSONA_IDS.map(id => ({ value: id, name: PERSONA_DISPLAY[id].displayName })),
      { value: RANDOM_PERSONA_TAG, name: '随机' },
    ]
    const editingPersonaName = editingPersonaValue ? (
      editingPersonaValue === 'auto'
        ? '自动分配（当前：' + personaPreview(save, this.data.editingSlot) + '）'
        : editingPersonaValue === RANDOM_PERSONA_TAG ? '随机（每局掷骰）'
          : PERSONA_DISPLAY[editingPersonaValue as AIPersona].displayName
    ) : ''

    // 2026-09-17 病毒图鉴分页：每页 4 个（2×2），21 种共 ceil/页。解锁态由 save.level 推导。
    const PAGE_SIZE = 4
    const encyAll: EncyView[] = ENCYCLOPEDIA_ORDER.map(it => ({
      type: it.type,
      name: it.name,
      color: it.color,
      unlockL: it.unlockL,
      tagline: it.tagline,
      desc: it.desc,
      threat: it.threat,
      unlocked: save.level >= it.unlockL,
      cur: save.level === it.unlockL,
      img: it.image,
    }))
    const encyPages = Math.max(1, Math.ceil(encyAll.length / PAGE_SIZE))
    const encyPage = Math.max(0, Math.min(this.data.encyPage || 0, encyPages - 1))
    const encyPageItems = encyAll.slice(encyPage * PAGE_SIZE, encyPage * PAGE_SIZE + PAGE_SIZE)

    this.setData({
      coinText: fmtNum(save.cheat ? save.cheatCoins : save.coins),
      cheat: save.cheat,
      autopilot: save.autopilot,
      muted: save.muted,
      coop: save.coop,
      squadSize: rosterSize,
      roster,
      editingWingId,
      editingWingName: editingWingId ? nameOf(editingWingId) : '',
      editingPersonaValue,
      editingPersonaName,
      personaOptions,
      level: save.level,
      // 无尽模式（301+）不再显示「第 X / 300 关」，避免出现 305 / 300 的越界读数
      levelText: save.level > MAX_LEVEL ? `第 ${save.level} 关（无尽模式）` : `第 ${save.level} / ${MAX_LEVEL} 关`,
      power: save.power,
      powerCost: batchCost(save.power, UPGRADE_MAX.power, lv => upgradeCost('power', lv)),
      powerMax,
      rate: save.rate,
      rateCost: batchCost(save.rate, UPGRADE_MAX.rate, lv => upgradeCost('rate', lv)),
      rateMax,
      life: save.life,
      lifeCost: save.life >= UPGRADE_MAX.life ? '' : fmtNum(lifeCost(save.life)),
      lifeMax: save.life >= UPGRADE_MAX.life,
      damage: stats.damage,
      interval: stats.interval,
      bullets: stats.bullets,
      wingPower: activeTracks.dmg,
      wingRate: activeTracks.rate,
      wingPowerCost: batchCost(activeTracks.dmg, WING_TRACK_MAX, wingTrackCost),
      wingRateCost: batchCost(activeTracks.rate, WING_RATE_FULL, wingRateTrackCost),
      wingPowerMax,
      wingRateMax,
      wingName: nameOf(activeWingId),
      wingLocked,
      softHint,
      wingmen,
    wingmanCount: wingmen.length,
    unlockedWingCount: wingmen.filter(w => w.unlocked).length,
    wingNextUnlockLevel: wingmen.find(w => !w.unlocked)?.unlockLevel ?? 0,
      currentSlot: getCurrentSlot(),
      // 2026-09-17 「我的」迁入：存档列表随 refresh 同步（存档使用/重置在同页完成）
      slots: listSlots().map(s => ({ ...s, coinText: fmtNum(s.coins) })),
      // 2026-09-17 病毒图鉴：分页卡片（当前页 4 个）
      encyPage,
      encyPages,
      encyTotal: encyAll.length,
      encyPageItems,
      encyUnlockedCount: encyAll.filter(v => v.unlocked).length,
      encyNextLevel: ENCYCLOPEDIA_ORDER.find(it => save.level < it.unlockL)?.unlockL ?? 0,
    })
  },

  onSetBatch(e: WechatMiniprogram.TouchEvent) {
    const batch = Number((e.currentTarget.dataset as { batch: number }).batch)
    if (this.data.batchOptions.indexOf(batch) < 0) return
    this.setData({ batch })
    this.refresh()
  },

  // 2026-09-10：副武器列表一键收起/展开（仅视图状态，不落存档）
  onToggleWings() {
    this.setData({ wingsCollapsed: !this.data.wingsCollapsed })
  },

  onUpgrade(e: WechatMiniprogram.TouchEvent) {
    const kind = (e.currentTarget.dataset as { kind: string }).kind
    const save = loadSave()
    // 升级：钱不够或到达该轨上限即停——power 轨 2700 软增长（收益递减、永不禁购）；
    // rate 轨满级 = 原版 lCountMax 360（0bb96be 用户口径）：升满后弹道 378/射速 30、
    // 饱和输出恒等，UI 显示「已满级」并禁止继续升级（AGENTS 无收益禁购条款）。
    const batch = Math.max(1, this.data.batch || 1)
    const wallet: 'coins' | 'cheatCoins' = save.cheat ? 'cheatCoins' : 'coins'
    const buy = (cost: number): boolean => {
      if (save[wallet] < cost) return false
      save[wallet] -= cost
      return true
    }
    let bought = 0
    if (kind === 'power' || kind === 'rate') {
      while (bought < batch && save[kind] < UPGRADE_MAX[kind] && buy(upgradeCost(kind, save[kind]))) {
        save[kind] += 1
        bought++
      }
    } else if (kind === 'life') {
      if (save.life < UPGRADE_MAX.life && buy(lifeCost(save.life))) {
        save.life += 1
        bought++
      }
    } else if (kind === 'wpower' || kind === 'wrate') {
      // v14：全库共享双线（伤害线 wingPower / 强度线 wingRate），一次升级全库 18 把 +1。
      // 强度线满级 = WING_RATE_FULL（36，直接对齐原版 fu_num 最后数据行），到顶禁购。
      const field = kind === 'wpower' ? 'wingPower' : 'wingRate'
      const costOf = kind === 'wpower' ? wingTrackCost : wingRateTrackCost
      const trackMax = kind === 'wpower' ? WING_TRACK_MAX : WING_RATE_FULL
      while (bought < batch && save[field] < trackMax && buy(costOf(save[field]))) {
        save[field]++
        bought++
      }
    } else {
      return
    }
    if (!bought) {
      wx.showToast({ title: '金币不足', icon: 'none' })
      return
    }

    storeSave(save)
    audio.play('upgrade')
    this.refresh()
  },

  onAutopilotChange(e: WechatMiniprogram.SwitchChange) {
    const save = loadSave()
    save.autopilot = e.detail.value
    storeSave(save)
    this.setData({ autopilot: save.autopilot })
  },

  onMutedChange(e: WechatMiniprogram.SwitchChange) {
    const save = loadSave()
    save.muted = e.detail.value
    storeSave(save)
    audio.setMuted(save.muted)
    this.setData({ muted: save.muted })
  },

  onCheatChange(e: WechatMiniprogram.SwitchChange) {
    const enable = e.detail.value
    if (enable) {
      // 爽玩模式是测试用途的大额钱包，开启前二次确认，避免误触毁掉正常存档体验
      wx.showModal({
        title: '爽玩模式（测试用）',
        content: '开启后使用独立的大额金币钱包，升级不再受金币约束。仅建议测试用途。',
        confirmText: '开启',
        cancelText: '取消',
        success: res => {
          if (!res.confirm) {
            this.refresh()
            return
          }
          const save = loadSave()
          save.cheat = true
          if (save.cheatCoins <= 0) save.cheatCoins = cheatWalletSize()
          storeSave(save)
          this.refresh()
        },
        fail: () => this.refresh(),
      })
      return
    }
    const save = loadSave()
    save.cheat = false
    storeSave(save)
    this.refresh()
  },

  onSelectWingman(e: WechatMiniprogram.TouchEvent) {
    const id = (e.currentTarget.dataset as { id: string }).id
    const save = loadSave()
    if (!save.wingUnlocked[id]) return
    // v11：出战武器只改 0 号机席位（玩家机），其他席位独立配置，不再强制互异
    save.wingSelected = id
    if (Array.isArray(save.squadRoster) && save.squadRoster.length) save.squadRoster[0] = id
    // w18 核弹多人限制：0 号（玩家）优先，AI 席位已带的核弹由已解锁武器轮转回填
    save.squadRoster = nukeLimitedRoster(Array.isArray(save.squadRoster) ? save.squadRoster : [], WINGMAN_DEFS.map(d => d.id).filter(n => save.wingUnlocked[n]))
    storeSave(save)
    this.refresh()
  },

  onCoopChange(e: WechatMiniprogram.SwitchChange) {
    const save = loadSave()
    save.coop = e.detail.value
    storeSave(save)
    this.refresh()
  },

  // 编队席位交互（v11）：点座位进入该席位选武模式，允许与其它席位重复
  onSlotTap(e: WechatMiniprogram.TouchEvent) {
    const index = Number((e.currentTarget.dataset as { index: number }).index)
    if (index < 0 || index >= this.data.roster.length) return
    const same = this.data.editingSlot === index
    const next = same ? -1 : index
    const wingId = next >= 0 ? this.data.roster[next].wingId : ''
    const save = next >= 0 ? loadSave() : null
    const personaValue = next > 0 && save
      ? ((save.squadPersonas && save.squadPersonas[next]) || 'auto') : ''
    const personaName = personaValue ? (
      personaValue === 'auto'
        ? '自动分配（当前：' + personaPreview(save!, next) + '）'
        : personaValue === RANDOM_PERSONA_TAG ? '随机（每局掷骰）'
          : PERSONA_DISPLAY[personaValue as AIPersona].displayName
    ) : ''
    this.setData({
      editingSlot: next,
      editingWingId: wingId,
      editingWingName: wingId ? this.data.roster[next].name : '',
      editingPersonaValue: personaValue,
      editingPersonaName: personaName,
    })
  },

  // 2026-09-11：为当前编辑席位选性格原型（写 save.squadPersonas，v15 存档字段）。
  // 'auto' 清除该席位配置，回到「按机位确定性自动分配」；'random' 每局掷骰。
  onPickPersona(e: WechatMiniprogram.TouchEvent) {
    const value = (e.currentTarget.dataset as { value: string }).value
    const slot = this.data.editingSlot
    if (slot <= 0 || slot >= this.data.roster.length) return
    const save = loadSave()
    if (!save.squadPersonas) save.squadPersonas = {}
    if (value === 'auto') delete save.squadPersonas[slot]
    else save.squadPersonas[slot] = value
    storeSave(save)
    this.setData({ editingSlot: -1 })
    this.refresh()
  },

  onPickWing(e: WechatMiniprogram.TouchEvent) {
    const id = (e.currentTarget.dataset as { id: string }).id
    const slot = this.data.editingSlot
    if (slot < 0 || slot >= this.data.roster.length) return
    const save = loadSave()
    if (!save.wingUnlocked[id]) return
    // w18 核弹多人限制：全队至多 1 把；非 0 号位在已有核弹占据时不可再选
    // （0 号位玩家机优先，冲突由 onSelectWingman 让 AI 位回填解决）
    if (id === WING_NUKE_ID && slot !== 0 && Array.isArray(save.squadRoster) && save.squadRoster.some((x, i) => x === id && i !== slot)) {
      wx.showToast({ title: '核弹全队仅限 1 把（其他席位已携带）', icon: 'none' })
      return
    }
    if (!Array.isArray(save.squadRoster)) save.squadRoster = [save.wingSelected, save.wingPartner || 'w1']
    while (save.squadRoster.length <= slot) save.squadRoster.push(save.squadRoster[0])
    save.squadRoster[slot] = id
    save.squadRoster = nukeLimitedRoster(save.squadRoster, WINGMAN_DEFS.map(d => d.id).filter(n => save.wingUnlocked[n]))
    if (slot === 0) save.wingSelected = id
    storeSave(save)
    this.setData({ editingSlot: -1 })
    this.refresh()
  },

  // 编队规模 2~10 循环切换（v11 扩展；roster 不足时按 0 号机武器补齐）
  onSquadSizeCycle() {
    const save = loadSave()
    const cur = Math.max(2, Math.min(10, Math.round(save.squadSize || 2)))
    save.squadSize = cur >= 10 ? 2 : cur + 1
    if (!Array.isArray(save.squadRoster) || !save.squadRoster.length) {
      save.squadRoster = [save.wingSelected, save.wingPartner || save.wingSelected]
    }
    while (save.squadRoster.length < save.squadSize) save.squadRoster.push(save.squadRoster[0])
    save.squadRoster = nukeLimitedRoster(save.squadRoster.slice(0, save.squadSize), WINGMAN_DEFS.map(d => d.id).filter(n => save.wingUnlocked[n]))
    storeSave(save)
    this.refresh()
  },

  // 重置金钱（2026-09-09 用户功能）：全部升级退款（各轨升级历史投入总和，与升级消费账单
  // 逐级一致）返还当前生效钱包（爽玩模式 → cheatCoins），全部升级等级归 1。
  // 副武器解锁/关卡进度是进度不是可退款消费，保留不动。
  onResetUpgrades() {
    const save = loadSave()
    const refund = refundUpgradeValue(save)
    if (refund <= 0) {
      wx.showToast({ title: '当前没有可返还的升级', icon: 'none' })
      return
    }
    wx.showModal({
      title: '重置金钱',
      content: `将返还全部升级已花费的 ${fmtNum(refund)} 金币，并把火力/射速/生命/副武器等级重置为 1。确认继续？`,
      confirmColor: '#ff6b6b',
      success: res => {
        if (!res.confirm) return
        applyRefundUpgrades(save)
        storeSave(save)
        this.refresh()
        wx.showToast({ title: `已返还 ${fmtNum(refund)} 金币`, icon: 'none' })
      },
    })
  },

  onStart() {
    wx.navigateTo({ url: '/pages/game/game' })
  },
})
