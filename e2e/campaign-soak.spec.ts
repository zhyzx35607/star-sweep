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
  rafCallbacks: number
  rafPending: number
  rafLastDurationMs: number
  rafMaxDurationMs: number
  rafLastError: string
  pageHeartbeat: number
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

test('a solo campaign keeps spawning, advances waves, and stays readable through extended w1 combat', async ({ page }) => {
  test.skip(test.info().project.name === 'mobile-chromium', 'The long combat soak runs in desktop Chromium.')
  test.setTimeout(300_000)
  const browserErrors: string[] = []
  page.on('pageerror', error => browserErrors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') browserErrors.push(message.text())
  })

  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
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

    // Keep the real Rust/WASM simulation and renderer running while advancing
    // its requestAnimationFrame clock at six game ticks per rendered frame.
    // This lets the soak reach the previously reported 7,774-tick failure in
    // a practical CI interval without changing game state or bypassing WASM.
    let accelerateCombat = false
    let virtualTime = performance.now()
    const diagnostics = {
      rafCallbacks: 0,
      rafPending: 0,
      rafLastDurationMs: 0,
      rafMaxDurationMs: 0,
      rafLastError: '',
      pageHeartbeat: 0,
    }
    Object.assign(window, { __campaignSoakDiagnostics: diagnostics })
    window.setInterval(() => { diagnostics.pageHeartbeat++ }, 250)
    const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window)
    const nativeCancelAnimationFrame = window.cancelAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => {
      if (!accelerateCombat) return nativeRequestAnimationFrame(callback)
      diagnostics.rafPending++
      return window.setTimeout(() => {
        virtualTime += 100
        diagnostics.rafPending--
        diagnostics.rafCallbacks++
        const startedAt = performance.now()
        try {
          callback(virtualTime)
        } catch (error) {
          diagnostics.rafLastError = error instanceof Error ? error.stack ?? error.message : String(error)
          throw error
        } finally {
          const duration = performance.now() - startedAt
          diagnostics.rafLastDurationMs = duration
          diagnostics.rafMaxDurationMs = Math.max(diagnostics.rafMaxDurationMs, duration)
        }
      }, 16)
    }
    window.cancelAnimationFrame = handle => {
      window.clearTimeout(handle)
      nativeCancelAnimationFrame(handle)
    }
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
      // `launch()` records performance.now() during the same click's bubble
      // handler. Rebase before that happens so the first accelerated RAF tick
      // cannot arrive with a timestamp older than the simulation's origin.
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
  const start = page.getByRole('button', { name: /开始出击|开始玩/ })
  await expect(start).toBeVisible()
  await start.click()
  await chooseFutureDrafts(page)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect(page.locator('#hudWave')).toHaveText('01')

  // Capture wave 1 before the accelerated RAF loop can finish its short opening
  // wave. Waiting for a tick threshold here can miss that boundary entirely.
  const opening = await readCampaignSnapshot(page)
  expect(opening.runMode).toBe('campaign')
  expect(opening.wave).toBe(1)

  const waveSnapshots = [opening]
  let previousBoundary = opening
  for (let wave = 1; wave < 6; wave++) {
    const boundary = await sampleWaveUntilAdvance(page, wave, previousBoundary, 90_000)
    expect(boundary.wave, `campaign boundary ${wave} → ${wave + 1}`).toBe(wave + 1)
    expect(boundary.tick, `tick at wave ${wave + 1}`).toBeGreaterThan(previousBoundary.tick)
    expect(boundary.score, `score must advance while clearing wave ${wave}`).toBeGreaterThan(previousBoundary.score)
    expect(
      boundary.activeEnemies + boundary.plannedRemaining,
      `wave ${wave + 1} must have live enemies or scheduled spawns as soon as its HUD counter appears`,
    ).toBeGreaterThan(0)
    waveSnapshots.push(boundary)
    previousBoundary = boundary
  }

  // Sample actual combat after the reported flashbang threshold. A quiet
  // between-wave frame does not prove that the battlefield remains readable.
  const firstSnapshot = await waitForActiveCombatTick(page, 2_000, 120_000)
  expect(firstSnapshot.wave).toBeGreaterThanOrEqual(3)
  expect(firstSnapshot.score).toBeGreaterThan(opening.score)
  const firstImage = await captureArenaReadability(page)
  await saveArenaEvidence(firstSnapshot, firstImage)
  const fullPageImage = await page.screenshot({ fullPage: true })
  const fullPagePath = test.info().outputPath(`page-at-arena-tick-${firstSnapshot.tick}.png`)
  await writeFile(fullPagePath, fullPageImage)
  await test.info().attach(`page-at-arena-tick-${firstSnapshot.tick}.png`, { path: fullPagePath, contentType: 'image/png' })
  expect(firstImage.whitePixelRatio, `white pixel ratio at tick ${firstSnapshot.tick}`).toBeLessThan(0.20)
  expect(firstImage.meanLuminance, `mean arena luminance at tick ${firstSnapshot.tick}`).toBeLessThan(0.70)
  expect(firstImage.nonBlackPixelRatio, `non-black pixel ratio at tick ${firstSnapshot.tick}`).toBeGreaterThan(0.03)

  // The authored campaign has six waves, so its final state is a completed
  // campaign rather than an endlessly increasing wave counter.
  const extendedSnapshot = await waitForActiveCombatTick(page, 3_000, 150_000)
  expect(extendedSnapshot.wave).toBeGreaterThanOrEqual(firstSnapshot.wave)
  expect(extendedSnapshot.score).toBeGreaterThan(firstSnapshot.score)
  const extendedImage = await captureArenaReadability(page)
  await saveArenaEvidence(extendedSnapshot, extendedImage)
  expect(extendedImage.whitePixelRatio, `white pixel ratio at tick ${extendedSnapshot.tick}`).toBeLessThan(0.20)
  expect(extendedImage.meanLuminance, `mean arena luminance at tick ${extendedSnapshot.tick}`).toBeLessThan(0.70)
  expect(extendedImage.nonBlackPixelRatio, `non-black pixel ratio at tick ${extendedSnapshot.tick}`).toBeGreaterThan(0.03)

  // The end of authored wave six is a valid terminal state.
  await expect.poll(async () => (await readCampaignSnapshot(page)).engineStatus, {
    timeout: 30_000,
    intervals: [100, 250, 500, 1_000],
    message: 'The authored campaign did not reach its completed state after wave six',
  }).toContain('战役通关')
  const completedSnapshot = await readCampaignSnapshot(page)
  expect(completedSnapshot.wave).toBe(6)
  expect(completedSnapshot.wave).toBe(extendedSnapshot.wave)
  expect(completedSnapshot.tick).toBe(extendedSnapshot.tick)
  expect(completedSnapshot.score).toBe(extendedSnapshot.score)

  const journey = [...waveSnapshots, firstSnapshot, extendedSnapshot, completedSnapshot]
  expect(journey.every(snapshot => snapshot.runMode === 'campaign')).toBe(true)
  expect(journey.every((snapshot, index) => index === 0 || snapshot.wave >= journey[index - 1]!.wave)).toBe(true)
  const journeyPath = test.info().outputPath('campaign-journey.json')
  await mkdir(dirname(journeyPath), { recursive: true })
  await writeFile(journeyPath, JSON.stringify(journey, null, 2))
  await test.info().attach('campaign-journey.json', { path: journeyPath, contentType: 'application/json' })
  expect(browserErrors, 'browser console and page errors').toEqual([])
})

