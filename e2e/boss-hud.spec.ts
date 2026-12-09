import { expect, test } from '@playwright/test'
import { chooseFutureDrafts } from './fixtures'

test('Boss Rush plays its authored encounter and updates the in-battle boss HUD', async ({ page }) => {
  test.setTimeout(120_000)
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
    const probe = window as Window & { __bossBreakCallouts?: number; __bossStaggerPeaks?: number[] }
    probe.__bossBreakCallouts = 0
    probe.__bossStaggerPeaks = []
    const originalFillText = CanvasRenderingContext2D.prototype.fillText
    CanvasRenderingContext2D.prototype.fillText = function (...args: Parameters<typeof originalFillText>) {
      if (args[0] === '破防') probe.__bossBreakCallouts = (probe.__bossBreakCallouts ?? 0) + 1
      return originalFillText.apply(this, args)
    }
    const observeStagger = (): void => {
      const stagger = document.querySelector<HTMLElement>('#bossHudStagger')
      if (!stagger || stagger.dataset.e2eObserved === 'true') return
      stagger.dataset.e2eObserved = 'true'
      const collect = (): void => {
        const width = Number.parseFloat(stagger.style.width)
        if (Number.isFinite(width)) probe.__bossStaggerPeaks?.push(width)
      }
      collect()
      new MutationObserver(collect).observe(stagger, { attributes: true, attributeFilter: ['style'] })
    }
    new MutationObserver(observeStagger).observe(document, { subtree: true, childList: true })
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

  const draft = page.locator('#roguelikeDraft')
  await expect(draft).toBeVisible({ timeout: 30_000 })
  await draft.locator('[data-draft-choice="0"]').click()
  await expect(draft).toBeHidden()
  await chooseFutureDrafts(page)

  const bossHud = page.locator('#bossHud')
  await expect(bossHud).toBeVisible({ timeout: 30_000 })
  await expect(bossHud).toContainText('BOSS')
  await expect(page.locator('#bossHudPhase')).toContainText('阶段', { timeout: 30_000 })
  await expect(page.locator('#bossHudPhase')).toContainText('阶段 I', { timeout: 30_000 })
  await expect.poll(async () => page.locator('#bossHudHealth').evaluate(element => {
    const width = Number.parseFloat((element as HTMLElement).style.width)
    return Number.isFinite(width) && width > 0
  }), { timeout: 10_000 }).toBe(true)

  await expect.poll(async () => page.locator('#bossHudStagger').evaluate(element =>
    Number.parseFloat((element as HTMLElement).style.width),
  ), { timeout: 30_000 }).toBeGreaterThan(0)
  await expect.poll(async () => page.locator('#bossHudPhase').textContent(), { timeout: 90_000 })
    .toContain('阶段 II')
  await expect.poll(async () => page.evaluate(() => Math.max(...(
    (window as Window & { __bossStaggerPeaks?: number[] }).__bossStaggerPeaks ?? [0]
  ))), { timeout: 90_000 }).toBeGreaterThanOrEqual(100)
  await expect.poll(async () => page.evaluate(() =>
    (window as Window & { __bossBreakCallouts?: number }).__bossBreakCallouts ?? 0,
  ), { timeout: 90_000 }).toBeGreaterThan(0)
  expect(browserErrors).toEqual([])
})
