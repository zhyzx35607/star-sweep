import { describe, expect, it } from 'vitest'
import {
  bindHangarConfigurationEvents,
  configureWasmGame,
  validateHangarConfig,
} from '../web/src/hangar'
import {
  bindReplayRuntimeEvents,
  loadReplayIntoWasm,
  parseReplayMetadata,
  seekWasmReplay,
  takeOverWasmReplay,
  validateReplayCode,
  type ReplayRuntimeCommand,
} from '../web/src/replay-theatre'

function campaignConfig() {
  return validateHangarConfig({
    mode: 'campaign',
    level: 180,
    seed: 0x51a7_0021,
    squadSize: 2,
    ships: [
      { primaryWeapon: 0, supportWeapon: 15, evolved: [true, false], fusionId: 0, personality: 'vanguard' },
      { primaryWeapon: 2, supportWeapon: 16, evolved: [false, true], fusionId: 3, personality: 'flanker' },
    ],
  })
}

function validReplayCode(version: 1 | 2 = 2): string {
  const frameStart = version === 2 ? 63 : 22
  const bytes = new Uint8Array(frameStart + 8 + 1 + 10 * 2 + 1)
  bytes.set([0x53, 0x53, 0x52, 0x50, version, 1, 0, 0])
  const view = new DataView(bytes.buffer)
  view.setUint16(8, 180, true)
  view.setBigUint64(10, 1234n, true)
  view.setUint32(18, 1, true)

  if (version === 2) {
    bytes[22] = 2
    for (let slot = 0; slot < 10; slot++) {
      const offset = 23 + slot * 4
      bytes[offset] = 0
      bytes[offset + 1] = 255
      bytes[offset + 2] = 0
      bytes[offset + 3] = 0
    }
    bytes.set([0, 15, 1, 0], 23)
    bytes.set([2, 16, 2, 3], 27)
  }

  view.setBigUint64(frameStart, 60n, true)
  let offset = frameStart + 8
  bytes[offset++] = 0
  for (let pilot = 0; pilot < 10; pilot++) {
    bytes[offset++] = 0
    bytes[offset++] = pilot === 0 ? 1 : 0
  }
  bytes[offset] = 0
  return btoa(String.fromCharCode(...bytes))
}

describe('Hangar runtime bridge', () => {
  it('applies mode, seed, squad, weapon slots, evolutions, and AI personalities through the WASM contract', () => {
    const calls: unknown[][] = []
    const game = {
      set_run_mode: (...args: [number, number, number, bigint]) => { calls.push(['mode', ...args]); return true },
      set_squad_size: (size: number) => { calls.push(['squad', size]); return true },
      configure_ship: (...args: [number, number, number, boolean, boolean, number]) => {
        calls.push(['ship', ...args])
        return true
      },
    }

    const result = configureWasmGame(game, campaignConfig())

    expect(result.squadSize).toBe(2)
    expect(calls).toEqual([
      ['mode', 0, 180, 0x51a7_0021, 0n],
      ['squad', 2],
      ['ship', 0, 0, 15, true, false, 0],
      ['ship', 1, 2, 16, false, true, 3],
    ])
  })

  it('uses the daily seed as the WASM u64 challenge seed and rejects mismatched fusion pairs', () => {
    const calls: unknown[][] = []
    const dailyGame = {
      set_run_mode: (...args: [number, number, number, bigint]) => { calls.push(args); return true },
      set_squad_size: () => true,
      configure_ship: () => true,
    }
    configureWasmGame(dailyGame, {
      mode: 'daily', level: 1, seed: 20261203, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: null, evolved: [false, false], personality: 'vanguard' }],
    })
    expect(calls).toEqual([[3, 1, 20261203, 20261203n]])
    expect(() => validateHangarConfig({
      mode: 'campaign', level: 1, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: 1, fusionId: 0 }],
    })).toThrow('战机 1的融合技与当前主武器、协战武器不匹配：「电弧弹球场」需要同时装备「能量炮」和「连锁闪电」。')
  })

  it('routes the Hangar apply event into the WASM configuration calls and reports acceptance', async () => {
    const target = new EventTarget()
    const calls: unknown[][] = []
    const game = {
      set_run_mode: (...args: [number, number, number, bigint]) => { calls.push(['mode', ...args]); return true },
      set_squad_size: (size: number) => { calls.push(['squad', size]); return true },
      configure_ship: (...args: [number, number, number, boolean, boolean, number]) => {
        calls.push(['ship', ...args])
        return true
      },
    }
    const accepted = new Promise<CustomEvent<{ accepted: boolean; message: string }>>(resolve => {
      target.addEventListener('starsweep:configuration-applied', event => resolve(event as CustomEvent<{ accepted: boolean; message: string }>), { once: true })
    })
    bindHangarConfigurationEvents(target, config => {
      configureWasmGame(game, config)
      return 'WASM configured'
    })

    target.dispatchEvent(new CustomEvent('starsweep:configure-run', { detail: campaignConfig() }))
    const response = await accepted

    expect(response.detail).toEqual({ accepted: true, message: 'WASM configured' })
    expect(calls).toHaveLength(4)
    expect(calls[0]).toEqual(['mode', 0, 180, 0x51a7_0021, 0n])
    expect(calls[3]).toEqual(['ship', 1, 2, 16, false, true, 3])
  })

  it('returns the actionable Rust rejection reason to the Hangar instead of a generic failure', async () => {
    const target = new EventTarget()
    const game = {
      set_run_mode: () => true,
      set_squad_size: () => true,
      configure_ship: () => false,
    }
    const responsePromise = new Promise<CustomEvent<{ accepted: boolean; message: string }>>(resolve => {
      target.addEventListener('starsweep:configuration-applied', event => resolve(event as CustomEvent<{ accepted: boolean; message: string }>), { once: true })
    })
    bindHangarConfigurationEvents(target, config => configureWasmGame(game, config))

    target.dispatchEvent(new CustomEvent('starsweep:configure-run', { detail: campaignConfig() }))
    const response = await responsePromise

    expect(response.detail.accepted).toBe(false)
    expect(response.detail.message).toContain('战机 1的武器组合未被仿真引擎接受')
    expect(response.detail.message).toContain('主武器「能量炮」')
    expect(response.detail.message).toContain('协战武器「连锁闪电」')
    expect(response.detail.message).toContain('主武器进化已启用')
    expect(response.detail.message).toContain('协战武器进化未启用')
    expect(response.detail.message).toContain('融合技「电弧弹球场」')
    expect(response.detail.message).toContain('战术人格「突击先锋」')
    expect(response.detail.message).not.toContain('配置失败')
  })

  it('explains a locked weapon before the Rust configuration call can fail generically', async () => {
    const target = new EventTarget()
    const config = {
      mode: 'campaign', level: 1, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 2, supportWeapon: null, evolved: [false, false] }],
    }
    const responsePromise = new Promise<CustomEvent<{ accepted: boolean; message: string }>>(resolve => {
      target.addEventListener('starsweep:configuration-applied', event => resolve(event as CustomEvent<{ accepted: boolean; message: string }>), { once: true })
    })
    bindHangarConfigurationEvents(target, value => configureWasmGame({
      set_run_mode: () => true,
      set_squad_size: () => true,
      configure_ship: () => false,
    }, value))

    target.dispatchEvent(new CustomEvent('starsweep:configure-run', { detail: config }))
    const response = await responsePromise

    expect(response.detail.accepted).toBe(false)
    expect(response.detail.message).toContain('主武器「轨道激光」尚未解锁：需达到第 10 关')
  })
})

