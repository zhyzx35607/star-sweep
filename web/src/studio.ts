export const STUDIO_WEAPONS = [
  '弹射炮', '日冕火焰', '轨道激光', '追踪导弹', '环轨无人机',
  '先锋突击', '双线推进', '锯刃环轨', '酸蚀池', '时间力场',
  '地狱火塔', '泡沫陷阱', '蜂群导弹', '黑洞', '圣光护卫',
  '连锁闪电', '刀锋弧斩', '核子打击',
] as const

export const STUDIO_BOSSES = [
  'APEX-01 · 疾风迅影', 'TITAN-02 · 震荡巨像', 'CHRONO-03 · 泥沼时钟',
  'BROOD-04 · 霓虹母巢', 'CYCLONE-05 · 飓风双镰', 'MIASMA-06 · 瘴气菌皇',
  'CRIMSON-07 · 猩红血皇', 'FURY-08 · 熔核狂狮', 'NOVA-09 · 殉爆恒星',
  'LANCE-10 · 折跃枪骑', 'PULSAR-11 · 磁暴脉冲星', 'PRISM-12 · 棱镜光尊',
  'GLACIER-13 · 极寒霜后', 'HUNTER-14 · 天眼猎杀者', 'AEGIS-15 · 圣盾堡垒',
  'WRAITH-16 · 量子魅影', 'MAW-17 · 虚空巨噬', 'SERAPH-18 · 纳米圣愈',
  'HYDRA-19 · 裂变九头蛇', 'NEXUS-20 · 折跃枢纽',
] as const

export const STUDIO_VIRUSES = [
  'Normal', 'Fast', 'Mid', 'Slow', 'Tadpole', 'Fan', 'Spore', 'Vampire', 'Berserk',
  'Explode', 'Charger', 'Magnet', 'Reflector', 'Frost', 'Track', 'Shield', 'Ghost',
  'Devourer', 'Healer', 'Split', 'Summoner',
] as const

export const STUDIO_LAUNCH_EVENT = 'starsweep:studio-launch'
export const STUDIO_FORMATION_COUNT = 36
export const STUDIO_ELEMENT_COUNT = 6
export const STUDIO_RELIC_COUNT = 48
export const STUDIO_RELIC_LOADOUT_SIZE = 3
export const STUDIO_AI_PERSONALITY_COUNT = 6
export const STUDIO_PROGRESSION_LEVELS = 400
export const STUDIO_PROGRESSION_ROW_STRIDE = 29

export type StudioScenarioKind = 'campaign' | 'custom-wave' | 'boss-encounter'

export interface StudioConfig {
  scenario: StudioScenarioKind
  level: number
  squadSize: number
  weaponIndex: number
  samples: 50 | 200 | 500
  seed: number
  tier: number
  bossIndex: number
  enemyCount: number
  virusRoster: number[]
  formationIndex: number
  bossLineup: number[]
  relicLoadout: number[]
  aiPersonalities: number[]
}

export type StudioLaunchEvent = CustomEvent<StudioConfig>

export function createStudioLaunchEvent(value: unknown): StudioLaunchEvent {
  return new CustomEvent<StudioConfig>(STUDIO_LAUNCH_EVENT, {
    bubbles: true,
    detail: validateStudioConfig(value),
  })
}

export interface StudioProgressionPoint {
  level: number
  income: number
  cumulativeIncome: number
  credits: number
  wingRateReserve: number
  mainPower: number
  mainRate: number
  wingPower: number
  wingRate: number
  nextWingPowerCost: number
  nextWingRateCost: number
  weaponDps: number[]
}

interface StudioRuntime {
  default(): Promise<void>
  studio_progression_curve(): Float64Array
  studio_formation_count(): number
  studio_formation_id(index: number): string
  studio_formation_name(index: number): string
  studio_relic_count(): number
  studio_relic_name(index: number): string
  studio_ai_personality_count(): number
  studio_ai_personality_name(index: number): string
  studio_element_count(): number
  studio_element_name(index: number): string
  studio_reaction_name(index: number): string
  studio_element_reaction_matrix(): Uint8Array
}

export interface StudioSample {
  seed: number
  clearSeconds: number
  stateHash: string
  eliminations: number
  remainingViruses: number
  weaponIndex: number
  terminalTick: number
  weaponDamage: number[]
  weaponDamageComparison: Array<number | null> | null
  teammateDamage?: number[]
  pressureSamples: StudioPressureSample[]
  bossEncountered: boolean
  pilotSurvived: boolean
  targetBossEncountered: boolean
  determinismMatches: boolean | null
}

export interface StudioPressureSample {
  tick: number
  activeViruses: number
  enemyOrbs: number
  scheduledEnemies: number
  directorTensionPermille: number | null
}

export interface WeaponDamageShare {
  weaponIndex: number
  totalDamage: number
  averageDamage: number
  sharePercent: number
  observedSamples: number
}

export interface TeammateDamageShare {
  shipSlot: number
  totalDamage: number
  averageDamage: number
  sharePercent: number
  observedSamples: number
}

export interface PressureCurvePoint extends StudioPressureSample {
  activeSamples: number
}

interface StudioSummary {
  completed: number
  clears: number
  bossEncounters: number
  pilotSurvivals: number
  targetBossEncounters: number
  totalEliminations: number
  clearMedian: number | null
  clearP95: number | null
  deterministic: boolean | null
  weaponDamageShares: WeaponDamageShare[]
  teammateDamageShares: TeammateDamageShare[]
  pressureCurve: PressureCurvePoint[]
}

interface RunMessage {
  type: 'sample' | 'error' | 'complete'
  runId: number
  index?: number
  sample?: StudioSample
  message?: string
}

const SAMPLE_COUNTS = [50, 200, 500] as const
const WORKER_LIMIT = 4
const TOUCH_WORKER_LIMIT = 2
let nextRunId = 0
let studioRuntimePromise: Promise<StudioRuntime> | null = null

export function validateStudioConfig(value: unknown): StudioConfig {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new Error('实验室配置必须是 JSON 对象')
  }
  const config = value as Record<string, unknown>
  const scenarios: StudioScenarioKind[] = ['campaign', 'custom-wave', 'boss-encounter']
  const scenario = config.scenario === undefined ? 'campaign' : config.scenario as StudioScenarioKind
  if (!scenarios.includes(scenario)) throw new Error('请选择支持的实验室场景')
  const level = finiteInteger(config.level, 1, 300, 'campaign level')
  const squadSize = finiteInteger(config.squadSize, 1, 10, 'squad size')
  const weaponIndex = finiteInteger(config.weaponIndex, 0, STUDIO_WEAPONS.length - 1, 'weapon index')
  const sampleCount = finiteInteger(config.samples, 50, 500, 'sample count')
  if (!SAMPLE_COUNTS.includes(sampleCount as typeof SAMPLE_COUNTS[number])) {
    throw new Error('仿真样本数必须为 50、200 或 500 局')
  }
  const seed = finiteInteger(config.seed, 0, 0xffff_ffff, 'seed')
  const tierMaximum = scenario === 'boss-encounter' ? 3 : 20
  const tier = finiteInteger(config.tier ?? 1, 1, tierMaximum, 'scenario tier')
  const bossIndex = finiteInteger(config.bossIndex ?? 0, 0, STUDIO_BOSSES.length - 1, 'Boss')
  const enemyCount = finiteInteger(config.enemyCount ?? 12, 1, 48, 'enemy count')
  const virusRoster = validateVirusRoster(config.virusRoster ?? [0, 1])
  const formationIndex = finiteInteger(config.formationIndex ?? 0, 0, STUDIO_FORMATION_COUNT - 1, 'formation')
  const bossLineup = validateIndexList(config.bossLineup ?? [], STUDIO_BOSSES.length, STUDIO_BOSSES.length, 'Boss lineup')
  const relicLoadout = validateIndexList(config.relicLoadout ?? [], STUDIO_RELIC_COUNT, STUDIO_RELIC_LOADOUT_SIZE, 'relic loadout')
  const aiPersonalities = validateIndexList(config.aiPersonalities ?? [], STUDIO_AI_PERSONALITY_COUNT, 9, 'AI personality')
  if (scenario !== 'boss-encounter' && bossLineup.length > 0) {
    throw new Error('Boss lineup settings are only available in Boss encounter scenarios')
  }
  if (aiPersonalities.length > 0 && aiPersonalities.length !== squadSize - 1) {
    throw new Error(`AI personality list must contain exactly ${squadSize - 1} wingman settings`)
  }
  return {
    scenario,
    level,
    squadSize,
    weaponIndex,
    samples: sampleCount as StudioConfig['samples'],
    seed,
    tier,
    bossIndex,
    enemyCount,
    virusRoster,
    formationIndex,
    bossLineup,
    relicLoadout,
    aiPersonalities,
  }
}

