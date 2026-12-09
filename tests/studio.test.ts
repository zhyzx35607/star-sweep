import { describe, expect, it } from 'vitest'
import {
  createStudioLaunchEvent,
  parseProgressionCurve,
  parseStudioConfig,
  percentile,
  runStudioBatch,
  serializeStudioConfig,
  STUDIO_FORMATION_COUNT,
  STUDIO_LAUNCH_EVENT,
  STUDIO_PROGRESSION_LEVELS,
  STUDIO_PROGRESSION_ROW_STRIDE,
  summarizeSamples,
  validateStudioConfig,
  type StudioSample,
} from '../web/src/studio'

describe('Balance Studio configuration and measurements', () => {
  it('accepts bounded campaign, squad, weapon, sample-count, and seed values', () => {
    expect(validateStudioConfig({ level: 300, squadSize: 10, weaponIndex: 17, samples: 500, seed: 0xffffffff }))
      .toEqual({
        scenario: 'campaign', level: 300, squadSize: 10, weaponIndex: 17, samples: 500,
        seed: 0xffffffff, tier: 1, bossIndex: 0, enemyCount: 12, virusRoster: [0, 1], formationIndex: 0,
        bossLineup: [], relicLoadout: [], aiPersonalities: [],
      })
  })

  it.each([
    { level: 0, squadSize: 1, weaponIndex: 0, samples: 50, seed: 1 },
    { level: 5, squadSize: 11, weaponIndex: 0, samples: 50, seed: 1 },
    { level: 5, squadSize: 1, weaponIndex: 18, samples: 50, seed: 1 },
    { level: 5, squadSize: 1, weaponIndex: 0, samples: 100, seed: 1 },
    { level: 5, squadSize: 1, weaponIndex: 0, samples: 50, seed: -1 },
  ])('rejects out-of-range settings %#', config => {
    expect(() => validateStudioConfig(config)).toThrow()
  })

  it('round-trips versioned JSON configurations and rejects unknown schemas', () => {
    const config = {
      scenario: 'custom-wave' as const, level: 55, squadSize: 6, weaponIndex: 8,
      samples: 200 as const, seed: 735_571, tier: 7, bossIndex: 3,
      enemyCount: 24, virusRoster: [0, 4, 20], formationIndex: 35,
      bossLineup: [], relicLoadout: [], aiPersonalities: [],
    }
    expect(parseStudioConfig(serializeStudioConfig(config))).toEqual(config)
    expect(parseStudioConfig(JSON.stringify({ schema: 1, level: 9, squadSize: 2, weaponIndex: 0, samples: 50, seed: 7 })))
      .toMatchObject({ scenario: 'campaign', level: 9, tier: 1, bossIndex: 0, enemyCount: 12, virusRoster: [0, 1] })
    expect(() => parseStudioConfig('{broken')).toThrow('not valid JSON')
    expect(() => parseStudioConfig('{"schema":99}')).toThrow('Unsupported Studio configuration version')
  })

  it('validates authored wave rosters, tier, count, and Boss selection', () => {
    expect(validateStudioConfig({
      scenario: 'boss-encounter', level: 5, squadSize: 4, weaponIndex: 0,
      samples: 50, seed: 7, tier: 3, bossIndex: 19, enemyCount: 12, virusRoster: [0],
    })).toMatchObject({ scenario: 'boss-encounter', tier: 3, bossIndex: 19 })
    expect(validateStudioConfig({
      scenario: 'custom-wave', level: 180, squadSize: 4, weaponIndex: 17,
      samples: 50, seed: 7, tier: 1, bossIndex: 0, enemyCount: 12, virusRoster: [0],
    })).toMatchObject({ scenario: 'custom-wave', level: 180, weaponIndex: 17 })
    for (const invalid of [
      { scenario: 'custom-wave', virusRoster: [] },
      { scenario: 'custom-wave', virusRoster: [0, 0] },
      { scenario: 'custom-wave', virusRoster: [21] },
      { scenario: 'custom-wave', enemyCount: 49 },
      { scenario: 'custom-wave', tier: 21 },
      { scenario: 'boss-encounter', bossIndex: 20 },
      { scenario: 'boss-encounter', tier: 4 },
      { scenario: 'custom-wave', formationIndex: 36 },
      { scenario: 'unknown' },
    ]) {
      expect(() => validateStudioConfig({
        level: 5, squadSize: 2, weaponIndex: 0, samples: 50, seed: 1,
        tier: 1, bossIndex: 0, enemyCount: 12, virusRoster: [0, 1], ...invalid,
      })).toThrow()
    }
  })

  it('validates ordered Boss lineups, relic loadouts, and per-wingman personalities', () => {
    const configured = validateStudioConfig({
      scenario: 'boss-encounter', level: 5, squadSize: 4, weaponIndex: 0,
      samples: 50, seed: 7, tier: 1, bossIndex: 3, enemyCount: 12, virusRoster: [0],
      bossLineup: [3, 0, 2], relicLoadout: [47, 2, 0], aiPersonalities: [5, 4, 3],
    })
    expect(configured.bossLineup).toEqual([3, 0, 2])
    expect(configured.relicLoadout).toEqual([47, 2, 0])
    expect(configured.aiPersonalities).toEqual([5, 4, 3])
    for (const invalid of [
      { scenario: 'campaign', bossLineup: [1] },
      { scenario: 'boss-encounter', bossLineup: Array(21).fill(0) },
      { relicLoadout: [0, 0] },
      { relicLoadout: [48] },
      { relicLoadout: [0, 1, 2, 3] },
      { aiPersonalities: [0] },
      { aiPersonalities: Array(10).fill(0) },
    ]) {
      expect(() => validateStudioConfig({
        scenario: 'boss-encounter', level: 5, squadSize: 4, weaponIndex: 0,
        samples: 50, seed: 7, tier: 1, bossIndex: 0, enemyCount: 12, virusRoster: [0],
        ...invalid,
      })).toThrow()
    }
  })

  it('parses all Rust-backed progression rows and rejects malformed bridge data', () => {
    const data = new Float64Array(STUDIO_PROGRESSION_LEVELS * STUDIO_PROGRESSION_ROW_STRIDE)
    for (let level = 1; level <= STUDIO_PROGRESSION_LEVELS; level++) {
      const offset = (level - 1) * STUDIO_PROGRESSION_ROW_STRIDE
      data[offset] = level
      data[offset + 1] = level * 100
      data[offset + 2] = level * (level + 1) * 50
      data[offset + 8] = Math.min(36, level)
      data[offset + 11] = level * 3
    }
    const points = parseProgressionCurve(data)
    expect(points).toHaveLength(400)
    expect(points[0]).toMatchObject({ level: 1, income: 100, wingRate: 1 })
    expect(points[0]!.weaponDps[0]).toBe(3)
    expect(points[399]).toMatchObject({ level: 400, income: 40_000, wingRate: 36 })
    expect(points[399]!.weaponDps[0]).toBe(1_200)
    expect(() => parseProgressionCurve(data.slice(0, -1))).toThrow('expected')
    expect(STUDIO_FORMATION_COUNT).toBe(36)
  })

  it('dispatches only validated authored scenarios with formation settings intact', () => {
    const event = createStudioLaunchEvent({
      scenario: 'custom-wave', level: 90, squadSize: 6, weaponIndex: 8,
      samples: 50, seed: 123, tier: 5, bossIndex: 0, enemyCount: 24,
      virusRoster: [0, 13, 20], formationIndex: 17,
    })
    expect(event.type).toBe(STUDIO_LAUNCH_EVENT)
    expect(event.bubbles).toBe(true)
    expect(event.detail).toMatchObject({ scenario: 'custom-wave', enemyCount: 24, formationIndex: 17 })
    expect(() => createStudioLaunchEvent({ scenario: 'custom-wave', formationIndex: 36 })).toThrow()
  })

  it('uses nearest-rank percentiles for actual clear-time samples', () => {
    expect(percentile([9, 1, 7, 3, 5], 50)).toBe(5)
    expect(percentile([9, 1, 7, 3, 5], 95)).toBe(9)
    expect(percentile([], 50)).toBeNull()
  })

  it('summarizes clear, survival, boss, elimination, and repeated-hash observations', () => {
    const samples: StudioSample[] = [
      sample({ seed: 1, clearSeconds: 40, eliminations: 8, bossEncountered: true, pilotSurvived: true, targetBossEncountered: true, determinismMatches: true, weaponIndex: 0, weaponDamage: [120, 0], weaponDamageComparison: [100, 300, null], pressureSamples: [], terminalTick: 0 }),
      sample({ seed: 2, clearSeconds: -1, eliminations: 5, remainingViruses: 3, pilotSurvived: false, weaponIndex: 1, weaponDamage: [0, 30], pressureSamples: [pressure(0, 3, 1, 6, 250), pressure(300, 2, 0, 4, 400)], terminalTick: 420 }),
      sample({ seed: 3, clearSeconds: 60, eliminations: 10, bossEncountered: true, pilotSurvived: true, weaponIndex: 0, weaponDamage: [80, 0], pressureSamples: [pressure(0, 5, 2, 10, 600), pressure(300, 4, 1, 8, 800), pressure(3_600, 0, 0, 0, 0)], terminalTick: 3_600 }),
    ]
    const summary = summarizeSamples(samples)
    expect(summary).toMatchObject({
      completed: 3,
      clears: 2,
      bossEncounters: 2,
      pilotSurvivals: 2,
      targetBossEncounters: 1,
      totalEliminations: 23,
      clearMedian: 40,
      clearP95: 60,
      deterministic: true,
    })
    expect(summary.weaponDamageShares.slice(0, 3)).toEqual([
      { weaponIndex: 0, totalDamage: 100, averageDamage: 100, sharePercent: 25, observedSamples: 1 },
      { weaponIndex: 1, totalDamage: 300, averageDamage: 300, sharePercent: 75, observedSamples: 1 },
      { weaponIndex: 2, totalDamage: 0, averageDamage: 0, sharePercent: 0, observedSamples: 0 },
    ])
    expect(summary.pressureCurve).toEqual([
      { tick: 0, activeViruses: 4, enemyOrbs: 1.5, scheduledEnemies: 8, directorTensionPermille: 425, activeSamples: 2 },
      { tick: 300, activeViruses: 3, enemyOrbs: 0.5, scheduledEnemies: 6, directorTensionPermille: 600, activeSamples: 2 },
      { tick: 3_600, activeViruses: 0, enemyOrbs: 0, scheduledEnemies: 0, directorTensionPermille: 0, activeSamples: 1 },
    ])
  })

  it('uses individual sampled weapon runs when no matched weapon comparison is present', () => {
    const samples = [
      sample({ weaponIndex: 2, weaponDamage: [0, 0, 90] }),
      sample({ weaponIndex: 2, weaponDamage: [0, 0, 110] }),
      sample({ weaponIndex: 5, weaponDamage: [0, 0, 0, 0, 0, 50] }),
    ]
    const summary = summarizeSamples(samples)
    expect(summary.weaponDamageShares[2]).toMatchObject({ totalDamage: 200, averageDamage: 100, observedSamples: 2 })
    expect(summary.weaponDamageShares[5]).toMatchObject({ totalDamage: 50, averageDamage: 50, observedSamples: 1 })
    expect(summary.weaponDamageShares[2]!.sharePercent).toBeCloseTo(200 / 3)
    expect(summary.weaponDamageShares[5]!.sharePercent).toBeCloseTo(100 / 3)
  })

  it('summarizes legacy samples without teammate-damage telemetry', () => {
    const summary = summarizeSamples([sample({ teammateDamage: undefined })])
    expect(summary.teammateDamageShares).toEqual([])
  })
})

