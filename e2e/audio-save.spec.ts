import { expect, test } from './fixtures'
import type { BrowserContext, Page } from '@playwright/test'
import { LOCKSTEP_INPUT_DELAY_TICKS } from '../web/src/webrtc-session'

test('legacy saves survive reload and the live Rust event bridge drives audio on desktop and mobile', async ({ page }) => {
  test.setTimeout(90_000)
  const browserErrors: string[] = []
  page.on('pageerror', error => browserErrors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') browserErrors.push(message.text())
  })
  page.on('response', response => {
    if (response.status() >= 400) browserErrors.push(`${response.status()} ${response.url()}`)
  })
  page.on('requestfailed', request => {
    browserErrors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`)
  })
  await page.addInitScript(() => {
    localStorage.setItem('star_sweep_slot', '1')
    localStorage.setItem('virus_hunter_save_1', JSON.stringify({
      saveVersion: 16,
      level: 23,
      coins: 700,
      power: 4,
      wingRate: 9,
      keepsake: { imported: true },
    }))
    const audioWindow = window as Window & { __audioOscillators?: number }
    audioWindow.__audioOscillators = 0
    const prototype = AudioContext.prototype
    const createOscillator = prototype.createOscillator
    prototype.createOscillator = function (...args: Parameters<typeof createOscillator>) {
      audioWindow.__audioOscillators = (audioWindow.__audioOscillators ?? 0) + 1
      return createOscillator.apply(this, args)
    }
  })

  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/')
  const migratedRaw = await page.evaluate(() => localStorage.getItem('starsweep.v3.slot.1'))
  expect(JSON.parse(migratedRaw ?? 'null')).toMatchObject({
    schema: 3,
    slot: 1,
    level: 23,
    credits: 700,
    progression: { mainPower: 4, wingRate: 9 },
    legacy: { keepsake: { imported: true } },
  })

  await page.locator('.cockpit-tab').filter({ hasText: '平衡实验室' }).click()
  await expect.poll(async () => page.evaluate(() => (window as Window & { __audioOscillators?: number }).__audioOscillators ?? 0)).toBeGreaterThan(0)
  await page.locator('.cockpit-tab').filter({ hasText: '出击作战' }).click()
  await expect(page.locator('#tab-sortie')).toBeChecked()
  await expect(page.locator('#start')).toBeEnabled()

  await page.getByRole('button', { name: /开始出击/ }).click()
  await expectLaunch(page)
  await expect.poll(async () => page.evaluate(() => (window as Window & { __audioOscillators?: number }).__audioOscillators ?? 0)).toBeGreaterThan(0)
  await expect.poll(async () => page.locator('#score').textContent()).toContain('帧')

  await page.reload()
  const afterReload = await page.evaluate(() => JSON.parse(localStorage.getItem('starsweep.v3.slot.1') ?? 'null'))
  expect(afterReload).toMatchObject({
    schema: 3,
    level: 23,
    credits: 700,
    progression: { mainPower: 4, wingRate: 9 },
    legacy: { keepsake: { imported: true } },
  })
  expect(await page.evaluate(() => localStorage.getItem('virus_hunter_save_1'))).not.toBeNull()

  await page.setViewportSize({ width: 390, height: 844 })
  await expect(page.locator('#gameCanvas')).toBeVisible()
  const mobileViewportFit = await page.evaluate(() => {
    const viewport = document.querySelector<HTMLElement>('.viewport')!
    const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')!
    const box = canvas.getBoundingClientRect()
    const viewportBox = viewport.getBoundingClientRect()
    return {
      documentHeight: document.documentElement.scrollHeight,
      innerHeight: window.innerHeight,
      centerOffset: Math.abs((box.left + box.right) / 2 - (viewportBox.left + viewportBox.right) / 2),
      canvasVisible: box.width > 0 && box.height > 0,
    }
  })
  expect(mobileViewportFit.documentHeight).toBeLessThanOrEqual(mobileViewportFit.innerHeight)
  expect(mobileViewportFit.centerOffset).toBeLessThanOrEqual(2)
  expect(mobileViewportFit.canvasVisible).toBe(true)
  await expect(page.locator('#tab-sortie')).toBeChecked()
  await expect(page.locator('#start')).toBeEnabled()
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expectLaunch(page)
  await expect.poll(async () => page.evaluate(() => (window as Window & { __audioOscillators?: number }).__audioOscillators ?? 0)).toBeGreaterThan(1)
  await expect.poll(async () => page.locator('#score').textContent()).toContain('帧')
  expect(browserErrors).toEqual([])
})

async function expectLaunch(page: import('@playwright/test').Page): Promise<void> {
  const status = page.locator('#status')
  await expect(status).toHaveText(/正在载入战斗引擎…|引擎运行中 · 60 Hz/, { timeout: 5_000 })
  await expect(status).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })
}

test('WebRTC connects real peers, transports lockstep input, and takes over with AI after disconnect', async ({ browser, page }) => {
  test.setTimeout(180_000)
  const mobile = test.info().project.name === 'mobile-chromium'
  const viewport = page.viewportSize() ?? { width: 1440, height: 900 }
  const contexts: BrowserContext[] = []
  const errors: string[] = []
  const contextOptions = {
    viewport,
    isMobile: mobile,
    hasTouch: mobile,
    deviceScaleFactor: mobile ? 3 : 1,
  }
  const hostContext = await browser.newContext(contextOptions)
  const guestContext = await browser.newContext(contextOptions)
  contexts.push(hostContext, guestContext)
  const host = await hostContext.newPage()
  const guest = await guestContext.newPage()
  const observeErrors = (candidate: Page): void => {
    candidate.on('pageerror', error => errors.push(error.message))
    candidate.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    candidate.on('requestfailed', request => {
      errors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`)
    })
    candidate.on('response', response => {
      if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
    })
  }
  observeErrors(host)
  observeErrors(guest)
  await host.addInitScript(() => {
    const probe = window as Window & {
      __peerPackets?: { peer: number; tick: string; checksum: string; sequence: number; fire: boolean }[]
    }
    probe.__peerPackets = []
    window.addEventListener('starsweep:peer-input', event => {
      const packet = (event as CustomEvent<{
        peer: number
        tick: bigint
        checksum: bigint
        sequence: number
        input: { fire: boolean }
      }>).detail
      probe.__peerPackets?.push({
        peer: packet.peer,
        tick: packet.tick.toString(),
        checksum: packet.checksum.toString(),
        sequence: packet.sequence,
        fire: packet.input.fire,
      })
    })
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
  })
  await guest.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
  })

  try {
    await configurePeerPage(host, 'host')
    await configurePeerPage(guest, 'guest')

    await host.locator('#peerCreateOffer').click()
    await expect(host.locator('#peerNotice')).toContainText('邀请已生成', { timeout: 30_000 })
    await expect(host.locator('#peerOfferOutput')).not.toHaveValue('')
    const offer = await host.locator('#peerOfferOutput').inputValue()
    expect(offer).toMatch(/^v=0/m)

    await guest.locator('#peerOfferInput').fill(offer)
    await guest.locator('#peerCreateAnswer').click()
    await expect(guest.locator('#peerNotice')).toContainText('应答已生成', { timeout: 30_000 })
    await expect(guest.locator('#peerAnswerOutput')).not.toHaveValue('')
    const answer = await guest.locator('#peerAnswerOutput').inputValue()
    expect(answer).toMatch(/^v=0/m)

    await host.locator('#peerAnswerInput').fill(answer)
    await host.locator('#peerAcceptAnswer').click()
    await expect(host.locator('#peerStatus')).toHaveText('已连接 · 实时协作就绪', { timeout: 30_000 })
    await expect(guest.locator('#peerStatus')).toHaveText('已连接 · 实时协作就绪', { timeout: 30_000 })

    // This packet crosses the negotiated RTCDataChannel. The listener observes
    // the event emitted by the receiving WebRTC session, not a synthetic peer event.
    await guest.evaluate(delayTicks => {
      window.dispatchEvent(new CustomEvent('starsweep:peer-send-input', {
        detail: {
          peer: 1,
          tick: BigInt(delayTicks),
          checksum: 0x5a17n,
          input: { movement: { kind: 'axis', x: 16_384, y: -8_192 }, fire: true, overdrive: true, paused: false },
        },
      }))
    }, LOCKSTEP_INPUT_DELAY_TICKS)
    await expect.poll(async () => host.evaluate(() => {
      const packets = (window as Window & {
        __peerPackets?: { peer: number; tick: string; checksum: string; sequence: number; fire: boolean }[]
      }).__peerPackets ?? []
      return packets.at(-1) ?? null
    }), { timeout: 10_000 }).toMatchObject({
      peer: 1,
      tick: String(LOCKSTEP_INPUT_DELAY_TICKS),
      checksum: '23063',
      sequence: 1,
      fire: true,
    })

    await Promise.all([
      host.locator('.cockpit-tab').filter({ hasText: '出击作战' }).click(),
      guest.locator('.cockpit-tab').filter({ hasText: '出击作战' }).click(),
    ])
    await Promise.all([
      host.getByRole('button', { name: /开始出击/ }).click(),
      guest.getByRole('button', { name: /开始出击/ }).click(),
    ])
    await Promise.all([expectLaunch(host), expectLaunch(guest)])
    await expect.poll(async () => readTick(await host.locator('#score').textContent()), { timeout: 30_000 })
      .toBeGreaterThan(5)
    await expect.poll(async () => readTick(await guest.locator('#score').textContent()), { timeout: 30_000 })
      .toBeGreaterThan(5)

    const hostTickBeforeDisconnect = readTick(await host.locator('#score').textContent())
    const guestTickBeforeDisconnect = readTick(await guest.locator('#score').textContent())
    await host.locator('#peerClose').click()
    await expect(host.locator('#peerStatus')).toHaveText('连接已关闭')
    await expect(guest.locator('#peerStatus')).toHaveText('连接中断 · 正在等待恢复', { timeout: 10_000 })
    await expect.poll(async () => readTick(await host.locator('#score').textContent()), { timeout: 10_000 })
      .toBeGreaterThan(hostTickBeforeDisconnect)
    await expect.poll(async () => readTick(await guest.locator('#score').textContent()), { timeout: 10_000 })
      .toBeGreaterThan(guestTickBeforeDisconnect)
    expect(errors).toEqual([])
  } finally {
    await Promise.all(contexts.map(context => context.close()))
  }
})

