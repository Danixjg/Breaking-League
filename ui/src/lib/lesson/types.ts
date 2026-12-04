/** Mirrors of crates/lesson and the core-model types it carries. */
import type { Portrait, Side, Vec2 } from '../video/types'

export type MacroAction = 'Farm' | 'Objective' | 'Fight' | 'Poke' | 'Rotate' | 'Vision'

export interface GameRef {
  series_id: string
  game_id: string
  game_number: number
  session: number
  valid: boolean
}

export interface Tag {
  code: string
  side: Side
  players: string[]
  detail: string
}

/** core-model `GameEvent` (externally tagged). Only the shape the UI reads. */
export type GameEvent = Record<string, { t: number } & Record<string, unknown>>

export interface Moment {
  game: GameRef
  t: number
  window: [number, number]
  trigger: GameEvent
  tags: Tag[]
  focus: string[]
}

export interface Prediction {
  player: string
  t: number
  probs: [MacroAction, number][]
  target: Vec2 | null
}

export interface Question {
  prompt: string
  choices: MacroAction[]
}

export interface TagCard {
  code: string
  title: string
  detail: string
}

export interface Reveal {
  actual: [MacroAction, Vec2 | null] | null
  predicted: Prediction | null
  tags: Tag[]
  cards: TagCard[]
  text: string
  focus_at: Vec2 | null
  portraits: Portrait[]
}

export interface Step {
  moment: Moment
  lead_in_s: number
  question: Question | null
  reveal: Reveal
}

export interface Lesson {
  game: GameRef
  focus: string
  steps: Step[]
}

export type Phase = 'Ready' | 'Playing' | 'Question' | 'Reveal' | 'Finished'

export interface LessonRun {
  /** Which lesson this progress belongs to (Lesson::id in Rust). */
  lesson_id: string
  step: number
  phase: Phase
  answers: (MacroAction | null)[]
  slow: boolean
}

export type RunEvent =
  | { kind: 'Start' }
  | { kind: 'ReachedPause' }
  | { kind: 'Answer'; choice: MacroAction }
  | { kind: 'Next' }
  | { kind: 'Back' }
  | { kind: 'Replay' }
  | { kind: 'Skip' }
  | { kind: 'ToggleSlow' }
  | { kind: 'Restart' }

export type Cue =
  | { cue: 'Play'; from_t: number; pause_at_t: number; speed: number }
  | { cue: 'SetSpeed'; speed: number }
  | { cue: 'ShowQuestion' }
  | { cue: 'ShowReveal' }
  | { cue: 'Finished' }

export interface Score {
  matched: number
  answered: number
  questions: number
  rewatch: number[]
}
