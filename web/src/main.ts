import {
  UPGRADE_MAX,
  WING_RATE_FULL,
  WING_TRACK_MAX,
  cheatWalletSize,
  lifeCost,
  playerStats,
  upgradeCost,
  wingRateTrackCost,
  wingTrackCost,
  wingTracksOf,
} from '@game/config'
import { fmtNum } from '@game/format'
import { MAX_LEVEL } from '@game/levels'
import { ENCYCLOPEDIA_ORDER } from '@game/encyclopedia'
import { WINGMAN_DEFS } from '@game/wingmen'
import {
  applyRefundUpgrades,
  getCurrentSlot,
  loadSave,
  resetSlot,
  setCurrentSlot,
  storeSave,
} from '@game/save'
import { EndResult, GameWorld } from '@game/world'
import type { WingmanDef } from '@game/wingmen'
import type { EncyclopediaEntry } from '@game/encyclopedia'
import { audio } from '@game/audio'
import { clearLeaderboard, computeRunScore, loadLeaderboard, recordLeaderboard } from './leaderboard'

type BattleState = 'idle' | 'playing' | 'paused' | 'won' | 'lost'

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T

const canvas = $<HTMLCanvasElement>('gameCanvas')
const canvasFrame = $<HTMLDivElement>('canvasFrame')
const overlayPanel = $<HTMLDivElement>('overlayPanel')
const overlayTitle = $<HTMLHeadingElement>('overlayTitle')
const overlayDesc = $<HTMLParagraphElement>('overlayDesc')
const overlayMetrics = $<HTMLDivElement>('overlayMetrics')
const overlayBtns = $<HTMLDivElement>('overlayBtns')

const stageTitle = $<HTMLDivElement>('stageTitle')
const btnLaunch = $<HTMLButtonElement>('btnLaunch')
const btnPause = $<HTMLButtonElement>('btnPause')
const btnAbort = $<HTMLButtonElement>('btnAbort')

const hudLevel = $<HTMLElement>('hudLevel')
const hudCoins = $<HTMLElement>('hudCoins')
const hudHighScore = $<HTMLElement>('hudHighScore')
const mainSummary = $<HTMLElement>('mainSummary')
const activeWingLabel = $<HTMLElement>('activeWingLabel')

const lvPower = $<HTMLElement>('lvPower')
const lvRate = $<HTMLElement>('lvRate')
const lvLife = $<HTMLElement>('lvLife')
const lvWingPower = $<HTMLElement>('lvWingPower')
const lvWingRate = $<HTMLElement>('lvWingRate')

const btnUpPower = $<HTMLButtonElement>('btnUpPower')
const btnUpRate = $<HTMLButtonElement>('btnUpRate')
const btnUpLife = $<HTMLButtonElement>('btnUpLife')
const btnUpWPower = $<HTMLButtonElement>('btnUpWPower')
const btnUpWRate = $<HTMLButtonElement>('btnUpWRate')

const chkAutopilot = $<HTMLInputElement>('chkAutopilot')
const chkCoop = $<HTMLInputElement>('chkCoop')
const chkAutoNext = $<HTMLInputElement>('chkAutoNext')
const chkMuted = $<HTMLInputElement>('chkMuted')
const chkCheat = $<HTMLInputElement>('chkCheat')

const weaponGrid = $<HTMLDivElement>('weaponGrid')
const wingUnlockMeta = $<HTMLElement>('wingUnlockMeta')
const encyGrid = $<HTMLDivElement>('encyGrid')
const encyUnlockMeta = $<HTMLElement>('encyUnlockMeta')
const scoreList = $<HTMLOListElement>('scoreList')

let batch = 1
let battleState: BattleState = 'idle'
let world: GameWorld | null = null
let runLevel = 1
let dragging = false

const pressedKeys = new Set<string>()
let keyLoopId = 0

function totalKills(result: EndResult): number {
  let kills = 0
  for (const stat of Object.values(result.metrics.bySource) as Array<{ kills: number } | undefined>) {
    if (stat) kills += stat.kills
  }
  return kills
}

