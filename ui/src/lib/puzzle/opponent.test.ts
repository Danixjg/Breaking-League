import { describe, expect, it } from 'vitest'
import type { Puzzle as BoundPuzzle } from '../bindings'
import { start } from './engine'
import { fromBindings } from './opponent'

// What `scout_puzzles` returns (numbers are nullable in the bindings).
const bound = (): BoundPuzzle => ({
  id: 'g1-dragon-780',
  title: 'T1: Dragon setup',
  rating: null,
  toMove: 'Blue',
  clock: '13:00',
  objective: 'Dragon taken in 1:30',
  you: 'bJungle',
  pieces: [
    { id: 'bJungle', champion: 'LeeSin', name: 'Lee Sin', role: 'JGL', side: 'Blue', at: { x: 4000, y: 9000 } },
    { id: 'rJungle', champion: 'Vi', name: 'Vi', role: 'JGL', side: 'Red', at: { x: 10000, y: 5000 } },
  ],
  lastSeen: { rJungle: { x: 10000, y: 5000 } },
  steps: [
    {
      piece: 'bJungle',
      prompt: "Lee Sin: where does T1's jungler go?",
      target: { at: { x: 9800, y: 4400 }, r: 1200 },
      wrong: [{ at: { x: 3000, y: 12000 }, r: 900, reason: "T1's jungler went to the bottom river, not top lane." }],
      miss: "Not where T1's jungler went. Think about the Dragon.",
      then: { rJungle: { x: 10500, y: 4500 } },
    },
  ],
  solution: 'T1 took the Dragon at 14:30; T1 had 3 players near the pit.',
})

describe('fromBindings', () => {
  it('turns a scouted puzzle into one the engine plays, unrated', () => {
    const p = fromBindings(bound())
    expect(p).not.toBeNull()
    expect(p!.rating).toBeNull()
    expect(p!.pieces[0]).toEqual(bound().pieces[0])
    expect(p!.steps[0].target).toEqual({ at: { x: 9800, y: 4400 }, r: 1200 })
    expect(p!.steps[0].wrong[0].r).toBe(900)
    expect(p!.steps[0].then).toEqual({ rJungle: { x: 10500, y: 4500 } })
    expect(p!.lastSeen).toEqual({ rJungle: { x: 10000, y: 5000 } })
    // The engine can start it.
    expect(start(p!).at.bJungle).toEqual({ x: 4000, y: 9000 })
  })

  it('keeps a rating when there is one', () => {
    expect(fromBindings({ ...bound(), rating: 1450 })!.rating).toBe(1450)
  })

  it('refuses a puzzle with any missing number (NaN in Rust)', () => {
    const cases: ((b: BoundPuzzle) => void)[] = [
      (b) => (b.pieces[1].at.x = null),
      (b) => (b.lastSeen.rJungle.y = null),
      (b) => (b.steps[0].target.r = null),
      (b) => (b.steps[0].target.at.y = null),
      (b) => (b.steps[0].wrong[0].at.x = null),
      (b) => (b.steps[0].wrong[0].r = null),
      (b) => (b.steps[0].then.rJungle.x = null),
    ]
    for (const spoil of cases) {
      const b = bound()
      spoil(b)
      expect(fromBindings(b)).toBeNull()
    }
  })
})
