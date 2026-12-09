import { expect, test } from './fixtures'

test('configurable wingmen follow live squad commands', async ({ page }) => {
  test.setTimeout(90_000)
  await page.goto('/')
  await page.locator('.cockpit-tab').filter({ hasText: '机库整备' }).click()
  await expect(page.getByRole('heading', { name: '机库整备' })).toBeVisible()
  await page.locator('.cockpit-tab').filter({ hasText: '出击作战' }).click()
  await page.locator('#squadSize').selectOption('10')
  await expect(page.locator('#squadReadout')).toContainText('10 艘战机 · 1 名人类 · 9 架 AI 僚机')
  await page.getByRole('button', { name: /集火/ }).click()
  await expect(page.getByRole('button', { name: /集火/ })).toHaveAttribute('aria-pressed', 'true')
  await page.locator('.cockpit-tab').filter({ hasText: '机库整备' }).click()
  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await page.locator('.cockpit-tab').filter({ hasText: '出击作战' }).click()

  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  const tutorial = page.locator('#controlsTutorial')
  if (await tutorial.evaluate(element => (element as HTMLDialogElement).open)) {
    await page.locator('#tutorialSkip').click({ force: true })
    await expect(tutorial).not.toHaveAttribute('open', '')
  }
  await expect(page.locator('#score')).toContainText('编队 10 艘', { timeout: 20_000 })
  await expect(page.locator('#hudShips')).toHaveText('10')
  await page.keyboard.press('e')
  await expect(page.getByRole('button', { name: /散开/ })).toHaveAttribute('aria-pressed', 'true')
  await page.keyboard.press('g')
  await expect(page.getByRole('button', { name: /全力进攻/ })).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('#squadReadout')).toContainText('全力进攻')
})