function syncUnlockedWings(): ReturnType<typeof loadSave> {
  const save = loadSave()
  let changed = false
  for (const def of WINGMAN_DEFS) {
    if (!save.wingUnlocked[def.id] && save.level >= def.unlockLevel) {
      save.wingUnlocked[def.id] = true
      changed = true
    }
  }
  if (changed) storeSave(save)
  return save
}

function batchCost(cur: number, max: number, costOf: (lv: number) => number): string {
  let total = 0
  const steps = Math.min(batch, max - cur)
  for (let i = 0; i < steps; i++) total += costOf(cur + i)
  return steps > 0 ? fmtNum(total) : '已满'
}

function renderScores(): void {
  const scores = loadLeaderboard()
  hudHighScore.textContent = scores.length ? fmtNum(scores[0].score) : '0'
  scoreList.innerHTML = ''
  if (!scores.length) {
    const li = document.createElement('li')
    li.className = 'score-empty'
    li.textContent = '暂无出击记录，点击「开始战斗」立即挑战！'
    scoreList.appendChild(li)
    return
  }
  scores.forEach((entry, idx) => {
    const li = document.createElement('li')
    li.className = 'score-row'
    const left = document.createElement('span')
    left.textContent = `#${idx + 1} · L${entry.level} ${entry.win ? '通关' : '阵亡'} · ${entry.weapon}`
    const right = document.createElement('strong')
    right.style.color = '#5ef2e0'
    right.textContent = `${fmtNum(entry.score)} 分`
    li.appendChild(left)
    li.appendChild(right)
    scoreList.appendChild(li)
  })
}

