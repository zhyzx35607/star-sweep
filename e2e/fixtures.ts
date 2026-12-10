import { expect, test as base, type Page } from '@playwright/test'

type BrowserErrorFixture = { browserErrorCapture: void }

/** Every page in gameplay feature suites must finish without browser/runtime errors. */
export const test = base.extend<BrowserErrorFixture>({
  browserErrorCapture: [async ({ page }, use) => {
    const errors: string[] = []
    page.on('pageerror', error => errors.push(error.stack ?? error.message))
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    page.on('requestfailed', request => {
      errors.push(`${request.method()} ${request.url()} ${request.failure()?.errorText ?? ''}`)
    })
    page.on('response', response => {
      if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
    })

    await use()
    expect(errors).toEqual([])
  }, { auto: true }],
})

/** Selects each later breather card so gameplay-based checks can keep ticking. */
export async function chooseFutureDrafts(page: Page, preferredCard?: RegExp): Promise<void> {
  await page.evaluate(preference => {
    const dialog = document.querySelector<HTMLDialogElement>('#roguelikeDraft')
    if (!dialog) throw new Error('The sortie draft dialog is missing')
    const preferredPattern = preference
      ? new RegExp(preference.source, preference.flags.replace(/[gy]/g, ''))
      : null

    let choicePending = false
    new MutationObserver(() => {
      if (!dialog.open) {
        choicePending = false
        return
      }
      if (choicePending) return
      const choices = [...dialog.querySelectorAll<HTMLButtonElement>('[data-draft-choice]')]
      const preferred = preferredPattern
        ? choices.find(candidate => preferredPattern.test(candidate.textContent ?? ''))
        : undefined
      const choice = preferred ?? choices[0]
      if (!choice) return

      choicePending = true
      choice.click()
    }).observe(dialog, { attributes: true, childList: true, subtree: true })
  }, preferredCard ? { source: preferredCard.source, flags: preferredCard.flags } : null)
}

export { expect }

/** Opens a primary view or the collapsed advanced-tools menu, then selects its tab. */
export async function selectCockpitTab(page: Page, radioId: string, label: string): Promise<void> {
  const toolsRadioIds = new Set(['tab-encyclopedia', 'tab-replay', 'tab-laboratory'])
  if (toolsRadioIds.has(radioId.replace(/^#/, ''))) {
    const toolsMenu = page.locator('.cockpit-tools-menu')
    if (!(await toolsMenu.evaluate(element => (element as HTMLDetailsElement).open))) {
      await toolsMenu.locator(':scope > summary').click()
    }
  }

  // Target the visible label that owns the requested radio. Matching a tab
  // only by text/class can select the wrong view when menus are open or when
  // the page is under load; the radio id is the authoritative tab identity.
  const radio = page.locator(radioId)
  const tabLabel = page.locator(`label.cockpit-tab:has(> ${radioId})`)
  await expect(tabLabel).toHaveCount(1)
  await tabLabel.click()
  await expect(radio).toBeChecked()
}
