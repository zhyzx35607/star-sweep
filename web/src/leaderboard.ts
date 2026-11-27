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

const LEADERBOARD_KEY = 'star_sweep_web_leaderboard_v1'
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
  const list = [...loadLeaderboard(), next]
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
