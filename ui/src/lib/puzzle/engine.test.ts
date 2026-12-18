import { describe, expect, it } from 'vitest'
import { boundsFrom, drop, fromPx, lenPx, nudge, NUDGE, start, toPx, visibleEnemies, type Puzzle } from './engine'
import { DRAGON_SETUP } from './puzzles'

// A tiny puzzle: one blue piece, one red piece, two steps.
const P: Puzzle = {
  id: 't',
  title: 'Test',
  rating: 1000,
  toMove: 'Blue',
  clock: '10:00',
  objective: 'Dragon in 0:30',
  you: 'a',
  pieces: [
    { id: 'a', champion: 'Vi', name: 'Vi', role: 'JGL', side: 'Blue', at: { x: 1000, y: 1000 } },
    { id: 'b', champion: 'Ahri', name: 'Ahri', role: 'MID', side: 'Blue', at: { x: 9000, y: 9000 } },
    { id: 'e', champion: 'LeeSin', name: 'Lee Sin', role: 'JGL', side: 'Red', at: { x: 5000, y: 5000 } },
  ],
  lastSeen: { e: { x: 6000, y: 6000 } },
  steps: [
    {
      piece: 'a',
      prompt: 'Move Vi',
      target: { at: { x: 4000, y: 4000 }, r: 500 },
      ward: { x: 4200, y: 4200 },
      wrong: [{ at: { x: 1000, y: 3000 }, r: 500, reason: 'Too slow' }],
      miss: 'Try again',
      then: { e: { x: 4600, y: 4600 } },
    },
    {
      piece: 'b',
      prompt: 'Move Ahri',
      target: { at: { x: 4500, y: 3500 }, r: 500 },
      wrong: [],
      miss: 'Closer',
      then: {},
    },
  ],
  solution: 'Ward, then group.',
}

describe('puzzle run', () => {
  it('starts at the puzzle position with no mistakes', () => {
    const run = start(P)
    expect(run.step).toBe(0)
    expect(run.at.a).toEqual({ x: 1000, y: 1000 })
    expect(run.mistakes).toBe(0)
    expect(run.solved).toBe(false)
    expect(run.wards).toEqual([])
  })

  it('a wrong drop keeps the position, counts a mistake and gives the zone reason', () => {
    const run = start(P)
    const out = drop(P, run, 'a', { x: 1100, y: 3100 })
    expect(out.kind).toBe('wrong')
    if (out.kind !== 'wrong') return
    expect(out.reason).toBe('Too slow')
    expect(out.run.at.a).toEqual({ x: 1000, y: 1000 })
    expect(out.run.mistakes).toBe(1)
    expect(out.run.step).toBe(0)
  })

  it('a drop outside every zone uses the step miss text', () => {
    const out = drop(P, start(P), 'a', { x: 12000, y: 12000 })
    expect(out.kind === 'wrong' && out.reason).toBe('Try again')
  })

  it('a correct drop snaps to the target, places the ward and plays the reply', () => {
    const out = drop(P, start(P), 'a', { x: 4300, y: 3800 })
    expect(out.kind).toBe('correct')
    expect(out.run.at.a).toEqual({ x: 4000, y: 4000 })
    expect(out.run.at.e).toEqual({ x: 4600, y: 4600 })
    expect(out.run.wards).toEqual([{ x: 4200, y: 4200 }])
    expect(out.run.step).toBe(1)
    expect(out.run.solved).toBe(false)
  })

  it('moving a piece that is not to move is ignored', () => {
    const run = start(P)
    const out = drop(P, run, 'b', { x: 4500, y: 3500 })
    expect(out.kind).toBe('ignored')
    expect(out.run).toBe(run)
  })

  it('the last correct move solves the puzzle and later drops are ignored', () => {
    const one = drop(P, start(P), 'a', { x: 4000, y: 4000 }).run
    const wrong = drop(P, one, 'b', { x: 0, y: 0 }).run
    const two = drop(P, wrong, 'b', { x: 4500, y: 3500 })
    expect(two.kind).toBe('correct')
    expect(two.run.solved).toBe(true)
    expect(two.run.mistakes).toBe(1)
    expect(drop(P, two.run, 'a', { x: 0, y: 0 }).kind).toBe('ignored')
  })

  it('does not change the run it was given', () => {
    const run = start(P)
    drop(P, run, 'a', { x: 4000, y: 4000 })
    expect(run.at.a).toEqual({ x: 1000, y: 1000 })
    expect(run.step).toBe(0)
  })
})

describe('fog of war', () => {
  it('hides enemies outside every ally and ward sight radius', () => {
    expect(visibleEnemies(P, start(P))).toEqual([])
  })
  it('shows an enemy once a ward or ally sees it', () => {
    const run = drop(P, start(P), 'a', { x: 4000, y: 4000 }).run
    expect(visibleEnemies(P, run)).toEqual(['e'])
  })
})

