/**
 * Button and heading text. Sentences about the game come from Rust templates
 * (crates/lesson/src/text.rs). Wording rule: "what pros did here", never "the
 * right answer".
 */
import type { MacroAction } from '../bindings'

const CHOICES: Record<MacroAction, string> = {
  Farm: 'Keep farming',
  Objective: 'Play for the objective',
  Fight: 'Take a fight',
  Poke: 'Poke',
  Rotate: 'Rotate',
  Vision: 'Set up vision',
}

export function choiceLabel(a: MacroAction): string {
  return CHOICES[a]
}

export const HEADINGS = {
  question: 'Your call',
  pros: 'What pros did here',
  actual: 'What happened',
  tags: 'What the review flagged',
  finished: 'Lesson complete',
} as const

/** "2 of 3 matched what happened" — never "correct". */
export function scoreLine(matched: number, questions: number): string {
  if (questions === 0) return 'No questions in this lesson.'
  return `${matched} of ${questions} matched what happened in the game.`
}
