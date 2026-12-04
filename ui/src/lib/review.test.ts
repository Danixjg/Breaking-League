import { describe, expect, it } from 'vitest'
import type { EventChoice } from './bindings'
import { filterTree, scrubRange, severityClass } from './review'

const ref = (n: number) => ({ series_id: 's', game_id: `g${n}`, game_number: n, session: 1, valid: true })
const tree: EventChoice[] = [
  {
    event: 'LCS',
    series: [
      { series_id: 's1', title: 'Cloud9 vs Team Liquid', date: '2026-01-10', games: [{ game: ref(1), label: 'Game 1', winner: 'Cloud9' }] },
      { series_id: 's2', title: 'FlyQuest vs Dignitas', date: '2026-01-11', games: [] },
    ],
  },
  { event: 'MSI', series: [{ series_id: 's3', title: 'G2 vs T1', date: '2026-05-01', games: [] }] },
]

describe('filterTree', () => {
  it('keeps everything for an empty search', () => {
    expect(filterTree(tree, '  ')).toEqual(tree)
  })
  it('keeps series whose teams match, case-insensitively, and drops empty events', () => {
    const t = filterTree(tree, 'cloud9')
    expect(t.map((e) => e.event)).toEqual(['LCS'])
    expect(t[0].series.map((s) => s.series_id)).toEqual(['s1'])
  })
  it('matches the event name too', () => {
    expect(filterTree(tree, 'msi').map((e) => e.series.length)).toEqual([1])
  })
})

describe('scrubRange', () => {
  it('is ±60 s around the moment, inside the game', () => {
    expect(scrubRange(600, 1800)).toEqual([540, 660])
    expect(scrubRange(30, 1800)).toEqual([0, 90])
    expect(scrubRange(1790, 1800)).toEqual([1730, 1800])
  })
})

describe('severityClass', () => {
  it('maps severity (1–5, lesson::severity) to a marker colour class', () => {
    expect(severityClass(0)).toBe('sev-none')
    expect(severityClass(1)).toBe('sev-low')
    expect(severityClass(2)).toBe('sev-low')
    expect(severityClass(3)).toBe('sev-mid')
    expect(severityClass(4)).toBe('sev-mid')
    expect(severityClass(5)).toBe('sev-high')
  })
})
