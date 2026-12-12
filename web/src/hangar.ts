import './features.css'

export const HANGAR_STORAGE_KEY = 'starsweep.hangar.v1'

export const HANGAR_WEAPONS = [
  '能量炮', '日冕火焰', '轨道激光', '追踪导弹', '环轨无人机',
  '先锋狙击机', '双联增幅线', '电锯切割器', '酸液喷射器', '时间缓滞场',
  '地狱塔', '晶泡机', '蜂群导弹', '黑洞发生器', '圣光庇护', '连锁闪电',
  '激光利刃', '核弹发射器',
] as const

/** Authored unlock levels in the same stable order as the Rust weapon catalog. */
export const HANGAR_WEAPON_UNLOCK_LEVELS = [
  1, 1, 10, 20, 30, 40, 50, 60, 70, 80, 100, 120, 130, 140, 150, 160, 170, 180,
] as const

/** Authored evolution labels in the same stable order as the Rust weapon catalog. */
export const HANGAR_EVOLUTIONS = [
  '量子弹珠矩阵', '日冕熔流', '轨道歼星炮', '巡航集束弹', '星环浮游阵列', '幽灵斩首中队',
  '光棱折射网', '链锯风暴环', '生化融甲海', '绝对时停穹顶', '炼狱三叉塔', '深海晶泡矩阵',
  '天幕蜂巢风暴', '超新星白洞坍缩', '炽天使神域', '雷暴特斯拉网', '星穹居合斩', '热核聚变天罚',
] as const

/** Base hit and cooldown values copied from the authored Rust WeaponSpec catalog. */
export const HANGAR_WEAPON_PROFILES = [
  [12, 42], [70, 36], [130, 72], [330, 96], [68, 30], [500, 108],
  [8, 240], [72, 42], [18.5, 120], [156, 300], [33, 60], [296, 108],
  [50, 120], [310, 240], [236, 180], [35, 78], [15.5, 48], [2_500, 900],
] as const

export interface HangarWeaponChoice {
  value: string
  label: string
  disabled: boolean
  requirements: string[]
}

export const HANGAR_FUSIONS = [
  ['电弧弹球场', 0, 15],
  ['永动棱镜阵', 0, 6],
  ['焦熔剧毒爆', 1, 8],
  ['光刃十字裁决', 2, 16],
  ['饱和打击指挥链', 3, 12],
  ['猎杀蜂群网络', 4, 5],
  ['神圣锯刃壁垒', 7, 14],
  ['引力奇点监狱', 9, 13],
  ['熔甲穿透射线', 10, 8],
  ['雷爆晶泡链', 11, 15],
  ['轨道弹球加速器', 13, 0],
  ['时停核冬降临', 17, 9],
] as const

export interface HangarUpgradeLevels {
  mainPower: number
  mainRate: number
  wingPower: number
  wingRate: number
}

export type HangarUpgradeTrack = keyof HangarUpgradeLevels

export interface HangarUpgradeWeaponPreview {
  weaponIndex: number
  name: string
  currentDamage: number
  nextDamage: number
  currentDps: number
  nextDps: number
}

export interface HangarUpgradePreview {
  track: HangarUpgradeTrack
  level: number
  nextLevel: number | null
  currentDamage: number
  nextDamage: number
  currentDps: number
  nextDps: number
  nextMainRateMilestone: { level: number; name: string; levelsRemaining: number } | null
  weapons: HangarUpgradeWeaponPreview[]
}

export interface HangarWeaponBuildMap {
  weapons: Array<{
    index: number
    name: string
    evolution: string
    primary: boolean
    support: boolean
    primaryEvolved: boolean
    supportEvolved: boolean
    primaryUnlocked: boolean
    supportUnlocked: boolean
    primaryUnlockRequirement: string | null
    supportUnlockRequirement: string | null
  }>
  fusions: Array<{
    index: number
    name: string
    firstWeapon: string
    secondWeapon: string
    configured: boolean
  }>
}

const MAIN_RATE_MILESTONES = [
  { level: 10, name: '双发' },
  { level: 25, name: '三发' },
  { level: 45, name: '五发散射' },
  { level: 70, name: '穿甲弹' },
  { level: 95, name: '反弹弹' },
  { level: 120, name: '超频光束' },
] as const

const MAIN_POWER_GROWTH = 1.0526
const MAIN_RATE_GROWTH = 0.015
const WEAPON_RATE_DAMAGE_GROWTH = 0.035
const WEAPON_RATE_CADENCE_BASIS_POINTS = 150

/** Returns the selected loadout's authored, theoretical upgrade projections. */
export function hangarUpgradePreview(
  track: HangarUpgradeTrack,
  levels: HangarUpgradeLevels,
  pilot: HangarShipConfig,
): HangarUpgradePreview {
  const maximum = track === 'mainPower' || track === 'wingPower' ? 2_700 : track === 'mainRate' ? 120 : 36
  const level = Math.max(1, Math.min(maximum, Math.floor(levels[track])))
  const nextLevel = level < maximum ? level + 1 : null
  const nextLevels = { ...levels, [track]: nextLevel ?? level }
  const current = track.startsWith('main')
    ? theoreticalMain(levels.mainPower, levels.mainRate)
    : theoreticalWing(pilot, levels.wingPower, levels.wingRate)
  const next = track.startsWith('main')
    ? theoreticalMain(nextLevels.mainPower, nextLevels.mainRate)
    : theoreticalWing(pilot, nextLevels.wingPower, nextLevels.wingRate)
  const milestone = track === 'mainRate'
    ? nextMainRateMilestone(level)
    : null
  return {
    track,
    level,
    nextLevel,
    currentDamage: current.damage,
    nextDamage: next.damage,
    currentDps: current.dps,
    nextDps: next.dps,
    nextMainRateMilestone: milestone ? { ...milestone, levelsRemaining: milestone.level - level } : null,
    weapons: track.startsWith('main') ? [] : wingWeaponPreviews(pilot, levels, nextLevels),
  }
}

/** Lists weapon locks, evolution paths, and fusion pairings for the selected sortie level. */
export function hangarWeaponBuildMap(pilot: HangarShipConfig, unlockLevel: number): HangarWeaponBuildMap {
  return {
    weapons: HANGAR_WEAPONS.map((name, index) => {
      const primaryRequirements = weaponUnlockRequirements(index, false, unlockLevel)
      const supportRequirements = weaponUnlockRequirements(index, true, unlockLevel)
      return {
        index,
        name,
        evolution: HANGAR_EVOLUTIONS[index]!,
        primary: pilot.primaryWeapon === index,
        support: pilot.supportWeapon === index,
        primaryEvolved: pilot.primaryWeapon === index && pilot.evolved[0],
        supportEvolved: pilot.supportWeapon === index && pilot.evolved[1],
        primaryUnlocked: primaryRequirements.length === 0,
        supportUnlocked: supportRequirements.length === 0,
        primaryUnlockRequirement: primaryRequirements.length ? primaryRequirements.join('；') : null,
        supportUnlockRequirement: supportRequirements.length ? supportRequirements.join('；') : null,
      }
    }),
    fusions: HANGAR_FUSIONS.map(([name, first, second], index) => ({
      index,
      name,
      firstWeapon: HANGAR_WEAPONS[first]!,
      secondWeapon: HANGAR_WEAPONS[second]!,
      configured: pilot.fusionId === index,
    })),
  }
}

function theoreticalMain(powerLevel: number, rateLevel: number): { damage: number; dps: number } {
  const power = Math.max(1, Math.min(2_700, Math.floor(powerLevel)))
  const rate = Math.max(1, Math.min(120, Math.floor(rateLevel)))
  const damage = MAIN_POWER_GROWTH ** (power - 1)
  const shotsPerSecond = 8 * (1 + MAIN_RATE_GROWTH * (rate - 1))
  const projectilesPerShot = rate >= 45 && rate < 70 ? 5 : rate >= 25 ? (rate < 45 ? 3 : 1) : rate >= 10 ? 2 : 1
  return { damage: damage * projectilesPerShot, dps: damage * shotsPerSecond * projectilesPerShot }
}

