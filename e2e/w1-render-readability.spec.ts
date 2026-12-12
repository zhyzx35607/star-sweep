import { expect, test } from './fixtures'
import { chooseFutureDrafts } from './fixtures'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

type CombatSample = {
  tick: number
  wave: number
  enemies: number
  plannedEnemies: number
  w01ProjectileCount: number
  pilotHealth: string
  weapon: string
  status: string
  renderer: string
  nearWhiteRatio: number
  nonBlackRatio: number
  meanLuminance: number
  luminanceDeviation: number
  screenshot: Buffer
}

test('W01 stacked combat never washes the rendered arena out to white', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop-chromium', 'Dense combat pixel sampling runs in desktop Chromium.')
  test.setTimeout(300_000)
  const pageErrors: string[] = []
  page.on('console', message => {
    if (message.type() === 'error') pageErrors.push(message.text())
  })
  page.on('pageerror', error => pageErrors.push(error.message))

  await page.addInitScript(() => {
    // SwiftShader is a CPU renderer in headless Chromium. Keep the CSS arena
    // size unchanged while using a reduced-resolution WebGL backing store so
    // the long real-combat soak remains practical on constrained CI hosts.
    Object.defineProperty(window, 'devicePixelRatio', { configurable: true, value: 0.125 })
    const diagnostics = {
      scheduled: 0,
      fired: 0,
      pending: 0,
      lastScheduleAt: 0,
      lastFireAt: 0,
      lastFrameTime: 0,
      errors: [] as string[],
    }
    Object.assign(window, { __w01Diagnostics: diagnostics })
    window.addEventListener('error', event => diagnostics.errors.push(event.message))
    window.addEventListener('unhandledrejection', event => diagnostics.errors.push(String(event.reason)))
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.v3.slot.1', JSON.stringify({
      schema: 3,
      slot: 1,
      level: 1,
      credits: 0,
      creditsExact: '0',
      // Use an early-game loadout so the campaign remains active long enough
      // to sample late W01 combat. Maximum upgrades clear the full campaign
      // before tick 700 and make this visual soak end before its first sample.
      progression: { mainPower: 1, mainRate: 8, wingPower: 1, wingRate: 1 },
      techMask: 0,
      prestige: 0,
      starCoreShards: '0',
      campaignCompleted: false,
      achievements: '0',
      encyclopedia: '0',
      legacy: {},
    }))
    // Weapon index zero is W01 Energy Cannon. Keep one ship equipped so this
    // exercise covers its bounce-and-stack visuals without squad effects.
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      // Campaign has a finite boss sequence and can end before the later
      // readability samples. Endless keeps the same real combat renderer and
      // W01 bounce behavior running through the long-duration checkpoints.
      mode: 'endless',
      level: 1,
      seed: 741_923,
      squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }],
    }))

    // Keep the real WASM simulation and renderer active while advancing up to
    // one second of simulation per browser frame. Park the next RAF after each
    // checkpoint so screenshots can be read without racing active rendering.
    let accelerateCombat = false
    let virtualTime = performance.now()
    let pointerCanvas: HTMLCanvasElement | null = null
    let pointerStartedAt = 0
    let firstCombatFrame = true
    let targetTick = 2_000
    let heldFrame: FrameRequestCallback | null = null
    const readTick = (): number => Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0)
    const readEnemies = (): number => Number(document.querySelector('#hudRemaining')?.textContent?.trim() ?? 0)
    const nativeMin = Math.min.bind(Math)
    Math.min = ((...values: number[]) => values[0] === 100 && (values[1] ?? 0) > 100
      ? values[1]!
      : nativeMin(...values)) as typeof Math.min
    const movePilot = (): void => {
      if (!pointerCanvas) return
      const bounds = pointerCanvas.getBoundingClientRect()
      const phase = (performance.now() - pointerStartedAt) / 3_500
      pointerCanvas.dispatchEvent(new PointerEvent('pointermove', {
        bubbles: true,
        pointerType: 'mouse',
        clientX: bounds.left + bounds.width * (0.5 + 0.28 * Math.sin(phase)),
        clientY: bounds.top + bounds.height * (0.65 + 0.14 * Math.sin(phase * 0.63 + 1)),
      }))
    }
    const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window)
    const nativeCancelAnimationFrame = window.cancelAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => {
      diagnostics.scheduled++
      diagnostics.pending++
      diagnostics.lastScheduleAt = performance.now()
      if (!accelerateCombat) return nativeRequestAnimationFrame(time => {
        diagnostics.fired++
        diagnostics.pending--
        diagnostics.lastFireAt = performance.now()
        diagnostics.lastFrameTime = time
        callback(time)
      })
      return window.setTimeout(() => {
        const currentTick = readTick()
        // Keep taking short real simulation steps through a quiet wave boundary;
        // hold rendering only when the requested checkpoint has active combat.
        if (targetTick > 0 && currentTick >= targetTick && readEnemies() > 0) {
          heldFrame = callback
          return
        }
        diagnostics.fired++
        diagnostics.pending--
        diagnostics.lastFireAt = performance.now()
        // launch() awaits WASM setup before beginLoop() records its baseline.
        // Rebase only once; folding later CPU/render stalls into virtual time
        // makes the accelerated simulation overshoot checkpoints indefinitely.
        if (firstCombatFrame) {
          virtualTime = Math.max(virtualTime, performance.now())
          firstCombatFrame = false
        }
        movePilot()
        const remainingTicks = Math.max(1, targetTick - currentTick)
        const frameAdvance = targetTick > 0 ? nativeMin(1_000, remainingTicks * (1_000 / 60)) : 1_000
        virtualTime += frameAdvance
        diagnostics.lastFrameTime = virtualTime
        callback(virtualTime)
      }, 0)
    }
    window.cancelAnimationFrame = handle => {
      window.clearTimeout(handle)
      nativeCancelAnimationFrame(handle)
    }
    Object.assign(window, {
      __w01SetTargetTick: (next: number) => {
        targetTick = Math.max(0, Math.floor(next))
        if (!heldFrame) return
        const pending = heldFrame
        heldFrame = null
        // Resume the parked RAF with one tick so the next loop can approach
        // the new checkpoint in bounded batches.
        window.setTimeout(() => {
          diagnostics.fired++
          diagnostics.pending--
          movePilot()
          virtualTime += (1_000 / 60)
          diagnostics.lastFrameTime = virtualTime
          pending(virtualTime)
        }, 0)
      },
    })
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
      virtualTime = performance.now()
      firstCombatFrame = true
      accelerateCombat = true
      pointerCanvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')
      pointerStartedAt = performance.now()
    }, true)
  })

  await page.goto('/?w01-render-debug=1')
  // Exercise the maximum bloom chain because it is the highest-risk path for
  // stacked W01 projectile brightness.
  await page.locator('#graphicsQuality').selectOption('high')
  await page.getByRole('button', { name: /开始出击|开始玩/ }).click()
  await chooseFutureDrafts(page)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect(page.locator('#hudWeapons')).toContainText('能量炮')
  await expect(page.locator('#hudWave')).toHaveText('01')

  const samples: CombatSample[] = []
  for (const targetTick of [2_000, 4_000, 6_000, 7_774]) {
    await page.evaluate(target => {
      (window as Window & { __w01SetTargetTick?: (next: number) => void }).__w01SetTargetTick?.(target)
    }, targetTick)
    const state = await readUntilActiveAt(page, targetTick)
    const rendered = await captureRenderedArena(page)
    const sample = { ...state, ...rendered }
    samples.push(sample)
    const metric = {
      tick: sample.tick,
      wave: sample.wave,
      enemies: sample.enemies,
      plannedEnemies: sample.plannedEnemies,
      w01ProjectileCount: sample.w01ProjectileCount,
      pilotHealth: sample.pilotHealth,
      weapon: sample.weapon,
      status: sample.status,
      renderer: sample.renderer,
      nearWhiteRatio: sample.nearWhiteRatio,
      nonBlackRatio: sample.nonBlackRatio,
      meanLuminance: sample.meanLuminance,
      luminanceDeviation: sample.luminanceDeviation,
    }
    console.log('W01_ARENA_PIXEL_SAMPLE', JSON.stringify(metric))
    await saveEvidence(sample)
    expect(sample.tick, `active W01 combat tick for target ${targetTick}`).toBeGreaterThanOrEqual(targetTick)
    expect(sample.enemies, `active enemy count at tick ${sample.tick}`).toBeGreaterThan(0)
    expect(Number.parseInt(sample.pilotHealth, 10), `pilot health at tick ${sample.tick}`).toBeGreaterThan(0)
    expect(sample.w01ProjectileCount, `active W01 projectiles at tick ${sample.tick}`).toBeGreaterThan(0)
    expect(sample.nearWhiteRatio, `near-white arena pixels at tick ${sample.tick}`).toBeLessThan(0.20)
    expect(sample.meanLuminance, `mean arena luminance at tick ${sample.tick}`).toBeLessThan(0.70)
    expect(sample.nonBlackRatio, `visible arena detail at tick ${sample.tick}`).toBeGreaterThan(0.03)
    expect(sample.luminanceDeviation, `arena contrast at tick ${sample.tick}`).toBeGreaterThan(0.015)
  }
  expect(samples.at(-1)?.w01ProjectileCount, 'W01 projectile stack at the late-combat checkpoint').toBeGreaterThanOrEqual(500)
  const runtimeErrors = await page.evaluate(() =>
    (window as Window & { __w01Diagnostics?: { errors: string[] } }).__w01Diagnostics?.errors ?? [],
  )
  expect([...pageErrors, ...runtimeErrors], 'browser console and page errors during the soak').toEqual([])
})

