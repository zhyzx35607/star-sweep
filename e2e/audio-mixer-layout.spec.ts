import { expect, test } from './fixtures'

test('opening the audio mixer keeps it in flow and clear of the quick guide', async ({ page }) => {
  await page.goto('/')
  const audioControls = page.locator('.audio-controls')
  await audioControls.locator(':scope > summary').click()
  await expect(audioControls).toHaveAttribute('open', '')

  const layout = await page.evaluate(() => {
    const mixer = document.querySelector<HTMLElement>('.audio-mixer')!.getBoundingClientRect()
    const guide = document.querySelector<HTMLElement>('.quick-guide-card')!.getBoundingClientRect()
    return {
      mixerWidth: mixer.width,
      mixerHeight: mixer.height,
      guideWidth: guide.width,
      guideHeight: guide.height,
      viewportWidth: window.innerWidth,
      horizontalOverlap: mixer.left < guide.right && mixer.right > guide.left,
      verticalOverlap: mixer.top < guide.bottom && mixer.bottom > guide.top,
      overflowX: document.documentElement.scrollWidth > window.innerWidth,
    }
  })

  expect(layout.mixerWidth).toBeGreaterThan(0)
  expect(layout.mixerHeight).toBeGreaterThan(0)
  if (layout.viewportWidth <= 760) {
    expect(layout.guideWidth).toBe(0)
    expect(layout.guideHeight).toBe(0)
  } else {
    expect(layout.guideWidth).toBeGreaterThan(0)
    expect(layout.guideHeight).toBeGreaterThan(0)
    expect(layout.horizontalOverlap && layout.verticalOverlap).toBe(false)
  }
  expect(layout.overflowX).toBe(false)
})
