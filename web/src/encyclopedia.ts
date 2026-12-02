/** Stable species ordering mirrors starsweep_content::VirusId::ALL in the WASM API. */
export const virusCatalog = [
  ['normal', 'Normal', 'Baseline swarm unit'],
  ['fast', 'Fast', 'High-speed interceptor'],
  ['mid', 'Mid', 'Mid-range pressure unit'],
  ['slow', 'Slow', 'Armored heavy unit'],
  ['tadpole', 'Tadpole', 'Small split-stage unit'],
  ['fan', 'Fan', 'Radial projectile formation'],
  ['spore', 'Spore', 'Area denial and brood support'],
  ['vampire', 'Vampire', 'Siphons vitality to build a shield'],
  ['berserk', 'Berserk', 'Escalates while wounded'],
  ['explode', 'Explode', 'Telegraphed proximity detonation'],
  ['charger', 'Charger', 'Locks a lane before a high-speed dash'],
  ['magnet', 'Magnet', 'Pulls nearby ships toward its field'],
  ['reflector', 'Reflector', 'Returns incoming projectile pressure'],
  ['frost', 'Frost', 'Applies chill and brittle freeze'],
  ['track', 'Track', 'Tracks the pilot with guided movement'],
  ['shield', 'Shield', 'Protects nearby units with a barrier'],
  ['ghost', 'Ghost', 'Phases out during a warned dash'],
  ['devourer', 'Devourer', 'Consumes units to grow into a higher rank'],
  ['healer', 'Healer', 'Repairs nearby allies over time'],
  ['split', 'Split', 'Creates offspring when destroyed'],
  ['summoner', 'Summoner', 'Calls reinforcements into the arena'],
] as const

export function virusOptions(): { value: string; label: string; slug: string }[] {
  return virusCatalog.map(([slug, label], index) => ({
    value: String(index),
    label: `${String(index + 1).padStart(2, '0')} · ${label}`,
    slug,
  }))
}

export function populateVirusCatalog(select: HTMLSelectElement): void {
  select.replaceChildren(...virusOptions().map(({ value, label, slug }) => {
    const option = document.createElement('option')
    option.value = value
    option.textContent = label
    option.dataset.slug = slug
    return option
  }))
}

export function describeVirus(index: number): string {
  const entry = virusCatalog[index]
  return entry ? entry[2] : 'Select one of the 21 simulation species.'
}
