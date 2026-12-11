import { expect, test } from './fixtures'
import { chooseFutureDrafts } from './fixtures'
import { mkdir, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'

type CampaignSnapshot = {
  tick: number
  score: number
  wave: number
  remaining: number
  activeEnemies: number
  plannedRemaining: number
  hitPoints: number
  shield: number
  runMode: string
  engineStatus: string
  draftOpen: boolean
  draftChoices: number
  wasm: {
    tick: number
    modeCode: number
    level: number
    liveViruses: number
    spawnQueue: number
    deferredQueue: number
    inFlight: number
    budgetWave: number
    remainingWaveBudget: number
    remainingPlannedEnemies: number
    remainingThreatBudget: number
    replayActive: boolean
    replayErrorTick: number
    replayComplete: boolean
  } | null
}

type CampaignWaveTransition = {
  tick: number
  score: number
  wave: number
  remaining: number
  activeEnemies: number
  plannedRemaining: number
  liveViruses: number
  spawnQueue: number
  deferredQueue: number
  inFlight: number
  remainingPlannedEnemies: number
  modeCode: number
  replayActive: boolean
  runMode: string
  engineStatus: string
}

test('a solo campaign records every wave, keeps spawning, and completes without stalling', async ({ page }) => {
  test.skip(test.info().project.name === 'mobile-chromium', 'The campaign soak runs in desktop Chromium.')
  test.setTimeout(300_000)
  const browserErrors: string[] = []
  page.on('pageerror', error => browserErrors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') browserErrors.push(message.text())
  })

  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.beginner-coach.v1', 'done')
    localStorage.setItem('starsweep.v3.slot.1', JSON.stringify({
      schema: 3,
      slot: 1,
      level: 1,
      credits: 0,
      creditsExact: '0',
      progression: { mainPower: 120, mainRate: 120, wingPower: 120, wingRate: 36 },
      techMask: 0,
      prestige: 0,
      starCoreShards: '0',
      campaignCompleted: false,
      achievements: '0',
      encyclopedia: '0',
      legacy: {},
    }))
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      mode: 'campaign',
      level: 1,
      seed: 741_923,
      squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }],
    }))

    // Keep the real Rust/WASM simulation running at roughly one game tick per
    // rendered frame. This leaves each short authored wave visible to the HUD.
    let accelerateCombat = false
    let virtualTime = performance.now()
    const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window)
    const nativeCancelAnimationFrame = window.cancelAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => {
      if (!accelerateCombat) return nativeRequestAnimationFrame(callback)
      return window.setTimeout(() => {
        // WASM startup is asynchronous after the Start click, so its first
        // beginLoop() timestamp can be later than the capture-phase click.
        // Rebase each virtual RAF timestamp to the browser clock before
        // advancing it; otherwise the first elapsed values are negative and
        // the fixed-step simulation never gets a tick.
        virtualTime = Math.max(virtualTime, performance.now()) + 16.667
        callback(virtualTime)
      }, 16)
    }
    window.cancelAnimationFrame = handle => {
      window.clearTimeout(handle)
      nativeCancelAnimationFrame(handle)
    }
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
      // The first accelerated RAF rebases against beginLoop() after WASM setup.
      virtualTime = performance.now()
      accelerateCombat = true
      const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')
      if (!canvas) return
      const startedAt = performance.now()
      window.setInterval(() => {
        const bounds = canvas.getBoundingClientRect()
        const phase = (performance.now() - startedAt) / 3_500
        canvas.dispatchEvent(new PointerEvent('pointermove', {
          bubbles: true,
          pointerType: 'mouse',
          clientX: bounds.left + bounds.width * (0.5 + 0.28 * Math.sin(phase)),
          clientY: bounds.top + bounds.height * (0.65 + 0.14 * Math.sin(phase * 0.63 + 1)),
        }))
      }, 120)
    }, true)
  })

  await page.goto('/?campaign-soak-debug=1')
  await installCampaignWaveRecorder(page)
  const start = page.getByRole('button', { name: /开始出击|开始玩/ })
  await expect(start).toBeVisible()
  await start.click()
  await chooseFutureDrafts(page)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })

  // With strong test upgrades, the real simulation can advance from wave 1
  // through several short authored waves before Playwright gets its next
  // browser round trip. The per-tick recorder is the source of truth for the
  // opening wave; asserting the current DOM is still wave 1 here was racy and
  // made a successfully progressing campaign look like a startup failure.
  const opening = (await readCampaignWaveTransitions(page))[0]
  expect(opening, 'the recorder must observe the first campaign wave').toBeDefined()
  expect(opening?.wave).toBe(1)
  expect(opening?.runMode).toBe('campaign')
  expect(opening?.modeCode, 'the engine must start a campaign run').toBe(0)
  expect(opening?.replayActive, 'campaign start must not enter replay playback').toBe(false)
  const current = await readCampaignSnapshot(page)
  expect(current.runMode).toBe('campaign')
  expect(current.wasm, 'the Rust campaign diagnostic snapshot must be available').not.toBeNull()
  expect(current.wasm?.modeCode).toBe(0)
  expect(current.wasm?.replayActive).toBe(false)
  await expect(page.locator('#stageWelcomeOverlay')).toBeHidden()
  await expect(page.locator('#hudWave')).toBeVisible()
  await expect(page.locator('#hudRemaining')).toBeVisible()
  expect(current.draftOpen, 'the campaign combat screenshot must not be covered by an upgrade draft').toBe(false)
  expect(current.wave, 'the campaign combat screenshot must show an in-progress wave').toBeLessThan(6)
  expect(
    current.activeEnemies + current.plannedRemaining + (current.wasm?.liveViruses ?? 0)
      + (current.wasm?.spawnQueue ?? 0) + (current.wasm?.deferredQueue ?? 0)
      + (current.wasm?.inFlight ?? 0) + (current.wasm?.remainingPlannedEnemies ?? 0),
    'the campaign combat screenshot must include live or scheduled enemies',
  ).toBeGreaterThan(0)
  const combatScreenshot = await page.locator('.viewport').screenshot()
  const combatScreenshotPath = test.info().outputPath('campaign-live-combat-viewport.png')
  await writeFile(combatScreenshotPath, combatScreenshot)
  await test.info().attach('campaign-live-combat-viewport.png', {
    path: combatScreenshotPath,
    contentType: 'image/png',
  })
  const completedSnapshot = await waitForCampaignCompletion(page, 90_000)
  const waveTransitions = await readCampaignWaveTransitions(page)
  expect(
    waveTransitions.map(boundary => boundary.wave),
    'page-side mutation recording must capture every authored wave boundary, even between Playwright polls',
  ).toEqual([1, 2, 3, 4, 5, 6])

  let previousBoundary = opening!
  for (const boundary of waveTransitions.slice(1)) {
    expect(boundary.tick, `tick at wave ${boundary.wave}`).toBeGreaterThan(previousBoundary.tick)
    expect(boundary.score, `score must advance while clearing wave ${boundary.wave - 1}`).toBeGreaterThan(previousBoundary.score)
    expect(boundary.modeCode, `wave ${boundary.wave} must remain in campaign mode`).toBe(0)
    expect(boundary.replayActive, `wave ${boundary.wave} must not be replay playback`).toBe(false)
    // Waves 2–5 are intermediate entries and must expose active or scheduled
    // work. Wave 6 is the campaign terminal counter and can be observed after
    // its last enemy has already been cleared, so completion is its proof.
    if (boundary.wave < 6) {
      expect(
        boundary.activeEnemies + boundary.plannedRemaining + boundary.liveViruses + boundary.spawnQueue
          + boundary.deferredQueue + boundary.inFlight + boundary.remainingPlannedEnemies,
        `wave ${boundary.wave} must have live enemies or scheduled spawns when its HUD counter appears`,
      ).toBeGreaterThan(0)
    }
    previousBoundary = { ...previousBoundary, ...boundary, wasm: previousBoundary.wasm }
  }

  expect(completedSnapshot.wave).toBe(6)
  expect(completedSnapshot.engineStatus).toContain('战役通关')
  expect(completedSnapshot.wasm?.modeCode).toBe(0)
  expect(completedSnapshot.wasm?.replayActive).toBe(false)
  expect(completedSnapshot.tick).toBeGreaterThan(previousBoundary.tick)
  expect(completedSnapshot.score).toBeGreaterThanOrEqual(previousBoundary.score)

  const journey = [opening!, ...waveTransitions.slice(1), completedSnapshot]
  expect(journey.every(snapshot => snapshot.runMode === 'campaign')).toBe(true)
  expect(journey.every((snapshot, index) => index === 0 || snapshot.wave >= journey[index - 1]!.wave)).toBe(true)
  const journeyPath = test.info().outputPath('campaign-journey.json')
  await mkdir(dirname(journeyPath), { recursive: true })
  await writeFile(journeyPath, JSON.stringify(journey, null, 2))
  await test.info().attach('campaign-journey.json', { path: journeyPath, contentType: 'application/json' })
  const completionScreenshot = await page.screenshot({ fullPage: true })
  const completionPath = test.info().outputPath('campaign-completed.png')
  await writeFile(completionPath, completionScreenshot)
  await test.info().attach('campaign-completed.png', { path: completionPath, contentType: 'image/png' })
  expect(browserErrors, 'browser console and page errors').toEqual([])
})

