import { expect, test } from '@playwright/test'

test('Rust draft offers pause the sortie and resume after a button or 1/2/3 selection', async ({ page }) => {
  test.setTimeout(90_000)
  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      mode: 'boss-rush',
      level: 1,
      seed: 741_923,
      squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }],
    }))
  })

  for (const selection of ['button', 'keyboard'] as const) {
    await page.goto('/')
    await page.getByRole('button', { name: /开始出击/ }).click()
    await expect(page.locator('#status')).toHaveText(/引擎运行中 · 60 Hz|呼吸波 · 选择一项战术强化/)

    const draft = page.locator('#roguelikeDraft')
    await expect(draft).toBeVisible({ timeout: 45_000 })
    const choices = draft.locator('[data-draft-choice]')
    await expect(choices).toHaveCount(3)
    const offeredCards = (await choices.allTextContents()).map(text => text.trim())
    expect(offeredCards.every(Boolean)).toBe(true)
    expect(new Set(offeredCards).size).toBe(3)
    for (let index = 0; index < 3; index++) {
      await expect(choices.nth(index)).toBeEnabled()
    }

    const tickBeforeChoice = readTick(await page.locator('#score').textContent())
    if (selection === 'button') {
      await choices.nth(0).click()
    } else {
      await page.keyboard.press('2')
    }

    await expect(draft).toBeHidden()
    await expect.poll(async () => readTick(await page.locator('#score').textContent()))
      .toBeGreaterThan(tickBeforeChoice)
  }
})

function readTick(value: string | null): number {
  return Number(value?.match(/帧\s+(\d+)/)?.[1] ?? 0)
}