async function readUntilActiveAt(page: import('@playwright/test').Page, targetTick: number) {
  let latest = { tick: 0, wave: 1, enemies: 0, plannedEnemies: 0, w01ProjectileCount: 0, pilotHealth: '0%', weapon: '', status: '', readout: '', diagnostics: {} }
  try {
    await expect.poll(async () => {
    latest = await page.evaluate(() => ({
      tick: Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0),
      wave: Number((document.querySelector('#hudWave')?.textContent ?? '0').replace(/\D/g, '')) || 0,
      enemies: Number((document.querySelector('#hudRemaining')?.textContent ?? '0').replace(/\D/g, '')) || 0,
      plannedEnemies: Number((document.querySelector('#hudPlannedRemaining')?.textContent ?? '0').replace(/\D/g, '')) || 0,
      w01ProjectileCount: (window as Window & { __w01ProjectileCount?: () => number }).__w01ProjectileCount?.() ?? 0,
      pilotHealth: document.querySelector('#hudHp')?.textContent?.trim() ?? '0%',
      weapon: document.querySelector('#hudWeapons')?.textContent?.trim() ?? '',
      status: document.querySelector('#status')?.textContent?.trim() ?? '',
      readout: document.querySelector('#score')?.textContent?.trim() ?? '',
      diagnostics: (window as Window & { __w01Diagnostics?: Record<string, unknown> }).__w01Diagnostics ?? {},
    }))
    return latest.tick >= targetTick && latest.enemies > 0 ? latest.tick : 0
    }, {
      timeout: 120_000,
      intervals: [50, 100, 250, 500],
      message: `W01 combat did not reach active tick ${targetTick}`,
    }).toBeGreaterThanOrEqual(targetTick)
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    throw new Error(`W01 combat did not reach active tick ${targetTick}; latest actual DOM state ${JSON.stringify(latest)}\n${detail}`, { cause: error })
  }
  return latest
}

