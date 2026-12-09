export interface LeaderboardEntry {
  id: string
  score: number
  level: number
  coins: number
  win: boolean
  weapon: string
  durationSec: number
  date: string
}

export interface DailyLeaderboardEntry extends LeaderboardEntry {
  challengeSeed: string
}

export type DailyChallengeSeed = number | bigint | string

const LEADERBOARD_KEY = 'star_sweep_web_leaderboard_v1'
const DAILY_LEADERBOARD_KEY_PREFIX = 'star_sweep_web_daily_leaderboard_v1_'
const MAX_ENTRIES = 12

export function computeRunScore(level: number, coins: number, bonus: number, kills: number, win: boolean): number {
  const base = level * 1200 + kills * 45 + coins + bonus
  return Math.max(0, Math.round(win ? base * 1.25 : base))
}

export function loadLeaderboard(): LeaderboardEntry[] {
  try {
    const raw = localStorage.getItem(LEADERBOARD_KEY)
    if (!raw) return []
    const parsed = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed
      .filter((item): item is LeaderboardEntry => Boolean(item && typeof item.score === 'number'))
      .sort((a, b) => b.score - a.score)
      .slice(0, MAX_ENTRIES)
  } catch {
    return []
  }
}

export function recordLeaderboard(entry: Omit<LeaderboardEntry, 'id' | 'date'>): LeaderboardEntry[] {
  const next: LeaderboardEntry = {
    ...entry,
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    date: new Date().toLocaleString('zh-CN', { hour12: false }),
  }
  const list = [next, ...loadLeaderboard()]
    .sort((a, b) => b.score - a.score)
    .slice(0, MAX_ENTRIES)
  try {
    localStorage.setItem(LEADERBOARD_KEY, JSON.stringify(list))
  } catch {
    // ignore storage errors
  }
  return list
}

export function clearLeaderboard(): void {
  try {
    localStorage.removeItem(LEADERBOARD_KEY)
  } catch {
    // ignore
  }
}

export function loadDailyLeaderboard(challengeSeed: DailyChallengeSeed): DailyLeaderboardEntry[] {
  const normalizedSeed = normalizeDailyChallengeSeed(challengeSeed)
  if (normalizedSeed === null) return []

  try {
    const raw = localStorage.getItem(dailyLeaderboardKey(normalizedSeed))
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed
      .filter((item): item is DailyLeaderboardEntry => isDailyLeaderboardEntry(item, normalizedSeed))
      .sort((a, b) => b.score - a.score)
      .slice(0, MAX_ENTRIES)
  } catch {
    return []
  }
}

export function recordDailyLeaderboard(
  entry: Omit<LeaderboardEntry, 'id' | 'date'>,
  challengeSeed: DailyChallengeSeed,
): DailyLeaderboardEntry[] {
  const normalizedSeed = normalizeDailyChallengeSeed(challengeSeed)
  if (normalizedSeed === null) return []

  const next: DailyLeaderboardEntry = {
    ...entry,
    challengeSeed: normalizedSeed,
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    date: new Date().toLocaleString('zh-CN', { hour12: false }),
  }
  const list = [next, ...loadDailyLeaderboard(normalizedSeed)]
    .sort((a, b) => b.score - a.score)
    .slice(0, MAX_ENTRIES)
  try {
    localStorage.setItem(dailyLeaderboardKey(normalizedSeed), JSON.stringify(list))
  } catch {
    // ignore storage errors
  }
  return list
}

export function clearDailyLeaderboard(challengeSeed: DailyChallengeSeed): void {
  const normalizedSeed = normalizeDailyChallengeSeed(challengeSeed)
  if (normalizedSeed === null) return

  try {
    localStorage.removeItem(dailyLeaderboardKey(normalizedSeed))
  } catch {
    // ignore storage errors
  }
}

function dailyLeaderboardKey(challengeSeed: string): string {
  return `${DAILY_LEADERBOARD_KEY_PREFIX}${challengeSeed}`
}

function normalizeDailyChallengeSeed(challengeSeed: DailyChallengeSeed): string | null {
  let seed: bigint
  try {
    if (typeof challengeSeed === 'bigint') {
      seed = challengeSeed
    } else if (typeof challengeSeed === 'number') {
      if (!Number.isSafeInteger(challengeSeed) || challengeSeed < 0) return null
      seed = BigInt(challengeSeed)
    } else {
      if (!/^\d+$/.test(challengeSeed)) return null
      seed = BigInt(challengeSeed)
    }
  } catch {
    return null
  }

  if (seed < 0n || seed > 0xffff_ffff_ffff_ffffn) return null
  return seed.toString()
}

function isDailyLeaderboardEntry(item: unknown, challengeSeed: string): item is DailyLeaderboardEntry {
  if (!item || typeof item !== 'object' || Array.isArray(item)) return false
  const entry = item as Partial<DailyLeaderboardEntry>
  return typeof entry.score === 'number' && entry.challengeSeed === challengeSeed
}
