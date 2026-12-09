import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  clearDailyLeaderboard,
  clearLeaderboard,
  computeRunScore,
  loadDailyLeaderboard,
  loadLeaderboard,
  recordDailyLeaderboard,
  recordLeaderboard,
} from '../web/src/leaderboard'

const KEY = 'star_sweep_web_leaderboard_v1'
const DAILY_KEY_PREFIX = 'star_sweep_web_daily_leaderboard_v1_'

function installStorage() {
  const values = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
  })
  return values
}

describe('leaderboard score calculation', () => {
  it.each([
    [1, 0, 0, 0, false, 1200],
    [3, 25, 100, 7, false, 4040],
    [3, 25, 100, 7, true, 5050],
    [0, 0, 0, 0, false, 0],
    [-1, 0, 0, 0, false, 0],
    [1, -100, 0, 0, false, 1100],
  ])('scores run inputs %j as %i', (level, coins, bonus, kills, win, score) => {
    expect(computeRunScore(level, coins, bonus, kills, win)).toBe(score)
  })

  it('rounds the victory multiplier to an integer', () => {
    expect(computeRunScore(1, 0, 1, 0, true)).toBe(1501)
  })

  it.each([
    [2, 10, 5, 3, false, 2550],
    [2, 10, 5, 3, true, 3188],
    [1, 1, 0, 0, true, 1501],
    [1, 0, 0, 0, false, 1200],
  ])('calculates score for level/coins/bonus/kills/win = %j as %i', (level, coins, bonus, kills, win, score) => {
    expect(computeRunScore(level, coins, bonus, kills, win)).toBe(score)
  })
})

describe('leaderboard storage', () => {
  beforeEach(() => {
    installStorage()
  })

  it('returns an empty list when no saved board exists', () => {
    expect(loadLeaderboard()).toEqual([])
  })

  it.each(['{broken', 'null', '42', '"text"'])('ignores invalid saved JSON %s', raw => {
    localStorage.setItem(KEY, raw)
    expect(loadLeaderboard()).toEqual([])
  })

  it('filters entries without numeric scores and orders valid entries descending', () => {
    localStorage.setItem(KEY, JSON.stringify([{ id: 'low', score: 2 }, { id: 'bad', score: '9' }, { id: 'high', score: 9 }]))
    expect(loadLeaderboard().map(entry => entry.id)).toEqual(['high', 'low'])
  })

  it('keeps equal-score entries in their original relative order', () => {
    localStorage.setItem(KEY, JSON.stringify([{ id: 'first', score: 10 }, { id: 'second', score: 10 }, { id: 'last', score: 9 }]))
    expect(loadLeaderboard().map(entry => entry.id)).toEqual(['first', 'second', 'last'])
  })

  it.each([null, {}, 'not-an-array', 17])('returns an empty list for non-array stored payload %j', payload => {
    localStorage.setItem(KEY, JSON.stringify(payload))
    expect(loadLeaderboard()).toEqual([])
  })

  it('handles storage reads that throw', () => {
    vi.stubGlobal('localStorage', { getItem: () => { throw new Error('blocked') }, setItem: () => undefined, removeItem: () => undefined })
    expect(loadLeaderboard()).toEqual([])
  })

  it('keeps the new run when its score ties the lowest stored score', () => {
    localStorage.setItem(KEY, JSON.stringify(Array.from({ length: 12 }, (_, index) => ({ id: `old-${index}`, score: index + 1 }))))
    const ranked = recordLeaderboard({ score: 1, level: 1, coins: 0, win: false, weapon: 'w1', durationSec: 1 })
    expect(ranked).toHaveLength(12)
    expect(ranked.at(-1)?.score).toBe(1)
    expect(ranked.at(-1)?.id).not.toBe('old-0')
  })

  it('keeps a new high score at the top and drops the former lowest score', () => {
    localStorage.setItem(KEY, JSON.stringify(Array.from({ length: 12 }, (_, index) => ({ id: `old-${index}`, score: index + 1 }))))
    const ranked = recordLeaderboard({ score: 100, level: 1, coins: 0, win: true, weapon: 'w18', durationSec: 42 })
    expect(ranked[0]).toMatchObject({ score: 100, weapon: 'w18', durationSec: 42 })
    expect(ranked.some(entry => entry.id === 'old-0')).toBe(false)
  })

  it('keeps only the twelve highest-scoring entries', () => {
    localStorage.setItem(KEY, JSON.stringify(Array.from({ length: 15 }, (_, score) => ({ id: `${score}`, score }))))
    expect(loadLeaderboard()).toHaveLength(12)
    expect(loadLeaderboard()[0].score).toBe(14)
    expect(loadLeaderboard().at(-1)?.score).toBe(3)
  })

  it('records new runs with generated identifiers and persists the ranked list', () => {
    vi.spyOn(Date, 'now').mockReturnValue(1234)
    vi.spyOn(Math, 'random').mockReturnValue(0.5)
    const entries = recordLeaderboard({ score: 50, level: 2, coins: 3, win: false, weapon: 'w1', durationSec: 20 })
    expect(entries[0]).toMatchObject({ id: expect.stringMatching(/^1234-/), score: 50, weapon: 'w1' })
    expect(JSON.parse(localStorage.getItem(KEY) ?? '[]')).toEqual(entries)
  })

  it('does not fail when writing storage throws', () => {
    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => { throw new Error('quota') },
      removeItem: () => { throw new Error('unavailable') },
    })
    expect(recordLeaderboard({ score: 1, level: 1, coins: 0, win: false, weapon: 'w1', durationSec: 1 })).toHaveLength(1)
    expect(() => clearLeaderboard()).not.toThrow()
  })

  it('clears the persisted board', () => {
    localStorage.setItem(KEY, '[]')
    clearLeaderboard()
    expect(localStorage.getItem(KEY)).toBeNull()
  })
})

