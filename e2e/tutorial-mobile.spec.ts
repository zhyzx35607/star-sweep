import { expect, test } from './fixtures'

test('mobile first run leaves the arena clear and keeps the controls guide available', async ({ page }) => {
  test.setTimeout(90_000)
  test.skip((page.viewportSize()?.width ?? 1440) > 760, 'mobile-specific first-run coverage')

  await page.goto('/')
  await page.evaluate(() => window.localStorage.removeItem('starsweep.controls-tutorial.v1'))
  await page.locator('#start').click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })

  const tutorial = page.locator('#controlsTutorial')
  await expect(tutorial).not.toHaveAttribute('open', '')
  await page.locator('#tutorialReplay').click()
  await expect(tutorial).toHaveAttribute('open', '')
  await expect.poll(() => tutorial.evaluate(dialog => (dialog as HTMLDialogElement).matches(':modal'))).toBe(true)
  await page.locator('#tutorialSkip').click()
  await expect(tutorial).not.toHaveAttribute('open', '')
})
