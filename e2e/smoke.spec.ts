import { expect, test } from '@playwright/test'

test('WASM runtime, Studio controls, and responsive shell load without browser errors', async ({ page }) => {
  test.setTimeout(90_000)
  const errors: string[] = []
  page.on('requestfailed', request => errors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`))
  page.on('response', response => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
  })
  page.on('pageerror', error => errors.push(error.message))
  page.on('console', message => {
    if (message.type() !== 'error') return
    const detail = `${message.text()} ${message.location().url}`
    errors.push(detail)
  })
  await page.addInitScript(() => {
    const webglErrors: string[] = []
    const probe = window as Window & {
      __webglContextErrors?: string[]
      __webglShaderErrors?: string[]
      __renderedVirusInstances?: number
      __canvasEntityArcs?: number
    }
    probe.__webglContextErrors = webglErrors
    probe.__webglShaderErrors = []
    probe.__renderedVirusInstances = 0
    probe.__canvasEntityArcs = 0
    const glPrototype = WebGL2RenderingContext.prototype
    const originalCompileShader = glPrototype.compileShader
    const originalBufferSubData = glPrototype.bufferSubData
    const originalDrawElementsInstanced = glPrototype.drawElementsInstanced
    const instanceFloats = 12
    let virusInstancesInBuffer = 0
    glPrototype.compileShader = function (shader) {
      originalCompileShader.call(this, shader)
      if (!this.getShaderParameter(shader, this.COMPILE_STATUS)) {
        probe.__webglShaderErrors?.push(this.getShaderInfoLog(shader) ?? 'WebGL shader compilation failed')
      }
    }
    glPrototype.bufferSubData = function (target, destinationOffset, source, sourceOffset, length) {
      if (source instanceof Float32Array && length !== undefined && length > 0) {
        virusInstancesInBuffer = 0
        const end = (sourceOffset ?? 0) + length
        for (let offset = (sourceOffset ?? 0) + 8; offset < end; offset += instanceFloats) {
          if (source[offset] === 1) virusInstancesInBuffer++
        }
      }
      originalBufferSubData.call(this, target, destinationOffset, source, sourceOffset, length)
    }
    glPrototype.drawElementsInstanced = function (mode, count, type, offset, instanceCount) {
      probe.__renderedVirusInstances = virusInstancesInBuffer
      originalDrawElementsInstanced.call(this, mode, count, type, offset, instanceCount)
    }
    const originalArc = CanvasRenderingContext2D.prototype.arc
    CanvasRenderingContext2D.prototype.arc = function (x, y, radius, startAngle, endAngle, counterclockwise) {
      if (radius >= 3) probe.__canvasEntityArcs = (probe.__canvasEntityArcs ?? 0) + 1
      originalArc.call(this, x, y, radius, startAngle, endAngle, counterclockwise)
    }
    window.addEventListener('webglcontextcreationerror', event => {
      webglErrors.push((event as WebGLContextEvent).statusMessage || 'WebGL context creation failed')
    }, true)
    localStorage.setItem('star_sweep_slot', '1')
    localStorage.setItem('virus_hunter_save_1', JSON.stringify({ saveVersion: 16, level: 23, coins: 700, power: 4 }))
  })
  await page.goto('/')
  await expect(page).toHaveTitle('病毒猎手 · STARSWEEP')
  const linkedStylesheet = await page.locator('link[rel="stylesheet"]').count()
  expect(linkedStylesheet).toBeGreaterThan(0)
  const bundledStylesheets = await page.locator('link[rel="stylesheet"]').evaluateAll(links =>
    links.map(link => (link as HTMLLinkElement).getAttribute('href') ?? ''),
  )
  expect(bundledStylesheets.some(href => /^\.\/assets\/[^/]+\.css$/.test(href))).toBe(true)
  // The app shell is the game cockpit itself; module views live inside its
  // viewport stack instead of being preceded by a separate landing page.
  await expect(page.locator('body > main.layout.cockpit > .view-stack')).toHaveCount(1)
  const migrated = await page.evaluate(() => JSON.parse(localStorage.getItem('starsweep.v3.slot.1') ?? 'null'))
  expect(migrated).toMatchObject({ schema: 3, level: 23, credits: 700, progression: { mainPower: 4 } })
  await expect(page.getByRole('link', { name: '病毒猎手 STARSWEEP' })).toBeVisible()
  await expect(page.locator('#tab-sortie')).toBeChecked()
  await expect(page.locator('#tab-hangar')).toBeAttached()
  const toolsMenu = page.locator('.cockpit-tools-menu')
  await expect(toolsMenu).not.toHaveAttribute('open', '')
  await expect(page.locator('.cockpit-tools-list')).toBeHidden()
  await expect(page.locator('#gameCanvas')).toBeVisible()
  await expect(page.locator('#stageWelcomeOverlay')).toBeVisible()
  const viewportFit = await page.evaluate(() => {
    const viewport = document.querySelector<HTMLElement>('.viewport')!
    const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const box = canvas.getBoundingClientRect()
    const viewportBox = viewport.getBoundingClientRect()
    return {
      documentHeight: document.documentElement.scrollHeight,
      documentWidth: document.documentElement.scrollWidth,
      innerHeight: window.innerHeight,
      innerWidth: window.innerWidth,
      layoutHeight: document.querySelector<HTMLElement>('.layout')!.getBoundingClientRect().height,
      visualHeight: window.visualViewport?.height ?? window.innerHeight,
      horizontalCenterOffset: Math.abs((box.left + box.right) / 2 - (viewportBox.left + viewportBox.right) / 2),
      arenaWidth: viewportBox.width,
      canvasFillsMobileArena: window.innerWidth > 760 || box.width >= viewportBox.width - 4,
      actionHudOverlap: window.innerWidth <= 760 && (() => {
        const actions = document.querySelector<HTMLElement>('.actions')!.getBoundingClientRect()
        const hud = document.querySelector<HTMLElement>('.arcade-hud')!.getBoundingClientRect()
        return actions.left < hud.right && actions.right > hud.left && actions.top < hud.bottom && actions.bottom > hud.top
      })(),
      canvasVisible: box.width > 0 && box.height > 0,
      mobileTouchTargets: window.innerWidth <= 760
        ? [
            document.querySelector<HTMLElement>('.cockpit-tab.is-primary-tab')!.getBoundingClientRect().height,
            document.querySelector<HTMLElement>('#mobileOverdrive')!.getBoundingClientRect().height,
          ]
        : [],
    }
  })
  expect(viewportFit.documentHeight).toBeLessThanOrEqual(viewportFit.innerHeight)
  expect(viewportFit.documentWidth).toBeLessThanOrEqual(viewportFit.innerWidth)
  expect(Math.abs(viewportFit.layoutHeight - viewportFit.visualHeight)).toBeLessThanOrEqual(2)
  expect(viewportFit.horizontalCenterOffset).toBeLessThanOrEqual(2)
  if (viewportFit.innerWidth <= 760) expect(viewportFit.arenaWidth).toBeGreaterThanOrEqual(viewportFit.innerWidth - 12)
  expect(viewportFit.canvasFillsMobileArena).toBe(true)
  expect(viewportFit.actionHudOverlap).toBe(false)
  expect(viewportFit.canvasVisible).toBe(true)
  for (const height of viewportFit.mobileTouchTargets) expect(height).toBeGreaterThanOrEqual(40)

  await page.locator('.cockpit-tab.is-primary-tab').filter({ hasText: '机库升级' }).click()
  await expect(page.locator('#tab-hangar')).toBeChecked()
  await expect(page.locator('#hangarTitle')).toBeVisible()
  await page.locator('.cockpit-tab.is-primary-tab').filter({ hasText: '开始玩' }).click()
  await expect(page.locator('#sortieView')).toBeVisible()

  const selectTool = async (radioId: string, label: string, heading: string) => {
    if (!(await toolsMenu.evaluate(element => (element as HTMLDetailsElement).open))) {
      await toolsMenu.locator(':scope > summary').click()
    }
    await toolsMenu.locator('.cockpit-tab').filter({ hasText: label }).click()
    await expect(page.locator(radioId)).toBeChecked()
    await expect(page.getByRole('heading', { name: heading })).toBeVisible()
  }

  await selectTool('#tab-encyclopedia', '病毒图鉴', '病毒图鉴')
  await selectTool('#tab-replay', '回放剧场', '回放剧场')
  await selectTool('#tab-laboratory', '平衡实验室', '平衡实验室')
  await page.locator('.cockpit-tab.is-primary-tab').filter({ hasText: '开始玩' }).click()
  await expect(page.locator('#sortieView')).toBeVisible()

  const squadConsole = page.locator('.squad-console')
  await expect(squadConsole).not.toHaveAttribute('open', '')
  await expect(page.getByRole('group', { name: '小队战术指令' })).toBeHidden()
  await squadConsole.locator(':scope > summary').click()
  const squadSize = page.getByRole('combobox', { name: '小队规模' })
  await expect(squadSize).toHaveValue('1')
  await expect(page.getByRole('group', { name: '小队战术指令' })).toBeHidden()
  await expect(page.locator('#tacticalOverlay')).toBeHidden()
  await squadSize.selectOption('2')
  const squadButtons = page.locator('.command-button')
  await expect(squadButtons).toHaveCount(5)
  await expect(page.getByRole('group', { name: '小队战术指令' })).toBeVisible()
  await expect(page.locator('#tacticalOverlay')).toBeVisible()
  if (viewportFit.innerWidth <= 760) {
    const squadButtonHeights = await squadButtons.evaluateAll(buttons =>
      buttons.map(button => button.getBoundingClientRect().height),
    )
    for (const height of squadButtonHeights) expect(height).toBeGreaterThanOrEqual(40)
  }
  await page.getByRole('button', { name: /集火/ }).click()
  await expect(page.locator('.command-button[data-squad-command="1"]')).toHaveAttribute('aria-pressed', 'true')
  await squadSize.selectOption('1')
  await expect(page.getByRole('group', { name: '小队战术指令' })).toBeHidden()
  await squadConsole.locator(':scope > summary').click()

  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz')
  await expect(page.locator('#score')).toContainText('帧')
  await expect(page.locator('#hudHp')).toHaveText('100%')
  await expect(page.locator('#hudShield')).toHaveText('0%')
  await expect(page.locator('#hudWave')).toHaveText('01')
  const renderSurface = await page.evaluate(() => {
    const source = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const fallback = source.parentElement?.querySelector<HTMLCanvasElement>('canvas:not(#gameCanvas)')
    const active = source.style.visibility === 'hidden' ? fallback : source
    if (!active) return { renderer: 'missing', checksum: 0 }
    if (active === source) {
      const gl = active.getContext('webgl2')
      if (!gl) return { renderer: 'missing-webgl2', checksum: 0 }
      const pixel = new Uint8Array(4)
      gl.readPixels(Math.floor(gl.drawingBufferWidth / 2), Math.floor(gl.drawingBufferHeight / 2), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel)
      return { renderer: 'webgl2', checksum: pixel.reduce((sum, channel) => sum + channel, 0) }
    }
    const context = active.getContext('2d')
    if (!context) return { renderer: 'missing-canvas2d', checksum: 0 }
    const pixel = context.getImageData(Math.floor(active.width / 2), Math.floor(active.height / 2), 1, 1).data
    return { renderer: 'canvas2d', checksum: [...pixel].reduce((sum, channel) => sum + channel, 0) }
  })
  expect(['webgl2', 'canvas2d']).toContain(renderSurface.renderer)
  expect(renderSurface.checksum).toBeGreaterThan(0)
  const hudOverlayStyle = await page.evaluate(() => {
    const hud = document.querySelector<HTMLCanvasElement>('.arena-hud-overlay')
    if (!hud) return null
    const cs = getComputedStyle(hud)
    return { backgroundColor: cs.backgroundColor, backgroundImage: cs.backgroundImage }
  })
  if (hudOverlayStyle) {
    expect(hudOverlayStyle.backgroundColor).toBe('rgba(0, 0, 0, 0)')
    expect(hudOverlayStyle.backgroundImage).toBe('none')
  }
  await page.mouse.move(700, 500)
  await page.keyboard.down('Space')
  await page.waitForTimeout(100)
  await page.keyboard.up('Space')
  // The mute button changes its accessible name to reflect the next action.
  // Keep a stable locator across both state transitions, especially in mobile
  // Chromium where Playwright resolves it again after each action.
  const muteButton = page.locator('#mute')
  await muteButton.click()
  await expect(muteButton).toHaveAttribute('aria-pressed', 'true')
  await muteButton.click()
  await expect(muteButton).toHaveAttribute('aria-pressed', 'false')
  await selectTool('#tab-encyclopedia', '病毒图鉴', '病毒图鉴')
  await expect(page.getByRole('heading', { name: '病毒图鉴' })).toBeVisible()
  await expect(page.getByRole('combobox', { name: '病毒种类' }).locator('option')).toHaveCount(21)
  await page.getByRole('combobox', { name: '病毒种类' }).selectOption('20')
  // The encyclopedia copy follows the selected cockpit language; keep this
  // gameplay assertion valid in either Chinese-primary or English mode.
  await expect(page.locator('#virusDescription')).toContainText(/增援|reinforcements/i)
  const demonstrate = page.getByRole('button', { name: /加入当前战场/ })
  await demonstrate.click({ timeout: 20_000 })
  await expect(page.locator('#status')).toContainText('图鉴演示 ·')
  await expect.poll(() => page.evaluate(() => {
    const probe = window as Window & { __renderedVirusInstances?: number; __canvasEntityArcs?: number }
    return Math.max(probe.__renderedVirusInstances ?? 0, probe.__canvasEntityArcs ?? 0)
  })).toBeGreaterThan(0)
  expect(errors).toEqual([])
  expect(await page.evaluate(() => (window as Window & { __webglContextErrors?: string[] }).__webglContextErrors ?? [])).toEqual([])
  expect(await page.evaluate(() => (window as Window & { __webglShaderErrors?: string[] }).__webglShaderErrors ?? [])).toEqual([])
})
