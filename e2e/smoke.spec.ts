import { expect, test } from '@playwright/test'

test('responsive StarSweep shell and studio controls load without browser errors', async ({ page }) => {
  const errors: string[] = []
  page.on('requestfailed', request => errors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`))
  page.on('response', response => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
  })
  page.on('pageerror', error => errors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') errors.push(`${message.text()} ${message.location().url}`)
  })
  await page.addInitScript(() => {
    localStorage.setItem('star_sweep_slot', '1')
    localStorage.setItem('virus_hunter_save_1', JSON.stringify({ saveVersion: 16, level: 23, coins: 700, power: 4 }))
  })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/')
  const migrated = await page.evaluate(() => JSON.parse(localStorage.getItem('starsweep.v3.slot.1') ?? 'null'))
  expect(migrated).toMatchObject({ schema: 3, level: 23, credits: 700, progression: { mainPower: 4 } })
  await expect(page.getByRole('heading', { name: /Hold the line/ })).toBeVisible()
  await expect(page.locator('#gameCanvas')).toBeVisible()
  await page.getByRole('button', { name: /Initialize simulation/ }).click()
  await expect(page.locator('#status')).toHaveText('RUST SIMULATION ONLINE · 60 HZ')
  await expect(page.locator('#score')).toContainText('TICK')
  await page.getByRole('button', { name: 'MUTE' }).click()
  await expect(page.getByRole('button', { name: 'UNMUTE' })).toHaveAttribute('aria-pressed', 'true')
  await page.getByRole('button', { name: 'UNMUTE' }).click()
  await page.getByRole('button', { name: 'STUDIO' }).click()
  await expect(page.getByRole('heading', { name: 'Encounter Studio' })).toBeVisible()
  await page.getByRole('button', { name: /SPAWN INTO ARENA/ }).click()
  await expect(page.locator('#status')).toHaveText('STUDIO · VIRUS SPAWNED INTO LIVE SIMULATION')
  await page.setViewportSize({ width: 390, height: 844 })
  await expect(page.locator('#gameCanvas')).toBeVisible()
  expect(errors).toEqual([])
})