function validateVirusRoster(value: unknown): number[] {
  if (!Array.isArray(value) || value.length === 0 || value.length > STUDIO_VIRUSES.length) {
    throw new Error('自定义波次请选择 1 至 21 种病毒')
  }
  const roster = value.map((species, index) => finiteInteger(species, 0, STUDIO_VIRUSES.length - 1, `virus ${index + 1}`))
  if (new Set(roster).size !== roster.length) throw new Error('病毒编队不能包含重复物种')
  return roster.sort((left, right) => left - right)
}

function validateIndexList(value: unknown, catalogSize: number, maximum: number, label: string): number[] {
  if (!Array.isArray(value) || value.length > maximum) {
    throw new Error(`${label} must contain no more than ${maximum} entries`)
  }
  const indices = value.map((entry, index) => finiteInteger(entry, 0, catalogSize - 1, `${label} ${index + 1}`))
  if (new Set(indices).size !== indices.length) throw new Error(`${label} cannot contain duplicates`)
  return indices
}

function finiteInteger(value: unknown, minimum: number, maximum: number, label: string): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < minimum || value > maximum) {
    throw new Error(`${label} must be an integer from ${minimum} to ${maximum}`)
  }
  return value
}

export function percentile(values: readonly number[], percentileValue: number): number | null {
  if (values.length === 0) return null
  const sorted = [...values].sort((left, right) => left - right)
  const rank = Math.ceil((percentileValue / 100) * sorted.length) - 1
  return sorted[Math.max(0, Math.min(sorted.length - 1, rank))]
}

export function summarizeSamples(samples: readonly StudioSample[], squadSize?: number): StudioSummary {
  const clearTimes = samples.map(sample => sample.clearSeconds).filter(value => value >= 0)
  const hasWeaponComparisons = samples.some(sample => sample.weaponDamageComparison !== null)
  const damageObservations = Array.from({ length: STUDIO_WEAPONS.length }, (_, weaponIndex) => {
    return samples.flatMap(sample => {
      const comparison = sample.weaponDamageComparison
      if (hasWeaponComparisons) {
        if (!comparison) return []
        const damage = comparison[weaponIndex]
        return damage === null || damage === undefined ? [] : [damage]
      }
      return sample.weaponIndex === weaponIndex ? [sample.weaponDamage[weaponIndex] ?? 0] : []
    })
  })
  const teammateCount = Math.max(0, (squadSize ?? Math.max(0, ...samples.map(sample => sample.teammateDamage?.length ?? 0))) - 1)
  const teammateObservations = Array.from({ length: teammateCount }, (_, index) => samples
    .filter(sample => (sample.teammateDamage?.length ?? 0) > index + 1)
    .map(sample => sample.teammateDamage?.[index + 1] ?? 0))
  const damageTotals = damageObservations.map(observations => observations.reduce((total, damage) => total + damage, 0))
  const teammateTotals = teammateObservations.map(observations => observations.reduce((total, damage) => total + damage, 0))
  const averageDamage = damageObservations.map(observations => observations.length === 0 ? 0 : mean(observations))
  const teammateAverageDamage = teammateObservations.map(observations => observations.length === 0 ? 0 : mean(observations))
  const totalDamage = [...averageDamage, ...teammateAverageDamage].reduce((total, damage) => total + damage, 0)
  return {
    completed: samples.length,
    clears: clearTimes.length,
    bossEncounters: samples.filter(sample => sample.bossEncountered).length,
    pilotSurvivals: samples.filter(sample => sample.pilotSurvived).length,
    targetBossEncounters: samples.filter(sample => sample.targetBossEncountered).length,
    totalEliminations: samples.reduce((total, sample) => total + sample.eliminations, 0),
    clearMedian: percentile(clearTimes, 50),
    clearP95: percentile(clearTimes, 95),
    deterministic: samples.find(sample => sample.determinismMatches !== null)?.determinismMatches ?? null,
    weaponDamageShares: damageTotals.map((damage, weaponIndex) => ({
      weaponIndex,
      totalDamage: damage,
      averageDamage: damageObservations[weaponIndex]!.length === 0 ? 0 : damage / damageObservations[weaponIndex]!.length,
      sharePercent: totalDamage === 0 ? 0 : averageDamage[weaponIndex]! / totalDamage * 100,
      observedSamples: damageObservations[weaponIndex]!.length,
    })),
    teammateDamageShares: teammateTotals.map((damage, index) => ({
      shipSlot: index + 1,
      totalDamage: damage,
      averageDamage: teammateAverageDamage[index] ?? 0,
      sharePercent: totalDamage === 0 ? 0 : (teammateAverageDamage[index] ?? 0) / totalDamage * 100,
      observedSamples: teammateObservations[index]!.length,
    })),
    pressureCurve: summarizePressureCurve(samples),
  }
}

/** Averages observed pressure snapshots at fixed ticks, excluding runs that have already ended. */
export function summarizePressureCurve(samples: readonly StudioSample[]): PressureCurvePoint[] {
  const validSamples = samples.filter(sample => sample.pressureSamples.length > 0 && sample.terminalTick >= 0)
  if (validSamples.length === 0) return []

  const ticks = new Set<number>()
  for (const sample of validSamples) {
    for (const point of sample.pressureSamples) {
      if (point.tick <= sample.terminalTick) ticks.add(point.tick)
    }
  }

  const curve: PressureCurvePoint[] = []
  const orderedTicks = [...ticks].sort((left, right) => left - right)
  const selectedTicks = orderedTicks.length <= 64
    ? orderedTicks
    : Array.from({ length: 64 }, (_, index) => orderedTicks[Math.round(index * (orderedTicks.length - 1) / 63)]!)
  for (const tick of selectedTicks) {
    const observations = validSamples.flatMap(sample => {
      if (sample.terminalTick < tick) return []
      const point = sample.pressureSamples.reduce<StudioPressureSample | null>(
        (latest, candidate) => candidate.tick <= tick && (!latest || candidate.tick > latest.tick) ? candidate : latest,
        null,
      )
      return point ? [{ point }] : []
    })
    if (observations.length === 0) continue
    const directorSamples = observations.flatMap(({ point }) => point.directorTensionPermille === null
      ? []
      : [point.directorTensionPermille])
    curve.push({
      tick,
      activeViruses: mean(observations.map(({ point }) => point.activeViruses)),
      enemyOrbs: mean(observations.map(({ point }) => point.enemyOrbs)),
      scheduledEnemies: mean(observations.map(({ point }) => point.scheduledEnemies)),
      directorTensionPermille: directorSamples.length === 0 ? null : mean(directorSamples),
      activeSamples: observations.length,
    })
  }
  return curve
}

function mean(values: readonly number[]): number {
  return values.length === 0 ? 0 : values.reduce((total, value) => total + value, 0) / values.length
}

export function serializeStudioConfig(config: StudioConfig): string {
  return JSON.stringify({ schema: 4, ...validateStudioConfig(config) }, null, 2)
}

