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
  expect(await lockedPrimary.textContent()).toContain('需达到第 10 关解锁')

  const lockedSupport = wingman.locator('#crew-1-support option[value="0"]')
  await expect(lockedSupport).toBeDisabled()
  expect(await lockedSupport.textContent()).toContain('第 30 关开放协战位')
})

test('early campaign presets replace locked weapons before saving or applying', async ({ page }) => {
  await page.goto('/')
  await page.locator('.cockpit-tab.is-primary-tab').filter({ hasText: '机库升级' }).click()

  await page.locator('#squadPreset').selectOption('iron-triangle')

  await expect(page.locator('#hangarNotice')).toContainText('尚未解锁的武器已替换为可用武器')
  const selections = await page.locator('#pilotPrimary, #pilotSupport, #crewSlots select[id$="-primary"], #crewSlots select[id$="-support"]')
    .evaluateAll(selects => selects.map(select => {
      const input = select as HTMLSelectElement
      return {
        label: input.getAttribute('aria-label'),
        value: input.value,
        selectedOptionDisabled: input.selectedOptions[0]?.disabled ?? false,
      }
    }))
  expect(selections.length).toBeGreaterThan(2)
  for (const selection of selections) expect(selection.selectedOptionDisabled).toBe(false)

  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText(/配置失败|尚未解锁/)
})

test('a locked preset loadout is made usable and accepted with a clear status', async ({ page }) => {
  await page.goto('/')
  await page.locator('.squad-console > summary').click()
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  await page.locator('#squadPreset').selectOption('star-fleet')
  await expect(page.locator('#squadSize')).toHaveValue('10')
  await expect(page.locator('#hangarNotice')).toContainText('尚未解锁的武器已替换为可用武器')

  const lockedWingmanWeapon = page.locator('#crewSlots [data-crew-slot="2"] #crew-2-primary option[value="2"]')
  await expect(lockedWingmanWeapon).toBeDisabled()
  expect(await lockedWingmanWeapon.textContent()).toContain('需达到第 10 关解锁')

  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText('配置失败')
})