function theoreticalWing(
  pilot: HangarShipConfig,
  powerLevel: number,
  rateLevel: number,
): { damage: number; dps: number } {
  const previews = wingWeaponPreviews(pilot, { mainPower: 1, mainRate: 1, wingPower: powerLevel, wingRate: rateLevel })
  return previews.reduce((sum, weapon) => ({
    damage: sum.damage + weapon.currentDamage,
    dps: sum.dps + weapon.currentDps,
  }), { damage: 0, dps: 0 })
}

function wingWeaponPreviews(
  pilot: HangarShipConfig,
  currentLevels: HangarUpgradeLevels,
  nextLevels = currentLevels,
): HangarUpgradeWeaponPreview[] {
  const weaponIndices = [pilot.primaryWeapon, pilot.supportWeapon]
    .filter((index): index is number => index !== null)
  return weaponIndices.map(weaponIndex => {
    const [baseDamage, cooldownTicks] = HANGAR_WEAPON_PROFILES[weaponIndex]!
    const calculate = (powerLevel: number, rateLevel: number): { damage: number; dps: number } => {
      const power = Math.max(1, Math.min(2_700, Math.floor(powerLevel)))
      const rate = Math.max(1, Math.min(36, Math.floor(rateLevel)))
      const damage = baseDamage * MAIN_POWER_GROWTH ** (power - 1) * (1 + WEAPON_RATE_DAMAGE_GROWTH * (rate - 1))
      const rateOffset = rate - 1
      const cadencePermille = Math.min(4_000, 1_000 + Math.floor(WEAPON_RATE_CADENCE_BASIS_POINTS * rateOffset / 10))
      const cooldown = Math.floor(cooldownTicks * 1_000 / cadencePermille) + 1
      return { damage, dps: damage * 60 / cooldown }
    }
    const current = calculate(currentLevels.wingPower, currentLevels.wingRate)
    const next = calculate(nextLevels.wingPower, nextLevels.wingRate)
    return {
      weaponIndex,
      name: HANGAR_WEAPONS[weaponIndex]!,
      currentDamage: current.damage,
      nextDamage: next.damage,
      currentDps: current.dps,
      nextDps: next.dps,
    }
  })
}

function nextMainRateMilestone(rateLevel: number): (typeof MAIN_RATE_MILESTONES)[number] | null {
  return MAIN_RATE_MILESTONES.find(milestone => milestone.level > rateLevel) ?? null
}

export const HANGAR_PERSONALITIES = [
  ['vanguard', '突击先锋'],
  ['gunship', '重装炮艇'],
  ['sniper', '幽灵狙手'],
  ['flanker', '游击侧翼'],
  ['guardian', '圣盾护卫'],
  ['tactician', '战术大脑'],
] as const

export type HangarPersonality = typeof HANGAR_PERSONALITIES[number][0]

export interface HangarShipConfig {
  slot: number
  primaryWeapon: number
  supportWeapon: number | null
  evolved: [boolean, boolean]
  fusionId: number | null
  personality: HangarPersonality
}

export interface HangarSquadPreset {
  id: string
  label: string
  description: string
  command: number
  ships: Array<Omit<HangarShipConfig, 'slot'>>
}

export const HANGAR_SQUAD_PRESETS: readonly HangarSquadPreset[] = [
  {
    id: 'iron-triangle',
    label: '铁三角 · 3 艘',
    description: '突击先锋、幽灵狙手与圣盾护卫组成紧凑护航阵型。',
    command: 3,
    ships: [
      { primaryWeapon: 1, supportWeapon: 14, evolved: [false, false], fusionId: null, personality: 'vanguard' },
      { primaryWeapon: 2, supportWeapon: 16, evolved: [false, false], fusionId: 3, personality: 'sniper' },
      { primaryWeapon: 7, supportWeapon: 14, evolved: [false, false], fusionId: 6, personality: 'guardian' },
    ],
  },
  {
    id: 'ricochet-barrage',
    label: '弹球狂潮 · 6 艘',
    description: '六架分工不同的僚机展开阵型，全部保留 W01 能量炮反弹火力。',
    command: 2,
    ships: [
      { primaryWeapon: 0, supportWeapon: 6, evolved: [true, false], fusionId: 1, personality: 'vanguard' },
      { primaryWeapon: 0, supportWeapon: 15, evolved: [false, false], fusionId: 0, personality: 'gunship' },
      { primaryWeapon: 0, supportWeapon: 5, evolved: [false, false], fusionId: null, personality: 'sniper' },
      { primaryWeapon: 0, supportWeapon: 13, evolved: [false, false], fusionId: 10, personality: 'flanker' },
      { primaryWeapon: 0, supportWeapon: 14, evolved: [false, false], fusionId: null, personality: 'guardian' },
      { primaryWeapon: 0, supportWeapon: 8, evolved: [false, false], fusionId: null, personality: 'tactician' },
    ],
  },
  {
    id: 'elemental-relay',
    label: '元素接力 · 4 艘',
    description: '热能、极寒、腐蚀与雷电编队通过集火指令协同作战。',
    command: 1,
    ships: [
      { primaryWeapon: 1, supportWeapon: 8, evolved: [false, false], fusionId: 2, personality: 'vanguard' },
      { primaryWeapon: 10, supportWeapon: 8, evolved: [false, false], fusionId: 8, personality: 'gunship' },
      { primaryWeapon: 11, supportWeapon: 15, evolved: [false, false], fusionId: 9, personality: 'tactician' },
      { primaryWeapon: 5, supportWeapon: 4, evolved: [false, false], fusionId: 5, personality: 'sniper' },
    ],
  },
  {
    id: 'star-fleet',
    label: '星穹舰队 · 10 艘',
    description: '十架战机搭配多样武器与人格，以宽幅横阵覆盖战场。',
    command: 2,
    ships: [
      { primaryWeapon: 0, supportWeapon: 6, evolved: [true, false], fusionId: 1, personality: 'vanguard' },
      { primaryWeapon: 1, supportWeapon: 8, evolved: [false, false], fusionId: 2, personality: 'gunship' },
      { primaryWeapon: 2, supportWeapon: 16, evolved: [false, false], fusionId: 3, personality: 'sniper' },
      { primaryWeapon: 3, supportWeapon: 12, evolved: [false, false], fusionId: 4, personality: 'flanker' },
      { primaryWeapon: 4, supportWeapon: 5, evolved: [false, false], fusionId: 5, personality: 'guardian' },
      { primaryWeapon: 7, supportWeapon: 14, evolved: [false, false], fusionId: 6, personality: 'tactician' },
      { primaryWeapon: 9, supportWeapon: 13, evolved: [false, false], fusionId: 7, personality: 'gunship' },
      { primaryWeapon: 10, supportWeapon: 8, evolved: [false, false], fusionId: 8, personality: 'vanguard' },
      { primaryWeapon: 11, supportWeapon: 15, evolved: [false, false], fusionId: 9, personality: 'sniper' },
      { primaryWeapon: 17, supportWeapon: 9, evolved: [false, false], fusionId: 11, personality: 'guardian' },
    ],
  },
]

export const CAMPAIGN_SECTORS = [
  { firstLevel: 1, lastLevel: 50, name: '近地蓝星轨道', tone: '深靛星空与高空大气光带' },
  { firstLevel: 51, lastLevel: 100, name: '琥珀星云带', tone: '暖橙星云与紫红陨石带' },
  { firstLevel: 101, lastLevel: 150, name: '极寒晶界', tone: '青蓝极光与冰尘' },
  { firstLevel: 151, lastLevel: 200, name: '腐化瘴域', tone: '毒紫裂隙与幽绿孢子' },
  { firstLevel: 201, lastLevel: 250, name: '熔核星缘', tone: '炽红日珥与太阳风暴' },
  { firstLevel: 251, lastLevel: 300, name: '虚空奇点回廊', tone: '量子金紫光环与时空网格' },
] as const