export function parseStudioConfig(json: string): StudioConfig {
  let parsed: unknown
  try {
    parsed = JSON.parse(json)
  } catch {
    throw new Error('Configuration file is not valid JSON')
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('Configuration file must contain an object')
  }
  const record = parsed as Record<string, unknown>
  if (record.schema !== 1 && record.schema !== 2 && record.schema !== 3 && record.schema !== 4) {
    throw new Error('Unsupported Studio configuration version')
  }
  return validateStudioConfig({
    ...record,
    scenario: record.schema === 1 ? 'campaign' : record.scenario,
    formationIndex: typeof record.schema === 'number' && record.schema >= 3 ? record.formationIndex : 0,
    bossLineup: record.schema === 4 ? record.bossLineup : [],
    relicLoadout: record.schema === 4 ? record.relicLoadout : [],
    aiPersonalities: record.schema === 4 ? record.aiPersonalities : [],
  })
}

export function mountBalanceStudio(root: HTMLElement): void {
  const scenarioInput = required<HTMLSelectElement>(root, '#studioScenarioKind')
  const levelInput = required<HTMLInputElement>(root, '#studioLevel')
  const squadInput = required<HTMLSelectElement>(root, '#studioSquadSize')
  const weaponInput = required<HTMLSelectElement>(root, '#studioWeapon')
  const samplesInput = required<HTMLSelectElement>(root, '#studioSampleCount')
  const seedInput = required<HTMLInputElement>(root, '#studioSeed')
  const scenarioDescription = required<HTMLElement>(root, '#studioScenarioDescription')
  const tierInput = required<HTMLInputElement>(root, '#studioTier')
  const bossInput = required<HTMLSelectElement>(root, '#studioBoss')
  const enemyCountInput = required<HTMLInputElement>(root, '#studioEnemyCount')
  const rosterInput = required<HTMLSelectElement>(root, '#studioVirusRoster')
  const formationField = document.createElement('label')
  formationField.className = 'studio-formation-field'
  formationField.id = 'studioFormationField'
  formationField.hidden = true
  const formationInput = document.createElement('select')
  formationInput.id = 'studioFormation'
  formationInput.setAttribute('aria-label', '自定义波次阵型')
  formationInput.add(new Option('载入 36 套阵型…', '0'))
  formationField.append('进场阵型', formationInput)
  const bossLineupField = document.createElement('fieldset')
  bossLineupField.className = 'studio-boss-lineup-field'
  bossLineupField.id = 'studioBossLineupField'
  bossLineupField.hidden = true
  const bossLineupLegend = document.createElement('legend')
  bossLineupLegend.textContent = '连续 Boss 编排'
  const bossLineupRows = document.createElement('ol')
  bossLineupRows.id = 'studioBossLineup'
  bossLineupRows.setAttribute('aria-label', '按顺序出场的 Boss')
  const addBossButton = document.createElement('button')
  addBossButton.type = 'button'
  addBossButton.id = 'studioAddBoss'
  addBossButton.className = 'quiet'
  addBossButton.textContent = '添加 Boss'
  bossLineupField.append(bossLineupLegend, bossLineupRows, addBossButton)

  const relicField = document.createElement('label')
  relicField.className = 'studio-relic-field'
  relicField.id = 'studioRelicField'
  const relicInput = document.createElement('select')
  relicInput.id = 'studioRelics'
  relicInput.multiple = true
  relicInput.size = 4
  relicInput.setAttribute('aria-label', '本次仿真携带的遗物')
  relicField.append('战前遗物（最多 3 件）', relicInput)

  const personalityField = document.createElement('fieldset')
  personalityField.className = 'studio-ai-personality-field'
  personalityField.id = 'studioAiPersonalities'
  const personalityLegend = document.createElement('legend')
  personalityLegend.textContent = '僚机战术人格'
  const personalityRows = document.createElement('div')
  personalityRows.className = 'studio-ai-personality-rows'
  personalityField.append(personalityLegend, personalityRows)

  const balanceConfig = required<HTMLElement>(root, '.balance-config')
  balanceConfig.append(formationField, bossLineupField, relicField, personalityField)
  const tierField = required<HTMLElement>(root, '#studioTierField')
  const bossField = required<HTMLElement>(root, '#studioBossField')
  const enemyCountField = required<HTMLElement>(root, '#studioEnemyCountField')
  const rosterField = required<HTMLElement>(root, '#studioVirusRosterField')
  const runButton = required<HTMLButtonElement>(root, '#studioRun')
  const cancelButton = document.createElement('button')
  cancelButton.type = 'button'
  cancelButton.id = 'studioCancel'
  cancelButton.className = 'quiet'
  cancelButton.textContent = '取消仿真'
  cancelButton.disabled = true
  required<HTMLElement>(root, '.studio-actions').insertBefore(
    cancelButton,
    required<HTMLButtonElement>(root, '#studioExport'),
  )
  const exportButton = required<HTMLButtonElement>(root, '#studioExport')
  const importInput = required<HTMLInputElement>(root, '#studioImport')
  const progress = required<HTMLElement>(root, '#studioProgress')
  const output = required<HTMLElement>(root, '#studioResults')
  const configNotice = required<HTMLElement>(root, '#studioConfigNotice')
  const defaults: StudioConfig = {
    scenario: 'campaign', level: 5, squadSize: 4, weaponIndex: 0,
    samples: 50, seed: 0x51a7_0001, tier: 1, bossIndex: 0, enemyCount: 12, virusRoster: [0, 1], formationIndex: 0,
    bossLineup: [], relicLoadout: [], aiPersonalities: defaultPersonalities(4),
  }

  scenarioInput.value = defaults.scenario
  levelInput.value = String(defaults.level)
  squadInput.value = String(defaults.squadSize)
  weaponInput.value = String(defaults.weaponIndex)
  samplesInput.value = String(defaults.samples)
  seedInput.value = String(defaults.seed)
  tierInput.value = String(defaults.tier)
  bossInput.value = String(defaults.bossIndex)
  enemyCountInput.value = String(defaults.enemyCount)
  formationInput.value = String(defaults.formationIndex)
  refreshPersonalityInputs(personalityRows, defaults.squadSize, defaults.aiPersonalities)
  renderBossLineupRows(bossLineupRows, defaults.bossLineup)

  addBossButton.addEventListener('click', () => {
    if (bossLineupRows.children.length >= STUDIO_BOSSES.length) return
    bossLineupRows.append(createBossLineupRow(bossLineupRows.children.length, 0))
  })
  squadInput.addEventListener('change', () => {
    const selected = Array.from(personalityRows.querySelectorAll<HTMLSelectElement>('select'), input => Number(input.value))
    refreshPersonalityInputs(personalityRows, Number(squadInput.value), selected)
  })

  const refreshScenarioFields = (): void => {
    const kind = scenarioInput.value
    const customWave = kind === 'custom-wave'
    const bossEncounter = kind === 'boss-encounter'
    setFieldVisibility(tierField, !customWave && !bossEncounter)
    setFieldVisibility(bossField, bossEncounter)
    setFieldVisibility(enemyCountField, !customWave)
    setFieldVisibility(rosterField, !customWave)
    setFieldVisibility(formationField, !customWave)
    setFieldVisibility(bossLineupField, bossEncounter)
    levelInput.disabled = kind === 'boss-encounter'
    tierInput.max = bossEncounter ? '3' : '20'
    scenarioDescription.textContent = customWave
      ? '按设定数量循环生成所选病毒。出击关卡决定武器解锁，难度层级会提升敌方阶级、耐久、护甲与移动速度。'
      : bossEncounter
        ? '选择目标 Boss 与连续出场阵容。层级对应目标 Boss 首秀关，后续层级为该关卡加 100 与 200。'
        : '样本使用所选关卡的正式波次、阵型、物种池与 Boss 编排。'
  }
  scenarioInput.addEventListener('change', refreshScenarioFields)
  refreshScenarioFields()

  const readConfig = (): StudioConfig => validateStudioConfig({
    scenario: scenarioInput.value,
    level: Number(levelInput.value),
    squadSize: Number(squadInput.value),
    weaponIndex: Number(weaponInput.value),
    samples: Number(samplesInput.value),
    seed: Number(seedInput.value),
    tier: Number(tierInput.value),
    bossIndex: Number(bossInput.value),
    enemyCount: Number(enemyCountInput.value),
    virusRoster: Array.from(rosterInput.selectedOptions, option => Number(option.value)),
    formationIndex: Number(formationInput.value),
    bossLineup: readBossLineup(bossLineupRows),
    relicLoadout: Array.from(relicInput.selectedOptions, option => Number(option.value)),
    aiPersonalities: Array.from(personalityRows.querySelectorAll<HTMLSelectElement>('select'), input => Number(input.value)),
  })

  exportButton.addEventListener('click', () => {
    try {
      const config = readConfig()
      const file = new Blob([serializeStudioConfig(config)], { type: 'application/json' })
      const link = document.createElement('a')
      const objectUrl = URL.createObjectURL(file)
      link.href = objectUrl
      link.download = `starsweep-studio-l${config.level}.json`
      link.click()
      window.setTimeout(() => URL.revokeObjectURL(objectUrl), 1_000)
      configNotice.textContent = '配置已导出。'
    } catch (error) {
      configNotice.textContent = errorMessage(error)
    }
  })

  importInput.addEventListener('change', () => {
    const file = importInput.files?.[0]
    if (!file) return
    void file.text().then(json => {
      const config = parseStudioConfig(json)
      levelInput.value = String(config.level)
      scenarioInput.value = config.scenario
      squadInput.value = String(config.squadSize)
      weaponInput.value = String(config.weaponIndex)
      samplesInput.value = String(config.samples)
      seedInput.value = String(config.seed)
      tierInput.value = String(config.tier)
      bossInput.value = String(config.bossIndex)
      enemyCountInput.value = String(config.enemyCount)
      formationInput.value = String(config.formationIndex)
      renderBossLineupRows(bossLineupRows, config.bossLineup)
      for (const option of Array.from(relicInput.options)) option.selected = config.relicLoadout.includes(Number(option.value))
      refreshPersonalityInputs(personalityRows, config.squadSize, config.aiPersonalities)
      for (const option of Array.from(rosterInput.options)) option.selected = config.virusRoster.includes(Number(option.value))
      refreshScenarioFields()
      configNotice.textContent = '配置已载入。'
    }).catch(error => {
      configNotice.textContent = errorMessage(error)
    }).finally(() => {
      importInput.value = ''
    })
  })

  runButton.addEventListener('click', () => {
    let config: StudioConfig
    try {
      config = readConfig()
    } catch (error) {
      configNotice.textContent = errorMessage(error)
      return
    }
    configNotice.textContent = ''
    const wasmUrl = new URL('wasm-pkg/starsweep_wasm.js', document.baseURI).href
    void runStudioBatch(config, runButton, cancelButton, progress, output, configNotice, wasmUrl)
  })

  const referenceCurves = document.createElement('section')
  referenceCurves.className = 'studio-reference-curves'
  referenceCurves.id = 'studioReferenceCurves'
  referenceCurves.innerHTML = '<h3>实战武器与经济曲线</h3><p>正在读取 Rust 武器目录、伤害倍率和参数化经济模型…</p>'
  root.append(referenceCurves)
  void loadStudioReferenceData(referenceCurves, formationInput, relicInput, personalityRows).catch(error => {
    referenceCurves.replaceChildren()
    const heading = document.createElement('h3')
    heading.textContent = '实战曲线载入失败'
    const message = document.createElement('p')
    message.textContent = errorMessage(error)
    referenceCurves.append(heading, message)
  })
}

