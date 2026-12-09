import { expect, test } from '@playwright/test'

test('live encyclopedia configures a shared-core sandbox and hands the pilot to the player', async ({ page }) => {
  test.setTimeout(90_000)
  const errors: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') errors.push(message.text())
  })

  await page.goto('/')
  await page.locator('.cockpit-tab').filter({ hasText: '病毒图鉴' }).click()
  await expect(page.locator('#encyclopediaPrimary option')).toHaveCount(18)
  await expect(page.locator('#encyclopediaBoss option')).toHaveCount(20)

  await page.locator('#virusKind').selectOption('6')
  await page.locator('#virusRank').selectOption('1')
  await page.locator('#encyclopediaPrimary').selectOption('0')
  await page.locator('#encyclopediaSupport').selectOption('15')
  await expect(page.locator('#encyclopediaFusion')).toHaveValue('0')
  await page.locator('#encyclopediaPreview').click()
  await expect(page.locator('#status')).toContainText('图鉴沙盒')
  await expect(page.locator('#status')).toContainText('AI 演示')
  await expect(page.locator('#tab-sortie')).toBeChecked()
  await expect(page.locator('#score')).toContainText('帧', { timeout: 10_000 })

  await page.locator('.cockpit-tab').filter({ hasText: '病毒图鉴' }).click()
  await expect(page.locator('#encyclopediaTakeover')).toBeVisible()
  await page.locator('#encyclopediaTakeover').click()
  await expect(page.locator('#status')).toContainText('玩家驾驶')
  await expect(page.locator('#tab-sortie')).toBeChecked()

  await page.locator('.cockpit-tab').filter({ hasText: '病毒图鉴' }).click()
  await page.locator('#virusRank').selectOption('3')
  await expect(page.locator('#encyclopediaBossField')).toBeVisible()
  await expect(page.locator('#encyclopediaPhaseField')).toBeVisible()
  await page.locator('#encyclopediaBoss').selectOption('0')
  await page.locator('#encyclopediaPhase').selectOption('3')
  await page.locator('#encyclopediaPreview').click()
  await expect(page.locator('#status')).toContainText('阶段 III')
  await expect(page.locator('#bossHud')).toBeVisible()
  await expect(page.locator('#bossHudPhase')).toContainText('阶段 III')

  await page.locator('.cockpit-tab').filter({ hasText: '病毒图鉴' }).click()
  await page.locator('#encyclopediaExit').click()
  await expect(page.locator('#encyclopediaNotice')).toContainText('试炼已结束')
  expect(errors).toEqual([])
})
