import { expect, test } from '@playwright/test'

test('responsive StarSweep shell and studio controls load without browser errors', async ({ page }) => {
  const errors: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/')
  await expect(page.getByRole('heading', { name: /Hold the line/ })).toBeVisible()
  await expect(page.locator('#gameCanvas')).toBeVisible()
  await page.getByRole('button', { name: 'STUDIO' }).click()
  await expect(page.getByRole('heading', { name: 'Encounter Studio' })).toBeVisible()
  await page.setViewportSize({ width: 390, height: 844 })
  await expect(page.locator('#gameCanvas')).toBeVisible()
  expect(errors).toEqual([])
})