function setFieldVisibility(field: HTMLElement, visible: boolean): void {
  field.hidden = !visible
  field.style.display = visible ? '' : 'none'
}

function defaultPersonalities(squadSize: number): number[] {
  return Array.from({ length: Math.max(0, squadSize - 1) }, (_, index) => [0, 1, 2, 3, 4, 5, 1, 3, 2][index] ?? 0)
}

function refreshPersonalityInputs(root: HTMLElement, squadSize: number, selected: readonly number[]): void {
  const previous = selected.length > 0 ? selected : defaultPersonalities(squadSize)
  root.replaceChildren(...Array.from({ length: squadSize - 1 }, (_, index) => {
    const field = document.createElement('label')
    field.className = 'studio-ai-personality-row'
    const select = document.createElement('select')
    select.dataset.wingman = String(index)
    select.setAttribute('aria-label', `僚机 ${index + 1} 战术人格`)
    select.replaceChildren(...Array.from({ length: STUDIO_AI_PERSONALITY_COUNT }, (_, personality) =>
      new Option(['先锋', '炮艇', '狙击', '侧翼', '守护', '战术'][personality], String(personality)),
    ))
    select.value = String(previous[index] ?? defaultPersonalities(index + 2)[index] ?? 0)
    field.append(`僚机 ${index + 1}`, select)
    return field
  }))
}

function createBossLineupRow(position: number, bossIndex: number): HTMLLIElement {
  const row = document.createElement('li')
  row.className = 'studio-boss-lineup-row'
  const select = document.createElement('select')
  select.dataset.position = String(position)
  select.setAttribute('aria-label', `第 ${position + 1} 位 Boss`)
  select.replaceChildren(...STUDIO_BOSSES.map((boss, index) => new Option(boss, String(index))))
  select.value = String(bossIndex)
  const remove = document.createElement('button')
  remove.type = 'button'
  remove.className = 'quiet'
  remove.setAttribute('aria-label', `移除第 ${position + 1} 位 Boss`)
  remove.textContent = '移除'
  remove.addEventListener('click', () => {
    row.remove()
    Array.from(row.parentElement?.querySelectorAll<HTMLSelectElement>('select') ?? []).forEach((input, index) => {
      input.dataset.position = String(index)
      input.setAttribute('aria-label', `第 ${index + 1} 位 Boss`)
      const button = input.parentElement?.querySelector('button')
      button?.setAttribute('aria-label', `移除第 ${index + 1} 位 Boss`)
    })
  })
  row.append(select, remove)
  return row
}

function renderBossLineupRows(root: HTMLOListElement, lineup: readonly number[]): void {
  root.replaceChildren(...lineup.map((bossIndex, position) => createBossLineupRow(position, bossIndex)))
}

function readBossLineup(root: HTMLOListElement): number[] {
  return Array.from(root.querySelectorAll<HTMLSelectElement>('select'), input => Number(input.value))
}

function required<T extends Element>(root: HTMLElement, selector: string): T {
  const element = root.querySelector<T>(selector)
  if (!element) throw new Error(`未找到实验室控件 ${selector}`)
  return element
}

async function loadStudioRuntime(): Promise<StudioRuntime> {
  studioRuntimePromise ??= (async () => {
    const url = new URL('wasm-pkg/starsweep_wasm.js', document.baseURI).href
    const runtime = await import(/* @vite-ignore */ url) as StudioRuntime
    await runtime.default()
    return runtime
  })()
  return studioRuntimePromise
}

async function loadStudioReferenceData(
  root: HTMLElement,
  formationSelect: HTMLSelectElement,
  relicSelect: HTMLSelectElement,
  personalityRows: HTMLElement,
): Promise<void> {
  const runtime = await loadStudioRuntime()
  const previousFormation = formationSelect.value
  const formationCount = runtime.studio_formation_count()
  if (formationCount !== STUDIO_FORMATION_COUNT) {
    throw new Error(`Rust formation catalogue returned ${formationCount} entries; expected ${STUDIO_FORMATION_COUNT}`)
  }
  formationSelect.replaceChildren(...Array.from({ length: formationCount }, (_, index) => {
    const option = new Option(`${String(index + 1).padStart(2, '0')} · ${runtime.studio_formation_name(index)}`, String(index))
    option.dataset.formationId = runtime.studio_formation_id(index)
    return option
  }))
  formationSelect.value = previousFormation

  const relicCount = runtime.studio_relic_count()
  if (relicCount !== STUDIO_RELIC_COUNT) {
    throw new Error(`Rust relic catalogue returned ${relicCount} entries; expected ${STUDIO_RELIC_COUNT}`)
  }
  const selectedRelics = new Set(Array.from(relicSelect.selectedOptions, option => option.value))
  relicSelect.replaceChildren(...Array.from({ length: relicCount }, (_, index) => {
    const option = new Option(runtime.studio_relic_name(index), String(index))
    option.selected = selectedRelics.has(option.value)
    return option
  }))

  const personalityCount = runtime.studio_ai_personality_count()
  if (personalityCount !== STUDIO_AI_PERSONALITY_COUNT) {
    throw new Error(`Rust AI personality catalogue returned ${personalityCount} entries; expected ${STUDIO_AI_PERSONALITY_COUNT}`)
  }
  const personalityNames = Array.from({ length: personalityCount }, (_, index) => runtime.studio_ai_personality_name(index))
  for (const select of personalityRows.querySelectorAll<HTMLSelectElement>('select')) {
    const previous = select.value
    select.replaceChildren(...personalityNames.map((name, index) => new Option(name, String(index))))
    select.value = previous
  }

  const data = runtime.studio_progression_curve()
  const points = parseProgressionCurve(data)
  const elementCount = runtime.studio_element_count()
  if (elementCount !== STUDIO_ELEMENT_COUNT) {
    throw new Error(`Rust element catalogue returned ${elementCount} entries; expected ${STUDIO_ELEMENT_COUNT}`)
  }
  const elements = Array.from({ length: elementCount }, (_, index) => runtime.studio_element_name(index))
  const reactions = runtime.studio_element_reaction_matrix()
  if (reactions.length !== elementCount * elementCount) {
    throw new Error('Rust returned a malformed elemental reaction matrix')
  }

  root.replaceChildren(
    renderWeaponProgression(points),
    renderEconomyProgression(points),
    renderElementReactionMatrix(elements, reactions, index => runtime.studio_reaction_name(index)),
  )
}