export interface HangarConfig {
  mode: 'campaign' | 'endless' | 'boss-rush' | 'daily'
  level: number
  seed: number
  squadSize: number
  localCoop: boolean
  peerCoop: boolean
  aiCommander: boolean
  ships: HangarShipConfig[]
}

export interface HangarWasmGame {
  set_run_mode(mode: number, level: number, seed: number, daily_seed: bigint): boolean
  enable_local_coop?(): boolean
  set_ai_commander?(enabled: boolean): boolean
  set_squad_size(size: number): boolean
  configure_ship(
    slot: number,
    primary_weapon: number,
    support_weapon: number,
    primary_evolved: boolean,
    support_evolved: boolean,
    personality: number,
  ): boolean
}

const DEFAULT_CONFIG: HangarConfig = {
  mode: 'campaign',
  level: 1,
  seed: 20_260_417,
  squadSize: 1,
  localCoop: false,
  peerCoop: false,
  aiCommander: false,
  ships: [],
}

export function validateHangarConfig(value: unknown): HangarConfig {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new Error('机库配置格式无效。')
  }
  const record = value as Record<string, unknown>
  const modes: HangarConfig['mode'][] = ['campaign', 'endless', 'boss-rush', 'daily']
  if (!modes.includes(record.mode as HangarConfig['mode'])) {
    throw new Error('请选择支持的出击模式。')
  }
  const mode = record.mode as HangarConfig['mode']
  const levelMaximum = mode === 'campaign' ? 300 : mode === 'boss-rush' ? 20 : 400
  const level = finiteInteger(record.level, 1, levelMaximum, 'level')
  const seed = finiteInteger(record.seed, 0, 0xffff_ffff, 'seed')
  const requestedLocalCoop = record.localCoop ?? false
  const peerCoop = record.peerCoop ?? false
  const aiCommander = record.aiCommander ?? false
  if (typeof requestedLocalCoop !== 'boolean' || typeof peerCoop !== 'boolean' || typeof aiCommander !== 'boolean') {
    throw new Error('协作与 AI 指挥官选项格式无效。')
  }
  if (peerCoop && aiCommander) throw new Error('WebRTC 协作与 AI 指挥官不能同时控制同一场出击。')
  const localCoop = requestedLocalCoop || peerCoop
  if (localCoop && aiCommander) throw new Error('AI 指挥官模式要求僚机由 AI 操控。')
  const squadSize = finiteInteger(record.squadSize, localCoop ? 2 : 1, 10, 'squad size')
  const rawShips = Array.isArray(record.ships) ? record.ships : []
  const ships = Array.from({ length: squadSize }, (_, slot) => validateShip(rawShips[slot], slot))
  const unlockLevel = hangarRunUnlockLevel({ mode, level, seed })
  for (const ship of ships) validateShipUnlocks(ship, slotName(ship.slot), unlockLevel)
  return { mode, level, seed, squadSize, localCoop, peerCoop, aiCommander, ships }
}

/** Mirrors SimWorld::current_level for the four run modes. */
export function hangarRunUnlockLevel(config: Pick<HangarConfig, 'mode' | 'level' | 'seed'>): number {
  switch (config.mode) {
    case 'campaign': return config.level
    case 'endless': return 301 + (config.level - 1) * 25
    case 'boss-rush': return 300
    case 'daily': return config.seed % 300 + 1
  }
}

function slotName(slot: number): string {
  return `战机 ${slot + 1}`
}

function shipWeaponUnlockReason(ship: HangarShipConfig, label: string, unlockLevel: number): string | null {
  const primaryUnlock = HANGAR_WEAPON_UNLOCK_LEVELS[ship.primaryWeapon]!
  if (primaryUnlock > unlockLevel) {
    return `${label}的主武器「${HANGAR_WEAPONS[ship.primaryWeapon]}」尚未解锁：需达到第 ${primaryUnlock} 关，当前为第 ${unlockLevel} 关。`
  }
  if (ship.supportWeapon !== null) {
    const requirements: string[] = []
    const weaponUnlock = HANGAR_WEAPON_UNLOCK_LEVELS[ship.supportWeapon]!
    if (unlockLevel < 30) requirements.push('第 30 关开放协战位')
    if (weaponUnlock > unlockLevel) requirements.push(`达到第 ${weaponUnlock} 关解锁「${HANGAR_WEAPONS[ship.supportWeapon]}」`)
    if (requirements.length > 0) {
      return `${label}的协战武器「${HANGAR_WEAPONS[ship.supportWeapon]}」尚未解锁：${requirements.join('，')}；当前为第 ${unlockLevel} 关。`
    }
  }
  return null
}

function validateShipUnlocks(ship: HangarShipConfig, label: string, unlockLevel: number): void {
  const reason = shipWeaponUnlockReason(ship, label, unlockLevel)
  if (reason) throw new Error(reason)
}

function validateShip(value: unknown, slot: number): HangarShipConfig {
  if (value === null || value === undefined) return defaultShip(slot)
  const record = value && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {}
  const primaryWeapon = finiteInteger(record.primaryWeapon, 0, HANGAR_WEAPONS.length - 1, `ship ${slot + 1} primary`)
  const supportWeapon = record.supportWeapon === null || record.supportWeapon === undefined
    ? null
    : finiteInteger(record.supportWeapon, 0, HANGAR_WEAPONS.length - 1, `ship ${slot + 1} support`)
  if (supportWeapon === primaryWeapon) throw new Error(`${slotName(slot)}的主武器和协战武器不能相同。`)
  let evolved: [boolean, boolean] = [false, false]
  if (record.evolved !== undefined) {
    if (!Array.isArray(record.evolved) || record.evolved.length !== 2
      || typeof record.evolved[0] !== 'boolean' || typeof record.evolved[1] !== 'boolean') {
      throw new Error(`${slotName(slot)}的进化标记必须包含两个布尔值。`)
    }
    evolved = [record.evolved[0], record.evolved[1]]
  }
  const fusionId = record.fusionId === null || record.fusionId === undefined || record.fusionId === ''
    ? null
    : finiteInteger(record.fusionId, 0, HANGAR_FUSIONS.length - 1, `ship ${slot + 1} fusion`)
  if (fusionId !== null) {
    const [fusionName, first, second] = HANGAR_FUSIONS[fusionId]
    if (supportWeapon === null || !((primaryWeapon === first && supportWeapon === second)
      || (primaryWeapon === second && supportWeapon === first))) {
      throw new Error(`${slotName(slot)}的融合技与当前主武器、协战武器不匹配：「${fusionName}」需要同时装备「${HANGAR_WEAPONS[first]}」和「${HANGAR_WEAPONS[second]}」。`)
    }
  }
  const fallbackPersonality: HangarPersonality = slot === 0
    ? 'vanguard'
    : HANGAR_PERSONALITIES[slot % HANGAR_PERSONALITIES.length][0] as HangarPersonality
  let personality = fallbackPersonality
  if (record.personality !== undefined) {
    if (!isHangarPersonality(record.personality)) {
      throw new Error(`${slotName(slot)}的战术人格不受支持。`)
    }
    personality = record.personality
  }
  return { slot, primaryWeapon, supportWeapon, evolved, fusionId, personality }
}

function isHangarPersonality(value: unknown): value is HangarPersonality {
  return typeof value === 'string' && HANGAR_PERSONALITIES.some(([id]) => id === value)
}

function finiteInteger(value: unknown, minimum: number, maximum: number, label: string): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < minimum || value > maximum) {
    throw new Error(`${hangarFieldName(label)}必须是 ${minimum} 至 ${maximum} 之间的整数。`)
  }
  return value
}

