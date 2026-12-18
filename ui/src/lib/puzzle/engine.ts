// Macro puzzles, chess-puzzle style: the player drags a champion on the
// Summoner's Rift minimap. A wrong drop puts the piece back where it was; a
// right one keeps it there, and the other champions answer, until the last step.
// Pure functions: the screen holds a `Run` and replaces it after every drop.

/** Map units, as GRID and the rest of the app use them (blue fountain bottom-left). */
export interface Vec2 {
  x: number
  y: number
}

export type Side = 'Blue' | 'Red'
export type RoleTag = 'TOP' | 'JGL' | 'MID' | 'BOT' | 'SUP'

export interface Piece {
  id: string
  /** Data Dragon champion id, for <Icon>. */
  champion: string
  /** Display name. */
  name: string
  role: RoleTag
  side: Side
  at: Vec2
}

/** A circle on the map. */
export interface Zone {
  at: Vec2
  r: number
}

/** A tempting wrong answer, with the short reason it fails. */
export interface WrongZone extends Zone {
  reason: string
}

export interface Step {
  /** The piece the player moves. */
  piece: string
  /** A few words: "Vi: get vision on dragon". */
  prompt: string
  /** Dropping inside this circle is correct; the piece snaps to its centre. */
  target: Zone
  /** Checked in order after the target. */
  wrong: WrongZone[]
  /** Reason for a drop outside every zone. */
  miss: string
  /** Where the other champions go after a correct move. */
  then: Record<string, Vec2>
  /** A ward placed by the correct move. */
  ward?: Vec2
}

export interface Puzzle {
  id: string
  title: string
  /** Difficulty; null for a puzzle that isn't rated yet. */
  rating: number | null
  toMove: Side
  clock: string
  /** "Dragon in 0:45". */
  objective: string
  /** The piece the player is ("You"). */
  you: string
  pieces: Piece[]
  /** Enemies out of vision at the start, and where they were last seen. */
  lastSeen: Record<string, Vec2>
  steps: Step[]
  /** One line shown once solved. */
  solution: string
}

export interface Run {
  /** Index of the step to play. */
  step: number
  at: Record<string, Vec2>
  wards: Vec2[]
  mistakes: number
  solved: boolean
  /** Where the side to move last saw each enemy (drawn as a ghost while hidden). */
  seen: Record<string, Vec2>
}

export type Outcome =
  | { kind: 'correct'; run: Run }
  | { kind: 'wrong'; reason: string; run: Run }
  | { kind: 'ignored'; run: Run }

/** How far a champion and a ward see, in map units. */
export const CHAMPION_SIGHT = 1350
export const WARD_SIGHT = 1100

const inside = (p: Vec2, z: Zone) => Math.hypot(p.x - z.at.x, p.y - z.at.y) <= z.r

export function start(p: Puzzle): Run {
  return {
    step: 0,
    at: Object.fromEntries(p.pieces.map((pc) => [pc.id, { ...pc.at }])),
    wards: [],
    mistakes: 0,
    solved: false,
    seen: Object.fromEntries(Object.entries(p.lastSeen).map(([id, v]) => [id, { ...v }])),
  }
}

/** The player dropped `piece` at `at` (map units). */
export function drop(p: Puzzle, run: Run, piece: string, at: Vec2): Outcome {
  const step = p.steps[run.step]
  if (run.solved || !step || piece !== step.piece) return { kind: 'ignored', run }
  if (inside(at, step.target)) {
    const next: Run = {
      step: run.step + 1,
      at: { ...run.at, ...step.then, [piece]: { ...step.target.at } },
      wards: step.ward ? [...run.wards, { ...step.ward }] : run.wards,
      mistakes: run.mistakes,
      solved: run.step + 1 >= p.steps.length,
      seen: { ...run.seen },
    }
    for (const id of visibleEnemies(p, next)) next.seen[id] = { ...next.at[id] }
    return { kind: 'correct', run: next }
  }
  const reason = step.wrong.find((w) => inside(at, w))?.reason ?? step.miss
  return { kind: 'wrong', reason, run: { ...run, mistakes: run.mistakes + 1 } }
}

