// Scout screen helpers: filter from form fields, win rates, load status text.
import type { GamesStatus, ScoutFilter } from './bindings'

/** Blank fields are "no filter"; a reversed date range is swapped. */
export function scoutFilter(event: string, from: string, to: string): ScoutFilter {
  let [a, b] = [from || null, to || null]
  if (a && b && a > b) [a, b] = [b, a]
  return { event: event || null, from: a, to: b }
}

export function winRate(wins: number, known: number, total = known): string {
  if (!known) return 'N/A'
  const rate = `${Math.round((wins / known) * 100)}%`
  return known === total ? rate : `${rate} of ${known} known result${known === 1 ? '' : 's'}`
}

export function statusText(s: GamesStatus): string {
  switch (s.state) {
    case 'NoData':
      return 'No GRID data folder found. Set it in Settings.'
    case 'Loading':
      return 'Loading the pro games…'
    case 'Ready':
      return s.message ? `${s.games} games · ${s.message}` : `${s.games} games`
    case 'Failed':
      return `Could not read the games: ${s.message ?? 'unknown error'}`
  }
}
