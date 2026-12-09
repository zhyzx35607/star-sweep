export interface ShipDamageEvent {
  readonly slot: number
  readonly damage: number
}

export interface ShipDpsSample {
  readonly slot: number
  readonly damage: number
  readonly dps: number
}

export type SpectatorSpeed = 1 | 2 | 4

const MAX_SQUAD_SIZE = 10
const DPS_WINDOW_TICKS = 5 * 60

export function normalizeSpectatorSpeed(value: number): SpectatorSpeed {
  return value === 2 || value === 4 ? value : 1
}

/** Tracks source-attributed damage over the latest five seconds of simulation time. */
export class LiveShipDpsTracker {
  private readonly buckets = Array.from({ length: DPS_WINDOW_TICKS }, () => new Float64Array(MAX_SQUAD_SIZE))
  private readonly totals = new Float64Array(MAX_SQUAD_SIZE)
  private firstTick: bigint | null = null
  private lastTick: bigint | null = null

  reset(baseTick: bigint = 0n): void {
    for (const bucket of this.buckets) bucket.fill(0)
    this.totals.fill(0)
    this.firstTick = baseTick
    this.lastTick = baseTick
  }

  record(tick: bigint, squadSize: number, events: readonly ShipDamageEvent[]): ShipDpsSample[] {
    if (tick < 0n) return this.samples(0, 0)
    if (this.lastTick !== null && tick <= this.lastTick) {
      if (tick === this.lastTick) return this.samples(squadSize, this.elapsedTicks(tick))
      this.reset(tick - 1n)
    }
    if (this.firstTick === null) this.firstTick = tick - 1n

    if (this.lastTick === null) {
      this.clearBucket(tick)
    } else {
      const gap = tick - this.lastTick
      if (gap >= BigInt(DPS_WINDOW_TICKS)) {
        for (const bucket of this.buckets) bucket.fill(0)
        this.totals.fill(0)
      } else {
        for (let cursor = this.lastTick + 1n; cursor <= tick; cursor++) this.clearBucket(cursor)
      }
    }

    const bucket = this.buckets[this.bucketIndex(tick)]!
    for (const event of events) {
      if (!Number.isInteger(event.slot) || event.slot < 0 || event.slot >= MAX_SQUAD_SIZE) continue
      if (!Number.isFinite(event.damage) || event.damage <= 0) continue
      bucket[event.slot] += event.damage
      this.totals[event.slot] += event.damage
    }
    this.lastTick = tick
    return this.samples(squadSize, this.elapsedTicks(tick))
  }

  private clearBucket(tick: bigint): void {
    const index = this.bucketIndex(tick)
    const bucket = this.buckets[index]!
    for (let slot = 0; slot < MAX_SQUAD_SIZE; slot++) {
      this.totals[slot] = Math.max(0, this.totals[slot]! - bucket[slot]!)
      bucket[slot] = 0
    }
  }

  private bucketIndex(tick: bigint): number {
    return Number(tick % BigInt(DPS_WINDOW_TICKS))
  }

  private elapsedTicks(tick: bigint): number {
    if (this.firstTick === null) return 1
    const elapsed = tick - this.firstTick
    return Math.max(1, Math.min(DPS_WINDOW_TICKS, Number(elapsed)))
  }

  private samples(squadSize: number, ticks: number): ShipDpsSample[] {
    const size = Number.isFinite(squadSize) ? Math.max(0, Math.min(MAX_SQUAD_SIZE, Math.floor(squadSize))) : 0
    const seconds = Math.max(1, ticks) / 60
    return Array.from({ length: size }, (_, slot) => {
      const damage = this.totals[slot]!
      return { slot, damage, dps: damage / seconds }
    })
  }
}
