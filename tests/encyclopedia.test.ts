import { describe, expect, it } from 'vitest'
import { describeVirus, virusCatalog, virusOptions } from '../web/src/encyclopedia'

describe('live virus encyclopedia', () => {
  it('covers the complete stable Rust species order', () => {
    expect(virusCatalog).toHaveLength(21)
    expect(virusCatalog.map(([slug]) => slug)).toEqual([
      'normal', 'fast', 'mid', 'slow', 'tadpole', 'fan', 'spore', 'vampire', 'berserk',
      'explode', 'charger', 'magnet', 'reflector', 'frost', 'track', 'shield', 'ghost',
      'devourer', 'healer', 'split', 'summoner',
    ])
    expect(new Set(virusCatalog.map(([slug]) => slug)).size).toBe(21)
  })

  it('provides options whose numeric values match the Rust API species indices', () => {
    const options = virusOptions()
    expect(options).toHaveLength(21)
    expect(options[0]).toEqual({ value: '0', label: '01 · Normal', slug: 'normal' })
    expect(options[20]).toEqual({ value: '20', label: '21 · Summoner', slug: 'summoner' })
  })

  it('returns gameplay descriptions for known entries and a safe fallback', () => {
    expect(describeVirus(7)).toContain('Siphons vitality')
    expect(describeVirus(20)).toContain('reinforcements')
    expect(describeVirus(21)).toBe('Select one of the 21 simulation species.')
  })
})