export function parseProgressionCurve(data: ArrayLike<number>): StudioProgressionPoint[] {
  const expected = STUDIO_PROGRESSION_LEVELS * STUDIO_PROGRESSION_ROW_STRIDE
  if (data.length !== expected) {
    throw new Error(`Rust returned ${data.length} progression values; expected ${expected}`)
  }
  const points: StudioProgressionPoint[] = []
  for (let offset = 0; offset < data.length; offset += STUDIO_PROGRESSION_ROW_STRIDE) {
    const read = (index: number): number => Number(data[offset + index])
    points.push({
      level: read(0),
      income: read(1),
      cumulativeIncome: read(2),
      credits: read(3),
      wingRateReserve: read(4),
      mainPower: read(5),
      mainRate: read(6),
      wingPower: read(7),
      wingRate: read(8),
      nextWingPowerCost: read(9),
      nextWingRateCost: read(10),
      weaponDps: Array.from({ length: STUDIO_WEAPONS.length }, (_, index) => read(11 + index)),
    })
  }
  if (points[0]?.level !== 1 || points[points.length - 1]?.level !== STUDIO_PROGRESSION_LEVELS) {
    throw new Error('Rust progression levels are not contiguous from level 1 through Endless 100')
  }
  return points
}

function renderWeaponProgression(points: readonly StudioProgressionPoint[]): HTMLElement {
  const section = document.createElement('section')
  section.className = 'studio-curve-panel'
  const title = document.createElement('h3')
  title.textContent = '18 把副武器 · 1–300 关 + 无尽 100 层 DPS'
  const note = document.createElement('p')
  note.textContent = '按 Rust 武器基础伤害、射速倍率与平衡经济实购强化等级计算的单目标理论 DPS；解锁前为 0，不含场域覆盖、多目标命中和进化增益。'
  const series = STUDIO_WEAPONS.map((name, weaponIndex) => ({
    name: `W${String(weaponIndex + 1).padStart(2, '0')} · ${name}`,
    color: CURVE_COLORS[weaponIndex % CURVE_COLORS.length]!,
    value: (point: StudioProgressionPoint) => point.weaponDps[weaponIndex] ?? 0,
  }))
  section.append(title, note, renderLineChart(points, series, 'Rust 武器目录推算的十八把副武器等级 DPS 曲线'))
  return section
}

function renderEconomyProgression(points: readonly StudioProgressionPoint[]): HTMLElement {
  const section = document.createElement('section')
  section.className = 'studio-curve-panel'
  const title = document.createElement('h3')
  title.textContent = '参数化经济与升级余量'
  const note = document.createElement('p')
  note.textContent = '使用 Rust EconomyCurve 的关卡收入、累计收入与实购余额。曲线按各系列独立缩放；战役末尾保留 35% 僚机射速预算，无尽段继续参数化收入。'
  const series = [
    { name: '单关收入', color: CURVE_COLORS[0]!, value: (point: StudioProgressionPoint) => point.income },
    { name: '累计总收入', color: CURVE_COLORS[1]!, value: (point: StudioProgressionPoint) => point.cumulativeIncome },
    { name: '可用星币', color: CURVE_COLORS[2]!, value: (point: StudioProgressionPoint) => point.credits },
    { name: '僚机射速预留', color: CURVE_COLORS[3]!, value: (point: StudioProgressionPoint) => point.wingRateReserve },
    { name: '下一级僚机威力成本', color: CURVE_COLORS[4]!, value: (point: StudioProgressionPoint) => point.nextWingPowerCost },
    { name: '下一级僚机射速成本', color: CURVE_COLORS[5]!, value: (point: StudioProgressionPoint) => point.nextWingRateCost },
  ]
  const milestone = document.createElement('p')
  milestone.className = 'studio-curve-milestones'
  milestone.textContent = [150, 240, 295, 300, 400].map(level => {
    const point = points[level - 1]!
    return `L${level}: 射速 ${point.wingRate} · 威力 ${point.wingPower} · 收入 ${formatCredits(point.income)}`
  }).join('　/　')
  section.append(title, note, renderLineChart(points, series, 'Rust EconomyCurve 与平衡升级策略进度'), milestone)
  return section
}

function renderElementReactionMatrix(
  elements: readonly string[],
  matrix: Uint8Array,
  reactionName: (index: number) => string,
): HTMLElement {
  const section = document.createElement('section')
  section.className = 'studio-curve-panel'
  const title = document.createElement('h3')
  title.textContent = '六元素反应矩阵'
  const note = document.createElement('p')
  note.textContent = '每个单元格由 Rust ElementalStates 实际应用两种状态后生成；反应名称与战斗伤害管线一致。'
  const table = document.createElement('table')
  table.className = 'studio-element-matrix'
  table.setAttribute('aria-label', '六元素反应矩阵')
  const header = table.createTHead().insertRow()
  const corner = document.createElement('th')
  corner.scope = 'col'
  corner.textContent = '先施加 ↓ / 后施加 →'
  header.append(corner)
  for (const element of elements) {
    const cell = document.createElement('th')
    cell.scope = 'col'
    cell.textContent = element
    header.append(cell)
  }
  const body = table.createTBody()
  elements.forEach((element, rowIndex) => {
    const row = body.insertRow()
    const label = document.createElement('th')
    label.scope = 'row'
    label.textContent = element
    row.append(label)
    elements.forEach((_, columnIndex) => {
      const cell = row.insertCell()
      const code = matrix[rowIndex * elements.length + columnIndex] ?? 0xff
      cell.textContent = code === 0xff ? '—' : reactionName(code)
      if (code !== 0xff) cell.dataset.reaction = String(code)
    })
  })
  section.append(title, note, table)
  return section
}

const CURVE_COLORS = [
  '#62e8dc', '#ffbc6e', '#9c8cff', '#ff7086', '#85d66f', '#63a9ff',
  '#ffc95c', '#db77ff', '#65d1a3', '#ff935b', '#b6e35c', '#72b7e8',
  '#f17fa5', '#a4aaff', '#e3aa62', '#56d5ed', '#c5e178', '#ee83d8',
] as const

