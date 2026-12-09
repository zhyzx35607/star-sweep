import { describe, expect, it } from 'vitest'
import {
  countUnlockedAchievements,
  filterCareerAchievements,
  type CareerAchievementRow,
} from '../web/src/career-archive'

const entries: CareerAchievementRow[] = [
  { id: 0, category: '战役', title: '首航', description: '完成首次出击。', shardReward: 1, unlocked: true },
  { id: 1, category: '武器', title: '火力网', description: '使用全部副武器。', shardReward: 5, unlocked: false },
  { id: 2, category: '战役', title: '远征', description: '完成长期战役。', shardReward: 10, unlocked: true },
]

describe('career achievement archive', () => {
  it('counts unlocked bits in decimal saves without losing high bit positions', () => {
    expect(countUnlockedAchievements('5', 3)).toBe(2)
    expect(countUnlockedAchievements((1n << 59n).toString(), 60)).toBe(1)
  })

  it('treats malformed masks and invalid catalog sizes as locked', () => {
    expect(countUnlockedAchievements('invalid', 60)).toBe(0)
    expect(countUnlockedAchievements('-1', 60)).toBe(0)
    expect(countUnlockedAchievements('7', 61)).toBe(0)
  })

  it('filters the Rust catalog by authored category and unlock state', () => {
    expect(filterCareerAchievements(entries, '战役', 'all').map(entry => entry.id)).toEqual([0, 2])
    expect(filterCareerAchievements(entries, 'all', 'unlocked').map(entry => entry.id)).toEqual([0, 2])
    expect(filterCareerAchievements(entries, 'all', 'locked').map(entry => entry.id)).toEqual([1])
    expect(filterCareerAchievements(entries, '武器', 'unlocked')).toEqual([])
  })
})
