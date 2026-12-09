export type AchievementStateFilter = 'all' | 'unlocked' | 'locked'

export interface CareerAchievementRow {
  id: number
  category: string
  title: string
  description: string
  shardReward: number
  unlocked: boolean
}

export function countUnlockedAchievements(mask: string, count: number): number {
  if (!Number.isInteger(count) || count <= 0 || count > 60) return 0

  let bits: bigint
  try {
    bits = BigInt(mask)
  } catch {
    return 0
  }
  if (bits < 0n) return 0

  let unlocked = 0
  for (let id = 0; id < count; id++) {
    if ((bits & (1n << BigInt(id))) !== 0n) unlocked++
  }
  return unlocked
}

export function filterCareerAchievements(
  achievements: readonly CareerAchievementRow[],
  category: string,
  state: AchievementStateFilter,
): CareerAchievementRow[] {
  return achievements.filter(achievement =>
    (category === 'all' || achievement.category === category)
    && (state === 'all' || (state === 'unlocked') === achievement.unlocked),
  )
}
