import { expect, selectCockpitTab, test } from './fixtures'

// The app initializes its WebGL renderer before the first interaction. Keep
// the UI assertions unchanged while allowing that startup work on loaded CI hosts.
test.setTimeout(60_000)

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

test('locked weapon selections are corrected before they can be applied', async ({ page }) => {
  await page.goto('/')
  await page.locator('.squad-console > summary').click()
  await page.locator('#squadSize').selectOption('2')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  const lockedPrimary = page.locator('#pilotPrimary option[value="2"]')
  await expect(lockedPrimary).toBeDisabled()
  expect(await lockedPrimary.textContent()).toContain('需达到第 10 关解锁')

  // Model stale saved state and automation that bypasses the native disabled option.
  await page.locator('#pilotPrimary').evaluate(select => {
    const input = select as HTMLSelectElement
    input.value = '2'
    input.dispatchEvent(new Event('change', { bubbles: true }))
  })

  await expect(page.locator('#pilotPrimary')).toHaveValue('0')
  await expect(page.locator('#hangarNotice')).toContainText('主舰的主武器「轨道激光」尚未解锁')
  await expect(page.locator('#hangarNotice')).toContainText('已自动调整为「能量炮」')

  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText(/配置失败|尚未解锁/)
})

test('apply corrects a stale locked weapon and keeps the exact reason visible', async ({ page }) => {
  await page.goto('/')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  const primaryWeapon = page.locator('#pilotPrimary')
  await primaryWeapon.evaluate(select => {
    const input = select as HTMLSelectElement
    input.value = '2'
  })

  await page.locator('#applyHangar').click()

  await expect(primaryWeapon).toHaveValue('0')
  await expect(page.locator('#hangarNotice')).toContainText('主舰的主武器「轨道激光」尚未解锁：需达到第 10 关')
  await expect(page.locator('#hangarNotice')).toContainText('已自动调整为「能量炮」')
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText('配置失败')
})

test('early campaign presets replace locked weapons before saving or applying', async ({ page }) => {
  await page.goto('/')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  await page.locator('#squadPreset').selectOption('iron-triangle')

  await expect(page.locator('#hangarNotice')).toContainText('尚未解锁')
  await expect(page.locator('#hangarNotice')).toContainText('已自动调整为')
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
  await expect(page.locator('#hangarNotice')).toContainText('尚未解锁')
  await expect(page.locator('#hangarNotice')).toContainText('已自动调整为')

  const lockedWingmanWeapon = page.locator('#crewSlots [data-crew-slot="2"] #crew-2-primary option[value="2"]')
  await expect(lockedWingmanWeapon).toBeDisabled()
  expect(await lockedWingmanWeapon.textContent()).toContain('需达到第 10 关解锁')

  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText('配置失败')
})

test('duplicate support weapons are disabled and automatically cleared', async ({ page }) => {
  await page.goto('/')
  await page.locator('.squad-console > summary').click()
  await page.locator('#squadSize').selectOption('2')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')
  await page.locator('#campaignLevel').fill('30')
  await page.locator('#campaignLevel').dispatchEvent('change')

  const pilotPrimary = page.locator('#pilotPrimary')
  const pilotSupport = page.locator('#pilotSupport')
  await pilotSupport.selectOption('')
  await pilotPrimary.selectOption('0')
  await pilotSupport.selectOption('1')
  await pilotPrimary.selectOption('1')

  const duplicatePilotWeapon = pilotSupport.locator('option[value="1"]')
  await expect(duplicatePilotWeapon).toBeDisabled()
  await expect(duplicatePilotWeapon).toContainText('不可选：与当前主武器相同')
  await expect(pilotSupport).toHaveValue('')
  await expect(page.locator('#hangarNotice')).toContainText('主舰的协战武器「日冕火焰」与当前主武器「日冕火焰」重复，已自动调整为「无协战武器」。')

  const wingman = page.locator('#crewSlots [data-crew-slot="1"]')
  const wingmanPrimary = wingman.locator('#crew-1-primary')
  const wingmanSupport = wingman.locator('#crew-1-support')
  await wingmanSupport.selectOption('')
  await wingmanPrimary.selectOption('0')
  await wingmanSupport.selectOption('1')
  await wingmanPrimary.selectOption('1')

  const duplicateWingmanWeapon = wingmanSupport.locator('option[value="1"]')
  await expect(duplicateWingmanWeapon).toBeDisabled()
  await expect(duplicateWingmanWeapon).toContainText('不可选：与当前主武器相同')
  await expect(wingmanSupport).toHaveValue('')
  await expect(page.locator('#hangarNotice')).toContainText('战机 02的协战武器「日冕火焰」与当前主武器「日冕火焰」重复，已自动调整为「无协战武器」。')

  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText(/配置失败|不能相同/)
})

