import { expect, test } from './fixtures'

test('opening the audio mixer keeps it in flow and clear across responsive widths', async ({ page }) => {
  test.setTimeout(120_000)
  await page.goto('/')
  const audioControls = page.locator('.audio-controls')
  await audioControls.locator(':scope > summary').click()
  await expect(audioControls).toHaveAttribute('open', '')

  // Include the exact CSS breakpoint edges and a narrow phone where the three
  // range controls are most likely to force horizontal overflow.
  for (const viewport of [
    { width: 320, height: 700 },
    { width: 360, height: 780 },
    { width: 390, height: 844 },
    { width: 760, height: 900 },
    { width: 761, height: 900 },
    { width: 1024, height: 768 },
    { width: 1440, height: 900 },
  ]) {
    await page.setViewportSize(viewport)
    await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => resolve())))

    const layout = await page.evaluate(() => {
      const rect = (selector: string) => {
        const element = document.querySelector<HTMLElement>(selector)
        if (!element) throw new Error(`Expected layout element ${selector}`)
        const { top, right, bottom, left, width, height } = element.getBoundingClientRect()
        return { top, right, bottom, left, width, height }
      }
      const mixer = rect('.audio-mixer')
      const guide = rect('.quick-guide-card')
      const hud = rect('.arcade-hud')
      const canvas = rect('#gameCanvas')
      const hudOverlay = document.querySelector<HTMLCanvasElement>('.arena-hud-overlay')
      const intersects = (left: typeof mixer, right: typeof mixer) =>
        left.left < right.right && left.right > right.left && left.top < right.bottom && left.bottom > right.top
      return {
        mixer,
        guide,
        hud,
        canvas,
        guideVisible: guide.width > 0 && guide.height > 0,
        mixerHudOverlap: intersects(mixer, hud),
        mixerCanvasOverlap: intersects(mixer, canvas),
        mixerGuideOverlap: intersects(mixer, guide),
        hudOverlayPointerEvents: hudOverlay ? getComputedStyle(hudOverlay).pointerEvents : null,
        viewportWidth: window.innerWidth,
        documentWidth: document.documentElement.scrollWidth,
      }
    })

    expect(layout.mixer.width, `${viewport.width}px mixer width`).toBeGreaterThan(0)
    expect(layout.mixer.height, `${viewport.width}px mixer height`).toBeGreaterThan(0)
    expect(layout.mixer.left, `${viewport.width}px mixer left edge`).toBeGreaterThanOrEqual(0)
    expect(layout.mixer.right, `${viewport.width}px mixer right edge`).toBeLessThanOrEqual(viewport.width)
    expect(layout.hudOverlayPointerEvents, `${viewport.width}px HUD overlay input`).toBe('none')
    expect(layout.mixerHudOverlap, `${viewport.width}px mixer/HUD overlap`).toBe(false)
    expect(layout.mixerCanvasOverlap, `${viewport.width}px mixer/canvas overlap`).toBe(false)
    if (layout.guideVisible) expect(layout.mixerGuideOverlap, `${viewport.width}px mixer/guide overlap`).toBe(false)
    if (viewport.width <= 760) expect(layout.canvas.top, `${viewport.width}px arena top`).toBeGreaterThan(layout.mixer.bottom)
    expect(layout.documentWidth, `${viewport.width}px document width`).toBeLessThanOrEqual(layout.viewportWidth)
  }
})
