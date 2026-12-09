import { describe, expect, it } from 'vitest'
import { localeFromPreference, translateText } from '../web/src/i18n'

describe('cockpit locale selection', () => {
  it('defaults to Chinese and accepts the persisted English preference', () => {
    expect(localeFromPreference(null)).toBe('zh-CN')
    expect(localeFromPreference('zh-CN')).toBe('zh-CN')
    expect(localeFromPreference('en')).toBe('en')
    expect(localeFromPreference('unsupported')).toBe('zh-CN')
  })

  it('translates cockpit navigation, hangar controls, and replay actions in both directions', () => {
    expect(translateText('出击作战', 'en')).toBe('Sortie')
    expect(translateText('Sortie', 'zh-CN')).toBe('出击作战')
    expect(translateText('静音', 'en')).toBe('Mute')
    expect(translateText('Mute', 'zh-CN')).toBe('静音')
    expect(translateText('作战模式', 'en')).toBe('Mode')
    expect(translateText('Mode', 'zh-CN')).toBe('作战模式')
    expect(translateText('播放录像', 'en')).toBe('Play replay')
    expect(translateText('Play replay', 'zh-CN')).toBe('播放录像')
    expect(translateText('10 艘战机 · 1 名人类 · 9 架 AI 僚机 · 自由猎杀', 'en'))
      .toBe('10 ships · 1 human · 9 AI wingmen · Free hunt')
  })

  it('leaves telemetry, user data, and unknown labels untouched', () => {
    expect(translateText('HP', 'en')).toBe('HP')
    expect(translateText('W01 · 弹射炮', 'en')).toBe('W01 · Energy Cannon')
    expect(translateText('Custom player label', 'zh-CN')).toBe('Custom player label')
    expect(translateText('unmapped-user-field', 'zh-CN')).toBe('unmapped-user-field')
  })
})
