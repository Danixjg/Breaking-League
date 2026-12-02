import { describe as suite, expect, it } from 'vitest'
import { describe, RIOT_NOTICE } from './appInfo'

suite('describe', () => {
  it('summarises the app and Data Dragon versions', () => {
    expect(describe({ version: '0.1.0', data_dragon: '16.23.1', champions: 173, rift_items: 221 })).toBe(
      'Breaking League 0.1.0 · Data Dragon 16.23.1 · 173 champions · 221 items',
    )
  })
})

suite('RIOT_NOTICE', () => {
  it('carries the wording Riot requires', () => {
    expect(RIOT_NOTICE).toContain("isn't endorsed by Riot Games")
    expect(RIOT_NOTICE).toContain('registered trademarks of Riot Games, Inc.')
  })
})