describe('Balance Studio worker lifecycle', () => {
  it.each([200, 500] as const)('dispatches all %i samples across the desktop worker pool', async samples => {
    const workers: FakeStudioWorker[] = []
    const ui = fakeStudioUi()
    const pending = runStudioBatch(
      validateStudioConfig({ level: 5, squadSize: 4, weaponIndex: 0, samples, seed: 42 }),
      ui.runButton,
      ui.cancelButton,
      ui.progress,
      ui.output,
      ui.notice,
      'https://example.test/wasm-pkg/starsweep_wasm.js',
      () => {
        const worker = new FakeStudioWorker()
        workers.push(worker)
        return worker as unknown as Worker
      },
    )

    expect(workers).toHaveLength(4)
    expect(workers.map(worker => worker.messages[0])).toEqual(workers.map((_, workerIndex) => ({
      runId: expect.any(Number),
      wasmUrl: 'https://example.test/wasm-pkg/starsweep_wasm.js',
      workerIndex,
      workerCount: 4,
      config: expect.objectContaining({ samples }),
    })))
    ui.cancelButton.click()
    await pending
    expect(workers.every(worker => worker.terminated)).toBe(true)
    expect(ui.progress.textContent).toBe(`已取消 0 / ${samples} 局仿真。`)
  })

  it('terminates every worker on cancellation and ignores results already in flight', async () => {
    const workers: FakeStudioWorker[] = []
    const ui = fakeStudioUi()
    const pending = runStudioBatch(
      validateStudioConfig({ level: 5, squadSize: 4, weaponIndex: 0, samples: 50, seed: 42 }),
      ui.runButton,
      ui.cancelButton,
      ui.progress,
      ui.output,
      ui.notice,
      'https://example.test/wasm-pkg/starsweep_wasm.js',
      () => {
        const worker = new FakeStudioWorker()
        workers.push(worker)
        return worker as unknown as Worker
      },
    )

    expect(ui.runButton.disabled).toBe(true)
    expect(ui.cancelButton.disabled).toBe(false)
    expect(workers).toHaveLength(4)
    ui.cancelButton.click()
    await pending

    expect(workers.every(worker => worker.terminated)).toBe(true)
    expect(ui.runButton.disabled).toBe(false)
    expect(ui.cancelButton.disabled).toBe(true)
    expect(ui.progress.textContent).toBe('已取消 0 / 50 局仿真。')
    expect(ui.notice.textContent).toBe('')

    const request = workers[0]!.messages[0] as { runId: number }
    workers[0]!.dispatch('message', {
      data: { type: 'sample', runId: request.runId, index: 0, sample: sample() },
    })
    expect(ui.progress.textContent).toBe('已取消 0 / 50 局仿真。')
  })

  it('cleans up partially created workers and restores controls when worker startup fails', async () => {
    const workers: FakeStudioWorker[] = []
    const ui = fakeStudioUi()
    let constructionCount = 0
    await runStudioBatch(
      validateStudioConfig({ level: 5, squadSize: 4, weaponIndex: 0, samples: 50, seed: 7 }),
      ui.runButton,
      ui.cancelButton,
      ui.progress,
      ui.output,
      ui.notice,
      'https://example.test/wasm-pkg/starsweep_wasm.js',
      () => {
        constructionCount++
        if (constructionCount === 2) throw new Error('worker constructor failed')
        const worker = new FakeStudioWorker()
        workers.push(worker)
        return worker as unknown as Worker
      },
    )

    expect(workers).toHaveLength(1)
    expect(workers[0]!.terminated).toBe(true)
    expect(ui.runButton.disabled).toBe(false)
    expect(ui.cancelButton.disabled).toBe(true)
    expect(ui.progress.textContent).toBe('仿真已停止。')
    expect(ui.notice.textContent).toContain('worker constructor failed')
  })

  it('terminates the entire pool when a worker rejects task dispatch', async () => {
    const workers: FakeStudioWorker[] = []
    const ui = fakeStudioUi()
    await runStudioBatch(
      validateStudioConfig({ level: 5, squadSize: 4, weaponIndex: 0, samples: 50, seed: 8 }),
      ui.runButton,
      ui.cancelButton,
      ui.progress,
      ui.output,
      ui.notice,
      'https://example.test/wasm-pkg/starsweep_wasm.js',
      () => {
        const worker = new FakeStudioWorker()
        worker.failPostMessage = workers.length === 1
        workers.push(worker)
        return worker as unknown as Worker
      },
    )

    expect(workers).toHaveLength(4)
    expect(workers.every(worker => worker.terminated)).toBe(true)
    expect(ui.runButton.disabled).toBe(false)
    expect(ui.cancelButton.disabled).toBe(true)
    expect(ui.progress.textContent).toBe('仿真已停止。')
    expect(ui.notice.textContent).toContain('无法向仿真工作线程发送任务')
  })
})