test('forced locked support and wingman selections are corrected with their unlock reasons', async ({ page }) => {
  await page.goto('/')
  await page.locator('.squad-console > summary').click()
  await page.locator('#squadSize').selectOption('2')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  await page.locator('#pilotSupport').evaluate(select => {
    const input = select as HTMLSelectElement
    input.value = '1'
    input.dispatchEvent(new Event('change', { bubbles: true }))
  })
  await expect(page.locator('#pilotSupport')).toHaveValue('')
  await expect(page.locator('#hangarNotice')).toContainText('主舰的协战武器「日冕火焰」尚未解锁：第 30 关开放协战位')

  const wingmanPrimary = page.locator('#crewSlots [data-crew-slot="1"] #crew-1-primary')
  await wingmanPrimary.evaluate(select => {
    const input = select as HTMLSelectElement
    input.value = '2'
    input.dispatchEvent(new Event('change', { bubbles: true }))
  })
  await expect(wingmanPrimary).toHaveValue('0')
  await expect(page.locator('#hangarNotice')).toContainText('战机 02的主武器「轨道激光」尚未解锁：需达到第 10 关')

  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
  await expect(page.locator('#hangarNotice')).not.toContainText(/配置失败|尚未解锁/)
})

test('lowering the sortie level immediately removes newly locked selections', async ({ page }) => {
  await page.goto('/')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  await page.locator('#campaignLevel').fill('160')
  await page.locator('#campaignLevel').dispatchEvent('change')
  const primary = page.locator('#pilotPrimary')
  await primary.selectOption('15')
  await expect(primary).toHaveValue('15')
  await expect(primary.locator('option[value="15"]')).toBeEnabled()

  await page.locator('#campaignLevel').fill('1')
  await expect(primary).toHaveValue('0')
  await expect(primary.locator('option[value="15"]')).toBeDisabled()
  await expect(primary.locator('option[value="15"]')).toContainText('需达到第 160 关解锁')
  await expect(page.locator('#hangarNotice')).toContainText('主舰的主武器「连锁闪电」尚未解锁：需达到第 160 关')
})

test('weapon build map shows independent slot locks and remains read-only', async ({ page }) => {
  await page.goto('/')
  await selectCockpitTab(page, '#tab-hangar', '机库升级')

  const weaponCards = page.locator('#weaponEvolutionMap .weapon-map-card')
  await expect(weaponCards).toHaveCount(18)

  const energyCannon = page.locator('#weaponEvolutionMap [data-weapon-index="0"]')
  await expect(energyCannon).toBeVisible()
  await expect(energyCannon).toHaveAttribute('data-locked', 'false')
  await expect(energyCannon).toHaveAttribute('data-primary-locked', 'false')
  await expect(energyCannon).toHaveAttribute('data-support-locked', 'true')
  await expect(energyCannon).toContainText('主武器已解锁')
  await expect(energyCannon).toContainText('🔒 协战：第 30 关开放协战位')

  const orbitalLaser = page.locator('#weaponEvolutionMap [data-weapon-index="2"]')
  await expect(orbitalLaser).toBeVisible()
  await expect(orbitalLaser).toHaveAttribute('data-locked', 'true')
  await expect(orbitalLaser).toHaveAttribute('data-primary-locked', 'true')
  await expect(orbitalLaser).toHaveAttribute('data-support-locked', 'true')
  await expect(orbitalLaser).toContainText('🔒 主武器：需达到第 10 关解锁')
  await expect(orbitalLaser).toContainText('🔒 协战：第 30 关开放协战位；第 10 关解锁「轨道激光」')

  const beforeClicks = await page.evaluate(() => ({
    primary: (document.querySelector<HTMLSelectElement>('#pilotPrimary'))?.value ?? null,
    support: (document.querySelector<HTMLSelectElement>('#pilotSupport'))?.value ?? null,
    hangar: localStorage.getItem('starsweep.hangar.v1'),
    progression: localStorage.getItem('starsweep.v3.slot.1'),
  }))

  await energyCannon.click()
  await orbitalLaser.click()

  const afterClicks = await page.evaluate(() => ({
    primary: (document.querySelector<HTMLSelectElement>('#pilotPrimary'))?.value ?? null,
    support: (document.querySelector<HTMLSelectElement>('#pilotSupport'))?.value ?? null,
    hangar: localStorage.getItem('starsweep.hangar.v1'),
    progression: localStorage.getItem('starsweep.v3.slot.1'),
  }))
  expect(afterClicks).toEqual(beforeClicks)

  await page.locator('#campaignLevel').fill('30')
  await page.locator('#campaignLevel').dispatchEvent('change')

  await expect(energyCannon).toHaveAttribute('data-locked', 'false')
  await expect(energyCannon).toHaveAttribute('data-primary-locked', 'false')
  await expect(energyCannon).toHaveAttribute('data-support-locked', 'false')
  await expect(energyCannon).toContainText('主武器已解锁')
  await expect(energyCannon).toContainText('协战已解锁')
})