async function installCampaignWaveRecorder(page: import('@playwright/test').Page): Promise<void> {
  await page.evaluate(() => {
    type Boundary = {
      tick: number
      score: number
      wave: number
      remaining: number
      activeEnemies: number
      plannedRemaining: number
      liveViruses: number
      spawnQueue: number
      deferredQueue: number
      inFlight: number
      remainingPlannedEnemies: number
      modeCode: number
      replayActive: boolean
      runMode: string
      engineStatus: string
    }
    const readBoundary = (): Boundary => {
      const numberFrom = (selector: string, fallback = 0) => {
        const text = document.querySelector(selector)?.textContent ?? ''
        const parsed = Number(text.replace(/[^0-9]/g, ''))
        return Number.isFinite(parsed) ? parsed : fallback
      }
      const wasm = (window as typeof window & { __campaignSoakSnapshot?: () => number[] }).__campaignSoakSnapshot?.()
      const remaining = numberFrom('#hudRemaining')
      return {
        tick: Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0),
        score: numberFrom('#hudScore'),
        wave: numberFrom('#hudWave', 1) || 1,
        remaining,
        activeEnemies: remaining,
        plannedRemaining: numberFrom('#hudPlannedRemaining'),
        liveViruses: wasm?.[3] ?? 0,
        spawnQueue: wasm?.[4] ?? 0,
        deferredQueue: wasm?.[5] ?? 0,
        inFlight: wasm?.[6] ?? 0,
        remainingPlannedEnemies: wasm?.[9] ?? 0,
      modeCode: wasm?.[1] ?? -1,
      replayActive: (wasm?.[11] ?? 0) !== 0,
        runMode: document.querySelector<HTMLSelectElement>('#runMode')?.value ?? 'unknown',
        engineStatus: (document.querySelector('#status')?.textContent ?? '').trim(),
      }
    }

    const history: Boundary[] = []
    const captureBoundary = () => {
      const latest = readBoundary()
      const previous = history[history.length - 1]
      // Begin with the first live fixed-step sample, not the title screen's
      // placeholder wave number. That also proves the run mode is campaign
      // before a fast test loadout can reach a later wave.
      if (!previous || latest.wave !== previous.wave || latest.modeCode !== previous.modeCode) history.push(latest)
    }
    // main.ts calls this from the fixed-step loop, after HUD telemetry has
    // been refreshed for that tick. A MutationObserver can run only after a
    // whole animation frame and miss intermediate wave values when one frame
    // catches up more than one simulation tick.
    Object.assign(window, {
      __campaignWaveTransitions: history,
      __campaignSoakOnTick: captureBoundary,
    })
  })
}