function renderLineChart(
  points: readonly StudioProgressionPoint[],
  series: readonly { name: string; color: string; value: (point: StudioProgressionPoint) => number }[],
  label: string,
): HTMLElement {
  const panel = document.createElement('div')
  panel.className = 'studio-line-chart'
  panel.setAttribute('role', 'img')
  panel.setAttribute('aria-label', label)
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  svg.setAttribute('viewBox', '0 0 780 260')
  svg.setAttribute('preserveAspectRatio', 'none')
  svg.setAttribute('aria-hidden', 'true')
  const left = 44, right = 766, top = 14, bottom = 212
  const levels = points.map(point => point.level)
  const minimumLevel = Math.min(...levels)
  const maximumLevel = Math.max(...levels)
  for (let tick = 0; tick <= 4; tick++) {
    const y = top + (bottom - top) * tick / 4
    const line = svgElement('line')
    line.setAttribute('x1', String(left)); line.setAttribute('x2', String(right))
    line.setAttribute('y1', String(y)); line.setAttribute('y2', String(y))
    line.setAttribute('stroke', 'rgba(157,180,213,.14)')
    svg.append(line)
  }
  const addAxisLabel = (x: number, y: number, text: string, anchor: string): void => {
    const node = svgElement('text')
    node.setAttribute('x', String(x)); node.setAttribute('y', String(y))
    node.setAttribute('text-anchor', anchor); node.setAttribute('fill', '#8797b4')
    node.textContent = text
    svg.append(node)
  }
  addAxisLabel(left, 244, `L${minimumLevel}`, 'start')
  addAxisLabel((left + right) / 2, 244, '关卡 / 无尽层级', 'middle')
  addAxisLabel(right, 244, `L${maximumLevel}`, 'end')
  for (const item of series) {
    const values = points.map(point => item.value(point))
    const maximum = Math.max(1, ...values)
    const coordinates = points.flatMap((point, index) => {
      const value = values[index]!
      if (!Number.isFinite(value) || value <= 0) return []
      const x = left + ((point.level - minimumLevel) / Math.max(1, maximumLevel - minimumLevel)) * (right - left)
      const y = bottom - value / maximum * (bottom - top)
      return [{ point, value, x, y }]
    })
    if (coordinates.length === 0) continue
    const path = svgElement('path')
    path.setAttribute('d', coordinates.map((coordinate, index) => `${index === 0 ? 'M' : 'L'} ${coordinate.x.toFixed(2)} ${coordinate.y.toFixed(2)}`).join(' '))
    path.setAttribute('fill', 'none'); path.setAttribute('stroke', item.color); path.setAttribute('stroke-width', '1.7')
    path.setAttribute('vector-effect', 'non-scaling-stroke')
    const pathTitle = svgElement('title')
    pathTitle.textContent = `${item.name} · 峰值 ${maximum.toFixed(2)}`
    path.append(pathTitle)
    svg.append(path)
  }
  const legend = document.createElement('div')
  legend.className = 'studio-curve-legend'
  for (const item of series) {
    const key = document.createElement('span')
    key.style.setProperty('--series-color', item.color)
    key.textContent = item.name
    legend.append(key)
  }
  panel.append(svg, legend)
  return panel
}

function svgElement(name: string): SVGElement {
  return document.createElementNS('http://www.w3.org/2000/svg', name)
}

