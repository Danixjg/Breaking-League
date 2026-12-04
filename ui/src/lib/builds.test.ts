import { describe, expect, it } from 'vitest'
import { profileSegments, toggleEnemy } from './builds'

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