function renderUI(): void {
  const save = syncUnlockedWings()
  const stats = playerStats(save)
  const tracks = wingTracksOf(save, save.wingSelected)
  const wallet = save.cheat ? save.cheatCoins : save.coins

  hudLevel.textContent = save.level > MAX_LEVEL ? `L${save.level} (无尽)` : `L${save.level} / ${MAX_LEVEL}`
  hudCoins.textContent = fmtNum(wallet)
  mainSummary.textContent = `伤害 ${fmtNum(stats.damage)} · 射速 ${Math.round(stats.interval)}ms · ${stats.bullets} 发`

  lvPower.textContent = `Lv.${save.power}`
  lvRate.textContent = `Lv.${save.rate}`
  lvLife.textContent = `${save.life}`
  lvWingPower.textContent = `Lv.${tracks.dmg}`
  lvWingRate.textContent = `Lv.${tracks.rate}`

  btnUpPower.disabled = save.power >= UPGRADE_MAX.power
  btnUpPower.textContent = btnUpPower.disabled ? '已满级' : `×${batch} · ${batchCost(save.power, UPGRADE_MAX.power, lv => upgradeCost('power', lv))}`
  btnUpRate.disabled = save.rate >= UPGRADE_MAX.rate
  btnUpRate.textContent = btnUpRate.disabled ? '已满级' : `×${batch} · ${batchCost(save.rate, UPGRADE_MAX.rate, lv => upgradeCost('rate', lv))}`
  btnUpLife.disabled = save.life >= UPGRADE_MAX.life
  btnUpLife.textContent = btnUpLife.disabled ? '已满级' : `${fmtNum(lifeCost(save.life))}`
  btnUpWPower.disabled = tracks.dmg >= WING_TRACK_MAX
  btnUpWPower.textContent = btnUpWPower.disabled ? '已满级' : `×${batch} · ${batchCost(tracks.dmg, WING_TRACK_MAX, wingTrackCost)}`
  btnUpWRate.disabled = tracks.rate >= WING_RATE_FULL
  btnUpWRate.textContent = btnUpWRate.disabled ? '已满级' : `×${batch} · ${batchCost(tracks.rate, WING_RATE_FULL, wingRateTrackCost)}`

  chkAutopilot.checked = save.autopilot
  chkCoop.checked = save.coop
  chkAutoNext.checked = save.autoNext
  chkMuted.checked = save.muted
  chkCheat.checked = save.cheat
  audio.setMuted(save.muted)

  const currentSlot = getCurrentSlot()
  document.querySelectorAll('#slotGroup .chip').forEach(el => {
    const slot = Number((el as HTMLElement).dataset.slot)
    el.classList.toggle('active', slot === currentSlot)
  })

  const selectedDef = WINGMAN_DEFS.find((d: WingmanDef) => d.id === save.wingSelected)
  const unlockedCount = WINGMAN_DEFS.filter((d: WingmanDef) => save.wingUnlocked[d.id]).length
  activeWingLabel.textContent = unlockedCount > 0 && selectedDef ? `当前：${selectedDef.name}` : '第 10 关解锁首把'
  wingUnlockMeta.textContent = `已解锁 ${unlockedCount} / ${WINGMAN_DEFS.length}`

  weaponGrid.innerHTML = ''
  const sorted = WINGMAN_DEFS.slice().sort((a: WingmanDef, b: WingmanDef) => a.unlockLevel - b.unlockLevel)
  sorted.forEach((def: WingmanDef) => {
    const unlocked = !!save.wingUnlocked[def.id]
    const selected = unlocked && save.wingSelected === def.id
    const card = document.createElement('div')
    card.className = `weapon-card${selected ? ' selected' : ''}${unlocked ? '' : ' locked'}`
    card.innerHTML = `
      <h3><span style="color:${def.color}">${def.name}</span><span>${unlocked ? (selected ? '出战中' : '可用') : `L${def.unlockLevel}`}</span></h3>
      <p>${def.desc}</p>
    `
    if (unlocked) {
      card.addEventListener('click', () => {
        const latest = loadSave()
        latest.wingSelected = def.id
        if (!latest.squadRoster || !latest.squadRoster.length) latest.squadRoster = [def.id, latest.wingPartner || 'w2']
        else latest.squadRoster[0] = def.id
        storeSave(latest)
        audio.unlock()
        audio.play('upgrade')
        renderUI()
      })
    }
    weaponGrid.appendChild(card)
  })

  const encyUnlocked = ENCYCLOPEDIA_ORDER.filter((it: EncyclopediaEntry) => save.level >= it.unlockL).length
  encyUnlockMeta.textContent = `已收录 ${encyUnlocked} / ${ENCYCLOPEDIA_ORDER.length}`
  encyGrid.innerHTML = ''
  ENCYCLOPEDIA_ORDER.forEach((item: EncyclopediaEntry) => {
    const unlocked = save.level >= item.unlockL
    const card = document.createElement('div')
    card.className = `ency-card${unlocked ? '' : ' locked'}`
    card.innerHTML = `
      <h3><span style="color:${unlocked ? item.color : '#8b95b6'}">${unlocked ? item.name : '未解密病毒'}</span><span>T${item.threat}</span></h3>
      <p>${unlocked ? item.tagline : `通关至第 ${item.unlockL} 关解锁`}</p>
    `
    encyGrid.appendChild(card)
  })

  if (battleState === 'idle') {
    stageTitle.textContent = `待命出击 · 第 ${save.level} 关`
    overlayTitle.textContent = `第 ${save.level} 关 · 准备出击`
    const startBtn = document.getElementById('btnOverlayStart')
    if (startBtn) startBtn.textContent = `出击第 ${save.level} 关`
  }

  btnLaunch.disabled = battleState === 'playing'
  btnPause.disabled = battleState !== 'playing' && battleState !== 'paused'
  btnPause.textContent = battleState === 'paused' ? '继续' : '暂停'
  btnAbort.disabled = battleState !== 'playing' && battleState !== 'paused'

  renderScores()
}

function showOverlay(
  title: string,
  desc: string,
  metrics: string[],
  buttons: Array<{ label: string; cls: string; onClick: () => void }>,
): void {
  overlayPanel.classList.remove('hidden')
  overlayTitle.textContent = title
  overlayDesc.textContent = desc
  overlayMetrics.innerHTML = metrics.map(m => `<div>${m}</div>`).join('')
  overlayBtns.innerHTML = ''
  for (const b of buttons) {
    const btn = document.createElement('button')
    btn.type = 'button'
    btn.className = b.cls
    btn.textContent = b.label
    btn.addEventListener('click', b.onClick)
    overlayBtns.appendChild(btn)
  }
}

function hideOverlay(): void {
  overlayPanel.classList.add('hidden')
}

