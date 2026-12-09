import { expect, test } from './fixtures'
import { chooseFutureDrafts } from './fixtures'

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
}

test('a solo campaign keeps spawning, advances waves, and stays readable through extended w1 combat', async ({ page }) => {
  test.skip(test.info().project.name === 'mobile-chromium', 'The long combat soak runs in desktop Chromium.')
  test.setTimeout(300_000)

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
    const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window)
    const nativeCancelAnimationFrame = window.cancelAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => {
      if (!accelerateCombat) return nativeRequestAnimationFrame(callback)
      return window.setTimeout(() => {
        virtualTime += 100
        callback(virtualTime)
      }, 16)
    }
    window.cancelAnimationFrame = handle => {
      window.clearTimeout(handle)
      nativeCancelAnimationFrame(handle)
    }
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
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

  await page.goto('/')
  const start = page.getByRole('button', { name: /开始出击|开始玩/ })
  await expect(start).toBeVisible()
  await start.click()
  await chooseFutureDrafts(page)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect(page.locator('#hudWave')).toHaveText('01')

  const firstSnapshot = await waitForTick(page, 2_000, 90_000)
  const firstImage = await captureArenaReadability(page, firstSnapshot.tick)
  expect(firstImage.whitePixelRatio, `white pixel ratio at tick ${firstSnapshot.tick}`).toBeLessThan(0.20)
  expect(firstImage.meanLuminance, `mean arena luminance at tick ${firstSnapshot.tick}`).toBeLessThan(0.70)
  expect(firstImage.nonBlackPixelRatio, `non-black pixel ratio at tick ${firstSnapshot.tick}`).toBeGreaterThan(0.03)
  await test.info().attach(`arena-tick-${firstSnapshot.tick}.png`, {
    body: firstImage.png,
    contentType: 'image/png',
  })

  const extendedSnapshot = await waitForTick(page, 8_000, 150_000)
  const extendedImage = await captureArenaReadability(page, extendedSnapshot.tick)
  expect(extendedImage.whitePixelRatio, `white pixel ratio at tick ${extendedSnapshot.tick}`).toBeLessThan(0.20)
  expect(extendedImage.meanLuminance, `mean arena luminance at tick ${extendedSnapshot.tick}`).toBeLessThan(0.70)
  expect(extendedImage.nonBlackPixelRatio, `non-black pixel ratio at tick ${extendedSnapshot.tick}`).toBeGreaterThan(0.03)
  await test.info().attach(`arena-tick-${extendedSnapshot.tick}.png`, {
    body: extendedImage.png,
    contentType: 'image/png',
  })

  await waitForCampaignWave(page, 2, 120_000)

  const afterWaveTwo = await readCampaignSnapshot(page)
  expect(afterWaveTwo.tick).toBeGreaterThan(extendedSnapshot.tick)
  expect(afterWaveTwo.score).toBeGreaterThan(firstSnapshot.score)
  await expect.poll(async () => (await readCampaignSnapshot(page)).remaining, {
    timeout: 20_000,
    intervals: [250, 500, 1_000],
  }).toBeGreaterThan(0)

  const progressSamples: CampaignSnapshot[] = [afterWaveTwo]
  for (let sample = 0; sample < 5; sample++) {
    await page.waitForTimeout(1_000)
    progressSamples.push(await readCampaignSnapshot(page))
  }
  expect(progressSamples.at(-1)!.tick).toBeGreaterThan(progressSamples[0]!.tick)
  expect(progressSamples.at(-1)!.score).toBeGreaterThan(progressSamples[0]!.score)
  expect(progressSamples.some(snapshot => snapshot.wave > 1 && snapshot.remaining > 0)).toBe(true)
})

async function waitForTick(page: import('@playwright/test').Page, target: number, timeout: number): Promise<CampaignSnapshot> {
  await expect.poll(async () => (await readCampaignSnapshot(page)).tick, {
    timeout,
    intervals: [100, 250, 500, 1_000],
  }).toBeGreaterThanOrEqual(target)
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
    }
  })
}

async function waitForCampaignWave(
  page: import('@playwright/test').Page,
  targetWave: number,
  timeout: number,
): Promise<void> {
  try {
    await expect.poll(async () => (await readCampaignSnapshot(page)).wave, {
      timeout,
      intervals: [250, 500, 1_000],
    }).toBeGreaterThanOrEqual(targetWave)
  } catch (error) {
    const snapshot = await readCampaignSnapshot(page)
    await test.info().attach('campaign-wave-timeout.json', {
      body: JSON.stringify(snapshot, null, 2),
      contentType: 'application/json',
    })
    const screenshot = await page.screenshot({ fullPage: true, timeout: 10_000 }).catch(() => null)
    if (screenshot) {
      await test.info().attach('campaign-wave-timeout.png', {
        body: screenshot,
        contentType: 'image/png',
      })
    }
    const cause = error instanceof Error ? error.message : String(error)
    throw new Error(`Campaign did not reach wave ${targetWave}. Latest state: ${JSON.stringify(snapshot)}\n${cause}`)
  }
}

async function captureArenaReadability(
  page: import('@playwright/test').Page,
  tick: number,
): Promise<{ png: Buffer; whitePixelRatio: number; nonBlackPixelRatio: number; meanLuminance: number }> {
  const activeCanvas = await page.locator('#gameCanvas').evaluate(element => {
    const source = element as HTMLCanvasElement
    if (getComputedStyle(source).visibility !== 'hidden') return '#gameCanvas'
    return source.parentElement?.querySelector('canvas:not(#gameCanvas)') ? 'canvas:not(#gameCanvas)' : '#gameCanvas'
  })
  const canvas = page.locator(activeCanvas).first()
  await expect(canvas).toBeVisible()
  const png = await canvas.screenshot()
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
  return { png, ...ratios }
}
