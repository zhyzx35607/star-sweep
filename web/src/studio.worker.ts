type StudioRunRequest = {
  runId: number
  wasmUrl: string
  workerIndex: number
  workerCount: number
  config: {
    scenario: 'campaign' | 'custom-wave' | 'boss-encounter'
    level: number
    squadSize: number
    weaponIndex: number
    samples: number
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
}

type StudioSample = {
  seed: number
  clearSeconds: number
  stateHash: string
  eliminations: number
  remainingViruses: number
  weaponIndex: number
  terminalTick: number
  weaponDamage: number[]
  weaponDamageComparison: Array<number | null> | null
  teammateDamage: number[]
  pressureSamples: Array<{
    tick: number
    activeViruses: number
    enemyOrbs: number
    scheduledEnemies: number
    directorTensionPermille: number | null
  }>
  bossEncountered: boolean
  pilotSurvived: boolean
  targetBossEncountered: boolean
  determinismMatches: boolean | null
}

type StudioWorkerMessage =
  | { type: 'sample'; runId: number; index: number; sample: StudioSample }
  | { type: 'error'; runId: number; message: string }
  | { type: 'complete'; runId: number }

type RustStudioSample = {
  free(): void
  seed(): number
  clear_seconds(): number
  state_hash(): string
  eliminations(): bigint
  remaining_viruses(): number
  weapon_index(): number
  terminal_tick(): number
  weapon_damage(weaponIndex: number): number
  teammate_damage(shipSlot: number): number
  pressure_samples(): Uint32Array
  boss_encountered(): boolean
  pilot_survived(): boolean
  target_boss_encountered(): boolean
}

type RustStudioModule = {
  default(): Promise<void>
  run_studio_scenario_configured_sample(
    seed: number,
    level: number,
    squadSize: number,
    weaponIndex: number,
    scenario: number,
    bossIndex: number,
    virusRoster: Uint8Array,
    enemyCount: number,
    tier: number,
    formationIndex: number,
    bossLineup: Uint8Array,
    relicLoadout: Uint8Array,
    aiPersonalities: Uint8Array,
  ): RustStudioSample
  studio_weapon_available(weaponIndex: number, level: number, scenario: number, bossIndex: number, tier: number): boolean
}

type WorkerScope = {
  addEventListener(type: 'message', listener: (event: MessageEvent<StudioRunRequest>) => void): void
  postMessage(message: StudioWorkerMessage): void
}

const scope = self as unknown as WorkerScope
let initializedUrl: string | null = null
let initializedModule: RustStudioModule | null = null

async function loadRuntime(wasmUrl: string): Promise<RustStudioModule> {
  if (initializedModule && initializedUrl === wasmUrl) return initializedModule
  const runtime = await import(/* @vite-ignore */ wasmUrl) as RustStudioModule
  await runtime.default()
  initializedUrl = wasmUrl
  initializedModule = runtime
  return runtime
}

function readSample(
  result: RustStudioSample,
  determinismMatches: boolean | null,
  weaponDamageComparison: Array<number | null> | null,
): StudioSample {
  return {
    seed: result.seed(),
    clearSeconds: result.clear_seconds(),
    stateHash: result.state_hash(),
    eliminations: Number(result.eliminations()),
    remainingViruses: result.remaining_viruses(),
    weaponIndex: result.weapon_index(),
    terminalTick: result.terminal_tick(),
    weaponDamage: Array.from({ length: 18 }, (_, weaponIndex) => result.weapon_damage(weaponIndex)),
    weaponDamageComparison,
    teammateDamage: Array.from({ length: 10 }, (_, shipSlot) => result.teammate_damage(shipSlot)),
    pressureSamples: readPressureSamples(result.pressure_samples()),
    bossEncountered: result.boss_encountered(),
    pilotSurvived: result.pilot_survived(),
    targetBossEncountered: result.target_boss_encountered(),
    determinismMatches,
  }
}

function readPressureSamples(data: Uint32Array): StudioSample['pressureSamples'] {
  const stride = 5
  if (data.length % stride !== 0) throw new Error('WASM Studio returned malformed pressure telemetry')
  const samples: StudioSample['pressureSamples'] = []
  for (let offset = 0; offset < data.length; offset += stride) {
    const tension = data[offset + 4]!
    samples.push({
      tick: data[offset]!,
      activeViruses: data[offset + 1]!,
      enemyOrbs: data[offset + 2]!,
      scheduledEnemies: data[offset + 3]!,
      directorTensionPermille: tension === 0xffff ? null : tension,
    })
  }
  return samples
}

scope.addEventListener('message', event => {
  void runBatch(event.data)
})

async function runBatch(request: StudioRunRequest): Promise<void> {
  try {
    const runtime = await loadRuntime(request.wasmUrl)
    for (
      let index = request.workerIndex;
      index < request.config.samples;
      index += request.workerCount
    ) {
      const seed = (request.config.seed + index) >>> 0
      const scenarioCode = ({ campaign: 0, 'custom-wave': 1, 'boss-encounter': 2 } as const)[request.config.scenario]
      const run = (weaponIndex = request.config.weaponIndex): RustStudioSample => runtime.run_studio_scenario_configured_sample(
        seed,
        request.config.level,
        request.config.squadSize,
        weaponIndex,
        scenarioCode,
        request.config.bossIndex,
        Uint8Array.from(request.config.virusRoster),
        request.config.enemyCount,
        request.config.tier,
        request.config.formationIndex,
        Uint8Array.from(request.config.bossLineup),
        Uint8Array.from(request.config.relicLoadout),
        Uint8Array.from(request.config.aiPersonalities),
      )
      const result = run()
      try {
        let determinismMatches: boolean | null = null
        if (index === 0) {
          const repeat = run()
          try {
            determinismMatches = result.state_hash() === repeat.state_hash()
              && result.clear_seconds() === repeat.clear_seconds()
              && result.eliminations() === repeat.eliminations()
              && result.target_boss_encountered() === repeat.target_boss_encountered()
          } finally {
            repeat.free()
          }
        }
        let weaponDamageComparison: Array<number | null> | null = null
        const availableWeapons = Array.from({ length: 18 }, (_, weaponIndex) => weaponIndex)
          .filter(weaponIndex => runtime.studio_weapon_available(
            weaponIndex,
            request.config.level,
            scenarioCode,
            request.config.bossIndex,
            request.config.tier,
          ))
        if (availableWeapons.length > 0) {
          const comparisonWeapon = availableWeapons[index % availableWeapons.length]!
          weaponDamageComparison = Array.from({ length: 18 }, () => null)
          if (comparisonWeapon === request.config.weaponIndex) {
            weaponDamageComparison[comparisonWeapon] = result.weapon_damage(comparisonWeapon)
          } else {
            const comparison = run(comparisonWeapon)
            try {
              weaponDamageComparison[comparisonWeapon] = comparison.weapon_damage(comparisonWeapon)
            } finally {
              comparison.free()
            }
          }
        }
        scope.postMessage({
          type: 'sample',
          runId: request.runId,
          index,
          sample: readSample(result, determinismMatches, weaponDamageComparison),
        })
      } finally {
        result.free()
      }
    }
    scope.postMessage({ type: 'complete', runId: request.runId })
  } catch (error) {
    scope.postMessage({
      type: 'error',
      runId: request.runId,
      message: error instanceof Error ? error.message : String(error),
    })
  }
}