async function readCampaignWaveTransitions(page: import('@playwright/test').Page): Promise<CampaignWaveTransition[]> {
  return page.evaluate(() => {
    return (window as typeof window & { __campaignWaveTransitions?: CampaignWaveTransition[] }).__campaignWaveTransitions ?? []
  })
}

async function waitForCampaignCompletion(
  page: import('@playwright/test').Page,
  timeout: number,
): Promise<CampaignSnapshot> {
  let latestSnapshot = await readCampaignSnapshot(page)
  let previousTick = latestSnapshot.tick
  let previousScore = latestSnapshot.score
  let previousWave = latestSnapshot.wave
  let lastTickAdvanceAt = Date.now()
  let lastCombatEvidenceTick = latestSnapshot.tick
  const deadline = Date.now() + timeout

  while (Date.now() < deadline) {
    await page.waitForTimeout(100)
    latestSnapshot = await readCampaignSnapshot(page)
    if (latestSnapshot.engineStatus.includes('战役通关')) return latestSnapshot

    expect(latestSnapshot.score, 'campaign score must never decrease').toBeGreaterThanOrEqual(previousScore)
    expect(latestSnapshot.wave, 'campaign wave must never go backwards').toBeGreaterThanOrEqual(previousWave)
    if (latestSnapshot.tick > previousTick) lastTickAdvanceAt = Date.now()
    if (latestSnapshot.wave > previousWave || latestSnapshot.score > previousScore) {
      lastCombatEvidenceTick = latestSnapshot.tick
    }

    if (!latestSnapshot.draftOpen) {
      expect(
        Date.now() - lastTickAdvanceAt,
        `campaign simulation stalled at tick ${latestSnapshot.tick}: ${JSON.stringify(latestSnapshot)}`,
      ).toBeLessThanOrEqual(3_000)
      expect(
        latestSnapshot.tick - lastCombatEvidenceTick,
        `campaign showed no active enemies, scheduled spawns, or score progress for 360 ticks: ${JSON.stringify(latestSnapshot)}`,
      ).toBeLessThanOrEqual(360)
      const wasm = latestSnapshot.wasm
      if (
        latestSnapshot.activeEnemies + latestSnapshot.plannedRemaining + (wasm?.liveViruses ?? 0)
        + (wasm?.spawnQueue ?? 0) + (wasm?.deferredQueue ?? 0) + (wasm?.inFlight ?? 0)
        + (wasm?.remainingPlannedEnemies ?? 0) > 0
      ) lastCombatEvidenceTick = latestSnapshot.tick
    }

    previousTick = latestSnapshot.tick
    previousScore = latestSnapshot.score
    previousWave = latestSnapshot.wave
  }

  const outputPath = test.info().outputPath('campaign-completion-timeout.json')
  await mkdir(dirname(outputPath), { recursive: true })
  await writeFile(outputPath, JSON.stringify({ latestSnapshot, transitions: await readCampaignWaveTransitions(page) }, null, 2))
  await test.info().attach('campaign-completion-timeout.json', { path: outputPath, contentType: 'application/json' })
  const screenshot = await page.screenshot({ fullPage: true, timeout: 10_000 }).catch(() => null)
  if (screenshot) {
    const screenshotPath = test.info().outputPath('campaign-completion-timeout.png')
    await writeFile(screenshotPath, screenshot)
    await test.info().attach('campaign-completion-timeout.png', { path: screenshotPath, contentType: 'image/png' })
  }
  throw new Error(`Campaign did not complete within ${timeout}ms. Latest state: ${JSON.stringify(latestSnapshot)}`)
}