function hangarFieldName(label: string): string {
  if (label === 'level') return '关卡'
  if (label === 'seed') return '随机种子'
  if (label === 'squad size') return '编队规模'
  const shipField = /^ship (\d+) (primary|support|fusion)$/.exec(label)
  if (shipField) {
    const field = shipField[2] === 'primary' ? '主武器' : shipField[2] === 'support' ? '协战武器' : '融合技'
    return `战机 ${shipField[1]}的${field}`
  }
  return '配置项'
}

export function mountHangar(root: ParentNode = document): void {
  const modeInput = required<HTMLSelectElement>(root, '#runMode')
  const levelInput = required<HTMLInputElement>(root, '#campaignLevel')
  const levelLabel = required<HTMLElement>(root, '#levelField')
  const seedInput = required<HTMLInputElement>(root, '#runSeed')
  const squadInput = required<HTMLSelectElement>(root, '#squadSize')
  const localCoopInput = required<HTMLInputElement>(root, '#localCoop')
  const pilotPrimary = required<HTMLSelectElement>(root, '#pilotPrimary')
  const pilotSupport = required<HTMLSelectElement>(root, '#pilotSupport')
  const pilotFusion = required<HTMLSelectElement>(root, '#pilotFusion')
  const primaryEvolved = required<HTMLInputElement>(root, '#pilotPrimaryEvolved')
  const supportEvolved = required<HTMLInputElement>(root, '#pilotSupportEvolved')
  const crewSlots = required<HTMLElement>(root, '#crewSlots')
  const squadPreset = required<HTMLSelectElement>(root, '#squadPreset')
  const aiCommanderInput = required<HTMLInputElement>(root, '#aiCommander')
  const peerCoopInput = required<HTMLInputElement>(root, '#peerCoop')
  const presetDescription = required<HTMLElement>(root, '#presetDescription')
  const hangarSummary = required<HTMLElement>(root, '#hangarSummary')
  const sectorRoute = required<HTMLElement>(root, '#sectorRoute')
  const sectorButtons = [...root.querySelectorAll<HTMLButtonElement>('[data-sector-level]')]
  const evolutionMap = required<HTMLElement>(root, '#weaponEvolutionMap')
  const fusionMap = required<HTMLElement>(root, '#weaponFusionMap')
  const applyButton = required<HTMLButtonElement>(root, '#applyHangar')
  const notice = required<HTMLElement>(root, '#hangarNotice')

  populateWeapons(pilotPrimary, false)
  populateWeapons(pilotSupport, true)
  populateFusions(pilotFusion)
  populateSquadPresets(squadPreset)
  let storedConfigNotice = ''
  const config = readStoredConfig(message => { storedConfigNotice = message })
  modeInput.value = config.mode
  levelInput.value = String(config.level)
  seedInput.value = String(config.seed)
  squadInput.value = String(config.squadSize)
  aiCommanderInput.checked = config.aiCommander
  peerCoopInput.checked = config.peerCoop
  localCoopInput.checked = config.localCoop && !config.peerCoop
  pilotPrimary.value = String(config.ships[0]?.primaryWeapon ?? 0)
  pilotSupport.value = config.ships[0]?.supportWeapon === null || config.ships[0]?.supportWeapon === undefined
    ? ''
    : String(config.ships[0].supportWeapon)
  pilotFusion.value = config.ships[0]?.fusionId === null || config.ships[0]?.fusionId === undefined
    ? ''
    : String(config.ships[0].fusionId)
  primaryEvolved.checked = config.ships[0]?.evolved[0] ?? false
  supportEvolved.checked = config.ships[0]?.evolved[1] ?? false
  refreshFusionChoices(pilotFusion, Number(pilotPrimary.value), pilotSupport.value === '' ? null : Number(pilotSupport.value))

  const renderCrew = (): void => {
    const current = readInputs()
    const unlockLevel = currentRunUnlockLevel()
    crewSlots.replaceChildren()
    for (let slot = 1; slot < current.squadSize; slot++) {
      crewSlots.append(createCrewCard(slot, current.ships[slot], unlockLevel))
    }
  }

  const readInputs = (): HangarConfig => {
    const squadSize = Number(squadInput.value)
    const peerCoop = peerCoopInput.checked
    const currentShips = Array.from(crewSlots.querySelectorAll<HTMLElement>('[data-crew-slot]'))
      .map(readCrewCard)
    const ships: HangarShipConfig[] = [
      {
        slot: 0,
        primaryWeapon: Number(pilotPrimary.value),
        supportWeapon: pilotSupport.value === '' ? null : Number(pilotSupport.value),
        evolved: [primaryEvolved.checked, supportEvolved.checked],
        fusionId: pilotFusion.value === '' ? null : Number(pilotFusion.value),
        personality: 'vanguard',
      },
      ...currentShips,
    ]
    while (ships.length < squadSize) ships.push(defaultShip(ships.length))
    return validateHangarConfig({
      mode: modeInput.value,
      level: Number(levelInput.value),
      seed: Number(seedInput.value),
      squadSize,
      localCoop: localCoopInput.checked || peerCoop,
      peerCoop,
      aiCommander: aiCommanderInput.checked,
      ships: ships.slice(0, squadSize),
    })
  }

  const saveConfig = (): HangarConfig => {
    const current = readInputs()
    try {
      window.localStorage.setItem(HANGAR_STORAGE_KEY, JSON.stringify(current))
    } catch {
      notice.textContent = '浏览器存储不可用，本次配置仅保存在当前页面。'
    }
    updateHangarSummary(current, hangarSummary, sectorButtons)
    renderWeaponBuildMap(evolutionMap, fusionMap, current.ships[0]!, hangarRunUnlockLevel(current))
    window.dispatchEvent(new CustomEvent<HangarConfig>('starsweep:hangar-changed', { detail: current }))
    return current
  }

  const refreshModeFields = (): void => {
    const mode = modeInput.value as HangarConfig['mode']
    sectorRoute.hidden = mode !== 'campaign'
    if (mode === 'daily') {
      levelLabel.hidden = true
      seedInput.value = String(dailySeed())
      seedInput.disabled = true
    } else {
      levelLabel.hidden = false
      seedInput.disabled = false
      levelLabel.firstChild!.textContent = mode === 'boss-rush' ? 'Boss 车轮难度' : mode === 'endless' ? '无尽层级' : '战役关卡'
      levelInput.max = String(mode === 'campaign' ? 300 : mode === 'boss-rush' ? 20 : 400)
      levelInput.value = String(Math.min(Number(levelInput.max), Math.max(1, Number(levelInput.value) || 1)))
    }
  }

  const refreshLocalCoopFields = (): void => {
    const soloOption = squadInput.querySelector<HTMLOptionElement>('option[value="1"]')
    const peerCoop = peerCoopInput.checked
    const aiCommander = aiCommanderInput.checked
    localCoopInput.disabled = peerCoop || aiCommander
    peerCoopInput.disabled = aiCommander
    aiCommanderInput.disabled = peerCoop || localCoopInput.checked
    if (soloOption) soloOption.disabled = localCoopInput.checked || peerCoop
    if ((localCoopInput.checked || peerCoop) && Number(squadInput.value) < 2) squadInput.value = '2'
    if (aiCommander && localCoopInput.checked) localCoopInput.checked = false
    if (aiCommander && peerCoop) peerCoopInput.checked = false
  }

  const currentRunUnlockLevel = (): number => {
    const mode = modeInput.value as HangarConfig['mode']
    const maxLevel = mode === 'campaign' ? 300 : mode === 'boss-rush' ? 20 : 400
    const requestedLevel = Number(levelInput.value)
    const level = Number.isSafeInteger(requestedLevel)
      ? Math.min(maxLevel, Math.max(1, requestedLevel))
      : 1
    const requestedSeed = Number(seedInput.value)
    const seed = Number.isSafeInteger(requestedSeed)
      ? Math.min(0xffff_ffff, Math.max(0, requestedSeed))
      : 20_260_417
    return hangarRunUnlockLevel({
      mode,
      level,
      seed,
    })
  }

  const refreshWeaponLocks = (): string[] => {
    const unlockLevel = currentRunUnlockLevel()
    const corrections: string[] = []
    const selects = [
      pilotPrimary,
      pilotSupport,
      ...Array.from(crewSlots.querySelectorAll<HTMLSelectElement>('select[id$="-primary"], select[id$="-support"]')),
    ]
    for (const select of selects) {
      const isSupport = select === pilotSupport || select.id.endsWith('-support')
      const primarySelect = select === pilotSupport
        ? pilotPrimary
        : isSupport
          ? select.closest<HTMLElement>('[data-crew-slot]')?.querySelector<HTMLSelectElement>('[id$="-primary"]')
          : undefined
      const primaryWeapon = primarySelect ? Number(primarySelect.value) : undefined
      const correction = refreshWeaponChoices(select, isSupport, unlockLevel, primaryWeapon)
      if (correction) corrections.push(correction)
    }
    return corrections
  }

  const changed = (keepPreset = false): string[] => {
    refreshModeFields()
    refreshLocalCoopFields()
    const corrections = refreshWeaponLocks()
    refreshFusionChoices(pilotFusion, Number(pilotPrimary.value), pilotSupport.value === '' ? null : Number(pilotSupport.value))
    refreshCrewFusionChoices(crewSlots)
    try {
      const current = saveConfig()
      if (!keepPreset) {
        squadPreset.value = ''
        presetDescription.textContent = '自定义编队 · 逐舰配置后应用本次出击。'
      }
      notice.textContent = corrections.length > 0
        ? `${corrections.join(' ')}配置已保存。`
        : '配置已保存。应用后将在下次出击生效。'
      return corrections
    } catch (error) {
      notice.textContent = error instanceof Error ? error.message : '配置保存失败。'
      return corrections
    }
  }

  squadPreset.addEventListener('change', () => {
    const preset = HANGAR_SQUAD_PRESETS.find(entry => entry.id === squadPreset.value)
    if (!preset) return
    squadInput.value = String(preset.ships.length)
    renderCrew()
    pilotPrimary.value = String(preset.ships[0]!.primaryWeapon)
    pilotSupport.value = preset.ships[0]!.supportWeapon === null ? '' : String(preset.ships[0]!.supportWeapon)
    pilotFusion.value = preset.ships[0]!.fusionId === null ? '' : String(preset.ships[0]!.fusionId)
    primaryEvolved.checked = preset.ships[0]!.evolved[0]
    supportEvolved.checked = preset.ships[0]!.evolved[1]
    for (let slot = 1; slot < preset.ships.length; slot++) {
      const card = crewSlots.querySelector<HTMLElement>(`[data-crew-slot="${slot}"]`)
      if (card) writeCrewCard(card, preset.ships[slot]!)
    }
    try {
      const corrections = changed(true)
      presetDescription.textContent = preset.description
      window.dispatchEvent(new CustomEvent<number>('starsweep:squad-command-request', { detail: preset.command }))
      squadInput.dispatchEvent(new Event('starsweep:squad-preset-applied'))
      notice.textContent = corrections.length > 0
        ? `已载入「${preset.label}」；${corrections.join(' ')}`
        : `已载入「${preset.label}」，应用后将配置 Rust 仿真。`
    } catch (error) {
      presetDescription.textContent = error instanceof Error ? error.message : '编队预设载入失败。'
    }
  })

  for (const button of sectorButtons) {
    button.addEventListener('click', () => {
      modeInput.value = 'campaign'
      levelInput.value = button.dataset.sectorLevel ?? '1'
      changed()
    })
  }

  modeInput.addEventListener('change', () => changed())
  levelInput.addEventListener('change', () => changed())
  seedInput.addEventListener('change', () => changed())
  squadInput.addEventListener('change', () => {
    changed()
    renderCrew()
    refreshWeaponLocks()
  })
  localCoopInput.addEventListener('change', () => {
    refreshLocalCoopFields()
    changed()
    renderCrew()
    refreshWeaponLocks()
    squadInput.dispatchEvent(new Event('starsweep:squad-preset-applied'))
  })
  aiCommanderInput.addEventListener('change', () => {
    refreshLocalCoopFields()
    changed()
    squadInput.dispatchEvent(new Event('starsweep:squad-preset-applied'))
  })
  peerCoopInput.addEventListener('change', () => {
    refreshLocalCoopFields()
    changed()
    renderCrew()
    refreshWeaponLocks()
    squadInput.dispatchEvent(new Event('starsweep:squad-preset-applied'))
  })
  for (const field of [pilotPrimary, pilotSupport, pilotFusion, primaryEvolved, supportEvolved]) {
    field.addEventListener('change', () => changed())
  }
  crewSlots.addEventListener('change', () => {
    try {
      const corrections = refreshWeaponLocks()
      refreshCrewFusionChoices(crewSlots)
      saveConfig()
      squadPreset.value = ''
      presetDescription.textContent = '自定义编队 · 逐舰配置后应用本次出击。'
      notice.textContent = corrections.length > 0
        ? `${corrections.join(' ')}配置已保存。`
        : '配置已保存。应用后将在下次出击生效。'
    } catch (error) {
      notice.textContent = error instanceof Error ? error.message : '配置保存失败。'
    }
  })
  let pendingApplyCorrections: string[] = []
  applyButton.addEventListener('click', () => {
    try {
      const corrections = refreshWeaponLocks()
      refreshFusionChoices(pilotFusion, Number(pilotPrimary.value), pilotSupport.value === '' ? null : Number(pilotSupport.value))
      refreshCrewFusionChoices(crewSlots)
      const detail = saveConfig()
      pendingApplyCorrections = corrections
      window.dispatchEvent(new CustomEvent<HangarConfig>('starsweep:configure-run', { detail }))
      notice.textContent = `${corrections.join(' ')}出击配置已发送至仿真引擎。`
    } catch (error) {
      pendingApplyCorrections = []
      notice.textContent = error instanceof Error ? error.message : '出击配置应用失败。'
    }
  })
  window.addEventListener('starsweep:configuration-applied', event => {
    const detail = (event as CustomEvent<{ accepted: boolean; message?: string }>).detail
    if (!detail) return
    const corrections = pendingApplyCorrections.join(' ')
    pendingApplyCorrections = []
    const message = detail.message ?? (detail.accepted ? '仿真引擎已接受本次出击配置。' : '仿真引擎拒绝了本次出击配置。')
    notice.textContent = `${corrections}${message}`
  })

  refreshModeFields()
  refreshLocalCoopFields()
  renderCrew()
  refreshWeaponLocks()
  refreshCrewFusionChoices(crewSlots)
  presetDescription.textContent = '自定义编队 · 逐舰配置后应用本次出击。'
  updateHangarSummary(readInputs(), hangarSummary, sectorButtons)
  const initialConfig = readInputs()
  renderWeaponBuildMap(evolutionMap, fusionMap, initialConfig.ships[0]!, hangarRunUnlockLevel(initialConfig))
  if (storedConfigNotice) notice.textContent = storedConfigNotice
  for (const field of [levelInput, seedInput]) {
    field.addEventListener('input', () => {
      try {
        refreshModeFields()
        refreshLocalCoopFields()
        const corrections = refreshWeaponLocks()
        refreshFusionChoices(pilotFusion, Number(pilotPrimary.value), pilotSupport.value === '' ? null : Number(pilotSupport.value))
        refreshCrewFusionChoices(crewSlots)
        saveConfig()
        squadPreset.value = ''
        presetDescription.textContent = '自定义编队 · 逐舰配置后应用本次出击。'
        notice.textContent = corrections.length > 0
          ? `${corrections.join(' ')}配置已保存。`
          : '配置已保存。应用后将在下次出击生效。'
      } catch {
        // Number fields can be temporarily empty while the player is editing.
      }
    })
  }
}

