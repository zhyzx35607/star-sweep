export interface GamepadConnection {
  readonly index: number
  readonly connected: boolean
}

/** Keeps connected controllers in the same pilot slot as the browser poll order changes. */
export class GamepadPilotRouter<T extends GamepadConnection = Gamepad> {
  private readonly slotsByIndex = new Map<number, 0 | 1>()

  route(gamepads: ArrayLike<T | null>, preferredPilotSlot?: 0 | 1): [T | null, T | null] {
    const connected = new Map<number, T>()
    for (let index = 0; index < gamepads.length; index++) {
      const gamepad = gamepads[index]
      if (gamepad?.connected && Number.isInteger(gamepad.index) && gamepad.index >= 0) {
        connected.set(gamepad.index, gamepad)
      }
    }

    for (const index of this.slotsByIndex.keys()) {
      if (!connected.has(index)) this.slotsByIndex.delete(index)
    }

    // In peer play the one local controller belongs to the local peer's pilot
    // slot, which can be P2 for a guest. Reconcile this even when the pad was
    // already connected before the peer role was selected.
    if (connected.size === 1 && preferredPilotSlot !== undefined) {
      const [index] = connected.keys()
      this.slotsByIndex.set(index, preferredPilotSlot)
    }

    const occupiedSlots = new Set(this.slotsByIndex.values())
    const newcomers = [...connected.values()]
      .filter(gamepad => !this.slotsByIndex.has(gamepad.index))
      .sort((left, right) => left.index - right.index)
    for (const gamepad of newcomers) {
      const slot = occupiedSlots.has(0) ? 1 : 0
      if (occupiedSlots.has(slot)) break
      this.slotsByIndex.set(gamepad.index, slot)
      occupiedSlots.add(slot)
    }

    const pilots: [T | null, T | null] = [null, null]
    for (const [index, gamepad] of connected) {
      const slot = this.slotsByIndex.get(index)
      if (slot !== undefined) pilots[slot] = gamepad
    }
    return pilots
  }
}
