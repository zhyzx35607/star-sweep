import { expect, test } from '@playwright/test'

test('inspect mute state during gameplay in mobile browser', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: /开始出击/ }).click()
  await page.screenshot({ path: '/tmp/starsweep-mobile-after-start.png' })
  const mute = page.locator('#mute')
  console.log('before', await mute.count(), await mute.evaluate(button => button.outerHTML))
  await mute.click()
  console.log('after first', await page.locator('#mute').count(), await page.locator('.mute-button').count(), await page.locator('.mute-button').evaluate(button => button.outerHTML))
  await expect(page.locator('.mute-button')).toHaveAttribute('aria-pressed', 'true')
  await page.locator('.mute-button').click()
  console.log('after second', await page.locator('.mute-button').evaluate(button => button.outerHTML))
})