function renderWeaponBuildMap(
  evolutionRoot: HTMLElement,
  fusionRoot: HTMLElement,
  pilot: HangarShipConfig,
  unlockLevel: number,
): void {
  const map = hangarWeaponBuildMap(pilot, unlockLevel)
  evolutionRoot.replaceChildren()
  for (const weapon of map.weapons) {
    const card = document.createElement('article')
    card.className = 'weapon-map-card'
    card.setAttribute('role', 'listitem')
    card.dataset.weaponIndex = String(weapon.index)
    card.dataset.primary = String(weapon.primary)
    card.dataset.support = String(weapon.support)
    card.dataset.evolved = String(weapon.primaryEvolved || weapon.supportEvolved)
    card.dataset.locked = String(!weapon.primaryUnlocked)
    card.dataset.primaryLocked = String(!weapon.primaryUnlocked)
    card.dataset.supportLocked = String(!weapon.supportUnlocked)

    const code = document.createElement('span')
    code.className = 'weapon-map-code'
    code.textContent = `W${String(weapon.index + 1).padStart(2, '0')}`
    const title = document.createElement('strong')
    title.textContent = weapon.name
    const evolution = document.createElement('span')
    evolution.className = 'weapon-map-evolution'
    evolution.textContent = `进化 · ${weapon.evolution}`
    const tags = document.createElement('div')
    tags.className = 'weapon-map-tags'
    if (weapon.primary) tags.append(mapTag('主武器', 'tag-primary'))
    if (weapon.support) tags.append(mapTag('副武器', 'tag-support'))
    if (weapon.primaryEvolved) tags.append(mapTag('主武器进化', 'tag-evolved'))
    if (weapon.supportEvolved) tags.append(mapTag('副武器进化', 'tag-evolved'))
    if (weapon.primaryUnlockRequirement) {
      tags.append(mapTag(`🔒 主武器：${weapon.primaryUnlockRequirement}`, 'tag-locked'))
    } else {
      tags.append(mapTag('主武器已解锁', 'tag-unlocked'))
    }
    if (weapon.supportUnlockRequirement) {
      tags.append(mapTag(`🔒 协战：${weapon.supportUnlockRequirement}`, 'tag-locked'))
    } else {
      tags.append(mapTag('协战已解锁', 'tag-unlocked'))
    }
    card.append(code, title, evolution, tags)
    evolutionRoot.append(card)
  }

  fusionRoot.replaceChildren()
  for (const fusion of map.fusions) {
    const card = document.createElement('article')
    card.className = 'weapon-map-card'
    card.setAttribute('role', 'listitem')
    card.dataset.fusionIndex = String(fusion.index)
    card.dataset.configured = String(fusion.configured)
    const code = document.createElement('span')
    code.className = 'weapon-map-code'
    code.textContent = `F${String(fusion.index + 1).padStart(2, '0')}`
    const title = document.createElement('strong')
    title.textContent = fusion.name
    const pair = document.createElement('span')
    pair.className = 'weapon-map-pair'
    pair.textContent = `${fusion.firstWeapon} + ${fusion.secondWeapon}`
    const tags = document.createElement('div')
    tags.className = 'weapon-map-tags'
    tags.append(mapTag(fusion.configured ? '已配置融合' : '融合配对', fusion.configured ? 'tag-fusion' : ''))
    card.append(code, title, pair, tags)
    fusionRoot.append(card)
  }
}