function measureCanvas(): { width: number; height: number; ctx: CanvasRenderingContext2D } {
  const rect = canvasFrame.getBoundingClientRect()
  const width = Math.max(320, Math.round(rect.width || 420))
  const height = Math.max(520, Math.round(rect.height || 700))
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  canvas.width = Math.round(width * dpr)
  canvas.height = Math.round(height * dpr)
  const ctx = canvas.getContext('2d')!
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  return { width, height, ctx }
}

function stopKeyboardDriver(): void {
  if (keyLoopId) {
    cancelAnimationFrame(keyLoopId)
    keyLoopId = 0
  }
}

function startKeyboardDriver(): void {
  stopKeyboardDriver()
  let last = performance.now()
  const tick = (now: number) => {
    const dt = Math.min(0.05, Math.max(0, (now - last) / 1000))
    last = now
    if (world && battleState === 'playing' && pressedKeys.size > 0) {
      let dx = 0
      let dy = 0
      if (pressedKeys.has('ArrowLeft') || pressedKeys.has('KeyA')) dx -= 1
      if (pressedKeys.has('ArrowRight') || pressedKeys.has('KeyD')) dx += 1
      if (pressedKeys.has('ArrowUp') || pressedKeys.has('KeyW')) dy -= 1
      if (pressedKeys.has('ArrowDown') || pressedKeys.has('KeyS')) dy += 1
      if (dx !== 0 || dy !== 0) {
        const len = Math.hypot(dx, dy) || 1
        const speed = 420
        world.setTouch(world.tx + (dx / len) * speed * dt, world.ty + (dy / len) * speed * dt)
      }
    }
    keyLoopId = requestAnimationFrame(tick)
  }
  keyLoopId = requestAnimationFrame(tick)
}

function startBattle(targetLevel?: number): void {
  audio.unlock()
  if (world) {
    world.destroy()
    world = null
  }
  const save = syncUnlockedWings()
  runLevel = targetLevel ?? save.level
  const { width, height, ctx } = measureCanvas()
  battleState = 'playing'
  hideOverlay()
  stageTitle.textContent = `作战中 · 第 ${runLevel} 关`

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const canvasAdapter: any = Object.assign(canvas, {
    requestAnimationFrame: (cb: FrameRequestCallback) => window.requestAnimationFrame(cb),
    cancelAnimationFrame: (id: number) => window.cancelAnimationFrame(id),
  })

  world = new GameWorld(canvasAdapter, ctx, width, height, runLevel, save, {
    onPauseRequest: () => togglePause(),
    onEnd: (result: EndResult) => handleBattleEnd(result),
  }, 14)

  world.start()
  startKeyboardDriver()
  renderUI()
}

function handleBattleEnd(result: EndResult): void {
  stopKeyboardDriver()
  audio.play(result.win ? 'win' : 'lose')
  const save = loadSave()
  save.coins += result.coins + result.bonus
  if (result.win && runLevel === save.level) {
    save.level += 1
  }
  storeSave(save)

  const kills = totalKills(result)
  const score = computeRunScore(runLevel, result.coins, result.bonus, kills, result.win)
  const wingDef = WINGMAN_DEFS.find((d: WingmanDef) => d.id === save.wingSelected)
  recordLeaderboard({
    score,
    level: runLevel,
    coins: result.coins + result.bonus,
    win: result.win,
    weapon: wingDef ? wingDef.name : '主炮',
    durationSec: Math.round((world?.now || 0) / 100) / 10,
  })

  if (result.win && save.autoNext) {
    renderUI()
    startBattle(runLevel + 1)
    return
  }

  battleState = result.win ? 'won' : 'lost'
  stageTitle.textContent = result.win ? `第 ${runLevel} 关 · 清剿完成` : `第 ${runLevel} 关 · 战机损毁`

  const nextLevel = result.win ? runLevel + 1 : runLevel
  showOverlay(
    result.win ? '清剿成功' : '战机被毁',
    result.win ? '深空威胁已清除，战利品已入库。' : '火力或走位不足，升级战机后再次挑战！',
    [
      `本局积分：${fmtNum(score)}`,
      `击杀敌机：${kills} 只`,
      `获取金币：+${fmtNum(result.coins + result.bonus)}`,
    ],
    [
      {
        label: result.win ? `出击第 ${nextLevel} 关` : `重打第 ${runLevel} 关`,
        cls: 'btn-primary large',
        onClick: () => startBattle(nextLevel),
      },
      {
        label: '返回战机整备',
        cls: 'btn-ghost',
        onClick: () => {
          battleState = 'idle'
          renderUI()
          const s = loadSave()
          showOverlay(
            `第 ${s.level} 关 · 准备出击`,
            '拖拽鼠标/手指或使用方向键控制战机，主武器与副武器全自动开火。',
            [],
            [{ label: `出击第 ${s.level} 关`, cls: 'btn-primary large', onClick: () => startBattle() }],
          )
        },
      },
    ],
  )
  renderUI()
}