/** Ids of the enemy champions the side to move can see. */
export function visibleEnemies(p: Puzzle, run: Run): string[] {
  const eyes: Zone[] = [
    ...p.pieces.filter((pc) => pc.side === p.toMove).map((pc) => ({ at: run.at[pc.id], r: CHAMPION_SIGHT })),
    ...run.wards.map((w) => ({ at: w, r: WARD_SIGHT })),
  ]
  return p.pieces.filter((pc) => pc.side !== p.toMove && eyes.some((e) => inside(run.at[pc.id], e))).map((pc) => pc.id)
}

/**
 * The map area the minimap image covers, in map units. It comes from the backend
 * (`puzzle_board`, i.e. `video::geometry::MapBounds::grid_seen`), the same bounds
 * the Review screen's overlays use, so the app has one definition of them.
 */
export interface Bounds {
  min: Vec2
  max: Vec2
}

/** A `Vec2` from the bindings: Rust's NaN arrives as null. */
export type MaybeVec2 = { x: number | null; y: number | null }

/** `MapBounds` from the bindings (numbers may be null there), or null if unusable. */
export function boundsFrom(b: { min: MaybeVec2; max: MaybeVec2 }): Bounds | null {
  const { min, max } = b
  if (min.x === null || min.y === null || max.x === null || max.y === null) return null
  if (!(max.x > min.x && max.y > min.y)) return null
  return { min: { x: min.x, y: min.y }, max: { x: max.x, y: max.y } }
}

/** Map units → pixels on a square minimap of `size` px (y grows downwards). */
export function toPx(v: Vec2, size: number, b: Bounds): Vec2 {
  return {
    x: ((v.x - b.min.x) / (b.max.x - b.min.x)) * size,
    y: ((b.max.y - v.y) / (b.max.y - b.min.y)) * size,
  }
}

/** Pixels on the minimap → map units. */
export function fromPx(v: Vec2, size: number, b: Bounds): Vec2 {
  return {
    x: b.min.x + (v.x / size) * (b.max.x - b.min.x),
    y: b.max.y - (v.y / size) * (b.max.y - b.min.y),
  }
}

/** A map distance in pixels on a `size` px minimap. */
export const lenPx = (units: number, size: number, b: Bounds) => (units / (b.max.x - b.min.x)) * size

/** How far one arrow key moves a piece, in map units. */
export const NUDGE = 250

/** Map direction of each arrow key (up is north). */
const ARROWS: Record<string, { dx: number; dy: number }> = {
  ArrowRight: { dx: 1, dy: 0 },
  ArrowLeft: { dx: -1, dy: 0 },
  ArrowUp: { dx: 0, dy: 1 },
  ArrowDown: { dx: 0, dy: -1 },
}

/** "Vi, 2 east and 1 north of start": where a keyboard move has taken a piece, in NUDGE steps. */
export function offsetText(name: string, from: Vec2, to: Vec2): string {
  const dx = Math.round((to.x - from.x) / NUDGE)
  const dy = Math.round((to.y - from.y) / NUDGE)
  const parts = [
    ...(dx ? [`${Math.abs(dx)} ${dx > 0 ? 'east' : 'west'}`] : []),
    ...(dy ? [`${Math.abs(dy)} ${dy > 0 ? 'north' : 'south'}`] : []),
  ]
  return parts.length ? `${name}, ${parts.join(' and ')} of start` : `${name}, back at the start`
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))

/** Keyboard play: where an arrow key moves a piece, kept on the map; null for other keys. */
export function nudge(at: Vec2, key: string, b: Bounds): Vec2 | null {
  const a = ARROWS[key]
  if (!a) return null
  return { x: clamp(at.x + a.dx * NUDGE, b.min.x, b.max.x), y: clamp(at.y + a.dy * NUDGE, b.min.y, b.max.y) }
}