describe('Replay runtime bridge', () => {
  it('reads v2 setup metadata so imported codes recreate their mode, crew, loadouts, and evolutions', () => {
    const metadata = parseReplayMetadata(validReplayCode())

    expect(metadata).toMatchObject({ seed: '1234', mode: 'campaign', modeCode: 0, level: 180, ticks: 60 })
    expect(metadata.runConfig).toMatchObject({
      mode: 'campaign', seed: 1234, level: 180, squadSize: 2,
      ships: [
        { primaryWeapon: 0, supportWeapon: 15, evolved: [true, false], fusionId: 0, personality: 'vanguard' },
        { primaryWeapon: 2, supportWeapon: 16, evolved: [false, true], fusionId: 3, personality: 'flanker' },
      ],
    })
    const legacyCode = validReplayCode(1)
    expect(validateReplayCode(legacyCode)).toBe(legacyCode)
  })

  it('routes play, seek, and takeover events to the matching WASM methods', () => {
    const target = new EventTarget()
    const code = validReplayCode()
    const calls: unknown[][] = []
    const game = {
      load_replay: (bytes: Uint8Array | number[]) => { calls.push(['load', [...bytes]]); return true },
      seek_replay: (tick: bigint) => { calls.push(['seek', tick]); return true },
      take_over_replay: () => { calls.push(['takeover']); return true },
    }
    const handled: ReplayRuntimeCommand[] = []
    bindReplayRuntimeEvents(target, (command, detail) => {
      handled.push(command)
      if (command === 'play') loadReplayIntoWasm(game, detail.shareCode)
      if (command === 'seek') seekWasmReplay(game, detail.tick ?? -1)
      if (command === 'takeover') takeOverWasmReplay(game)
    })

    target.dispatchEvent(new CustomEvent('starsweep:replay-play', { detail: { shareCode: code } }))
    target.dispatchEvent(new CustomEvent('starsweep:replay-seek', { detail: { shareCode: code, tick: 42 } }))
    target.dispatchEvent(new CustomEvent('starsweep:replay-takeover', { detail: { shareCode: code } }))

    expect(handled).toEqual(['play', 'seek', 'takeover'])
    expect(calls[0]).toEqual(['load', [...Uint8Array.from(atob(code), character => character.charCodeAt(0))]])
    expect(calls.slice(1)).toEqual([['seek', 42n], ['takeover']])
  })
})
