import { expect, test } from './fixtures'

test('opening the audio mixer keeps it in flow and clear of the combat HUD', async ({ page }) => {
  await page.goto('/')
  const audioControls = page.locator('.audio-controls')
  await audioControls.locator(':scope > summary').click()
  await expect(audioControls).toHaveAttribute('open', '')

  const layout = await page.evaluate(() => {
    const mixer = document.querySelector<HTMLElement>('.audio-mixer')!.getBoundingClientRect()
    const guide = document.querySelector<HTMLElement>('.quick-guide-card')!.getBoundingClientRect()
    const hud = document.querySelector<HTMLElement>('.arcade-hud')!.getBoundingClientRect()
    const hudOverlay = document.querySelector<HTMLCanvasElement>('.arena-hud-overlay')
    return {
      mixerWidth: mixer.width,
      mixerHeight: mixer.height,
      guideWidth: guide.width,
      guideHeight: guide.height,
      hudTop: hud.top,
      mixerBottom: mixer.bottom,
      mixerHudOverlap: mixer.left < hud.right && mixer.right > hud.left && mixer.top < hud.bottom && mixer.bottom > hud.top,
      hudOverlayPointerEvents: hudOverlay ? getComputedStyle(hudOverlay).pointerEvents : null,
      viewportWidth: window.innerWidth,
      overflowX: document.documentElement.scrollWidth > window.innerWidth,
    }
  })

  expect(layout.mixerWidth).toBeGreaterThan(0)
  expect(layout.mixerHeight).toBeGreaterThan(0)
  expect(layout.guideWidth).toBe(0)
  expect(layout.guideHeight).toBe(0)
  expect(layout.hudOverlayPointerEvents).toBe('none')
  expect(layout.mixerHudOverlap).toBe(false)
  if (layout.viewportWidth <= 760) expect(layout.hudTop).toBeGreaterThan(layout.mixerBottom)
  expect(layout.overflowX).toBe(false)
})