class FakeStudioWorker {
  terminated = false
  failPostMessage = false
  readonly messages: unknown[] = []
  private readonly listeners = new Map<string, Array<(event: { data?: unknown; message?: string }) => void>>()

  addEventListener(type: string, listener: (event: { data?: unknown; message?: string }) => void): void {
    const callbacks = this.listeners.get(type) ?? []
    callbacks.push(listener)
    this.listeners.set(type, callbacks)
  }

  postMessage(message: unknown): void {
    if (this.failPostMessage) throw new Error('postMessage failed')
    this.messages.push(message)
  }

  terminate(): void {
    this.terminated = true
  }

  dispatch(type: string, event: { data?: unknown; message?: string }): void {
    for (const listener of this.listeners.get(type) ?? []) listener(event)
  }
}

class FakeCancelButton {
  disabled = true
  private readonly listeners = new Set<EventListenerOrEventListenerObject>()

  addEventListener(type: string, listener: EventListenerOrEventListenerObject): void {
    if (type === 'click') this.listeners.add(listener)
  }

  removeEventListener(type: string, listener: EventListenerOrEventListenerObject): void {
    if (type === 'click') this.listeners.delete(listener)
  }

  click(): void {
    for (const listener of this.listeners) {
      if (typeof listener === 'function') listener(new Event('click'))
      else listener.handleEvent(new Event('click'))
    }
  }
}

