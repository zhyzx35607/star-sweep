import { expect, test } from './fixtures'

test('recording a live replay snapshot does not change the active sortie status', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('#stageWelcomeOverlay')).toBeVisible()
  await page.getByRole('button', { name: /开始出击/ }).click()
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz')

  const snapshotResult = await page.evaluate(() => {
    // A compact valid SSRP v1 recording exercises the same event path used by
    // the runtime's periodic saveReplaySnapshot() call.
    const bytes = new Uint8Array(22 + 8 + 1 + 10 * 2 + 1)
    bytes.set([0x53, 0x53, 0x52, 0x50, 1, 1, 0, 0])
    const view = new DataView(bytes.buffer)
    view.setUint16(8, 1, true)
    view.setBigUint64(10, 1234n, true)
    view.setUint32(18, 1, true)
    view.setBigUint64(22, 60n, true)
    let offset = 30
    bytes[offset++] = 0
    for (let pilot = 0; pilot < 10; pilot++) {
      bytes[offset++] = 0
      bytes[offset++] = pilot === 0 ? 1 : 0
    }
    bytes[offset] = 0

    let selectionEvents = 0
    const onSelected = () => selectionEvents++
    window.addEventListener('starsweep:replay-selected', onSelected, { once: true })
    window.dispatchEvent(new CustomEvent('starsweep:replay-recorded', {
      detail: {
        shareCode: btoa(String.fromCharCode(...bytes)),
        seed: '1234',
        mode: 'campaign',
        level: 1,
        ticks: 60,
        createdAt: Date.now(),
      },
    }))
    window.removeEventListener('starsweep:replay-selected', onSelected)
    return {
      selectionEvents,
      savedReplayCount: document.querySelectorAll('#replayList .replay-entry').length,
      status: document.querySelector<HTMLElement>('#status')?.textContent,
    }
  })

  expect(snapshotResult.savedReplayCount).toBe(1)
  expect(snapshotResult.selectionEvents).toBe(0)
  expect(snapshotResult.status).toBe('引擎运行中 · 60 Hz')

  await page.evaluate(() => {
    window.dispatchEvent(new CustomEvent('starsweep:replay-selected', {
      detail: {
        id: 'preview-only',
        shareCode: '',
        seed: '1234',
        mode: 'campaign',
        level: 1,
        ticks: 60,
        createdAt: Date.now(),
      },
    }))
  })
  await expect(page.locator('#status')).toHaveText('引擎运行中 · 60 Hz')
})
