import { describe, expect, it } from 'vitest'
import { LiveShipDpsTracker, normalizeSpectatorSpeed } from '../web/src/ai-commander'

describe('AI Commander spectator telemetry', () => {
  it('accepts only the authored 1×, 2×, and 4× simulation rates', () => {
    expect([1, 2, 4, 0, 8, Number.NaN].map(normalizeSpectatorSpeed)).toEqual([1, 2, 4, 1, 1, 1])
  })

  it('reports source-attributed moving DPS for every configured ship', () => {
    const tracker = new LiveShipDpsTracker()
    tracker.reset(0n)

    expect(tracker.record(1n, 3, [
      { slot: 0, damage: 10 },
      { slot: 2, damage: 5 },
      { slot: 9, damage: 1_000 },
      { slot: 1, damage: Number.NaN },
    ])).toEqual([
      { slot: 0, damage: 10, dps: 600 },
      { slot: 1, damage: 0, dps: 0 },
      { slot: 2, damage: 5, dps: 300 },
    ])

    const updated = tracker.record(30n, 3, [{ slot: 2, damage: 15 }])
    expect(updated[0]).toMatchObject({ slot: 0, damage: 10, dps: 20 })
    expect(updated[2]).toMatchObject({ slot: 2, damage: 20, dps: 40 })
  })

  it('expires damage outside the five-second window and avoids double-counting a tick', () => {
    const tracker = new LiveShipDpsTracker()
    tracker.reset(0n)
    tracker.record(1n, 2, [{ slot: 1, damage: 50 }])
    tracker.record(1n, 2, [{ slot: 1, damage: 500 }])
    expect(tracker.record(301n, 2, [])).toEqual([
      { slot: 0, damage: 0, dps: 0 },
      { slot: 1, damage: 0, dps: 0 },
    ])
  })
})