async function configurePeerPage(page: Page, role: 'host' | 'guest'): Promise<void> {
  await page.goto('/')
  await page.locator('.cockpit-tab').filter({ hasText: '机库整备' }).click()
  await page.locator('#peerCoop').check()
  await page.locator('#peerRole').selectOption(role)
  await page.locator('#applyHangar').click()
  await expect(page.locator('#hangarNotice')).toContainText('出击配置已载入')
}

function readTick(value: string | null): number {
  return Number(value?.match(/帧 (\d+)/)?.[1] ?? 0)
}

test('Hangar career archive shows the Rust achievement catalog and filters each save slot', async ({ page }) => {
  await page.goto('/')
  await page.locator('.cockpit-tab').filter({ hasText: '机库整备' }).click()
  await page.locator('#careerArchive > summary').click()
  await expect(page.locator('#achievementProgress')).toHaveText('0 / 60 已解锁')
  await expect(page.locator('#achievementList [role="listitem"]')).toHaveCount(60)

  await page.locator('#achievementCategory').selectOption({ label: '武器' })
  const weaponAchievements = page.locator('#achievementList [role="listitem"]')
  await expect(weaponAchievements).not.toHaveCount(60)
  await expect(weaponAchievements.first()).toContainText('武器')

  await page.locator('#achievementState').selectOption('unlocked')
  await expect(page.locator('#achievementList')).toContainText('此筛选条件下暂无成就')
})
