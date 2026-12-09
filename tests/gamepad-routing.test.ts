import { describe, expect, it } from 'vitest'
import { GamepadPilotRouter, type GamepadConnection } from '../web/src/gamepad-routing'

interface FakeGamepad extends GamepadConnection {
  readonly name: string
}

function pad(index: number, name = `pad-${index}`): FakeGamepad {
  return { index, name, connected: true }
}

describe('stable local-coop Gamepad routing', () => {
  it('assigns the first connected controllers to P1 and P2 in stable slots', () => {
    const router = new GamepadPilotRouter<FakeGamepad>()
    const first = pad(3)
    const second = pad(6)

    expect(router.route([first, second]).map(controller => controller?.name ?? null))
      .toEqual(['pad-3', 'pad-6'])
    // Browser polling order changes must not swap pilots.
    expect(router.route([second, first]).map(controller => controller?.name ?? null))
      .toEqual(['pad-3', 'pad-6'])
  })

  it('keeps the remaining controller in its slot and fills only the freed slot after disconnect', () => {
    const router = new GamepadPilotRouter<FakeGamepad>()
    const first = pad(2)
    const second = pad(5)
    const replacement = pad(7)
    router.route([first, second])

    expect(router.route([{ ...first, connected: false }, second]).map(controller => controller?.name ?? null))
      .toEqual([null, 'pad-5'])
    expect(router.route([replacement, second]).map(controller => controller?.name ?? null))
      .toEqual(['pad-7', 'pad-5'])
  })

  it('uses deterministic index order when multiple controllers appear together', () => {
    const router = new GamepadPilotRouter<FakeGamepad>()
    expect(router.route([pad(8), pad(1), pad(4)]).map(controller => controller?.name ?? null))
      .toEqual(['pad-1', 'pad-4'])
  })

  it('routes a single controller to a peer guest’s pilot slot, including an already connected pad', () => {
    const router = new GamepadPilotRouter<FakeGamepad>()
    const controller = pad(2)
    expect(router.route([controller]).map(value => value?.name ?? null))
      .toEqual(['pad-2', null])

    expect(router.route([controller], 1).map(value => value?.name ?? null))
      .toEqual([null, 'pad-2'])
  })
})
