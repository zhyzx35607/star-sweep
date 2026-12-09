import { expect, test } from './fixtures'
import { chooseFutureDrafts } from './fixtures'

type DiagnosticState = {
  scheduled: number
  called: number
  cancelled: number
  callbackActive: boolean
  lastRequestedAt: number
  lastCallbackAt: number
  lastReturnedAt: number
  exception: string | null
  recent: Array<{ n: number; tick: number; status: string; draftOpen: boolean; phase: string }>
}

test('temporary RAF diagnostic for campaign soak stall', async ({ page }) => {
  test.setTimeout(90_000)
  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.v3.slot.1', JSON.stringify({
      schema: 3, slot: 1, level: 1, credits: 0, creditsExact: '0',
      progression: { mainPower: 120, mainRate: 120, wingPower: 120, wingRate: 36 },
      techMask: 0, prestige: 0, starCoreShards: '0', campaignCompleted: false,
      achievements: '0', encyclopedia: '0', legacy: {},
    }))
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      mode: 'campaign', level: 1, seed: 741_923, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }],
    }))

    const diag = (window as any).__campaignRafDiag = {
      scheduled: 0, called: 0, cancelled: 0, callbackActive: false,
      lastRequestedAt: 0, lastCallbackAt: 0, lastReturnedAt: 0,
      exception: null, recent: [],
    }
    let accelerate = false
    let virtualTime = performance.now()
    const nativeRequest = window.requestAnimationFrame.bind(window)
    const nativeCancel = window.cancelAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => {
      if (!accelerate) return nativeRequest(callback)
      diag.scheduled++
      diag.lastRequestedAt = performance.now()
      return window.setTimeout(() => {
        diag.called++
        diag.lastCallbackAt = performance.now()
        virtualTime += 100
        diag.callbackActive = true
        try {
          callback(virtualTime)
        } catch (error) {
          diag.exception = error instanceof Error ? `${error.stack ?? error.message}` : String(error)
          throw error
        } finally {
          diag.callbackActive = false
          diag.lastReturnedAt = performance.now()
        }
      }, 16) as unknown as number
    }
    window.cancelAnimationFrame = handle => {
      diag.cancelled++
      window.clearTimeout(handle)
      nativeCancel(handle)
    }
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
      virtualTime = performance.now()
      accelerate = true
      const canvas = document.querySelector<HTMLCanvasElement>('#gameCanvas')
      if (!canvas) return
      const startedAt = performance.now()
      window.setInterval(() => {
        const bounds = canvas.getBoundingClientRect()
        const phase = (performance.now() - startedAt) / 3_500
        canvas.dispatchEvent(new PointerEvent('pointermove', {
          bubbles: true, pointerType: 'mouse',
          clientX: bounds.left + bounds.width * (0.5 + 0.28 * Math.sin(phase)),
          clientY: bounds.top + bounds.height * (0.65 + 0.14 * Math.sin(phase * 0.63 + 1)),
        }))
      }, 120)
    }, true)
  })

  await page.goto('/')
  await page.getByRole('button', { name: /开始出击|开始玩/ }).click()
  await chooseFutureDrafts(page)
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })

  const samples: Array<Record<string, unknown>> = []
  let previousTick = -1
  let unchangedSince = Date.now()
  let final: Record<string, unknown> | undefined
  const deadline = Date.now() + 60_000
  while (Date.now() < deadline) {
    const state = await page.evaluate(() => {
      const diag = (window as any).__campaignRafDiag
      return {
        tick: Number(document.querySelector('#score')?.textContent?.match(/帧\s+(\d+)/)?.[1] ?? 0),
        status: document.querySelector('#status')?.textContent?.trim(),
        startDisabled: (document.querySelector('#start') as HTMLButtonElement | null)?.disabled,
        pauseDisabled: (document.querySelector('#pause') as HTMLButtonElement | null)?.disabled,
        draftOpen: document.querySelector<HTMLDialogElement>('#roguelikeDraft')?.open ?? false,
        wave: document.querySelector('#hudWave')?.textContent,
        remaining: document.querySelector('#hudRemaining')?.textContent,
        planned: document.querySelector('#hudPlannedRemaining')?.textContent,
        diag: structuredClone(diag),
      }
    })
    final = state
    const tick = Number(state.tick)
    if (tick !== previousTick) {
      previousTick = tick
      unchangedSince = Date.now()
    }
    const diag = state.diag as any
    const last = samples[samples.length - 1] as any
    if (!last || last.diag.called !== diag.called || last.tick !== tick || last.status !== state.status) {
      samples.push(state)
    }
    if (tick >= 1_400 && Date.now() - unchangedSince > 3_000) break
    await page.waitForTimeout(200)
  }

  const report = { final, samples: samples.slice(-15) }
  console.log('CAMPAIGN_RAF_DIAGNOSTIC', JSON.stringify(report))
  expect(final, JSON.stringify(report)).toBeDefined()
  expect(Number(final?.tick), JSON.stringify(report)).toBeGreaterThan(1_400)
  expect(Number(final?.tick), JSON.stringify(report)).toBeGreaterThan(1_500)
})