async function waitForTick(page: import('@playwright/test').Page, target: number, timeout: number): Promise<CampaignSnapshot> {
  await expect.poll(async () => (await readCampaignSnapshot(page)).tick, {
    timeout,
    intervals: [100, 250, 500, 1_000],
  }).toBeGreaterThanOrEqual(target)
  return readCampaignSnapshot(page)
}

async function waitForActiveCombatTick(
  page: import('@playwright/test').Page,
  target: number,
  timeout: number,
): Promise<CampaignSnapshot> {
  let latestSnapshot = await readCampaignSnapshot(page)
  try {
    await expect.poll(async () => {
      latestSnapshot = await readCampaignSnapshot(page)
      return latestSnapshot.tick >= target && latestSnapshot.remaining > 0 ? latestSnapshot.tick : 0
    }, {
      timeout,
      intervals: [50, 100, 250],
      message: `No active campaign combat was sampled at or after tick ${target}`,
    }).toBeGreaterThanOrEqual(target)
  } catch (error) {
    const screenshot = await page.screenshot({ fullPage: true, timeout: 10_000 }).catch(() => null)
    if (screenshot) {
      const screenshotPath = test.info().outputPath(`campaign-combat-timeout-tick-${latestSnapshot.tick}.png`)
      await writeFile(screenshotPath, screenshot)
      await test.info().attach('campaign-combat-timeout.png', { path: screenshotPath, contentType: 'image/png' })
    }
    const cause = error instanceof Error ? error.message : String(error)
    throw new Error(`No active campaign combat at or after tick ${target}. Latest state: ${JSON.stringify(latestSnapshot)}\n${cause}`)
  }
  return readCampaignSnapshot(page)
}

