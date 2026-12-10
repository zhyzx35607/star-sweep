import { describe, expect, it } from 'vitest'
import {
  HANGAR_EVOLUTIONS,
  HANGAR_FUSIONS,
  HANGAR_SQUAD_PRESETS,
  hangarWeaponChoices,
  hangarUpgradePreview,
  hangarWeaponBuildMap,
  validateHangarConfig,
} from '../web/src/hangar'
import { loadReplayRecords, parseReplayMetadata, validateReplayCode } from '../web/src/replay-theatre'

function validReplayCode(): string {
  const bytes = new Uint8Array(22 + 8 + 1 + 10 * 2 + 1)
  bytes.set([0x53, 0x53, 0x52, 0x50, 1, 1, 0, 0])
  const view = new DataView(bytes.buffer)
  view.setUint16(8, 5, true)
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
  return btoa(String.fromCharCode(...bytes))
}

describe('Hangar configuration', () => {
  it('shows disabled weapon choices with their exact unlock and duplicate reasons', () => {
    const primary = hangarWeaponChoices(false, 1)
    expect(primary[0]).toMatchObject({
      value: '0', label: 'W01 · 能量炮', disabled: false, requirements: [],
    })
    expect(primary[2]).toMatchObject({
      value: '2',
      label: 'W03 · 轨道激光（🔒 需达到第 10 关解锁）',
      disabled: true,
      requirements: ['需达到第 10 关解锁'],
    })

    const support = hangarWeaponChoices(true, 1, 0)
    expect(support[0]).toMatchObject({ value: '', label: '无协战武器', disabled: false })
    expect(support[1]).toMatchObject({
      value: '0',
      label: 'W01 · 能量炮（🔒 第 30 关开放协战位；不可选：与当前主武器相同）',
      disabled: true,
      requirements: ['第 30 关开放协战位'],
    })
    expect(support[3]?.requirements).toEqual([
      '第 30 关开放协战位', '第 10 关解锁「轨道激光」',
    ])
  })

  it('normalizes a complete multi-ship sortie and keeps each slot bounded', () => {
    const config = validateHangarConfig({
      mode: 'campaign',
      level: 180,
      seed: 123,
      squadSize: 3,
      ships: [
        { primaryWeapon: 0, supportWeapon: 15, evolved: [true, false], fusionId: 0, personality: 'vanguard' },
        { primaryWeapon: 2, supportWeapon: 16, evolved: [false, true], fusionId: 3, personality: 'sniper' },
      ],
    })

    expect(config.ships).toHaveLength(3)
    expect(config.ships[0]).toMatchObject({ slot: 0, primaryWeapon: 0, supportWeapon: 15, fusionId: 0 })
    expect(config.ships[2]).toMatchObject({ slot: 2, primaryWeapon: 0, supportWeapon: null })
  })

  it('rejects out-of-range mode and duplicate weapon slots', () => {
    expect(() => validateHangarConfig({ mode: 'campaign', level: 301, seed: 1, squadSize: 1 })).toThrow()
    expect(() => validateHangarConfig({
      mode: 'campaign', level: 1, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: 0 }],
    })).toThrow(/主武器和协战武器不能相同/)
  })

  it('explains weapon and support-slot unlock requirements in Chinese', () => {
    expect(() => validateHangarConfig({
      mode: 'campaign', level: 1, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 2 }],
    })).toThrow('战机 1的主武器「轨道激光」尚未解锁：需达到第 10 关，当前为第 1 关。')

    expect(() => validateHangarConfig({
      mode: 'campaign', level: 10, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: 1 }],
    })).toThrow('战机 1的协战武器「日冕火焰」尚未解锁：第 30 关开放协战位；当前为第 10 关。')

    expect(() => validateHangarConfig({
      mode: 'campaign', level: 10, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: 15 }],
    })).toThrow('战机 1的协战武器「连锁闪电」尚未解锁：第 30 关开放协战位，达到第 160 关解锁「连锁闪电」；当前为第 10 关。')
  })

  it('defaults squad members to a varied personality rotation', () => {
    const config = validateHangarConfig({ mode: 'campaign', level: 1, seed: 1, squadSize: 7 })

    expect(config.ships.map(ship => ship.personality)).toEqual([
      'vanguard', 'gunship', 'sniper', 'flanker', 'guardian', 'tactician', 'vanguard',
    ])
  })

  it('rejects malformed evolution flags and unknown explicit personalities', () => {
    const base = { mode: 'campaign', level: 1, seed: 1, squadSize: 1 }
    expect(() => validateHangarConfig({
      ...base,
      ships: [{ primaryWeapon: 0, evolved: ['false', false] }],
    })).toThrow(/进化标记必须包含两个布尔值/)
    expect(() => validateHangarConfig({
      ...base,
      ships: [{ primaryWeapon: 0, personality: 'invincible' }],
    })).toThrow(/战术人格不受支持/)
  })

  it('keeps all built-in squad presets valid and preserves the W01 ricochet loadouts', () => {
    for (const preset of HANGAR_SQUAD_PRESETS) {
      const config = validateHangarConfig({
        mode: 'campaign', level: 180, seed: 1,
        squadSize: preset.ships.length,
        ships: preset.ships,
      })
      expect(config.ships).toHaveLength(preset.ships.length)
    }
    const ricochet = HANGAR_SQUAD_PRESETS.find(preset => preset.id === 'ricochet-barrage')!
    expect(ricochet.ships.every(ship => ship.primaryWeapon === 0)).toBe(true)
    expect(ricochet.command).toBe(2)
  })

  it('projects main-weapon damage and DPS with the authored power and rate milestones', () => {
    const pilot = validateHangarConfig({ mode: 'campaign', level: 1, seed: 1, squadSize: 1 }).ships[0]!
    const levels = { mainPower: 1, mainRate: 9, wingPower: 1, wingRate: 1 }
    const power = hangarUpgradePreview('mainPower', levels, pilot)
    const rate = hangarUpgradePreview('mainRate', levels, pilot)

    expect(power.currentDamage).toBe(1)
    expect(power.nextDamage).toBeCloseTo(1.0526, 8)
    expect(power.currentDps).toBeCloseTo(8.96, 8)
    expect(power.nextDps).toBeCloseTo(8.96 * 1.0526, 8)
    expect(rate.currentDamage).toBe(1)
    expect(rate.nextDamage).toBe(2)
    expect(rate.currentDps).toBeCloseTo(8.96, 8)
    expect(rate.nextDps).toBeCloseTo(18.16, 8)
    expect(rate.nextMainRateMilestone).toEqual({ level: 10, name: '双发', levelsRemaining: 1 })
  })

  it('projects wing weapon hit damage and DPS through the authored rate cadence formula', () => {
    const pilot = validateHangarConfig({
      mode: 'campaign', level: 30, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: 1 }],
    }).ships[0]!
    const levels = { mainPower: 1, mainRate: 8, wingPower: 1, wingRate: 1 }
    const power = hangarUpgradePreview('wingPower', levels, pilot)
    const rate = hangarUpgradePreview('wingRate', levels, pilot)

    expect(power.weapons).toHaveLength(2)
    expect(power.weapons[0]).toMatchObject({ weaponIndex: 0, currentDamage: 12, nextDamage: 12 * 1.0526 })
    expect(power.weapons[1]).toMatchObject({ weaponIndex: 1, currentDamage: 70, nextDamage: 70 * 1.0526 })
    expect(rate.weapons[0]?.currentDps).toBeCloseTo(12 * 60 / 43, 8)
    expect(rate.weapons[0]?.nextDamage).toBeCloseTo(12.42, 8)
    expect(rate.weapons[0]?.nextDps).toBeCloseTo(12.42 * 60 / 42, 8)
    expect(rate.currentDps).toBeGreaterThan(0)
    expect(rate.nextDps).toBeGreaterThan(rate.currentDps)
  })

  it('lists every evolution and fusion, highlighting the active main-ship build', () => {
    const pilot = validateHangarConfig({
      mode: 'campaign', level: 160, seed: 1, squadSize: 1,
      ships: [{ primaryWeapon: 0, supportWeapon: 15, evolved: [true, true], fusionId: 0 }],
    }).ships[0]!
    const map = hangarWeaponBuildMap(pilot, 160)

    expect(HANGAR_EVOLUTIONS).toHaveLength(18)
    expect(map.weapons).toHaveLength(18)
    expect(map.fusions).toHaveLength(12)
    expect(map.fusions).toHaveLength(HANGAR_FUSIONS.length)
    expect(map.weapons[0]).toMatchObject({ primary: true, support: false, primaryEvolved: true, primaryUnlocked: true, supportUnlocked: true })
    expect(map.weapons[15]).toMatchObject({ primary: false, support: true, supportEvolved: true, primaryUnlocked: true, supportUnlocked: true })
    expect(map.weapons[16]).toMatchObject({ primaryUnlocked: false, supportUnlocked: false })
    expect(map.fusions[0]).toMatchObject({
      name: '电弧弹球场',
      firstWeapon: '能量炮',
      secondWeapon: '连锁闪电',
      configured: true,
    })
    expect(map.fusions.filter(fusion => fusion.configured)).toHaveLength(1)
  })

  it('shows exact primary and support unlock requirements in the weapon build map', () => {
    const pilot = validateHangarConfig({ mode: 'campaign', level: 1, seed: 1, squadSize: 1 }).ships[0]!
    const startingMap = hangarWeaponBuildMap(pilot, 1)

    expect(startingMap.weapons[0]).toMatchObject({
      primaryUnlocked: true,
      supportUnlocked: false,
      primaryUnlockRequirement: null,
      supportUnlockRequirement: '第 30 关开放协战位',
    })
    expect(startingMap.weapons[15]).toMatchObject({
      primaryUnlocked: false,
      supportUnlocked: false,
      primaryUnlockRequirement: '需达到第 160 关解锁',
      supportUnlockRequirement: '第 30 关开放协战位；第 160 关解锁「连锁闪电」',
    })
    const unlocked = hangarWeaponBuildMap(pilot, 160).weapons[15]
    expect(unlocked).toMatchObject({
      primaryUnlocked: true,
      supportUnlocked: true,
      primaryUnlockRequirement: null,
      supportUnlockRequirement: null,
    })
  })
})