function mapTag(label: string, className: string): HTMLSpanElement {
  const tag = document.createElement('span')
  tag.textContent = label
  if (className) tag.className = className
  return tag
}

function populateSquadPresets(select: HTMLSelectElement): void {
  select.replaceChildren()
  addOption(select, '', '选择编队预设')
  for (const preset of HANGAR_SQUAD_PRESETS) addOption(select, preset.id, preset.label)
}

function updateHangarSummary(
  config: HangarConfig,
  summary: HTMLElement,
  sectorButtons: readonly HTMLButtonElement[],
): void {
  const sectorIndex = config.mode === 'campaign'
    ? Math.min(CAMPAIGN_SECTORS.length - 1, Math.floor((config.level - 1) / 50))
    : -1
  const sector = sectorIndex >= 0 ? CAMPAIGN_SECTORS[sectorIndex] : null
  const route = sector
    ? `星区 ${String(sectorIndex + 1).padStart(2, '0')} · ${sector.name} · L${sector.firstLevel}-L${sector.lastLevel}`
    : config.mode === 'daily' ? '每日固定种子挑战' : config.mode === 'boss-rush' ? `Boss 车轮难度 ${config.level}` : `无尽第 ${config.level} 层`
  const pilot = config.ships[0]!
  const support = pilot.supportWeapon === null ? '无协战武器' : HANGAR_WEAPONS[pilot.supportWeapon]!
  const fusion = pilot.fusionId === null ? '无融合技' : HANGAR_FUSIONS[pilot.fusionId]![0]
  summary.textContent = `${route} · ${config.squadSize} 艘 · 主舰 ${HANGAR_WEAPONS[pilot.primaryWeapon]} / ${support} · ${fusion}`
  for (const button of sectorButtons) {
    const startLevel = Number(button.dataset.sectorLevel)
    const active = sector !== null && config.level >= startLevel && config.level < startLevel + 50
    button.setAttribute('aria-pressed', String(active))
  }
}

export function configureWasmGame(game: HangarWasmGame, value: unknown): HangarConfig {
  const config = validateHangarConfig(value)
  const mode = ({ campaign: 0, endless: 1, 'boss-rush': 2, daily: 3 } as const)[config.mode]
  const dailySeed = config.mode === 'daily' ? BigInt(config.seed) : 0n
  if (!game.set_run_mode(mode, config.level, config.seed, dailySeed)) {
    throw new Error(`仿真引擎未接受${runModeLabel(config.mode)}第 ${config.level} 关（随机种子 ${config.seed}），请重新选择出击模式或关卡。`)
  }
  if (config.aiCommander && !(game.set_ai_commander?.(true) ?? false)) {
    throw new Error('仿真引擎未接受 AI 指挥官配置，请检查编队规模后重试。')
  }
  if (config.localCoop && !(game.enable_local_coop?.() ?? false)) {
    throw new Error('仿真引擎未接受本地双人配置，请至少配置 2 艘战机后重试。')
  }
  if (!game.set_squad_size(config.squadSize)) {
    throw new Error(`仿真引擎未接受 ${config.squadSize} 艘战机的编队规模，请选择 1 至 10 艘战机。`)
  }
  for (const ship of config.ships) {
    const personality = personalityCode(ship.personality)
    if (!game.configure_ship(
      ship.slot,
      ship.primaryWeapon,
      ship.supportWeapon ?? 255,
      ship.evolved[0],
      ship.evolved[1],
      personality,
    )) {
      const unlockLevel = hangarRunUnlockLevel(config)
      const unlockReason = shipWeaponUnlockReason(ship, slotName(ship.slot), unlockLevel)
      throw new Error(unlockReason ?? describeRejectedShipConfiguration(ship))
    }
  }
  return config
}

function runModeLabel(mode: HangarConfig['mode']): string {
  switch (mode) {
    case 'campaign': return '战役'
    case 'endless': return '无尽模式'
    case 'boss-rush': return 'Boss 车轮模式'
    case 'daily': return '每日挑战'
  }
}

function describeRejectedShipConfiguration(ship: HangarShipConfig): string {
  const support = ship.supportWeapon === null ? '无' : HANGAR_WEAPONS[ship.supportWeapon]!
  const fusion = ship.fusionId === null ? '无' : HANGAR_FUSIONS[ship.fusionId]![0]
  const personality = HANGAR_PERSONALITIES.find(([id]) => id === ship.personality)?.[1] ?? '未知'
  const evolution = (enabled: boolean): string => enabled ? '已启用' : '未启用'
  return `${slotName(ship.slot)}的武器组合未被仿真引擎接受：主武器「${HANGAR_WEAPONS[ship.primaryWeapon]}」，协战武器「${support}」，主武器进化${evolution(ship.evolved[0])}，协战武器进化${evolution(ship.evolved[1])}，融合技「${fusion}」，战术人格「${personality}」。请调整该配置后重试。`
}