async function readCampaignSnapshot(page: import('@playwright/test').Page): Promise<CampaignSnapshot> {
  return page.evaluate(() => {
    const tick = Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0)
    const score = Number((document.querySelector('#hudScore')?.textContent ?? '0').replace(/[^0-9]/g, '')) || 0
    const wave = Number((document.querySelector('#hudWave')?.textContent ?? '1').replace(/[^0-9]/g, '')) || 1
    const remaining = Number((document.querySelector('#hudRemaining')?.textContent ?? '0').replace(/[^0-9]/g, '')) || 0
    const plannedRemaining = Number((document.querySelector('#hudPlannedRemaining')?.textContent ?? '0').replace(/[^0-9]/g, '')) || 0
    const hitPoints = Number((document.querySelector('#hudHp')?.textContent ?? '0').replace(/[^0-9]/g, '')) || 0
    const shield = Number((document.querySelector('#hudShield')?.textContent ?? '0').replace(/[^0-9]/g, '')) || 0
    const runMode = (document.querySelector<HTMLSelectElement>('#runMode')?.value ?? 'unknown')
    const engineStatus = (document.querySelector('#status')?.textContent ?? '').trim()
    const draft = document.querySelector<HTMLDialogElement>('#roguelikeDraft')
    const diagnostics = (window as typeof window & { __campaignSoakDiagnostics?: {
      rafCallbacks: number
      rafPending: number
      rafLastDurationMs: number
      rafMaxDurationMs: number
      rafLastError: string
      pageHeartbeat: number
    } }).__campaignSoakDiagnostics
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
      rafCallbacks: diagnostics?.rafCallbacks ?? 0,
      rafPending: diagnostics?.rafPending ?? 0,
      rafLastDurationMs: diagnostics?.rafLastDurationMs ?? 0,
      rafMaxDurationMs: diagnostics?.rafMaxDurationMs ?? 0,
      rafLastError: diagnostics?.rafLastError ?? '',
      pageHeartbeat: diagnostics?.pageHeartbeat ?? 0,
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

async function sampleWaveUntilAdvance(
  page: import('@playwright/test').Page,
  currentWave: number,
  opening: CampaignSnapshot,
  timeout: number,
): Promise<CampaignSnapshot> {
  let previousSnapshot = opening
  let latestSnapshot = opening
  const diagnosticSamples: CampaignSnapshot[] = []
  let lastCombatEvidenceTick = opening.tick
  let lastTickAdvanceAt = Date.now()
  const deadline = Date.now() + timeout

  while (Date.now() < deadline) {
    await page.waitForTimeout(100)
    latestSnapshot = await readCampaignSnapshot(page)
    if (latestSnapshot.tick >= 450 && latestSnapshot.tick <= 850) diagnosticSamples.push(latestSnapshot)
    if (latestSnapshot.wave > currentWave) return latestSnapshot

    expect(latestSnapshot.wave, `campaign regressed while observing wave ${currentWave}`).toBe(currentWave)
    if (latestSnapshot.draftOpen) {
      lastCombatEvidenceTick = latestSnapshot.tick
      previousSnapshot = latestSnapshot
      continue
    }

    if (latestSnapshot.tick > previousSnapshot.tick) {
      lastTickAdvanceAt = Date.now()
    }
    expect(
      Date.now() - lastTickAdvanceAt,
      `simulation tick stopped advancing during wave ${currentWave}. Latest state: ${JSON.stringify(latestSnapshot)}`,
    ).toBeLessThanOrEqual(3_000)
    expect(latestSnapshot.score, `score monotonicity during wave ${currentWave}`).toBeGreaterThanOrEqual(previousSnapshot.score)

    const plannedSpawnObserved = latestSnapshot.plannedRemaining < previousSnapshot.plannedRemaining
    const combatProgressObserved = latestSnapshot.score > previousSnapshot.score
    if (latestSnapshot.activeEnemies > 0 || plannedSpawnObserved || combatProgressObserved) {
      lastCombatEvidenceTick = latestSnapshot.tick
    }
    expect(
      latestSnapshot.tick - lastCombatEvidenceTick,
      `no active enemies, scheduled spawns, or combat score for 360 simulation ticks during wave ${currentWave}. Latest state: ${JSON.stringify(latestSnapshot)}`,
    ).toBeLessThanOrEqual(360)

    previousSnapshot = latestSnapshot
  }

  const outputPath = test.info().outputPath('campaign-wave-timeout.json')
  await mkdir(dirname(outputPath), { recursive: true })
  const evidence = { latestSnapshot, diagnosticSamples }
  await writeFile(outputPath, JSON.stringify(evidence, null, 2))
  await test.info().attach('campaign-wave-timeout.json', { path: outputPath, contentType: 'application/json' })
  const screenshot = await page.screenshot({ fullPage: true, timeout: 10_000 }).catch(() => null)
  if (screenshot) {
    const screenshotPath = test.info().outputPath('campaign-wave-timeout.png')
    await writeFile(screenshotPath, screenshot)
    await test.info().attach('campaign-wave-timeout.png', { path: screenshotPath, contentType: 'image/png' })
  }
  throw new Error(`Campaign did not advance beyond wave ${currentWave}. Latest state: ${JSON.stringify(evidence)}`)
}

async function saveArenaEvidence(
  snapshot: CampaignSnapshot,
  image: ArenaReadability,
): Promise<void> {
  const info = test.info()
  const suffix = `tick-${snapshot.tick}`
  const imagePath = info.outputPath(`arena-${suffix}.png`)
  const metricsPath = info.outputPath(`arena-${suffix}.json`)
  await mkdir(dirname(imagePath), { recursive: true })
  await writeFile(imagePath, image.png)
  await writeFile(metricsPath, JSON.stringify({ ...snapshot, ...image, png: undefined }, null, 2))
  await info.attach(`arena-${suffix}.png`, { path: imagePath, contentType: 'image/png' })
  await info.attach(`arena-${suffix}.json`, { path: metricsPath, contentType: 'application/json' })
}

async function captureArenaReadability(
  page: import('@playwright/test').Page,
): Promise<ArenaReadability> {
  const activeSurface = await page.evaluate(() => {
    const source = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const viewport = document.querySelector<HTMLElement>('.viewport')!
    const fallback = viewport.querySelector<HTMLCanvasElement>('canvas:not(#gameCanvas):not(.arena-hud-overlay)')
    const active = source.style.visibility === 'hidden' ? fallback : source
    if (!active) throw new Error('No visible arena render surface was found')
    const box = (element: Element) => {
      const bounds = element.getBoundingClientRect()
      return { x: bounds.x, y: bounds.y, width: bounds.width, height: bounds.height }
    }
    return {
      selector: active === source ? '#gameCanvas' : '.viewport canvas:not(#gameCanvas):not(.arena-hud-overlay)',
      renderer: active === source ? 'webgl2-canvas' : 'canvas2d-fallback',
      viewport: box(viewport),
      activeCanvas: {
        ...box(active),
        bitmapWidth: active.width,
        bitmapHeight: active.height,
        display: getComputedStyle(active).display,
        visibility: getComputedStyle(active).visibility,
        className: active.className,
      },
      canvases: [...viewport.querySelectorAll('canvas')].map(canvas => ({
        id: canvas.id,
        className: canvas.className,
        ...box(canvas),
        bitmapWidth: canvas.width,
        bitmapHeight: canvas.height,
        display: getComputedStyle(canvas).display,
        visibility: getComputedStyle(canvas).visibility,
      })),
    }
  })
  const canvas = page.locator(activeSurface.selector).first()
  await expect(canvas).toBeVisible()
  const png = await canvas.screenshot()
  const screenshotWidth = png.readUInt32BE(16)
  const screenshotHeight = png.readUInt32BE(20)
  expect(activeSurface.activeCanvas.width, JSON.stringify(activeSurface)).toBeGreaterThan(100)
  expect(activeSurface.activeCanvas.height, JSON.stringify(activeSurface)).toBeGreaterThan(100)
  expect(screenshotWidth, `arena screenshot size ${screenshotWidth}x${screenshotHeight}; ${JSON.stringify(activeSurface)}`).toBeGreaterThan(100)
  expect(screenshotHeight, `arena screenshot size ${screenshotWidth}x${screenshotHeight}; ${JSON.stringify(activeSurface)}`).toBeGreaterThan(100)
  const ratios = await page.evaluate(async encodedPng => {
    const image = new Image()
    image.src = `data:image/png;base64,${encodedPng}`
    await image.decode()
    const sample = document.createElement('canvas')
    sample.width = image.naturalWidth
    sample.height = image.naturalHeight
    const context = sample.getContext('2d', { willReadFrequently: true })
    if (!context) throw new Error('Unable to inspect the arena screenshot')
    context.drawImage(image, 0, 0)
    const pixels = context.getImageData(0, 0, sample.width, sample.height).data
    let white = 0
    let nonBlack = 0
    let luminanceTotal = 0
    const count = sample.width * sample.height
    for (let offset = 0; offset < pixels.length; offset += 4) {
      const red = pixels[offset]!
      const green = pixels[offset + 1]!
      const blue = pixels[offset + 2]!
      if (red >= 245 && green >= 245 && blue >= 245) white++
      if (red + green + blue >= 36) nonBlack++
      luminanceTotal += (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255
    }
    return {
      whitePixelRatio: white / count,
      nonBlackPixelRatio: nonBlack / count,
      meanLuminance: luminanceTotal / count,
    }
  }, png.toString('base64'))
  return { png, screenshotWidth, screenshotHeight, ...activeSurface, ...ratios }
}

type ArenaReadability = {
  png: Buffer
  screenshotWidth: number
  screenshotHeight: number
  selector: string
  renderer: string
  viewport: { x: number; y: number; width: number; height: number }
  activeCanvas: {
    x: number
    y: number
    width: number
    height: number
    bitmapWidth: number
    bitmapHeight: number
    display: string
    visibility: string
    className: string
  }
  canvases: Array<{
    id: string
    className: string
    x: number
    y: number
    width: number
    height: number
    bitmapWidth: number
    bitmapHeight: number
    display: string
    visibility: string
  }>
  whitePixelRatio: number
  nonBlackPixelRatio: number
  meanLuminance: number
}
