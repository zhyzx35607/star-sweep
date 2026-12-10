import { test } from './fixtures'

test('debug W01 browser runtime', async ({ page }) => {
  test.setTimeout(30_000)
  await page.addInitScript(() => {
    localStorage.setItem('starsweep.controls-tutorial.v1', 'complete')
    localStorage.setItem('starsweep.v3.slot.1', JSON.stringify({ schema: 3, slot: 1, level: 1, credits: 0, creditsExact: '0', progression: { mainPower: 120, mainRate: 120, wingPower: 120, wingRate: 36 }, techMask: 0, prestige: 0, starCoreShards: '0', campaignCompleted: false, achievements: '0', encyclopedia: '0', legacy: {} }))
    localStorage.setItem('starsweep.hangar.v1', JSON.stringify({ mode: 'campaign', level: 1, seed: 741923, squadSize: 1, ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], fusionId: null, personality: 'vanguard' }] }))
    let accelerate = false
    let virtualTime = performance.now()
    const nativeRaf = window.requestAnimationFrame.bind(window)
    window.requestAnimationFrame = callback => accelerate ? window.setTimeout(() => { virtualTime += 100; callback(virtualTime) }, 16) : nativeRaf(callback)
    document.addEventListener('click', event => {
      if (!(event.target as HTMLElement | null)?.closest('#start')) return
      accelerate = true
      virtualTime = performance.now()
    }, true)
  })
  await page.goto('/')
  await page.getByRole('button', { name: /开始出击|开始玩/ }).click()
  for (let i = 0; i < 20; i++) {
    await page.waitForTimeout(500)
    const state = await page.evaluate(() => ({
      url: location.href,
      readyState: document.readyState,
      title: document.title,
      body: document.body.innerText.slice(0, 500),
      tick: document.querySelector('#score')?.textContent,
      wave: document.querySelector('#hudWave')?.textContent,
      remain: document.querySelector('#hudRemaining')?.textContent,
      planned: document.querySelector('#hudPlannedRemaining')?.textContent,
      weapon: document.querySelector('#hudWeapons')?.textContent,
      status: document.querySelector('#status')?.textContent,
      draft: (document.querySelector('#roguelikeDraft') as HTMLDialogElement | null)?.open,
      canvas: document.querySelector('#gameCanvas')?.getAttribute('width'),
    }))
    console.log('DEBUG_STATE', JSON.stringify(state))
  }
})