function togglePause(): void {
  if (!world) return
  if (battleState === 'playing') {
    world.pause()
    battleState = 'paused'
    stageTitle.textContent = `已暂停 · 第 ${runLevel} 关`
    showOverlay(
      '战斗暂停',
      '可随时继续当前波次或撤退并结算已拾取金币。',
      [],
      [
        {
          label: '继续战斗',
          cls: 'btn-primary large',
          onClick: () => togglePause(),
        },
        {
          label: '撤退并结算金币',
          cls: 'btn-ghost',
          onClick: () => abortBattle(),
        },
      ],
    )
    renderUI()
  } else if (battleState === 'paused') {
    hideOverlay()
    battleState = 'playing'
    stageTitle.textContent = `作战中 · 第 ${runLevel} 关`
    world.resume()
    renderUI()
  }
}

function abortBattle(): void {
  if (!world) return
  const settled = world.settleRunCoins()
  world.destroy()
  world = null
  stopKeyboardDriver()
  if (settled > 0) {
    const save = loadSave()
    save.coins += settled
    storeSave(save)
  }
  battleState = 'idle'
  renderUI()
  const latest = loadSave()
  showOverlay(
    `第 ${latest.level} 关 · 准备出击`,
    settled > 0 ? `已撤退并带回 ${fmtNum(settled)} 金币。` : '已撤退返回整备仓。',
    [],
    [{ label: `出击第 ${latest.level} 关`, cls: 'btn-primary large', onClick: () => startBattle() }],
  )
}

function buyUpgrade(kind: 'power' | 'rate' | 'life' | 'wpower' | 'wrate'): void {
  audio.unlock()
  const save = loadSave()
  const walletKey = save.cheat ? 'cheatCoins' : 'coins'
  const tryPay = (cost: number): boolean => {
    if (save[walletKey] < cost) return false
    save[walletKey] -= cost
    return true
  }
  let bought = 0
  if (kind === 'power' || kind === 'rate') {
    while (bought < batch && save[kind] < UPGRADE_MAX[kind] && tryPay(upgradeCost(kind, save[kind]))) {
      save[kind] += 1
      bought++
    }
  } else if (kind === 'life') {
    if (save.life < UPGRADE_MAX.life && tryPay(lifeCost(save.life))) {
      save.life += 1
      bought++
    }
  } else if (kind === 'wpower') {
    while (bought < batch && save.wingPower < WING_TRACK_MAX && tryPay(wingTrackCost(save.wingPower))) {
      save.wingPower += 1
      bought++
    }
  } else if (kind === 'wrate') {
    while (bought < batch && save.wingRate < WING_RATE_FULL && tryPay(wingRateTrackCost(save.wingRate))) {
      save.wingRate += 1
      bought++
    }
  }
  if (bought > 0) {
    storeSave(save)
    audio.play('upgrade')
  }
  renderUI()
}

function toCanvasCoords(clientX: number, clientY: number): { x: number; y: number } {
  const rect = canvas.getBoundingClientRect()
  const w = world ? world.W : rect.width
  const h = world ? world.H : rect.height
  const x = ((clientX - rect.left) / Math.max(1, rect.width)) * w
  const y = ((clientY - rect.top) / Math.max(1, rect.height)) * h
  return { x, y }
}

canvas.addEventListener('pointerdown', ev => {
  audio.unlock()
  dragging = true
  canvas.setPointerCapture(ev.pointerId)
  if (!world || battleState !== 'playing') return
  const pt = toCanvasCoords(ev.clientX, ev.clientY)
  world.tapAt(pt.x, pt.y)
})

