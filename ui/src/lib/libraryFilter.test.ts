import { describe, expect, it } from 'vitest'
import type { LibraryChampion, LibraryItem } from './bindings'
import { filterChampions, filterItems, groupItems, normalise } from './libraryFilter'

const champs: LibraryChampion[] = [
  { id: 'Ahri', name: 'Ahri', tags: ['Mage', 'Assassin'], roles: ['Mid'] },
  { id: 'KSante', name: "K'Sante", tags: ['Tank', 'Fighter'], roles: ['Top'] },
  { id: 'MonkeyKing', name: 'Wukong', tags: ['Fighter', 'Tank'], roles: ['Top', 'Jungle'] },
]
const items: LibraryItem[] = [
  { id: '3075', name: 'Thornmail', gold: 2450, group: 'Finished' },
  { id: '3047', name: 'Plated Steelcaps', gold: 1200, group: 'Boots' },
  { id: '1029', name: 'Cloth Armor', gold: 300, group: 'Component' },
]

describe('normalise', () => {
  it('ignores case, spaces and punctuation', () => {
    expect(normalise("K'Sante")).toBe('ksante')
    expect(normalise(' Dr. Mundo ')).toBe('drmundo')
  })
})

describe('filterChampions', () => {
  it('returns everything for an empty query', () => {
    expect(filterChampions(champs, '', null, null)).toHaveLength(3)
  })
  it('matches names without punctuation', () => {
    expect(filterChampions(champs, 'ksan', null, null).map((c) => c.id)).toEqual(['KSante'])
  })
  it('also matches the Data Dragon id (MonkeyKing)', () => {
    expect(filterChampions(champs, 'monkey', null, null).map((c) => c.id)).toEqual(['MonkeyKing'])
  })
  it('filters by class and by role', () => {
    expect(filterChampions(champs, '', 'Tank', null).map((c) => c.id)).toEqual(['KSante', 'MonkeyKing'])
    expect(filterChampions(champs, '', null, 'Jungle').map((c) => c.id)).toEqual(['MonkeyKing'])
    expect(filterChampions(champs, 'wu', 'Mage', null)).toEqual([])
  })
})

describe('filterItems / groupItems', () => {
  it('searches item names', () => {
    expect(filterItems(items, 'steel').map((i) => i.id)).toEqual(['3047'])
  })
  it('keeps the backend order inside labelled groups and drops empty groups', () => {
    const groups = groupItems(filterItems(items, 'o'))
    expect(groups.map((g) => g.label)).toEqual(['Finished items', 'Components'])
    expect(groups[0].items[0].name).toBe('Thornmail')
  })
})
