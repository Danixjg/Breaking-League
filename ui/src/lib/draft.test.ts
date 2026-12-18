import { describe, expect, it } from 'vitest'
import type { LibraryChampion, SeriesView, SideView } from './bindings'
import { liveBanner, lockedByGame, parsePool, poolText, seriesLabel, takenChampions } from './draft'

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

describe('liveBanner', () => {
  it('shows the client status until champ select starts', () => {
    expect(liveBanner({ state: 'NotRunning', message: 'League client not found.' }, false)).toEqual({
      tone: 'muted',
      text: 'League client not found.',
    })
    expect(liveBanner({ state: 'Idle', message: 'Waiting.' }, false).tone).toBe('muted')
    expect(liveBanner({ state: 'Error', message: 'HTTP 500' }, false)).toEqual({ tone: 'error', text: 'HTTP 500' })
  })
  it('says the view is read-only once champ select is shown', () => {
    expect(liveBanner({ state: 'InChampSelect', message: 'In champ select.' }, true)).toEqual({
      tone: 'ok',
      text: 'Live from the League client (read-only).',
    })
  })
})

describe('Fearless series', () => {
  const side = (champions: string[]): SideView => ({
    side: 'Blue',
    ours: true,
    bans: [],
    picks: champions.map((c) => ({ champion: c, name: c, active: false, label: null })),
  })
  const series = (over: Partial<SeriesView> = {}): SeriesView => ({
    game: 2,
    best_of: 3,
    fearless: 'Hard',
    wins: 1,
    losses: 0,
    locked: [
      { champion: 'Ahri', name: 'Ahri', game: 1, ours: true },
      { champion: 'KSante', name: "K'Sante", game: 1, ours: false },
    ],
    can_next: false,
    over: false,
    ...over,
  })

  it('counts champions locked by the series as taken', () => {
    const taken = takenChampions(side(['LeeSin']), side([]), series())
    expect([...taken].sort()).toEqual(['Ahri', 'KSante', 'LeeSin'])
    expect(takenChampions(side(['LeeSin']), side([]), null).size).toBe(1)
  })

  it('labels the series with game, length, rule and score', () => {
    expect(seriesLabel(series())).toBe('Game 2 of 3 · Fearless · 1–0')
    expect(seriesLabel(series({ fearless: 'Off', game: 1, wins: 0 }))).toBe('Game 1 of 3 · 0–0')
    expect(seriesLabel(series({ over: true, wins: 2, losses: 1, game: 4 }))).toBe('Series over · Fearless · 2–1')
  })

  it('groups locked champions by game, ours first', () => {
    const groups = lockedByGame(series({
      locked: [
        { champion: 'A', name: 'A', game: 1, ours: false },
        { champion: 'B', name: 'B', game: 1, ours: true },
        { champion: 'C', name: 'C', game: 2, ours: true },
      ],
    }).locked)
    expect(groups.map((g) => [g.game, g.ours.map((x) => x.champion), g.theirs.map((x) => x.champion)])).toEqual([
      [1, ['B'], ['A']],
      [2, ['C'], []],
    ])
  })
})