function formatCredits(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}K`
  return Math.round(value).toLocaleString()
}

export function runStudioBatch(
  config: StudioConfig,
  runButton: HTMLButtonElement,
  cancelButton: HTMLButtonElement,
  progress: HTMLElement,
  output: HTMLElement,
  notice: HTMLElement,
  wasmUrl: string,
  workerFactory: () => Worker = () => new Worker(
    new URL('./studio.worker.ts', import.meta.url),
    { type: 'module' },
  ),
): Promise<void> {
  runButton.disabled = true
  cancelButton.disabled = false
  output.replaceChildren()
  notice.textContent = ''
  progress.textContent = '正在启动确定性 Rust 仿真…'
  const runId = ++nextRunId
  const samples = new Array<StudioSample>(config.samples)
  const refreshEvery = Math.max(1, Math.ceil(config.samples / 25))

  const renderLiveResults = (): void => {
    const completedSamples = samples.filter((sample): sample is StudioSample => sample !== undefined)
    if (completedSamples.length === 0) return
    output.replaceChildren()
    renderResults(output, completedSamples, config)
  }

  return new Promise(resolve => {
    const workers: Worker[] = []
    const completedWorkers = new Set<number>()
    let completed = 0
    let finished = false
    const handleCancel = (): void => finish('cancelled')

    const finish = (outcome: 'complete' | 'cancelled' | 'error', error?: string): void => {
      if (finished) return
      finished = true
      cancelButton.removeEventListener('click', handleCancel)
      for (const worker of workers) worker.terminate()
      runButton.disabled = false
      cancelButton.disabled = true
      if (outcome === 'cancelled') {
        progress.textContent = `已取消 ${completed} / ${config.samples} 局仿真。`
        notice.textContent = ''
      } else if (outcome === 'error') {
        progress.textContent = '仿真已停止。'
        notice.textContent = error ?? '仿真工作线程发生错误。'
      } else if (completed !== config.samples || samples.some(sample => sample === undefined)) {
        progress.textContent = '仿真已停止。'
        notice.textContent = '仿真工作线程返回的样本不完整。'
      } else {
        try {
          renderLiveResults()
          progress.textContent = `已完成 ${completed} / ${config.samples} 局仿真。`
        } catch (renderError) {
          progress.textContent = '仿真已完成，但结果图表未能呈现。'
          notice.textContent = errorMessage(renderError)
        }
      }
      resolve()
    }

    cancelButton.addEventListener('click', handleCancel)
    const coarsePointer = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches
    const workerLimit = coarsePointer ? TOUCH_WORKER_LIMIT : WORKER_LIMIT
    const workerCount = Math.min(workerLimit, config.samples)

    try {
      for (let index = 0; index < workerCount; index++) workers.push(workerFactory())
    } catch (error) {
      finish('error', `无法启动仿真工作线程。${errorMessage(error)}`)
      return
    }

    workers.forEach((worker, workerIndex) => {
      worker.addEventListener('message', (event: MessageEvent<RunMessage>) => {
        if (finished) return
        const message = event.data
        if (!message || typeof message !== 'object') {
          finish('error', '仿真工作线程返回了无法识别的消息。')
          return
        }
        if (message.runId !== runId) return
        if (message.type === 'error') {
          finish('error', message.message ?? '仿真工作线程发生错误。')
          return
        }
        if (message.type === 'complete') {
          completedWorkers.add(workerIndex)
          if (completedWorkers.size === workers.length) finish('complete')
          return
        }
        if (message.type !== 'sample'
          || typeof message.index !== 'number'
          || !Number.isInteger(message.index)
          || message.index < 0
          || message.index >= samples.length
          || !message.sample) {
          finish('error', '仿真工作线程返回了不完整结果。')
          return
        }
        if (samples[message.index] !== undefined) {
          finish('error', `仿真工作线程重复返回第 ${message.index + 1} 局样本。`)
          return
        }
        samples[message.index] = message.sample
        completed++
        progress.textContent = `正在运行 Rust ${scenarioProgressLabel(config)}仿真 · ${completed} / ${config.samples} 局`
        if (completed % refreshEvery === 0 || completed === config.samples) {
          try {
            renderLiveResults()
          } catch (renderError) {
            finish('error', `实时图表渲染失败。${errorMessage(renderError)}`)
          }
        }
      })
      worker.addEventListener('error', event => {
        if (!finished) finish('error', event.message || '仿真工作线程载入失败。')
      })
      worker.addEventListener('messageerror', () => {
        if (!finished) finish('error', '仿真工作线程结果无法读取。')
      })
    })

    try {
      workers.forEach((worker, workerIndex) => worker.postMessage({
        runId,
        wasmUrl,
        workerIndex,
        workerCount,
        config,
      }))
    } catch (error) {
      finish('error', `无法向仿真工作线程发送任务。${errorMessage(error)}`)
    }
  })
}

function renderResults(root: HTMLElement, samples: readonly StudioSample[], config: StudioConfig): void {
  const summary = summarizeSamples(samples, config.squadSize)
  const cards = document.createElement('div')
  cards.className = 'studio-metrics'
  const values: Array<[string, string]> = [
    ['仿真场景', scenarioLabel(config)],
    ['通关率', `${((summary.clears / summary.completed) * 100).toFixed(1)}%`],
    ['飞行员存活率', `${((summary.pilotSurvivals / summary.completed) * 100).toFixed(1)}%`],
    ['通关耗时 P50', summary.clearMedian === null ? '—' : `${summary.clearMedian.toFixed(1)} 秒`],
    ['通关耗时 P95', summary.clearP95 === null ? '—' : `${summary.clearP95.toFixed(1)} 秒`],
    ['Boss 遭遇数', `${summary.bossEncounters} / ${summary.completed}`],
    ...(config.scenario === 'boss-encounter'
      ? [['目标 Boss 出场数', `${summary.targetBossEncounters} / ${summary.completed}`] as [string, string]]
      : []),
    ['击破敌人', summary.totalEliminations.toLocaleString()],
    ['哈希复核', summary.deterministic === null ? '未验证' : summary.deterministic ? '一致' : '不一致'],
  ]
  for (const [label, value] of values) {
    const metric = document.createElement('div')
    metric.className = 'studio-metric'
    const caption = document.createElement('span')
    caption.textContent = label
    const reading = document.createElement('strong')
    reading.textContent = value
    metric.append(caption, reading)
    cards.append(metric)
  }
  root.append(cards)

  if (config.scenario !== 'campaign') {
    const launchRow = document.createElement('div')
    launchRow.className = 'studio-launch-row'
    const launch = document.createElement('button')
    launch.type = 'button'
    launch.id = 'studioLaunchScenario'
    launch.className = 'launch'
    launch.textContent = config.scenario === 'custom-wave' ? '进入这次自定义波次' : '进入这场 Boss 试炼'
    launch.disabled = samples.length !== config.samples
    if (launch.disabled) launch.title = '所有仿真样本完成后即可进入试炼。'
    launch.addEventListener('click', () => {
      root.dispatchEvent(createStudioLaunchEvent(config))
    })
    const launchNote = document.createElement('span')
    launchNote.textContent = config.scenario === 'custom-wave'
      ? `沿用 ${config.enemyCount} 敌人、${config.virusRoster.length} 种病毒、阵型 ${config.formationIndex + 1} 与 ${config.squadSize} 艘舰队。`
      : `沿用 ${STUDIO_BOSSES[config.bossIndex]}、阶段 ${config.tier} 与 ${config.squadSize} 艘舰队。`
    launchRow.append(launch, launchNote)
    root.append(launchRow)
  }

  const durations = samples.map(sample => sample.clearSeconds).filter(value => value >= 0)
  const chart = document.createElement('div')
  chart.className = 'studio-chart'
  chart.setAttribute('role', 'img')
  chart.setAttribute('aria-label', `${scenarioLabel(config)}的通关耗时分布，每 15 秒一个区间`)
  const bins = Array.from({ length: 10 }, (_, index) => {
    const minimum = index * 15
    const maximum = minimum + 15
    const count = durations.filter(time => index === 9
      ? time >= minimum
      : time >= minimum && time < maximum).length
    return { minimum, maximum, count, openEnded: index === 9 }
  })
  const peak = Math.max(1, ...bins.map(bin => bin.count))
  for (const bin of bins) {
    const column = document.createElement('div')
    column.className = 'studio-chart-column'
    const bar = document.createElement('span')
    bar.style.height = `${Math.max(2, (bin.count / peak) * 100)}%`
    bar.title = bin.openEnded
      ? `${bin.minimum} 秒以上 · ${bin.count} 局通关`
      : `${bin.minimum}–${bin.maximum} 秒 · ${bin.count} 局通关`
    const label = document.createElement('small')
    label.textContent = bin.openEnded ? `${bin.minimum}秒以上` : `${bin.minimum}秒`
    column.append(bar, label)
    chart.append(column)
  }
  const chartHeading = document.createElement('h3')
  chartHeading.textContent = `通关耗时分布 · ${scenarioLabel(config)}`
  root.append(chartHeading, chart)

  const damageHeading = document.createElement('h3')
  damageHeading.textContent = '武器与僚机伤害占比'
  const damageDescription = document.createElement('p')
  damageDescription.className = 'studio-chart-note'
  damageDescription.textContent = '武器对照按种子轮换抽样，僚机按每局来源归属汇总；扇区按每局平均伤害计算。胜率与存活率采用设定的 Monte Carlo 样本数，测量时关闭主炮与暴走。'
  root.append(damageHeading, damageDescription, renderDamageShares(summary.weaponDamageShares, summary.teammateDamageShares))

  const pressureHeading = document.createElement('h3')
  pressureHeading.textContent = '战场压力变化'
  const pressureDescription = document.createElement('p')
  pressureDescription.className = 'studio-chart-note'
  pressureDescription.textContent = '来自运行中 Rust 样本的平均观测值。各曲线使用独立刻度，无刷怪导演的场景不显示导演张力。'
  root.append(pressureHeading, pressureDescription, renderPressureCurve(summary.pressureCurve))

  const hashes = document.createElement('details')
  const hashesHeading = document.createElement('summary')
  hashesHeading.textContent = 'Seed and deterministic state hashes'
  const hashList = document.createElement('ul')
  hashList.className = 'studio-hashes'
  for (const sample of samples.slice(0, 12)) {
    const item = document.createElement('li')
    item.textContent = `${sample.seed.toString(16).padStart(8, '0')} · ${sample.stateHash} · ${sample.clearSeconds < 0 ? 'incomplete' : `${sample.clearSeconds.toFixed(1)}s`}`
    hashList.append(item)
  }
  hashes.append(hashesHeading, hashList)
  root.append(hashes)
}

function renderDamageShares(
  weaponShares: readonly WeaponDamageShare[],
  teammateShares: readonly TeammateDamageShare[],
): HTMLElement {
  const chart = document.createElement('div')
  chart.className = 'studio-damage-chart'
  chart.style.cssText = 'display:flex;flex-wrap:wrap;align-items:center;gap:18px;padding:12px;border:1px solid var(--line);background:rgba(6,12,27,.72)'
  chart.setAttribute('role', 'img')
  chart.setAttribute('aria-label', '工作线程仿真样本中各副武器与僚机的平均实测伤害占比饼图')
  const sources = [
    ...weaponShares.map(share => ({
      label: STUDIO_WEAPONS[share.weaponIndex] ?? `Weapon ${share.weaponIndex + 1}`,
      averageDamage: share.averageDamage,
      sharePercent: share.sharePercent,
      observedSamples: share.observedSamples,
    })),
    ...teammateShares.map(share => ({
      label: `僚机 ${share.shipSlot}`,
      averageDamage: share.averageDamage,
      sharePercent: share.sharePercent,
      observedSamples: share.observedSamples,
    })),
  ]
  const colors = ['#62e8dc', '#ff7086', '#ffbc6e', '#9c8cff', '#7db5ff', '#f08fca', '#9be28b', '#f0dc70']
  const diameter = 220
  const radius = 100
  const center = diameter / 2
  const pie = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  pie.setAttribute('viewBox', `0 0 ${diameter} ${diameter}`)
  pie.setAttribute('width', String(diameter))
  pie.setAttribute('height', String(diameter))
  pie.setAttribute('aria-hidden', 'true')
  pie.style.cssText = 'display:block;width:min(220px,42vw);height:auto;flex:0 0 auto;filter:drop-shadow(0 0 18px rgba(98,232,220,.12))'
  const observed = sources.filter(source => source.averageDamage > 0)
  if (observed.length === 0) {
    const empty = document.createElementNS('http://www.w3.org/2000/svg', 'circle')
    empty.setAttribute('cx', String(center))
    empty.setAttribute('cy', String(center))
    empty.setAttribute('r', String(radius))
    empty.setAttribute('fill', 'rgba(124,145,181,.16)')
    pie.append(empty)
  } else if (observed.length === 1) {
    const onlySlice = document.createElementNS('http://www.w3.org/2000/svg', 'circle')
    onlySlice.setAttribute('cx', String(center))
    onlySlice.setAttribute('cy', String(center))
    onlySlice.setAttribute('r', String(radius))
    onlySlice.setAttribute('fill', colors[0]!)
    pie.append(onlySlice)
  } else {
    let angle = -Math.PI / 2
    for (const [index, source] of observed.entries()) {
      const nextAngle = angle + source.sharePercent / 100 * Math.PI * 2
      const startX = center + radius * Math.cos(angle)
      const startY = center + radius * Math.sin(angle)
      const endX = center + radius * Math.cos(nextAngle)
      const endY = center + radius * Math.sin(nextAngle)
      const largeArc = source.sharePercent > 50 ? 1 : 0
      const slice = document.createElementNS('http://www.w3.org/2000/svg', 'path')
      slice.setAttribute('d', `M ${center} ${center} L ${startX} ${startY} A ${radius} ${radius} 0 ${largeArc} 1 ${endX} ${endY} Z`)
      slice.setAttribute('fill', colors[index % colors.length]!)
      slice.setAttribute('stroke', '#050814')
      slice.setAttribute('stroke-width', '1.5')
      pie.append(slice)
      angle = nextAngle
    }
  }
  const legend = document.createElement('div')
  legend.className = 'studio-damage-legend'
  legend.style.cssText = 'display:grid;grid-template-columns:repeat(auto-fit,minmax(175px,1fr));gap:7px;flex:1 1 360px;max-height:340px;overflow:auto'
  for (const [index, source] of sources.entries()) {
    const row = document.createElement('div')
    row.className = 'studio-damage-row'
    row.style.cssText = 'display:grid;grid-template-columns:9px minmax(65px,1fr) auto;align-items:center;gap:7px;min-height:19px'
    const marker = document.createElement('i')
    marker.setAttribute('aria-hidden', 'true')
    marker.style.cssText = `width:8px;height:8px;border-radius:50%;background:${colors[index % colors.length]!};box-shadow:0 0 8px ${colors[index % colors.length]!}`
    const label = document.createElement('span')
    label.textContent = source.label
    label.style.cssText = 'overflow:hidden;color:#aebbd3;font:9px "DM Mono",monospace;text-overflow:ellipsis;white-space:nowrap'
    const value = document.createElement('strong')
    value.textContent = source.observedSamples === 0
      ? '该场景尚未解锁'
      : `${source.averageDamage.toFixed(1)} · ${source.sharePercent.toFixed(1)}% · ${source.observedSamples} 局`
    value.style.cssText = 'color:#8e9db9;font:8px "DM Mono",monospace;font-weight:400;text-align:right;white-space:nowrap'
    row.append(marker, label, value)
    legend.append(row)
  }
  chart.append(pie, legend)
  return chart
}

function renderPressureCurve(points: readonly PressureCurvePoint[]): HTMLElement {
  const chart = document.createElement('div')
  chart.className = 'studio-pressure-chart'
  chart.style.cssText = 'padding:12px;border:1px solid var(--line);background:rgba(6,12,27,.72)'
  chart.setAttribute('role', 'img')
  chart.setAttribute('aria-label', '仿真期间实测的存活病毒、敌方弹体、待出场敌人数量与导演张力')
  if (points.length === 0) {
    chart.textContent = '仿真工作线程未返回战场压力样本。'
    return chart
  }

  const svgNamespace = 'http://www.w3.org/2000/svg'
  const svg = document.createElementNS(svgNamespace, 'svg')
  svg.setAttribute('viewBox', '0 0 640 248')
  svg.setAttribute('preserveAspectRatio', 'none')
  svg.setAttribute('aria-hidden', 'true')
  svg.style.cssText = 'display:block;width:100%;height:220px;overflow:visible'
  const left = 44, right = 626, top = 24, bottom = 205
  const maximumTick = Math.max(1, points[points.length - 1]!.tick)
  const series: Array<{ label: string; color: string; value: (point: PressureCurvePoint) => number | null }> = [
    { label: '存活病毒', color: '#62e8dc', value: point => point.activeViruses },
    { label: '敌方弹体', color: '#ff7086', value: point => point.enemyOrbs },
    { label: '待出场敌人', color: '#ffbc6e', value: point => point.scheduledEnemies },
    { label: '导演张力', color: '#9c8cff', value: point => point.directorTensionPermille },
  ]
  const addLine = (x1: number, y1: number, x2: number, y2: number, color: string, width: number): void => {
    const line = document.createElementNS(svgNamespace, 'line')
    line.setAttribute('x1', String(x1)); line.setAttribute('y1', String(y1))
    line.setAttribute('x2', String(x2)); line.setAttribute('y2', String(y2))
    line.setAttribute('stroke', color); line.setAttribute('stroke-width', String(width))
    svg.append(line)
  }
  addLine(left, bottom, right, bottom, 'rgba(157,180,213,.4)', 1)
  addLine(left, top, left, bottom, 'rgba(157,180,213,.4)', 1)
  const xLabel = document.createElementNS(svgNamespace, 'text')
  xLabel.setAttribute('x', String(right)); xLabel.setAttribute('y', '237')
  xLabel.setAttribute('text-anchor', 'end'); xLabel.setAttribute('fill', '#9db4d5')
  xLabel.textContent = '仿真时间（秒）'
  svg.append(xLabel)

  const legend = document.createElement('div')
  legend.className = 'studio-pressure-legend'
  legend.style.cssText = 'display:flex;flex-wrap:wrap;gap:8px 15px;margin-top:6px'
  for (const item of series) {
    const values = points.flatMap(point => {
      const value = item.value(point)
      return value === null ? [] : [value]
    })
    if (values.length === 0) continue
    const maximum = Math.max(1, ...values)
    const coordinates = points.flatMap(point => {
      const value = item.value(point)
      if (value === null) return []
      const x = left + (point.tick / maximumTick) * (right - left)
      const y = bottom - (value / maximum) * (bottom - top)
      return [{ point, value, x, y }]
    })
    const path = document.createElementNS(svgNamespace, 'path')
    path.setAttribute('d', coordinates.map((coordinate, index) => `${index === 0 ? 'M' : 'L'} ${coordinate.x} ${coordinate.y}`).join(' '))
    path.setAttribute('fill', 'none'); path.setAttribute('stroke', item.color); path.setAttribute('stroke-width', '2.5')
    svg.append(path)
    for (const coordinate of coordinates) {
      const dot = document.createElementNS(svgNamespace, 'circle')
      dot.setAttribute('cx', String(coordinate.x)); dot.setAttribute('cy', String(coordinate.y)); dot.setAttribute('r', '2.5')
      dot.setAttribute('fill', item.color)
      const title = document.createElementNS(svgNamespace, 'title')
      title.textContent = `${item.label}：${coordinate.value.toFixed(1)}，仿真 ${(coordinate.point.tick / 60).toFixed(1)} 秒，来自 ${coordinate.point.activeSamples} 个有效样本`
      dot.append(title); svg.append(dot)
    }
    const key = document.createElement('span')
    key.className = 'studio-pressure-key'
    key.style.setProperty('--series-color', item.color)
    key.textContent = item.label
    key.style.cssText = `padding-left:9px;border-left:3px solid ${item.color};color:#9eacc5;font:8px "DM Mono",monospace`
    legend.append(key)
  }
  const timeLabels = document.createElement('div')
  timeLabels.className = 'studio-pressure-time-labels'
  timeLabels.textContent = `0 秒${maximumTick > 0 ? ` · ${(maximumTick / 60).toFixed(1)} 秒` : ''}`
  timeLabels.style.cssText = 'display:flex;justify-content:space-between;margin-top:8px;color:#687795;font:8px "DM Mono",monospace'
  chart.append(svg, legend, timeLabels)
  return chart
}

function scenarioLabel(config: StudioConfig): string {
  if (config.scenario === 'custom-wave') {
    const roster = config.virusRoster.map(index => STUDIO_VIRUSES[index]).join(', ')
    return `自定义波次 · 难度 ${config.tier} · ${config.enemyCount} 个敌人 · ${roster}`
  }
  if (config.scenario === 'boss-encounter') {
    return `Boss 战 · 难度 ${config.tier} · ${STUDIO_BOSSES[config.bossIndex]}`
  }
  return `战役第 ${config.level} 关`
}

function scenarioProgressLabel(config: StudioConfig): string {
  if (config.scenario === 'custom-wave') return '自定义波次'
  if (config.scenario === 'boss-encounter') return 'Boss 战'
  return '战役'
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}