function fakeStudioUi() {
  const runButton = { disabled: false } as HTMLButtonElement
  const cancelButton = new FakeCancelButton() as unknown as HTMLButtonElement
  const progress = { textContent: '' } as HTMLElement
  const notice = { textContent: '' } as HTMLElement
  const output = { replaceChildren: () => undefined } as unknown as HTMLElement
  return { runButton, cancelButton, progress, notice, output }
}

function sample(overrides: Partial<StudioSample> = {}): StudioSample {
  return {
    seed: 1,
    clearSeconds: 10,
    stateHash: 'hash',
    eliminations: 1,
    remainingViruses: 0,
    weaponIndex: 0,
    terminalTick: 600,
    weaponDamage: Array.from({ length: 18 }, () => 0),
    weaponDamageComparison: null,
    teammateDamage: Array.from({ length: 10 }, () => 0),
    pressureSamples: [pressure(0, 2, 0, 1, 300), pressure(300, 1, 0, 0, 200), pressure(600, 0, 0, 0, 100)],
    bossEncountered: false,
    pilotSurvived: true,
    targetBossEncountered: false,
    determinismMatches: null,
    ...overrides,
  }
}

function pressure(
  tick: number,
  activeViruses: number,
  enemyOrbs: number,
  scheduledEnemies: number,
  directorTensionPermille: number | null,
) {
  return { tick, activeViruses, enemyOrbs, scheduledEnemies, directorTensionPermille }
}