export function bindHangarConfigurationEvents(
  target: EventTarget,
  configure: (config: HangarConfig) => void | string | Promise<void | string>,
): void {
  target.addEventListener('starsweep:configure-run', event => {
    const detail = (event as CustomEvent<unknown>).detail
    void Promise.resolve().then(() => configure(validateHangarConfig(detail))).then(message => {
      target.dispatchEvent(new CustomEvent('starsweep:configuration-applied', {
        detail: { accepted: true, message: message || '仿真引擎已接受本次出击配置。' },
      }))
    }).catch(error => {
      const message = hangarConfigurationErrorMessage(error)
      target.dispatchEvent(new CustomEvent('starsweep:configuration-applied', {
        detail: {
          accepted: false,
          message,
        },
      }))
    })
  })
}

function hangarConfigurationErrorMessage(error: unknown): string {
  if (error instanceof Error && error.message.trim()) return error.message.trim()
  if (typeof error === 'string' && error.trim()) return error.trim()
  if (error && typeof error === 'object' && 'message' in error) {
    const message = (error as { message?: unknown }).message
    if (typeof message === 'string' && message.trim()) return message.trim()
  }
  return '仿真引擎未能应用本次配置，请检查出击模式、解锁条件和武器组合后重试。'
}

export function getStoredHangarConfig(): HangarConfig {
  return readStoredConfig()
}

function readStoredConfig(onWarning?: (message: string) => void): HangarConfig {
  if (typeof window === 'undefined') return validateHangarConfig(DEFAULT_CONFIG)
  let stored: string | null
  try {
    stored = window.localStorage.getItem(HANGAR_STORAGE_KEY)
  } catch {
    onWarning?.('浏览器存储不可用，已使用默认机库配置。')
    return validateHangarConfig(DEFAULT_CONFIG)
  }
  if (stored) {
    try {
      return validateHangarConfig(JSON.parse(stored))
    } catch (error) {
      const reason = error instanceof Error && error.message.trim()
        ? error.message.trim()
        : '配置数据无法读取'
      onWarning?.(`保存的机库配置无效：${reason} 已恢复默认配置。`)
    }
  }
  return validateHangarConfig(DEFAULT_CONFIG)
}

function defaultShip(slot: number): HangarShipConfig {
  return {
    slot,
    primaryWeapon: 0,
    supportWeapon: null,
    evolved: [false, false],
    fusionId: null,
    personality: slot === 0 ? 'vanguard' : HANGAR_PERSONALITIES[slot % HANGAR_PERSONALITIES.length][0],
  }
}

function createCrewCard(slot: number, ship: HangarShipConfig, unlockLevel: number): HTMLElement {
  const card = document.createElement('article')
  card.className = 'crew-card'
  card.dataset.crewSlot = String(slot)
  const heading = document.createElement('h4')
  heading.textContent = `战机 ${String(slot + 1).padStart(2, '0')}`
  card.append(heading)

  const personality = selectField('战术人格', `crew-${slot}-personality`, HANGAR_PERSONALITIES.map(([value, label]) => [value, label] as const), ship.personality)
  const primary = selectField('主武器', `crew-${slot}-primary`, HANGAR_WEAPONS.map((label, index) => [String(index), label] as const), String(ship.primaryWeapon))
  const support = selectField('协战武器', `crew-${slot}-support`, [['', '无协战武器'] as const, ...HANGAR_WEAPONS.map((label, index) => [String(index), label] as const)], ship.supportWeapon === null ? '' : String(ship.supportWeapon))
  refreshWeaponChoices(primary.querySelector<HTMLSelectElement>('select')!, false, unlockLevel)
  refreshWeaponChoices(support.querySelector<HTMLSelectElement>('select')!, true, unlockLevel, ship.primaryWeapon)
  const fusion = selectField('融合技', `crew-${slot}-fusion`, [['', '无融合技'] as const, ...HANGAR_FUSIONS.map(([label], index) => [String(index), label] as const)], ship.fusionId === null ? '' : String(ship.fusionId))
  const evolution = document.createElement('div')
  evolution.className = 'crew-evolution'
  evolution.append(
    checkboxField(`crew-${slot}-evolved-primary`, '主武器超频进化', ship.evolved[0]),
    checkboxField(`crew-${slot}-evolved-support`, '协战武器超频进化', ship.evolved[1]),
  )
  card.append(personality, primary, support, fusion, evolution)
  return card
}

function writeCrewCard(card: HTMLElement, ship: Omit<HangarShipConfig, 'slot'>): void {
  const slot = Number(card.dataset.crewSlot)
  const values: Array<[string, string]> = [
    [`#crew-${slot}-personality`, ship.personality],
    [`#crew-${slot}-primary`, String(ship.primaryWeapon)],
    [`#crew-${slot}-support`, ship.supportWeapon === null ? '' : String(ship.supportWeapon)],
    [`#crew-${slot}-fusion`, ship.fusionId === null ? '' : String(ship.fusionId)],
  ]
  for (const [selector, value] of values) {
    const input = card.querySelector<HTMLSelectElement>(selector)
    if (input) input.value = value
  }
  const primaryEvolved = card.querySelector<HTMLInputElement>(`#crew-${slot}-evolved-primary`)
  const supportEvolved = card.querySelector<HTMLInputElement>(`#crew-${slot}-evolved-support`)
  if (primaryEvolved) primaryEvolved.checked = ship.evolved[0]
  if (supportEvolved) supportEvolved.checked = ship.evolved[1]
}

function readCrewCard(card: HTMLElement): HangarShipConfig {
  const slot = Number(card.dataset.crewSlot)
  const primaryWeapon = Number(card.querySelector<HTMLSelectElement>(`#crew-${slot}-primary`)?.value)
  const supportValue = card.querySelector<HTMLSelectElement>(`#crew-${slot}-support`)?.value ?? ''
  const fusionValue = card.querySelector<HTMLSelectElement>(`#crew-${slot}-fusion`)?.value ?? ''
  const personality = card.querySelector<HTMLSelectElement>(`#crew-${slot}-personality`)?.value ?? 'vanguard'
  const evolvedPrimary = card.querySelector<HTMLInputElement>(`#crew-${slot}-evolved-primary`)?.checked ?? false
  const evolvedSupport = card.querySelector<HTMLInputElement>(`#crew-${slot}-evolved-support`)?.checked ?? false
  return validateShip({
    primaryWeapon,
    supportWeapon: supportValue === '' ? null : Number(supportValue),
    fusionId: fusionValue === '' ? null : Number(fusionValue),
    personality,
    evolved: [evolvedPrimary, evolvedSupport],
  }, slot)
}

function selectField(label: string, id: string, options: readonly (readonly [string, string])[], selected: string): HTMLLabelElement {
  const wrapper = document.createElement('label')
  wrapper.className = 'hangar-field'
  wrapper.textContent = label
  const select = document.createElement('select')
  select.id = id
  select.setAttribute('aria-label', label)
  for (const [value, text] of options) {
    const option = document.createElement('option')
    option.value = value
    option.textContent = text
    select.append(option)
  }
  select.value = selected
  wrapper.append(select)
  return wrapper
}

function checkboxField(id: string, text: string, checked: boolean): HTMLLabelElement {
  const label = document.createElement('label')
  const input = document.createElement('input')
  input.type = 'checkbox'
  input.id = id
  input.checked = checked
  const span = document.createElement('span')
  span.textContent = text
  label.append(input, span)
  return label
}

function populateWeapons(select: HTMLSelectElement, allowEmpty: boolean): void {
  if (allowEmpty) addOption(select, '', '无协战武器')
  HANGAR_WEAPONS.forEach((name, index) => addOption(select, String(index), `W${String(index + 1).padStart(2, '0')} · ${name}`))
}

