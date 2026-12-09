import { expect, test } from './fixtures'

test('AI Commander exposes live squad DPS and applies the selected spectator speed', async ({ page }) => {
  test.setTimeout(90_000)
  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      mode: 'campaign',
      level: 1,
      seed: 741_923,
      squadSize: 4,
      ships: Array.from({ length: 4 }, (_, slot) => ({
        primaryWeapon: 0,
        supportWeapon: null,
        evolved: [false, false],
        fusionId: null,
        personality: slot === 0 ? 'vanguard' : 'balanced',
      })),
    }))
  })

  await page.goto('/')
  await page.locator('.cockpit-tab').filter({ hasText: '机库整备' }).click()
  await page.locator('#aiCommander').check()
  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await page.locator('.cockpit-tab').filter({ hasText: '出击作战' }).click()
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })

  const panel = page.locator('#aiCommanderPanel')
  await expect(panel).toBeVisible()
  if (test.info().project.name === 'mobile-chromium') {
    await panel.locator('summary').click()
  }
  await expect(page.locator('#aiCommanderSpeedLabel')).toHaveText('1×')
  await expect(panel.locator('[data-ai-speed="1"]')).toHaveAttribute('aria-pressed', 'true')
  await panel.locator('[data-ai-speed="2"]').click()
  await expect(page.locator('#aiCommanderSpeedLabel')).toHaveText('2×')
  await expect(panel.locator('[data-ai-speed="2"]')).toHaveAttribute('aria-pressed', 'true')
  await panel.locator('[data-ai-speed="4"]').click()
  await expect(page.locator('#aiCommanderSpeedLabel')).toHaveText('4×')
  await expect(panel.locator('[data-ai-speed="4"]')).toHaveAttribute('aria-pressed', 'true')

  const stats = page.locator('#aiCommanderStats')
  await expect(stats.getByRole('listitem')).toHaveCount(4)
  await expect(stats).toContainText('DPS')
  await expect.poll(async () => stats.locator('strong').evaluateAll(values =>
    values.reduce((sum, value) => sum + Number.parseInt(value.textContent?.replace(/[^0-9]/g, '') ?? '0', 10), 0),
  ), { timeout: 45_000, intervals: [250, 500, 1_000] }).toBeGreaterThan(0)
})
