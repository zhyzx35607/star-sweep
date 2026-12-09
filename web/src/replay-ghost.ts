import type { ReplayGhostPoint } from './renderer'

export interface ReplayGhostSimulation {
  free(): void
  replay_end_tick(): bigint
  replay_error_tick(): bigint
  replay_tick(): bigint
  step(): bigint
}

export interface ReplayGhostSamplingOptions {
  isCancelled?: () => boolean
  yieldEveryTicks?: number
  yieldToBrowser?: () => Promise<void>
}

const MAX_REPLAY_GHOST_POINTS = 90
const DEFAULT_YIELD_EVERY_TICKS = 600

/** Samples a replay's pilot path evenly and releases the isolated simulation on every exit. */
export async function sampleReplayGhostTrail<T extends ReplayGhostSimulation>(
  game: T,
  readPilotPosition: () => ReplayGhostPoint,
  options: ReplayGhostSamplingOptions = {},
): Promise<ReplayGhostPoint[] | null> {
  const isCancelled = options.isCancelled ?? (() => false)
  const yieldEveryTicks = options.yieldEveryTicks ?? DEFAULT_YIELD_EVERY_TICKS
  const yieldToBrowser = options.yieldToBrowser ?? (() => new Promise<void>(resolve => setTimeout(resolve, 0)))

  try {
    if (!Number.isSafeInteger(yieldEveryTicks) || yieldEveryTicks < 1) {
      throw new RangeError('Replay ghost yield interval must be a positive safe integer')
    }
    if (isCancelled()) return null

    const endTick = game.replay_end_tick()
    if (endTick < 0n) return []

    const pointCount = endTick < BigInt(MAX_REPLAY_GHOST_POINTS - 1)
      ? Number(endTick) + 1
      : MAX_REPLAY_GHOST_POINTS
    const targetTicks = pointCount === 1
      ? [0n]
      : Array.from({ length: pointCount }, (_, index) => endTick * BigInt(index) / BigInt(pointCount - 1))
    const points: ReplayGhostPoint[] = []
    let nextTarget = 0

    const captureAtCurrentTick = (tick: bigint): void => {
      while (targetTicks[nextTarget] !== undefined && targetTicks[nextTarget]! <= tick) {
        const position = readPilotPosition()
        if (Number.isFinite(position.x) && Number.isFinite(position.y)) {
          points.push({ x: position.x, y: position.y })
        }
        nextTarget++
      }
    }

    captureAtCurrentTick(game.replay_tick())
    let ticksSinceYield = 0
    while (game.replay_tick() < endTick) {
      if (isCancelled()) return null
      game.step()
      if (game.replay_error_tick() > 0n) throw new Error('Replay ghost simulation failed validation')

      captureAtCurrentTick(game.replay_tick())
      ticksSinceYield++
      if (ticksSinceYield >= yieldEveryTicks) {
        ticksSinceYield = 0
        await yieldToBrowser()
        if (isCancelled()) return null
      }
    }

    return isCancelled() ? null : points
  } finally {
    game.free()
  }
}