describe('last seen', () => {
  it('starts from the puzzle and updates when an enemy is seen again', () => {
    const run = start(P)
    expect(run.seen).toEqual({ e: { x: 6000, y: 6000 } })
    const after = drop(P, run, 'a', { x: 4000, y: 4000 }).run
    expect(after.seen.e).toEqual({ x: 4600, y: 4600 })
  })
})

describe('map pixels', () => {
  // The backend's MapBounds::grid_seen(), as the puzzle_board command sends it.
  const rift = { min: { x: 0, y: -300 }, max: { x: 15000, y: 14700 } }

  it('puts the blue fountain corner bottom-left and round-trips', () => {
    expect(toPx({ x: 0, y: -300 }, 500, rift)).toEqual({ x: 0, y: 500 })
    expect(toPx({ x: 15000, y: 14700 }, 500, rift)).toEqual({ x: 500, y: 0 })
    const back = fromPx(toPx({ x: 9866, y: 4414 }, 640, rift), 640, rift)
    expect(back.x).toBeCloseTo(9866, 6)
    expect(back.y).toBeCloseTo(4414, 6)
  })

  it('follows the bounds it is given', () => {
    const small = { min: { x: 0, y: 0 }, max: { x: 1000, y: 1000 } }
    expect(toPx({ x: 500, y: 500 }, 100, small)).toEqual({ x: 50, y: 50 })
    expect(lenPx(1000, 100, small)).toBe(100)
  })

  it('reads bounds from the bindings and refuses missing numbers', () => {
    expect(boundsFrom(rift)).toEqual(rift)
    expect(boundsFrom({ min: { x: 0, y: null }, max: { x: 1, y: 1 } })).toBeNull()
    expect(boundsFrom({ min: { x: 5, y: 0 }, max: { x: 1, y: 1 } })).toBeNull()
  })
})

describe('keyboard moves', () => {
  it('arrows nudge in map directions, up is north', () => {
    const b = { min: { x: 0, y: -300 }, max: { x: 15000, y: 14700 } }
    const at = { x: 1000, y: 1000 }
    expect(nudge(at, 'ArrowRight', b)).toEqual({ x: 1000 + NUDGE, y: 1000 })
    expect(nudge(at, 'ArrowLeft', b)).toEqual({ x: 1000 - NUDGE, y: 1000 })
    expect(nudge(at, 'ArrowUp', b)).toEqual({ x: 1000, y: 1000 + NUDGE })
    expect(nudge(at, 'ArrowDown', b)).toEqual({ x: 1000, y: 1000 - NUDGE })
    expect(nudge(at, 'a', b)).toBeNull()
  })

  it('stops at the edge of the map', () => {
    const b = { min: { x: 0, y: -300 }, max: { x: 15000, y: 14700 } }
    expect(nudge({ x: 14900, y: 0 }, 'ArrowRight', b)).toEqual({ x: 15000, y: 0 })
    expect(nudge({ x: 100, y: -200 }, 'ArrowDown', b)).toEqual({ x: 100, y: -300 })
  })
})

describe('the dragon setup puzzle', () => {
  it('is solvable by dropping on each target in turn, with no mistakes', () => {
    let run = start(DRAGON_SETUP)
    for (const s of DRAGON_SETUP.steps) {
      const out = drop(DRAGON_SETUP, run, s.piece, s.target.at)
      expect(out.kind).toBe('correct')
      run = out.run
    }
    expect(run.solved).toBe(true)
    expect(run.mistakes).toBe(0)
  })

  it('gives a reason for every wrong zone, and no wrong zone overlaps its target', () => {
    for (const s of DRAGON_SETUP.steps) {
      for (const w of s.wrong) {
        expect(w.reason.length).toBeGreaterThan(0)
        const d = Math.hypot(w.at.x - s.target.at.x, w.at.y - s.target.at.y)
        expect(d).toBeGreaterThan(w.r + s.target.r)
      }
    }
  })

  it('starts with the enemy jungler hidden, and the first move reveals them', () => {
    const run = start(DRAGON_SETUP)
    expect(visibleEnemies(DRAGON_SETUP, run)).not.toContain('lee')
    const after = drop(DRAGON_SETUP, run, DRAGON_SETUP.steps[0].piece, DRAGON_SETUP.steps[0].target.at).run
    expect(visibleEnemies(DRAGON_SETUP, after)).toContain('lee')
  })

  it('has ten champions, five a side, one per role', () => {
    for (const side of ['Blue', 'Red'] as const) {
      const roles = DRAGON_SETUP.pieces.filter((p) => p.side === side).map((p) => p.role).sort()
      expect(roles).toEqual(['BOT', 'JGL', 'MID', 'SUP', 'TOP'])
    }
  })
})