async function readCampaignSnapshot(page: import('@playwright/test').Page): Promise<CampaignSnapshot> {
  return page.evaluate(() => {
    const numberFrom = (selector: string, fallback = 0) => {
      const text = document.querySelector(selector)?.textContent ?? ''
      const parsed = Number(text.replace(/[^0-9]/g, ''))
      return Number.isFinite(parsed) ? parsed : fallback
    }
    const tick = Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0)
    const score = numberFrom('#hudScore')
    const wave = numberFrom('#hudWave', 1) || 1
    const remaining = numberFrom('#hudRemaining')
    const plannedRemaining = numberFrom('#hudPlannedRemaining')
    const hitPoints = numberFrom('#hudHp')
    const shield = numberFrom('#hudShield')
    const runMode = document.querySelector<HTMLSelectElement>('#runMode')?.value ?? 'unknown'
    const engineStatus = (document.querySelector('#status')?.textContent ?? '').trim()
    const draft = document.querySelector<HTMLDialogElement>('#roguelikeDraft')
    const wasm = (window as typeof window & { __campaignSoakSnapshot?: () => number[] }).__campaignSoakSnapshot?.()
    return {
      tick,
      score,
      wave,
      remaining,
      activeEnemies: remaining,
      plannedRemaining,
      hitPoints,
      shield,
      runMode,
      engineStatus,
      draftOpen: draft?.open ?? false,
      draftChoices: draft?.querySelectorAll('[data-draft-choice]').length ?? 0,
      wasm: wasm ? {
        tick: wasm[0] ?? 0,
        modeCode: wasm[1] ?? 0,
        level: wasm[2] ?? 0,
        liveViruses: wasm[3] ?? 0,
        spawnQueue: wasm[4] ?? 0,
        deferredQueue: wasm[5] ?? 0,
        inFlight: wasm[6] ?? 0,
        budgetWave: wasm[7] ?? 0,
        remainingWaveBudget: wasm[8] ?? 0,
        remainingPlannedEnemies: wasm[9] ?? 0,
        remainingThreatBudget: wasm[10] ?? 0,
        replayActive: (wasm[11] ?? 0) !== 0,
        replayErrorTick: wasm[12] ?? 0,
        replayComplete: (wasm[13] ?? 0) !== 0,
      } : null,
    }
  })
}