/** Returns the exact selectable state and Chinese lock reason shown by Hangar weapon menus. */
export function hangarWeaponChoices(
  supportSlot: boolean,
  unlockLevel: number,
  excludedWeapon?: number,
): HangarWeaponChoice[] {
  const choices: HangarWeaponChoice[] = []
  if (supportSlot) {
    choices.push({ value: '', label: '无协战武器', disabled: false, requirements: [] })
  }
  HANGAR_WEAPONS.forEach((name, weaponIndex) => {
    const requirements = weaponUnlockRequirements(weaponIndex, supportSlot, unlockLevel)
    const duplicatesPrimary = supportSlot && weaponIndex === excludedWeapon
    const disabled = requirements.length > 0 || duplicatesPrimary
    const baseLabel = `W${String(weaponIndex + 1).padStart(2, '0')} · ${name}`
    const reasonParts = [
      ...(requirements.length > 0 ? [`🔒 ${requirements.join('；')}`] : []),
      ...(duplicatesPrimary ? ['不可选：与当前主武器相同'] : []),
    ]
    const reasonLabel = reasonParts.length === 0 ? '' : `（${reasonParts.join('；')}）`
    choices.push({
      value: String(weaponIndex),
      label: `${baseLabel}${reasonLabel}`,
      disabled,
      requirements,
    })
  })
  return choices
}

/** Applies authored unlock requirements directly to the visible weapon choices. */
function refreshWeaponChoices(
  select: HTMLSelectElement,
  supportSlot: boolean,
  unlockLevel: number,
  excludedWeapon?: number,
): string | null {
  const previousValue = select.value
  const choices = hangarWeaponChoices(supportSlot, unlockLevel, excludedWeapon)
  const choiceByValue = new Map(choices.map(choice => [choice.value, choice]))
  for (const option of Array.from(select.options)) {
    const choice = choiceByValue.get(option.value)
    if (!choice) {
      option.disabled = true
      option.textContent = `${option.textContent || '未知武器'}（不可选：武器数据无效）`
      continue
    }
    option.disabled = choice.disabled
    option.textContent = choice.label
  }

  const selectedOption = select.selectedOptions[0]
  if (selectedOption && !selectedOption.disabled) return null
  const selectedDuplicatesPrimary = supportSlot && previousValue !== '' && Number(previousValue) === excludedWeapon
  const fallback = selectedDuplicatesPrimary || (supportSlot && !selectedOption)
    ? Array.from(select.options).find(option => option.value === '' && !option.disabled)
    : Array.from(select.options).find(option => option.value !== '' && !option.disabled && Number(option.value) !== excludedWeapon)
      ?? Array.from(select.options).find(option => option.value === '' && !option.disabled)
      ?? Array.from(select.options).find(option => option.value !== '' && !option.disabled)
  if (!fallback) return null
  select.value = fallback.value
  if (previousValue === select.value && selectedOption) return null

  const previousWeapon = HANGAR_WEAPONS[Number(previousValue)] ?? (previousValue || '无有效选项')
  const replacement = fallback.value === '' ? '无协战武器' : HANGAR_WEAPONS[Number(fallback.value)] ?? fallback.textContent ?? '可用武器'
  const isPilot = select.id === 'pilotPrimary' || select.id === 'pilotSupport'
  const slot = isPilot ? '主舰' : `战机 ${String(Number(select.closest<HTMLElement>('[data-crew-slot]')?.dataset.crewSlot ?? 0) + 1).padStart(2, '0')}`
  const field = supportSlot ? '协战武器' : '主武器'
  const previousRequirements = choiceByValue.get(previousValue)?.requirements ?? []
  const unlockRequirements = previousRequirements.filter(reason => reason !== '与当前主武器相同')
  const correctionReason = selectedDuplicatesPrimary
    ? [
      `与当前主武器「${HANGAR_WEAPONS[excludedWeapon!] ?? '未知武器'}」重复`,
      ...(unlockRequirements.length > 0 ? [`尚未解锁：${unlockRequirements.join('，')}`] : []),
    ].join('；')
    : unlockRequirements.length > 0
      ? `尚未解锁：${unlockRequirements.join('，')}`
      : selectedOption
        ? '该武器不可用于当前配置'
        : '原武器选项已不存在'
  return `${slot}的${field}「${previousWeapon}」${correctionReason}，已自动调整为「${replacement}」。`
}

function weaponUnlockRequirements(weaponIndex: number, supportSlot: boolean, unlockLevel: number): string[] {
  const requirements: string[] = []
  if (supportSlot && unlockLevel < 30) requirements.push('第 30 关开放协战位')
  const weaponUnlock = HANGAR_WEAPON_UNLOCK_LEVELS[weaponIndex]!
  if (weaponUnlock > unlockLevel) {
    requirements.push(supportSlot
      ? `第 ${weaponUnlock} 关解锁「${HANGAR_WEAPONS[weaponIndex]}」`
      : `需达到第 ${weaponUnlock} 关解锁`)
  }
  return requirements
}

function populateFusions(select: HTMLSelectElement): void {
  addOption(select, '', '无融合技')
  HANGAR_FUSIONS.forEach(([name], index) => addOption(select, String(index), name))
}

function refreshFusionChoices(select: HTMLSelectElement, primary: number, support: number | null): void {
  for (const option of Array.from(select.options)) {
    if (option.value === '') {
      option.disabled = false
      continue
    }
    const fusionIndex = Number(option.value)
    const fusion = HANGAR_FUSIONS[fusionIndex]
    if (!fusion) continue
    const [name, first, second] = fusion
    const allowed = support !== null && ((first === primary && second === support) || (second === primary && first === support))
    option.disabled = !allowed
    option.textContent = allowed
      ? name
      : `🔒 ${name}（需装备「${HANGAR_WEAPONS[first]}」＋「${HANGAR_WEAPONS[second]}」）`
    option.title = allowed
      ? name
      : `需要同时装备「${HANGAR_WEAPONS[first]}」和「${HANGAR_WEAPONS[second]}」`
  }
  if (select.selectedOptions[0]?.disabled) select.value = ''
}

function refreshCrewFusionChoices(root: ParentNode): void {
  for (const card of Array.from(root.querySelectorAll<HTMLElement>('[data-crew-slot]'))) {
    const slot = Number(card.dataset.crewSlot)
    const primary = Number(card.querySelector<HTMLSelectElement>(`#crew-${slot}-primary`)?.value)
    const supportValue = card.querySelector<HTMLSelectElement>(`#crew-${slot}-support`)?.value ?? ''
    if (supportValue !== '' && Number(supportValue) === primary) {
      const support = card.querySelector<HTMLSelectElement>(`#crew-${slot}-support`)
      if (support) support.value = ''
    }
    const supportValueAfterValidation = card.querySelector<HTMLSelectElement>(`#crew-${slot}-support`)?.value ?? ''
    const fusion = card.querySelector<HTMLSelectElement>(`#crew-${slot}-fusion`)
    if (fusion) refreshFusionChoices(fusion, primary, supportValueAfterValidation === '' ? null : Number(supportValueAfterValidation))
  }
}

function addOption(select: HTMLSelectElement, value: string, label: string): void {
  const option = document.createElement('option')
  option.value = value
  option.textContent = label
  select.append(option)
}

function dailySeed(): number {
  const now = new Date()
  return Number(`${now.getUTCFullYear()}${String(now.getUTCMonth() + 1).padStart(2, '0')}${String(now.getUTCDate()).padStart(2, '0')}`)
}

function personalityCode(personality: string): number {
  const index = HANGAR_PERSONALITIES.findIndex(([id]) => id === personality)
  if (index < 0) throw new Error(`Unknown squad personality: ${personality}`)
  return index
}

function required<T extends Element>(root: ParentNode, selector: string): T {
  const element = root.querySelector<T>(selector)
  if (!element) throw new Error(`Missing Hangar element ${selector}`)
  return element
}

if (typeof document !== 'undefined') mountHangar()
