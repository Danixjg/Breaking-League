// "What would {team} do?" puzzles (specs/09-opponent-puzzles.md) come from the
// `scout_puzzles` command. Its bindings type has the engine's keys, but every
// number may be null (Rust's NaN), so check them once here, then play the
// result with the same engine as the hand-made puzzles.

import type { Puzzle as BoundPuzzle, Vec2 as MaybeVec2 } from '../bindings'
import type { Puzzle, Step, Vec2, WrongZone, Zone } from './engine'

function vec(v: MaybeVec2): Vec2 | null {
  return v.x === null || v.y === null ? null : { x: v.x, y: v.y }
}

function circle(c: { at: MaybeVec2; r: number | null }): Zone | null {
  const at = vec(c.at)
  return at === null || c.r === null ? null : { at, r: c.r }
}

function points(m: Partial<Record<string, MaybeVec2>>): Record<string, Vec2> | null {
  const out: Record<string, Vec2> = {}
  for (const [id, v] of Object.entries(m)) {
    const p = v && vec(v)
    if (!p) return null
    out[id] = p
  }
  return out
}

function all<T>(xs: (T | null)[]): T[] | null {
  return xs.every((x) => x !== null) ? (xs as T[]) : null
}

function step(s: BoundPuzzle['steps'][number]): Step | null {
  const target = circle(s.target)
  const wrong = all(
    s.wrong.map((w): WrongZone | null => {
      const z = circle(w)
      return z && { ...z, reason: w.reason }
    }),
  )
  const then = points(s.then)
  if (!target || !wrong || !then) return null
  return { piece: s.piece, prompt: s.prompt, target, wrong, miss: s.miss, then }
}

/** The engine's `Puzzle`, or null if any position or radius is missing. */
export function fromBindings(b: BoundPuzzle): Puzzle | null {
  const pieces = all(
    b.pieces.map((p) => {
      const at = vec(p.at)
      return at && { ...p, at }
    }),
  )
  const lastSeen = points(b.lastSeen)
  const steps = all(b.steps.map(step))
  if (!pieces || !lastSeen || !steps) return null
  return { ...b, pieces, lastSeen, steps }
}
