import { writeFile } from 'node:fs/promises'
import { expect, test } from './fixtures'
import { chooseFutureDrafts } from './fixtures'

test('solo W01 combat remains readable beyond tick 2,000', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop-chromium', 'Arena pixel sampling runs in desktop Chromium.')
  test.setTimeout(180_000)

  await page.addInitScript(() => {
    // Keep software WebGL practical in headless Chromium while preserving the
    // full-size CSS arena that the screenshot samples.
    Object.defineProperty(window, 'devicePixelRatio', { configurable: true, value: 0.125 })
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.beginner-coach.v1', 'done')
    localStorage.setItem('starsweep.v3.slot.1', JSON.stringify({
      schema: 3,
      slot: 1,
      level: 1,
      credits: 0,
      creditsExact: '0',
      progression: { mainPower: 1, mainRate: 8, wingPower: 1, wingRate: 1 },
      techMask: 0,
      prestige: 0,
      starCoreShards: '0',
      campaignCompleted: false,
      achievements: '0',
      encyclopedia: '0',
      legacy: {},
    }))
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      mode: 'endless',
      level: 1,
      seed: 741_923,
      squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }],
    }))

    let accelerateCombat = false
    let virtualTime = performance.now()
    let pointerCanvas: HTMLCanvasElement | null = null
    let pointerStartedAt = 0
    const targetTick = 2_000
    const readTick = (): number => Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0)
    const readEnemies = (): number => Number(document.querySelector('#hudRemaining')?.textContent?.trim() ?? 0)
    const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window)
    const nativeCancelAnimationFrame = window.cancelAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => {
      if (!accelerateCombat) return nativeRequestAnimationFrame(callback)
      return window.setTimeout(() => {
        // Stay inside the game's normal 100 ms frame clamp. The prior harness
        // bypassed that clamp and drove 60 fixed simulation ticks per callback,
        // which kept advancing the simulation during screenshot work and could
        // trigger a Wasm trap after the readability checkpoint had passed.
        virtualTime = Math.max(virtualTime, performance.now()) + 100
        // Serialize pointer input with the accelerated simulation frame. A
        // separate interval can dispatch into Wasm while another callback is
        // still borrowing the game object, which triggers wasm-bindgen's
        // recursive mutable-borrow guard in headless runs.
        if (readTick() >= targetTick && readEnemies() > 0) return
        if (pointerCanvas) {
          const bounds = pointerCanvas.getBoundingClientRect()
          const phase = (performance.now() - pointerStartedAt) / 3_500
          pointerCanvas.dispatchEvent(new PointerEvent('pointermove', {
            bubbles: true,
            pointerType: 'mouse',
            clientX: bounds.left + bounds.width * (0.5 + 0.28 * Math.sin(phase)),
            clientY: bounds.top + bounds.height * (0.65 + 0.14 * Math.sin(phase * 0.63 + 1)),
          }))
        }
        callback(virtualTime)
      }, 0)
    }
    window.cancelAnimationFrame = handle => {
      window.clearTimeout(handle)
      nativeCancelAnimationFrame(handle)
    }
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
      virtualTime = performance.now()
      accelerateCombat = true
      pointerCanvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')
      pointerStartedAt = performance.now()
    }, true)
  })

  await page.goto('/')
  await page.locator('#graphicsQuality').selectOption('low')
  await page.getByRole('button', { name: /开始出击|开始玩/ }).click()
  await chooseFutureDrafts(page)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect(page.locator('#hudWeapons')).toContainText('能量炮')
  await expect(page.locator('#hudWave')).toHaveText('01')

  let state = { tick: 0, wave: 0, enemies: 0, weapon: '' }
  await expect.poll(async () => {
    state = await page.evaluate(() => ({
      tick: Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0),
      wave: Number((document.querySelector('#hudWave')?.textContent ?? '0').replace(/\D/g, '')) || 0,
      enemies: Number((document.querySelector('#hudRemaining')?.textContent ?? '0').replace(/\D/g, '')) || 0,
      weapon: document.querySelector('#hudWeapons')?.textContent?.trim() ?? '',
    }))
    return state.tick >= 2_000 && state.enemies > 0 ? state.tick : 0
  }, {
    timeout: 100_000,
    intervals: [50, 100, 250, 500],
    message: `Solo W01 combat did not reach active tick 2,000; latest state ${JSON.stringify(state)}`,
  }).toBeGreaterThanOrEqual(2_000)

  const active = await page.evaluate(() => {
    const webglCanvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')
    const viewport = document.querySelector<HTMLElement>('.viewport')
    const fallbackCanvas = viewport?.querySelector<HTMLCanvasElement>('canvas:not(#gameCanvas):not(.arena-hud-overlay)')
    const canvas = webglCanvas?.style.visibility === 'hidden' ? fallbackCanvas : webglCanvas
    if (!canvas) throw new Error('No active WebGL or Canvas2D arena renderer was found')
    return {
      selector: canvas === webglCanvas ? '#gameCanvas' : '.viewport canvas:not(#gameCanvas):not(.arena-hud-overlay)',
      renderer: canvas === webglCanvas ? 'WebGL2' : 'Canvas2D fallback',
    }
  })
  const arenaCanvas = page.locator(active.selector).first()
  await expect(arenaCanvas).toBeVisible()
  await expect(page.locator('#stageWelcomeOverlay')).toBeHidden()
  await expect(page.locator('#hudWave')).toBeVisible()
  await expect(page.locator('#hudRemaining')).toBeVisible()
  const screenshot = await arenaCanvas.screenshot()
  const metrics = await page.evaluate(async encodedPng => {
    const image = new Image()
    image.src = `data:image/png;base64,${encodedPng}`
    await image.decode()
    const pixelsCanvas = document.createElement('canvas')
    pixelsCanvas.width = image.naturalWidth
    pixelsCanvas.height = image.naturalHeight
    const context = pixelsCanvas.getContext('2d', { willReadFrequently: true })
    if (!context) throw new Error('Unable to read the captured arena pixel buffer')
    context.drawImage(image, 0, 0)
    const pixels = context.getImageData(0, 0, pixelsCanvas.width, pixelsCanvas.height).data
    let nearWhitePixels = 0
    let luminanceTotal = 0
    const pixelCount = pixelsCanvas.width * pixelsCanvas.height
    for (let offset = 0; offset < pixels.length; offset += 4) {
      const red = pixels[offset]!
      const green = pixels[offset + 1]!
      const blue = pixels[offset + 2]!
      if (red >= 245 && green >= 245 && blue >= 245) nearWhitePixels++
      luminanceTotal += (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255
    }
    return {
      width: pixelsCanvas.width,
      height: pixelsCanvas.height,
      nearWhiteRatio: nearWhitePixels / pixelCount,
      meanLuminance: luminanceTotal / pixelCount,
    }
  }, screenshot.toString('base64'))

  console.log('W01_READABILITY_SAMPLE', JSON.stringify({ ...state, renderer: active.renderer, ...metrics }))
  const screenshotPath = test.info().outputPath(`w1-arena-tick-${state.tick}.png`)
  await writeFile(screenshotPath, screenshot)
  await test.info().attach(`w1-arena-tick-${state.tick}.png`, { path: screenshotPath, contentType: 'image/png' })

  const combatScreenshot = await page.locator('.viewport').screenshot()
  const combatScreenshotPath = test.info().outputPath('w1-live-combat-viewport.png')
  await writeFile(combatScreenshotPath, combatScreenshot)
  await test.info().attach('w1-live-combat-viewport.png', {
    path: combatScreenshotPath,
    contentType: 'image/png',
  })

  expect(state.tick).toBeGreaterThanOrEqual(2_000)
  expect(state.wave).toBeGreaterThan(0)
  expect(state.enemies).toBeGreaterThan(0)
  expect(state.weapon).toContain('能量炮')
  expect(metrics.nearWhiteRatio, `near-white arena pixels at tick ${state.tick}`).toBeLessThan(0.20)
  expect(metrics.meanLuminance, `mean arena luminance at tick ${state.tick}`).toBeLessThan(0.70)
})
