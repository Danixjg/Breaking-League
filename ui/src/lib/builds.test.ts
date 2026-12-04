import { describe, expect, it } from 'vitest'
import { buildSoFar, profileSegments, toggleEnemy } from './builds'

describe('toggleEnemy', () => {
  it('adds up to five enemies and removes one when clicked again', () => {
    let e: string[] = []
    for (const c of ['A', 'B', 'C', 'D', 'E', 'F']) e = toggleEnemy(e, c, 'Me')
    expect(e).toEqual(['A', 'B', 'C', 'D', 'E'])
    expect(toggleEnemy(e, 'C', 'Me')).toEqual(['A', 'B', 'D', 'E'])
  })
  it('never adds your own champion', () => {
    expect(toggleEnemy([], 'Me', 'Me')).toEqual([])
  })
})

describe('profileSegments', () => {
  it('splits the bar by threat count', () => {
    const s = profileSegments({ magic: 2, physical: 1, utility: 1, known: 4, bucket: 'Magic-heavy', traits: [] })
    expect(s.map((x) => [x.label, x.width])).toEqual([
      ['Magic', 50],
      ['Physical', 25],
      ['Utility', 25],
    ])
  })
  it('is empty with no known champions', () => {
    expect(profileSegments({ magic: 0, physical: 0, utility: 0, known: 0, bucket: 'Mixed', traits: [] })).toEqual([])
  })
})

describe('buildSoFar', () => {
  const slot = (champion: string | null) => ({ champion, name: champion, active: false, label: null })
  const side = (s: 'Blue' | 'Red', ours: boolean, picks: (string | null)[]) => ({ side: s, ours, bans: [], picks: picks.map(slot) })
  const view = { blue: side('Blue', true, ['KSante', 'Viego', null]), red: side('Red', false, ['Ahri', null]) }

  it('builds for our first pick into the enemy picks so far', () => {
    expect(buildSoFar(view, null)).toEqual({ mine: ['KSante', 'Viego'], champion: 'KSante', enemies: ['Ahri'] })
  })
  it('keeps the chosen champion while it is still ours', () => {
    expect(buildSoFar(view, 'Viego').champion).toBe('Viego')
    expect(buildSoFar(view, 'Jinx').champion).toBe('KSante')
  })
  it('works from red side and with no picks yet', () => {
    const red = { blue: side('Blue', false, ['Jinx']), red: side('Red', true, []) }
    expect(buildSoFar(red, null)).toEqual({ mine: [], champion: null, enemies: ['Jinx'] })
  })
})