canvas.addEventListener('pointermove', ev => {
  if (!dragging || !world || battleState !== 'playing') return
  const pt = toCanvasCoords(ev.clientX, ev.clientY)
  world.setTouch(pt.x, pt.y)
})

const endDrag = () => { dragging = false }
canvas.addEventListener('pointerup', endDrag)
canvas.addEventListener('pointercancel', endDrag)

window.addEventListener('keydown', ev => {
  if (ev.code === 'Space' && (battleState === 'playing' || battleState === 'paused')) {
    ev.preventDefault()
    togglePause()
    return
  }
  if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'KeyW', 'KeyA', 'KeyS', 'KeyD'].includes(ev.code)) {
    pressedKeys.add(ev.code)
  }
})

window.addEventListener('keyup', ev => {
  pressedKeys.delete(ev.code)
})

document.querySelectorAll('#mobileTabs .tab-btn').forEach(btn => {
  btn.addEventListener('click', () => {
    const tab = (btn as HTMLElement).dataset.tab
    document.querySelectorAll('#mobileTabs .tab-btn').forEach(b => b.classList.toggle('active', b === btn))
    document.querySelectorAll('.tab-panel').forEach(panel => {
      panel.classList.toggle('active', (panel as HTMLElement).dataset.panel === tab)
    })
  })
})

document.querySelectorAll('#batchGroup .chip').forEach(btn => {
  btn.addEventListener('click', () => {
    batch = Number((btn as HTMLElement).dataset.batch) || 1
    document.querySelectorAll('#batchGroup .chip').forEach(b => b.classList.toggle('active', b === btn))
    renderUI()
  })
})

document.querySelectorAll('#slotGroup .chip').forEach(btn => {
  btn.addEventListener('click', () => {
    if (battleState === 'playing') return
    const slot = Number((btn as HTMLElement).dataset.slot) || 1
    setCurrentSlot(slot)
    renderUI()
  })
})

btnUpPower.addEventListener('click', () => buyUpgrade('power'))
btnUpRate.addEventListener('click', () => buyUpgrade('rate'))
btnUpLife.addEventListener('click', () => buyUpgrade('life'))
btnUpWPower.addEventListener('click', () => buyUpgrade('wpower'))
btnUpWRate.addEventListener('click', () => buyUpgrade('wrate'))

chkAutopilot.addEventListener('change', () => {
  const save = loadSave()
  save.autopilot = chkAutopilot.checked
  storeSave(save)
  if (world) world.save.autopilot = save.autopilot
  renderUI()
})

chkCoop.addEventListener('change', () => {
  const save = loadSave()
  save.coop = chkCoop.checked
  storeSave(save)
  renderUI()
})

chkAutoNext.addEventListener('change', () => {
  const save = loadSave()
  save.autoNext = chkAutoNext.checked
  storeSave(save)
  renderUI()
})

chkMuted.addEventListener('change', () => {
  const save = loadSave()
  save.muted = chkMuted.checked
  storeSave(save)
  audio.setMuted(save.muted)
  renderUI()
})

chkCheat.addEventListener('change', () => {
  const save = loadSave()
  save.cheat = chkCheat.checked
  if (save.cheat && save.cheatCoins <= 0) save.cheatCoins = cheatWalletSize()
  storeSave(save)
  renderUI()
})

$<HTMLButtonElement>('btnRefund').addEventListener('click', () => {
  const save = loadSave()
  applyRefundUpgrades(save)
  storeSave(save)
  audio.play('upgrade')
  renderUI()
})

$<HTMLButtonElement>('btnResetSlot').addEventListener('click', () => {
  if (battleState === 'playing') return
  resetSlot(getCurrentSlot())
  renderUI()
})

$<HTMLButtonElement>('btnClearScores').addEventListener('click', () => {
  clearLeaderboard()
  renderScores()
})

btnLaunch.addEventListener('click', () => startBattle())
btnPause.addEventListener('click', () => togglePause())
btnAbort.addEventListener('click', () => abortBattle())
$<HTMLButtonElement>('btnOverlayStart').addEventListener('click', () => startBattle())

window.addEventListener('resize', () => {
  if (!world) return
  const { width, height, ctx } = measureCanvas()
  world.W = width
  world.H = height
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  world.rebind(canvas as any, ctx)
  if (battleState === 'playing') world.resume()
})

renderUI()
