import { expect, selectCockpitTab, test } from './fixtures'

async function openBalanceStudio(page: import('@playwright/test').Page): Promise<void> {
  await page.goto('/')
  await selectCockpitTab(page, '#tab-laboratory', '平衡实验室')
  await expect(page.getByRole('heading', { name: '平衡实验室' })).toBeVisible()
}

test('Balance Studio runs and reports real WASM campaign samples', async ({ page }) => {
  test.setTimeout(120_000)
  await openBalanceStudio(page)
  await page.locator('#studioLevel').fill('5')
  await page.locator('#studioSquadSize').selectOption('2')
  await page.locator('#studioWeapon').selectOption('0')
  await expect(page.locator('#studioRelics option')).toHaveCount(48)
  await page.locator('#studioRelics').selectOption(['0', '47'])
  await page.locator('#studioAiPersonalities select').nth(0).selectOption('4')
  await page.locator('#studioSampleCount').selectOption('50')
  await page.getByRole('button', { name: '开始仿真' }).click()
  await expect.poll(async () => page.evaluate(() => {
    const progress = document.querySelector('#studioProgress')?.textContent ?? ''
    if (progress === '仿真已停止。') {
      return `${progress} ${document.querySelector('#studioConfigNotice')?.textContent ?? ''}`
    }
    return progress
  }), { timeout: 110_000 }).toBe('已完成 50 / 50 局仿真。')
  await expect(page.locator('#studioResults')).toContainText('通关率')
  await expect(page.locator('#studioResults')).toContainText('哈希复核')
  await expect(page.locator('#studioResults')).toContainText('一致')
  await expect(page.locator('#studioResults').getByRole('img', { name: /通关耗时分布/ })).toBeVisible()
})

test('custom-wave Studio unlocks late weapons from the selected sortie level', async ({ page }) => {
  test.setTimeout(120_000)
  await openBalanceStudio(page)
  await page.locator('#studioScenarioKind').selectOption('custom-wave')
  await expect(page.locator('#studioLevel')).toBeEnabled()
  await page.locator('#studioLevel').fill('180')
  await page.locator('#studioWeapon').selectOption('17')
  await page.locator('#studioEnemyCount').fill('1')
  await expect(page.locator('#studioFormation option')).toHaveCount(36)
  await page.locator('#studioFormation').selectOption('35')
  await page.locator('#studioVirusRoster').selectOption('0')
  await page.locator('#studioSampleCount').selectOption('50')
  await page.getByRole('button', { name: '开始仿真' }).click()
  await expect(page.locator('#studioProgress')).toHaveText('已完成 50 / 50 局仿真。', { timeout: 110_000 })
  const thermonuclearWeapon = page.locator('.studio-damage-row').filter({ hasText: '核子打击' })
  await expect.poll(async () => Number.parseInt(
    (await thermonuclearWeapon.locator('strong').textContent())?.match(/·\s*(\d+) 局/)?.[1] ?? '0',
    10,
  )).toBeGreaterThanOrEqual(1)
  await expect(thermonuclearWeapon.locator('strong')).not.toHaveText('该场景尚未解锁')
  await expect(page.locator('#studioLaunchScenario')).toContainText('进入这次自定义波次')
  await expect(page.locator('.studio-launch-row')).toContainText('阵型 36')
  await page.locator('#studioLaunchScenario').click()
  await expect(page.locator('#status')).toHaveText('Studio 自定义波次 · 60 Hz')
  await expect(page.locator('#pause')).toBeEnabled()
})

test('Boss Studio runs the selected authored encounter and reports arrivals', async ({ page }) => {
  test.setTimeout(120_000)
  await openBalanceStudio(page)
  await page.locator('#studioScenarioKind').selectOption('boss-encounter')
  await expect(page.locator('#studioLevel')).toBeDisabled()
  await expect(page.locator('#studioBossField')).toBeVisible()
  await expect(page.locator('#studioBossLineupField')).toBeVisible()
  await page.locator('#studioBoss').selectOption('1')
  await page.locator('#studioAddBoss').click()
  await page.locator('#studioBossLineup select').nth(0).selectOption('0')
  await page.locator('#studioAddBoss').click()
  await page.locator('#studioBossLineup select').nth(1).selectOption('1')
  await page.locator('#studioRelics').selectOption(['1', '12', '47'])
  await page.locator('#studioTier').fill('1')
  await page.locator('#studioSquadSize').selectOption('4')
  await page.locator('#studioAiPersonalities select').nth(0).selectOption('5')
  await page.locator('#studioAiPersonalities select').nth(1).selectOption('3')
  await page.locator('#studioAiPersonalities select').nth(2).selectOption('4')
  await page.locator('#studioSampleCount').selectOption('50')
  await page.getByRole('button', { name: '开始仿真' }).click()
  await expect(page.locator('#studioProgress')).toHaveText('已完成 50 / 50 局仿真。', { timeout: 110_000 })
  await expect(page.locator('#studioResults')).toContainText('APEX-01')
  await expect(page.locator('#studioResults')).toContainText('TITAN-02')
  await expect(page.locator('#studioResults')).toContainText('目标 Boss 出场数')
  await expect(page.locator('#studioResults')).toContainText('50 / 50')
  await expect(page.locator('#studioLaunchScenario')).toContainText('进入这场 Boss 试炼')
  await page.locator('#studioLaunchScenario').click()
  await expect(page.locator('#status')).toHaveText('Studio Boss 试炼 · 60 Hz')
  await expect(page.locator('#pause')).toBeEnabled()
})
