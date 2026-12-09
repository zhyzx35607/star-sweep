import { expect, test } from '@playwright/test'
import { chooseFutureDrafts } from './fixtures'

type PilotPosition = { x: number; y: number }

test('pointer and touch controls move the Rust pilot in the rendered WASM snapshot', async ({ page }) => {
  test.setTimeout(60_000)
  const browserErrors: string[] = []
  page.on('pageerror', error => browserErrors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') browserErrors.push(message.text())
  })
  page.on('requestfailed', request => browserErrors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`))
  page.on('response', response => {
    if (response.status() >= 400) browserErrors.push(`${response.status()} ${response.url()}`)
  })

  await page.addInitScript(() => {
    const probe = window as Window & { __pilotRenderPositions?: PilotPosition[] }
    probe.__pilotRenderPositions = []
    const glPrototype = WebGL2RenderingContext.prototype
    const originalBufferSubData = glPrototype.bufferSubData
    glPrototype.bufferSubData = function (target, destinationOffset, source, sourceOffset, length) {
      if (target === this.ARRAY_BUFFER && source instanceof Float32Array) {
        const start = sourceOffset ?? 0
        const end = length === undefined ? source.length : start + length
        for (let offset = start; offset + 11 < end; offset += 12) {
          // Renderer instance shape 0 is the lead ship generated from the Rust
          // render snapshot; this reads its uploaded x/y, not a UI-side position.
          if (source[offset + 8] === 0) {
            probe.__pilotRenderPositions?.push({ x: source[offset]!, y: source[offset + 1]! })
          }
        }
        if ((probe.__pilotRenderPositions?.length ?? 0) > 240) {
          probe.__pilotRenderPositions?.splice(0, (probe.__pilotRenderPositions?.length ?? 0) - 240)
        }
      }
      originalBufferSubData.call(this, target, destinationOffset, source, sourceOffset, length)
    }
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
  })

  await page.goto('/')
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect.poll(async () => page.evaluate(() =>
    (window as Window & { __pilotRenderPositions?: PilotPosition[] }).__pilotRenderPositions?.length ?? 0,
  )).toBeGreaterThan(2)

  const initial = await readLastPilotPosition(page)
  const canvas = await page.locator('#gameCanvas').boundingBox()
  expect(canvas).not.toBeNull()
  const target = {
    x: canvas!.x + canvas!.width * 0.76,
    y: canvas!.y + canvas!.height * 0.48,
  }
  if (test.info().project.name === 'mobile-chromium') {
    await page.touchscreen.tap(target.x, target.y)
  } else {
    await page.mouse.move(target.x, target.y, { steps: 8 })
  }

  await expect.poll(async () => {
    const current = await readLastPilotPosition(page)
    return Math.hypot(current.x - initial.x, current.y - initial.y)
  }, { timeout: 5_000 }).toBeGreaterThan(8)
  expect(browserErrors).toEqual([])
})

test('holding the overdrive input activates the Rust charge and renders its combat event', async ({ page }) => {
  test.setTimeout(150_000)
  const browserErrors: string[] = []
  page.on('pageerror', error => browserErrors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') browserErrors.push(message.text())
  })
  page.on('requestfailed', request => browserErrors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`))
  page.on('response', response => {
    if (response.status() >= 400) browserErrors.push(`${response.status()} ${response.url()}`)
  })

  await page.addInitScript(() => {
    const probe = window as Window & { __overdriveCallouts?: number }
    probe.__overdriveCallouts = 0
    const originalFillText = CanvasRenderingContext2D.prototype.fillText
    CanvasRenderingContext2D.prototype.fillText = function (...args: Parameters<typeof originalFillText>) {
      if (args[0] === '暴走') probe.__overdriveCallouts = (probe.__overdriveCallouts ?? 0) + 1
      return originalFillText.apply(this, args)
    }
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
      mode: 'boss-rush',
      level: 1,
      seed: 741_923,
      squadSize: 4,
      ships: Array.from({ length: 4 }, (_, slot) => ({
        primaryWeapon: 17,
        supportWeapon: 0,
        evolved: [true, false],
        fusionId: null,
        personality: ['vanguard', 'gunship', 'sniper', 'guardian'][slot],
      })),
    }))
  })

  await page.goto('/')
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#roguelikeDraft')).toBeVisible({ timeout: 30_000 })
  await page.locator('#roguelikeDraft [data-draft-choice="0"]').click()
  await chooseFutureDrafts(page, /擦弹电容|超载引擎/)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz')
  await expect(page.locator('#bossHud')).toBeVisible({ timeout: 30_000 })

  // Boss phase transitions convert its cleared projectile fields into charge.
  // Wait on the Rust-backed HUD value rather than treating a keypress alone as
  // proof that an undercharged activation succeeded.
  await expect.poll(async () => Number.parseInt(await page.locator('#hudOverdriveValue').textContent() ?? '0', 10), {
    timeout: 110_000,
    intervals: [250, 500, 1_000],
  }).toBeGreaterThanOrEqual(80)

  if (test.info().project.name === 'mobile-chromium') {
    const button = await page.locator('#mobileOverdrive').boundingBox()
    expect(button).not.toBeNull()
    const session = await page.context().newCDPSession(page)
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: [{ x: button!.x + button!.width / 2, y: button!.y + button!.height / 2 }],
    })
    await expect.poll(async () => page.evaluate(() =>
      (window as Window & { __overdriveCallouts?: number }).__overdriveCallouts ?? 0,
    ), { timeout: 5_000 }).toBeGreaterThan(0)
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
    await session.detach()
  } else {
    await page.keyboard.down('Space')
    await expect.poll(async () => page.evaluate(() =>
      (window as Window & { __overdriveCallouts?: number }).__overdriveCallouts ?? 0,
    ), { timeout: 5_000 }).toBeGreaterThan(0)
    await page.keyboard.up('Space')
  }

  await expect.poll(async () => Number.parseInt(await page.locator('#hudOverdriveValue').textContent() ?? '100', 10))
    .toBeLessThan(80)
  expect(browserErrors).toEqual([])
})

async function readLastPilotPosition(page: import('@playwright/test').Page): Promise<PilotPosition> {
  const positions = await page.evaluate(() =>
    (window as Window & { __pilotRenderPositions?: PilotPosition[] }).__pilotRenderPositions ?? [],
  )
  const position = positions.at(-1)
  if (!position) throw new Error('Rust render bridge has not uploaded a pilot position')
  return position
}
