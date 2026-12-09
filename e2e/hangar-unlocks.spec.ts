import { expect, selectCockpitTab, test } from './fixtures'

test('new wingman slots show disabled weapons with their unlock requirements', async ({ page }) => {
  await page.goto('/')
  await page.locator('.squad-console > summary').click()
  await page.locator('#squadSize').selectOption('2')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  const wingman = page.locator('#crewSlots [data-crew-slot="1"]')
  await expect(wingman).toBeVisible()

  const lockedPrimary = wingman.locator('#crew-1-primary option[value="2"]')
  await expect(lockedPrimary).toBeDisabled()
  await expect(lockedPrimary).toContainText('需达到第 10 关解锁')

  const lockedSupport = wingman.locator('#crew-1-support option[value="0"]')
  await expect(lockedSupport).toBeDisabled()
  await expect(lockedSupport).toContainText('第 30 关开放协战位')
})
