import { expect, selectCockpitTab, test } from './fixtures'

test('recorded sorties can be replayed, inspected, resumed, and exported', async ({ page }) => {
  test.setTimeout(150_000)
  const errors: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('console', message => {
    if (message.type() === 'error') errors.push(message.text())
  })
  page.on('response', response => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
  })

  await page.addInitScript(() => {
    const probe = window as Window & { __replayRecordedEvents?: unknown[] }
    probe.__replayRecordedEvents = []
    const replayProbe = probe as Window & { __replayStates?: { tick: number; playing: boolean }[] }
    replayProbe.__replayStates = []
    const ghostProbe = probe as Window & { __replayGhostEvents?: { shareCode: string }[] }
    ghostProbe.__replayGhostEvents = []
    window.addEventListener('starsweep:replay-recorded', event => {
      probe.__replayRecordedEvents?.push((event as CustomEvent).detail)
    })
    window.addEventListener('starsweep:replay-state', event => {
      const state = (event as CustomEvent<{ tick: number; playing: boolean }>).detail
      replayProbe.__replayStates?.push({ tick: state.tick, playing: state.playing })
    })
    window.addEventListener('starsweep:replay-ghost', event => {
      const detail = (event as CustomEvent<{ shareCode: string }>).detail
      ghostProbe.__replayGhostEvents?.push({ shareCode: detail.shareCode })
    })
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({
      mode: 'campaign',
      level: 1,
      seed: 741_923,
      squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }],
    }))
  })
  await page.goto('/')
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz', { timeout: 30_000 })

  await expect.poll(async () => {
    const score = await page.locator('#score').textContent() ?? ''
    return Number(score.match(/帧\s+(\d+)/)?.[1] ?? 0)
  }, { timeout: 30_000 }).toBeGreaterThanOrEqual(60)
  await page.evaluate(() => window.dispatchEvent(new Event('pagehide')))
  await selectCockpitTab(page, '#tab-replay', '回放剧场')
  await expect(page.locator('#replayCount')).toHaveText('1 / 15', { timeout: 10_000 })
  const snapshot = await page.evaluate(() => ({
    events: (window as Window & { __replayRecordedEvents?: unknown[] }).__replayRecordedEvents,
    stored: JSON.parse(localStorage.getItem('starsweep.replays.v1') ?? '[]'),
  }))
  expect(snapshot.events).toHaveLength(1)
  expect(snapshot.stored).toHaveLength(1)
  await expect(page.locator('#replayPlay')).toBeDisabled()
  await page.locator('#replayList .replay-entry').click()
  await expect(page.locator('#replayPlay')).toBeEnabled()
  const shareCode = await page.locator('#replayShareCode').inputValue()
  expect(shareCode.length).toBeGreaterThan(40)
  await page.getByRole('button', { name: '显示轨迹幽灵' }).click()
  await expect(page.locator('#replayGhost')).toHaveAttribute('aria-pressed', 'true')
  expect(await page.evaluate(() => (window as Window & { __replayGhostEvents?: { shareCode: string }[] }).__replayGhostEvents?.at(-1)?.shareCode))
    .toBe(shareCode)

  const seek = page.locator('#replaySeek')
  const totalTicks = Number(await seek.getAttribute('max'))
  const takeoverTick = Math.min(10, totalTicks)
  await seek.evaluate((element, tick) => {
    const input = element as HTMLInputElement
    input.value = String(tick)
    input.dispatchEvent(new Event('change', { bubbles: true }))
  }, takeoverTick)
  await expect(page.locator('#replayNotice')).toHaveText('回放位置已更新。')
  await expect(page.locator('#replayTick')).toHaveText(`${takeoverTick} / ${totalTicks}`)

  await page.locator('#replaySpeed').selectOption('0.25')
  await page.getByRole('button', { name: '播放录像' }).click()
  await expect.poll(() => page.evaluate(tick =>
    (window as Window & { __replayStates?: { tick: number; playing: boolean }[] }).__replayStates
      ?.some(state => state.playing && state.tick > tick) ?? false,
  takeoverTick)).toBe(true)

  // Selecting a replay while its playback owns the simulation must leave the
  // combat status alone; the theatre itself already reports the selection.
  await page.evaluate(() => {
    const probe = window as Window & {
      __replaySelectionSnapshot?: { status: string | null; notice: string | null }
    }
    window.addEventListener('starsweep:replay-selected', () => {
      probe.__replaySelectionSnapshot = {
        status: document.querySelector('#status')?.textContent ?? null,
        notice: document.querySelector('#replayNotice')?.textContent ?? null,
      }
    }, { once: true })
  })
  await page.locator('#replayList .replay-entry').click()
  const selectionSnapshot = await page.evaluate(() =>
    (window as Window & { __replaySelectionSnapshot?: { status: string | null; notice: string | null } })
      .__replaySelectionSnapshot,
  )
  expect(selectionSnapshot).toEqual({
    status: '引擎运行中 · 60 Hz',
    notice: 'Replay loaded. Start playback to inspect the recording.',
  })

  const tickBeforeTakeover = Number((await page.locator('#score').textContent())?.match(/帧\s+(\d+)/)?.[1] ?? 0)
  await page.getByRole('button', { name: '从此帧接管' }).click()
  await expect(page.locator('#replayNotice')).toHaveText('已从所选回放帧接管战斗。')
  await expect.poll(async () => Number((await page.locator('#score').textContent())?.match(/帧\s+(\d+)/)?.[1] ?? 0))
    .toBeGreaterThan(tickBeforeTakeover)
  const downloadPromise = page.waitForEvent('download')
  await page.getByRole('button', { name: '导出所选' }).click()
  const download = await downloadPromise
  expect(download.suggestedFilename()).toMatch(/^starsweep-replay-741923-1\.ssrp\.txt$/)

  await page.reload({ waitUntil: 'domcontentloaded' })
  await selectCockpitTab(page, '#tab-replay', '回放剧场')
  await expect(page.locator('#replayList .replay-entry')).toHaveCount(1)
  await expect(page.locator('#replayCount')).toHaveText('1 / 15')
  await page.locator('#replayList .replay-entry').click()
  const reloadedShareCode = await page.locator('#replayShareCode').inputValue()
  expect(reloadedShareCode.length).toBeGreaterThan(40)
  expect(await page.evaluate(code => atob(code).slice(0, 4), reloadedShareCode)).toBe('SSRP')
  const storedRecords = await page.evaluate(() => JSON.parse(localStorage.getItem('starsweep.replays.v1') ?? '[]'))
  expect(storedRecords).toHaveLength(1)
  expect(storedRecords[0]).toMatchObject({
    seed: '741923',
    mode: 'campaign',
    level: 1,
    runConfig: { mode: 'campaign', level: 1, seed: 741_923, squadSize: 1 },
  })

  await page.evaluate(() => {
    localStorage.removeItem('starsweep.replays.v1')
    window.dispatchEvent(new StorageEvent('storage', { key: 'starsweep.replays.v1', newValue: null }))
  })
  await expect(page.locator('#replayCount')).toHaveText('0 / 15')
  await expect(page.locator('#replayPlay')).toBeDisabled()
  await expect(page.locator('#replayGhost')).toBeDisabled()
  expect(await page.evaluate(() => (window as Window & { __replayGhostEvents?: { shareCode: string }[] }).__replayGhostEvents?.at(-1)?.shareCode))
    .toBe('')
  expect(errors).toEqual([])
})
