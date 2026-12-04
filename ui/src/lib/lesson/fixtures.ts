/**
 * Invented lessons (no GRID data) for the video lab and tests, until the Review
 * and Predict crates feed real ones through the App's `lesson_build`.
 */
import type { Portrait } from '../video/types'
import type { GameEvent, Lesson, Objective, Step, Timeline } from '../bindings'

const game = { series_id: 'synthetic', game_id: 'synthetic-1', game_number: 1, session: 1, valid: true }

function portraits(focusAt: { x: number; y: number }): Portrait[] {
  const blue = ['Garen', 'Jinx', 'Ahri', 'LeeSin', 'Thresh']
  const red = ['KSante', 'Kaisa', 'Orianna', 'Vi', 'Nautilus']
  const spots = [
    [1800, 12500],
    [12000, 2000],
    [7000, 7200],
    [4200, 8800],
    [11800, 2400],
  ]
  return [
    ...blue.map((c, i): Portrait => ({
      player: `b${i + 1}`,
      champion: c,
      side: 'Blue',
      at: i === 1 ? focusAt : { x: spots[i][0], y: spots[i][1] },
      alive: true,
      stale: false,
      focus: i === 1,
    })),
    ...red.map((c, i): Portrait => ({
      player: `r${i + 1}`,
      champion: c,
      side: 'Red',
      at: { x: spots[i][0] + 900, y: spots[i][1] + 700 },
      alive: i !== 3,
      stale: i === 4,
      focus: false,
    })),
  ]
}

function step(t: number, leadIn: number): Step {
  const at = { x: 11500, y: 1900 }
  return {
    moment: {
      game,
      t,
      window: [Math.max(0, t - 45), t + 15],
      trigger: { Objective: { t, kind: { Dragon: 'Ocean' }, side: 'Red', player: 'r4', at: { x: 9800, y: 4400 } } },
      tags: [{ code: 'DIED_BEFORE_OBJECTIVE', side: 'Blue', players: ['b2'], detail: 'Ocean Dragon taken 18 s after Blue2 died, 3 of 5 alive.' }],
      focus: ['b2', 'r4'],
    },
    lead_in_s: leadIn,
    question: {
      prompt: `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')} · Red Herons take the Ocean Dragon. What would you do in the next minute?`,
      choices: ['Farm', 'Rotate', 'Objective', 'Fight'],
    },
    reveal: {
      actual: ['Farm', { x: 12500, y: 2600 }],
      predicted: {
        player: 'b2',
        t,
        probs: [
          ['Rotate', 0.62],
          ['Objective', 0.21],
          ['Farm', 0.12],
          ['Fight', 0.05],
        ],
        target: { x: 9800, y: 4400 },
      },
      tags: [{ code: 'DIED_BEFORE_OBJECTIVE', side: 'Blue', players: ['b2'], detail: 'Ocean Dragon taken 18 s after Blue2 died, 3 of 5 alive.' }],
      cards: [{ code: 'DIED_BEFORE_OBJECTIVE', title: 'Died before an objective', detail: 'Ocean Dragon taken 18 s after Blue2 died, 3 of 5 alive.' }],
      text: 'Pros in this spot rotated (62%). Next most often: played for the objective (21%). In this game, Blue2 kept farming. Ocean Dragon taken 18 s after Blue2 died, 3 of 5 alive.',
      focus_at: at,
      portraits: portraits(at),
    },
  }
}

/** A core-model `Timeline` with a few events, for the calibration candidates. */
export function labTimeline(): Timeline {
  const kill = (t: number): GameEvent => ({ Kill: { t, killer: 'r1', victim: 'b2', assists: [], at: null } })
  const obj = (t: number, kind: Objective): GameEvent => ({ Objective: { t, kind, side: 'Red', player: null, at: null } })
  return {
    game,
    frames: [],
    events: [kill(250), obj(400, 'Tower'), obj(420, { Dragon: 'Ocean' }), { Paused: { t: 1234 } }, { Resumed: { t: 1234 } }],
  }
}

/** One step at 0:08 with a 3 s lead-in: fits the 10 s end-to-end test clip. */
export function clipLesson(): Lesson {
  return { game, focus: 'b2', steps: [step(8, 3)] }
}

/** Three steps at realistic game times, for trying the flow on a real recording. */
export function gameLesson(): Lesson {
  return { game, focus: 'b2', steps: [step(300, 20), step(420, 20), step(905, 20)] }
}
