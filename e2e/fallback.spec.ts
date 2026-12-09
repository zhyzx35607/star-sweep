import { expect, test } from '@playwright/test'

test('sortie renders through Canvas2D when WebGL2 is unavailable', async ({ page }) => {
  test.setTimeout(60_000)
  const browserErrors: string[] = []
  page.on('pageerror', error => browserErrors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') browserErrors.push(message.text())
  })

  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    const probe = window as Window & { __webgl2Requests?: number; __canvas2dDraws?: number }
    probe.__webgl2Requests = 0
    probe.__canvas2dDraws = 0

    const originalGetContext = HTMLCanvasElement.prototype.getContext
    Object.defineProperty(HTMLCanvasElement.prototype, 'getContext', {
      configurable: true,
      value: function (this: HTMLCanvasElement, contextType: string, ...args: unknown[]) {
        if (contextType === 'webgl2') {
          probe.__webgl2Requests = (probe.__webgl2Requests ?? 0) + 1
          return null
        }
        return Reflect.apply(originalGetContext, this, [contextType, ...args])
      },
    })

    const originalFillRect = CanvasRenderingContext2D.prototype.fillRect
    CanvasRenderingContext2D.prototype.fillRect = function (...args: Parameters<typeof originalFillRect>) {
      probe.__canvas2dDraws = (probe.__canvas2dDraws ?? 0) + 1
      originalFillRect.apply(this, args)
    }
  })

  await page.goto('/')
  await expect(page.locator('#gameCanvas')).toBeVisible()
  await expect(page.locator('#start')).toBeEnabled()
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect(page.locator('#score')).toContainText('帧', { timeout: 10_000 })

  const rendererState = await page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const context = canvas.getContext('2d')
    const pixels = context?.getImageData(
      Math.floor(canvas.width / 2),
      Math.floor(canvas.height / 2),
      1,
      1,
    ).data
    const probe = window as Window & { __webgl2Requests?: number; __canvas2dDraws?: number }
    return {
      webgl2Requests: probe.__webgl2Requests ?? 0,
      canvas2dAvailable: context !== null,
      canvas2dDraws: probe.__canvas2dDraws ?? 0,
      pixelEnergy: pixels ? [...pixels].reduce((sum, channel) => sum + channel, 0) : 0,
      fallbackCanvases: document.querySelectorAll('.viewport canvas:not(#gameCanvas)').length,
    }
  })

  expect(rendererState.webgl2Requests).toBeGreaterThan(0)
  expect(rendererState.canvas2dAvailable).toBe(true)
  expect(rendererState.canvas2dDraws).toBeGreaterThan(0)
  expect(rendererState.pixelEnergy).toBeGreaterThan(0)
  expect(rendererState.fallbackCanvases).toBe(0)
  expect(browserErrors).toEqual([])
})
