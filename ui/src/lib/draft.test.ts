import { describe, expect, it } from 'vitest'
import type { LibraryChampion, SideView } from './bindings'
import { parsePool, poolText, takenChampions } from './draft'

const champs: LibraryChampion[] = [
  { id: 'Ahri', name: 'Ahri', tags: [], roles: [] },
  { id: 'KSante', name: "K'Sante", tags: [], roles: [] },
  { id: 'MonkeyKing', name: 'Wukong', tags: [], roles: [] },
  { id: 'LeeSin', name: 'Lee Sin', tags: [], roles: [] },
]

describe('parsePool', () => {
  it('resolves comma-separated names and ids, ignoring punctuation and case', () => {
    expect(parsePool("ksante, wukong , Lee Sin", champs)).toEqual({ ids: ['KSante', 'MonkeyKing', 'LeeSin'], unknown: [] })
    expect(parsePool('MonkeyKing', champs).ids).toEqual(['MonkeyKing'])
  })
  it('reports names it cannot resolve and drops duplicates', () => {
    expect(parsePool('Ahri, Nope, ahri', champs)).toEqual({ ids: ['Ahri'], unknown: ['Nope'] })
  })
  it('treats an empty field as an open pool', () => {
    expect(parsePool('  ,  ', champs)).toEqual({ ids: [], unknown: [] })
  })
})

describe('poolText', () => {
  it('shows names for ids, or an empty string for an open pool', () => {
    expect(poolText(['KSante', 'MonkeyKing'], champs)).toBe("K'Sante, Wukong")
    expect(poolText(null, champs)).toBe('')
  })
})

describe('takenChampions', () => {
  it('collects every picked or banned champion from both sides', () => {
    const slot = (champion: string | null) => ({ champion, name: champion, active: false, label: null })
    const side = (bans: (string | null)[], picks: (string | null)[]): SideView => ({
      side: 'Blue',
      ours: true,
      bans: bans.map(slot),
      picks: picks.map(slot),
    })
    const taken = takenChampions(side(['Ahri', null], [null]), side([], ['KSante']))
    expect([...taken].sort()).toEqual(['Ahri', 'KSante'])
  })
})