describe('daily fixed-seed leaderboard storage', () => {
  beforeEach(() => {
    installStorage()
  })

  it('keeps boards isolated by normalized fixed seed', () => {
    const run = { score: 100, level: 2, coins: 3, win: false, weapon: 'w1', durationSec: 20 }
    recordDailyLeaderboard(run, 20261208)
    recordDailyLeaderboard({ ...run, score: 250 }, '20261209')

    expect(loadDailyLeaderboard(20261208n).map(entry => entry.score)).toEqual([100])
    expect(loadDailyLeaderboard('020261208').map(entry => entry.score)).toEqual([100])
    expect(loadDailyLeaderboard(20261209).map(entry => entry.score)).toEqual([250])
  })

  it('stores the canonical seed with ranked entries and keeps the twelve best runs', () => {
    const run = { level: 2, coins: 3, win: false, weapon: 'w1', durationSec: 20 }
    for (let score = 0; score < 15; score++) recordDailyLeaderboard({ ...run, score }, 20261208)

    const entries = loadDailyLeaderboard('20261208')
    expect(entries).toHaveLength(12)
    expect(entries[0]).toMatchObject({ challengeSeed: '20261208', score: 14 })
    expect(entries.at(-1)?.score).toBe(3)
    expect(JSON.parse(localStorage.getItem(`${DAILY_KEY_PREFIX}20261208`) ?? '[]')).toEqual(entries)
  })

  it('keeps the newest daily run when it ties the lowest score on a full board', () => {
    for (let score = 1; score <= 12; score++) {
      recordDailyLeaderboard({ level: 2, coins: 3, win: false, weapon: 'w1', durationSec: 20, score }, 20261208)
    }
    const entries = recordDailyLeaderboard(
      { level: 2, coins: 3, win: false, weapon: 'w2', durationSec: 20, score: 1 },
      20261208,
    )

    expect(entries).toHaveLength(12)
    expect(entries.at(-1)).toMatchObject({ score: 1, weapon: 'w2' })
  })

  it('ignores malformed daily payloads and entries saved under another seed', () => {
    localStorage.setItem(`${DAILY_KEY_PREFIX}20261208`, JSON.stringify([
      { id: 'valid', score: 9, challengeSeed: '20261208' },
      { id: 'wrong-seed', score: 99, challengeSeed: '20261209' },
      { id: 'bad-score', score: '10', challengeSeed: '20261208' },
    ]))
    expect(loadDailyLeaderboard(20261208)).toMatchObject([{ id: 'valid', score: 9 }])

    localStorage.setItem(`${DAILY_KEY_PREFIX}20261208`, '{broken')
    expect(loadDailyLeaderboard(20261208)).toEqual([])
  })

  it.each([-1, 1.5, Number.MAX_SAFE_INTEGER + 1, '1e3', '18446744073709551616'])('rejects invalid fixed seeds %j without writing', seed => {
    const run = { score: 10, level: 1, coins: 0, win: false, weapon: 'w1', durationSec: 1 }
    expect(recordDailyLeaderboard(run, seed)).toEqual([])
    expect(loadDailyLeaderboard(seed)).toEqual([])
    expect(localStorage.getItem(`${DAILY_KEY_PREFIX}1`)).toBeNull()
  })

  it('clears only the selected daily seed board and leaves the general board intact', () => {
    const run = { score: 10, level: 1, coins: 0, win: false, weapon: 'w1', durationSec: 1 }
    recordLeaderboard(run)
    recordDailyLeaderboard(run, 20261208)
    recordDailyLeaderboard({ ...run, score: 20 }, 20261209)

    clearDailyLeaderboard(20261208)
    expect(loadDailyLeaderboard(20261208)).toEqual([])
    expect(loadDailyLeaderboard(20261209).map(entry => entry.score)).toEqual([20])
    expect(loadLeaderboard().map(entry => entry.score)).toEqual([10])
  })

  it('returns the ranked board when browser storage writes fail', () => {
    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => { throw new Error('quota') },
      removeItem: () => { throw new Error('unavailable') },
    })
    const run = { score: 10, level: 1, coins: 0, win: false, weapon: 'w1', durationSec: 1 }
    expect(recordDailyLeaderboard(run, 20261208)).toMatchObject([{ score: 10, challengeSeed: '20261208' }])
    expect(() => clearDailyLeaderboard(20261208)).not.toThrow()
  })
})
