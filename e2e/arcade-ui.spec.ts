import { mkdir, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import { expect, test } from './fixtures'

test('the arcade cockpit stays simple, readable, and usable at desktop and mobile sizes', async ({ page }) => {
  test.setTimeout(90_000)
  await page.goto('/')

  const landingCopy = await page.locator('body').innerText()
  expect(landingCopy).not.toMatch(/Hold the line against the void|01\s*\/\s*CORE/i)

  await expect(page.locator('#tab-sortie')).toBeChecked()
  await expect(page.locator('#start')).toBeVisible()
  await expect(page.locator('#tab-hangar')).toBeVisible()

  const toolsMenu = page.locator('.cockpit-tools-menu')
  await expect(toolsMenu).not.toHaveAttribute('open', '')
  await expect(page.locator('#tab-encyclopedia')).toBeHidden()
  await expect(page.locator('#tab-replay')).toBeHidden()
  await expect(page.locator('#tab-laboratory')).toBeHidden()

  const squadConsole = page.locator('.squad-console')
  await expect(squadConsole).not.toHaveAttribute('open', '')
  await expect(page.locator('#squadSize')).toHaveValue('1')
  await expect(page.locator('#tacticalOverlay')).toBeHidden()
  await expect(page.locator('.command-wheel')).toBeHidden()

  await page.locator('#tab-hangar').locator('xpath=..').click()
  await expect(page.locator('#tab-hangar')).toBeChecked()
  await expect(page.locator('#hangarTitle')).toBeVisible()
  await page.locator('#tab-sortie').locator('xpath=..').click()
  await expect(page.locator('#tab-sortie')).toBeChecked()

  const initialLayout = await inspectLayout(page)
  expect(initialLayout.documentWidth).toBeLessThanOrEqual(initialLayout.innerWidth)
  expect(initialLayout.canvasWidth).toBeGreaterThan(0)
  expect(initialLayout.canvasHeight).toBeGreaterThan(0)
  expect(initialLayout.canvasCenterOffset).toBeLessThanOrEqual(3)
  expect(initialLayout.primaryActionHeight).toBeGreaterThanOrEqual(initialLayout.isMobile ? 40 : 32)
  expect(initialLayout.advancedPanelHeight).toBeLessThanOrEqual(52)

  const audioControls = page.locator('.audio-controls')
  await audioControls.locator(':scope > summary').click()
  await expect(audioControls).toHaveAttribute('open', '')
  const mixerLayout = await inspectMixerLayout(page)
  expect(mixerLayout.mixerWidth).toBeGreaterThan(0)
  expect(mixerLayout.mixerHeight).toBeGreaterThan(0)
  expect(mixerLayout.mixerCoversHud).toBe(false)
  expect(mixerLayout.mixerCoversGuide).toBe(false)
  expect(mixerLayout.documentWidth).toBeLessThanOrEqual(mixerLayout.innerWidth)

  await audioControls.locator(':scope > summary').click()
  const combatInfoFontSizes = await page.locator('.telemetry-row, .overdrive-hud')
    .evaluateAll(elements => elements.map(element => Number.parseFloat(getComputedStyle(element).fontSize)))
  expect(combatInfoFontSizes.length).toBeGreaterThan(0)
  expect(Math.min(...combatInfoFontSizes), 'combat telemetry must stay readable at 12px or larger').toBeGreaterThanOrEqual(12)

  const overlay = await page.evaluate(() => {
    const element = document.querySelector<HTMLCanvasElement>('.arena-hud-overlay')
    if (!element) return null
    const style = getComputedStyle(element)
    return {
      backgroundColor: style.backgroundColor,
      backgroundImage: style.backgroundImage,
      opacity: Number(style.opacity),
      pointerEvents: style.pointerEvents,
      borderWidth: style.borderWidth,
      boxShadow: style.boxShadow,
    }
  })
  expect(overlay, 'the renderer should mount its HUD canvas over the arena').not.toBeNull()
  expect(overlay).toMatchObject({
    backgroundColor: 'rgba(0, 0, 0, 0)',
    backgroundImage: 'none',
    opacity: 1,
    pointerEvents: 'none',
    borderWidth: '0px',
    boxShadow: 'none',
  })

  // Capture the cockpit before starting the live WebGL loop. Taking screenshots
  // while the renderer is animating can stall Chromium on mobile GPUs.
  const screenshot = await page.screenshot({
    fullPage: false,
    scale: initialLayout.isMobile ? 'css' : 'device',
  })
  const screenshotPath = test.info().outputPath(`arcade-ui-${test.info().project.name}.png`)
  await mkdir(dirname(screenshotPath), { recursive: true })
  await writeFile(screenshotPath, screenshot)
  await test.info().attach(`arcade-ui-${test.info().project.name}.png`, {
    path: screenshotPath,
    contentType: 'image/png',
  })

  await page.locator('#start').click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
  await expect(page.locator('#score')).toContainText('帧')

  for (const selector of [
    '[data-stat="level"]',
    '[data-stat="wave"]',
    '[data-stat="remaining"]',
    '[data-stat="hp"]',
    '[data-stat="shield"]',
    '[data-stat="credits"]',
    '[data-stat="weapons"]',
    '[data-stat="combo"]',
    '[data-stat="score"]',
    '.overdrive-hud',
  ]) {
    await expect(page.locator(selector)).toBeVisible()
  }
  await expect(page.locator('#hudWave')).not.toBeEmpty()
  await expect(page.locator('#hudHp')).toContainText('%')
  await expect(page.locator('#hudShield')).toContainText('%')
  await expect(page.locator('#hudCredits')).not.toBeEmpty()
  await expect(page.locator('#hudWeapons')).not.toBeEmpty()
  await expect(page.locator('#hudOverdriveValue')).toContainText('%')
})

async function inspectLayout(page: import('@playwright/test').Page) {
  return page.evaluate(() => {
    const viewport = document.querySelector<HTMLElement>('.viewport')!
    const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const viewportBox = viewport.getBoundingClientRect()
    const canvasBox = canvas.getBoundingClientRect()
    const startBox = document.querySelector<HTMLElement>('#start')!.getBoundingClientRect()
    const advancedPanelBox = document.querySelector<HTMLElement>('.squad-console')!.getBoundingClientRect()
    return {
      innerWidth: window.innerWidth,
      documentWidth: document.documentElement.scrollWidth,
      isMobile: window.innerWidth <= 760,
      canvasWidth: canvasBox.width,
      canvasHeight: canvasBox.height,
      canvasCenterOffset: Math.abs((canvasBox.left + canvasBox.right) / 2 - (viewportBox.left + viewportBox.right) / 2),
      primaryActionHeight: startBox.height,
      advancedPanelHeight: advancedPanelBox.height,
    }
  })
}

async function inspectMixerLayout(page: import('@playwright/test').Page) {
  return page.evaluate(() => {
    const mixer = document.querySelector<HTMLElement>('.audio-mixer')!.getBoundingClientRect()
    const guide = document.querySelector<HTMLElement>('.quick-guide-card')?.getBoundingClientRect()
    const hud = document.querySelector<HTMLElement>('.arcade-hud')!.getBoundingClientRect()
    const intersects = (left: DOMRect, right: DOMRect) =>
      left.width > 0 && left.height > 0 && right.width > 0 && right.height > 0
      && left.left < right.right && left.right > right.left && left.top < right.bottom && left.bottom > right.top
    return {
      innerWidth: window.innerWidth,
      documentWidth: document.documentElement.scrollWidth,
      mixerWidth: mixer.width,
      mixerHeight: mixer.height,
      // The viewport includes desktop side columns and does not describe the
      // rendered game surface. The audio controls may sit over the top edge of
      // the canvas on mobile; they must stay clear of live combat information.
      mixerCoversHud: intersects(mixer, hud),
      mixerCoversGuide: Boolean(guide && intersects(mixer, guide)),
    }
  })
}