async function captureRenderedArena(page: import('@playwright/test').Page) {
  const active = await page.evaluate(() => {
    const source = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const viewport = document.querySelector<HTMLElement>('.viewport')!
    const fallback = viewport.querySelector<HTMLCanvasElement>('canvas:not(#gameCanvas):not(.arena-hud-overlay)')
    const canvas = source.style.visibility === 'hidden' ? fallback : source
    if (!canvas) throw new Error('No active canvas renderer was found')
    return {
      selector: canvas === source ? '#gameCanvas' : '.viewport canvas:not(#gameCanvas):not(.arena-hud-overlay)',
      renderer: canvas === source ? 'webgl2-canvas' : 'canvas2d-fallback',
    }
  })
  const canvas = page.locator(active.selector).first()
  await expect(canvas).toBeVisible()
  const screenshot = await canvas.screenshot()
  const pixels = await page.evaluate(async encodedPng => {
    const image = new Image()
    image.src = `data:image/png;base64,${encodedPng}`
    await image.decode()
    const sampleCanvas = document.createElement('canvas')
    sampleCanvas.width = image.naturalWidth
    sampleCanvas.height = image.naturalHeight
    const context = sampleCanvas.getContext('2d', { willReadFrequently: true })
    if (!context) throw new Error('Unable to read back the captured arena pixels')
    context.drawImage(image, 0, 0)
    const data = context.getImageData(0, 0, sampleCanvas.width, sampleCanvas.height).data
    let white = 0
    let nonBlack = 0
    let sum = 0
    let sumSquares = 0
    const count = sampleCanvas.width * sampleCanvas.height
    for (let offset = 0; offset < data.length; offset += 4) {
      const luminance = (0.2126 * data[offset]! + 0.7152 * data[offset + 1]! + 0.0722 * data[offset + 2]!) / 255
      if (data[offset]! >= 245 && data[offset + 1]! >= 245 && data[offset + 2]! >= 245) white++
      if (data[offset]! + data[offset + 1]! + data[offset + 2]! >= 36) nonBlack++
      sum += luminance
      sumSquares += luminance * luminance
    }
    const meanLuminance = sum / count
    return {
      nearWhiteRatio: white / count,
      nonBlackRatio: nonBlack / count,
      meanLuminance,
      luminanceDeviation: Math.sqrt(Math.max(0, sumSquares / count - meanLuminance * meanLuminance)),
    }
  }, screenshot.toString('base64'))
  return { renderer: active.renderer, screenshot, ...pixels }
}

async function saveEvidence(sample: CombatSample) {
  const evidenceDir = process.env.STARSWEEP_E2E_EVIDENCE_DIR
  if (evidenceDir) {
    await mkdir(evidenceDir, { recursive: true })
    await writeFile(join(evidenceDir, `w01-arena-tick-${sample.tick}.png`), sample.screenshot)
    const { screenshot: _screenshot, ...metrics } = sample
    await writeFile(join(evidenceDir, `w01-arena-tick-${sample.tick}.json`), JSON.stringify(metrics, null, 2))
  }
  await test.info().attach(`w01-arena-tick-${sample.tick}.png`, {
    body: sample.screenshot,
    contentType: 'image/png',
  })
  const { screenshot: _screenshot, ...metrics } = sample
  await test.info().attach(`w01-arena-tick-${sample.tick}.json`, {
    body: JSON.stringify(metrics, null, 2),
    contentType: 'application/json',
  })
}