describe('Replay Theatre codes', () => {
  it('accepts SSRP v1 recordings and rejects invalid binary payloads', () => {
    const code = validReplayCode()
    expect(validateReplayCode(code)).toBe(code)
    expect(() => validateReplayCode(btoa('not a replay'))).toThrow(/SSRP/)
    expect(() => validateReplayCode('%%%')).toThrow(/Base64/)
  })

  it('ignores malformed browser records while retaining valid recordings', () => {
    const shareCode = validReplayCode()
    const records = loadReplayRecords(JSON.stringify([
      { id: 'valid', shareCode, seed: 1234, mode: 'campaign', level: 5, ticks: 60, createdAt: 100 },
      { id: 'broken', shareCode: 'bad', seed: 2, mode: 'campaign', level: 1, ticks: 30, createdAt: 101 },
    ]))

    expect(records).toHaveLength(1)
    expect(records[0]).toMatchObject({ id: 'valid', seed: '1234', level: 5, ticks: 60 })
  })

  it('reads the v3 setup header and progression snapshot', () => {
    const frameStart = 22 + 1 + 2 + 2 + 8 + 10 * 4 + 4 * 2
    const bytes = new Uint8Array(frameStart + 8 + 1 + 10 * 2 + 1)
    bytes.set([0x53, 0x53, 0x52, 0x50, 3, 1, 0, 0])
    const view = new DataView(bytes.buffer)
    // The recorded loadout includes weapons 15 and 16, which unlock at level 160 and 170.
    view.setUint16(8, 180, true)
    view.setBigUint64(10, 1234n, true)
    view.setUint32(18, 1, true)
    bytes[22] = 2
    view.setUint16(23, 1, true)
    view.setUint16(25, 3, true)
    view.setBigUint64(27, 9876n, true)
    // Version 3 reserves 255 for the human pilot's personality slot.
    bytes.set([0, 15, 1, 255], 35)
    bytes.set([2, 16, 2, 3], 39)
    view.setUint16(75, 4, true)
    view.setUint16(77, 9, true)
    view.setUint16(79, 3, true)
    view.setUint16(81, 2, true)
    view.setBigUint64(frameStart, 60n, true)

    const metadata = parseReplayMetadata(btoa(String.fromCharCode(...bytes)))
    expect(metadata).toMatchObject({
      replayVersion: 3,
      level: 180,
      squadSize: 2,
      humanMask: 1,
      configuredMask: 3,
      runParameters: '9876',
      upgradeLevels: [4, 9, 3, 2],
      runConfig: {
        squadSize: 2,
        ships: [
          { primaryWeapon: 0, supportWeapon: 15, evolved: [true, false], fusionId: 0 },
          { primaryWeapon: 2, supportWeapon: 16, evolved: [false, true], fusionId: 3 },
        ],
      },
    })
  })

  it('decodes SSRP v4 frame boundaries including the recorded draft choice', () => {
    const frameStart = 22 + 1 + 2 + 2 + 8 + 10 * 4 + 4 * 2
    const bytes = new Uint8Array(frameStart + 8 + 1 + 10 * 2 + 1 + 1)
    bytes.set([0x53, 0x53, 0x52, 0x50, 4, 1, 0, 0])
    const view = new DataView(bytes.buffer)
    view.setUint16(8, 5, true)
    view.setBigUint64(10, 1234n, true)
    view.setUint32(18, 1, true)
    bytes[22] = 1
    view.setUint16(23, 1, true)
    view.setUint16(25, 1, true)
    for (let slot = 0; slot < 10; slot++) {
      bytes.set([0, 255, 0, slot === 0 ? 255 : 0], 35 + slot * 4)
    }
    view.setUint16(75, 1, true)
    view.setUint16(77, 1, true)
    view.setUint16(79, 1, true)
    view.setUint16(81, 1, true)
    view.setBigUint64(frameStart, 60n, true)
    let offset = frameStart + 8
    bytes[offset++] = 0
    for (let pilot = 0; pilot < 10; pilot++) {
      bytes[offset++] = 0
      bytes[offset++] = 0
    }
    bytes[offset++] = 0
    bytes[offset] = 255

    const code = btoa(String.fromCharCode(...bytes))
    expect(validateReplayCode(code)).toBe(code)
    expect(parseReplayMetadata(code)).toMatchObject({ replayVersion: 4, ticks: 60, squadSize: 1 })
  })

  it('decodes sparse SSRP v5 frames and includes empty frames in the duration', () => {
    const frameStart = 22 + 1 + 2 + 2 + 8 + 10 * 4 + 4 * 2
    const frameBytes = 8 + 1 + 21 + 8 + 1 + 8 + 1 + 8 + 1
    const bytes = new Uint8Array(frameStart + frameBytes)
    bytes.set([0x53, 0x53, 0x52, 0x50, 5, 1, 0, 0])
    const view = new DataView(bytes.buffer)
    view.setUint16(8, 5, true)
    view.setBigUint64(10, 1234n, true)
    view.setUint32(18, 3, true)
    bytes[22] = 1
    view.setUint16(23, 1, true)
    view.setUint16(25, 1, true)
    for (let slot = 0; slot < 10; slot++) {
      bytes.set([0, 255, 0, slot === 0 ? 255 : 0], 35 + slot * 4)
    }
    view.setUint16(75, 1, true)
    view.setUint16(77, 1, true)
    view.setUint16(79, 1, true)
    view.setUint16(81, 1, true)

    let offset = frameStart
    view.setBigUint64(offset, 60n, true)
    offset += 8
    bytes[offset++] = 1
    bytes[offset++] = 0
    for (let pilot = 0; pilot < 10; pilot++) {
      bytes[offset++] = 0
      bytes[offset++] = 0
    }

    view.setBigUint64(offset, 60n, true)
    offset += 8
    bytes[offset++] = 6
    view.setBigUint64(offset, 0x1234n, true)
    offset += 8
    bytes[offset++] = 4

    view.setBigUint64(offset, 40n, true)
    offset += 8
    bytes[offset] = 0

    const code = btoa(String.fromCharCode(...bytes))
    expect(validateReplayCode(code)).toBe(code)
    expect(parseReplayMetadata(code)).toMatchObject({ replayVersion: 5, ticks: 160, squadSize: 1 })

    const unknownFlags = bytes.slice()
    unknownFlags[offset] = 8
    expect(() => validateReplayCode(btoa(String.fromCharCode(...unknownFlags)))).toThrow(/frame flags/)
  })

  it('rejects v3 setup masks that reference slots outside the squad', () => {
    const frameStart = 83
    const bytes = new Uint8Array(frameStart + 8 + 1 + 10 * 2 + 1)
    bytes.set([0x53, 0x53, 0x52, 0x50, 3, 1, 0, 0])
    const view = new DataView(bytes.buffer)
    view.setUint16(8, 5, true)
    view.setBigUint64(10, 1234n, true)
    view.setUint32(18, 1, true)
    bytes[22] = 2
    view.setUint16(23, 5, true)
    view.setUint16(25, 3, true)
    expect(() => validateReplayCode(btoa(String.fromCharCode(...bytes)))).toThrow(/human pilot mask/)
  })
})
