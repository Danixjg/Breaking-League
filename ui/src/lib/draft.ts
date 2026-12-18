// Pure helpers for the Draft screen.
import type { LcuStatus, LibraryChampion, LockedView, SeriesView, SideView } from './bindings'
import { normalise } from './libraryFilter'

/** "K'Sante, wukong" → champion ids; names that don't resolve are reported. */
export function parsePool(text: string, champions: LibraryChampion[]): { ids: string[]; unknown: string[] } {
  const byKey = new Map<string, string>()
  for (const c of champions) {
    byKey.set(normalise(c.name), c.id)
    byKey.set(normalise(c.id), c.id)
  }
  const ids: string[] = []
  const unknown: string[] = []
  for (const raw of text.split(',')) {
    const name = raw.trim()
    if (name === '') continue
    const id = byKey.get(normalise(name))
    if (id === undefined) unknown.push(name)
    else if (!ids.includes(id)) ids.push(id)
  }
  return { ids, unknown }
}

export function poolText(pool: string[] | null, champions: LibraryChampion[]): string {
  if (!pool) return ''
  const names = new Map(champions.map((c) => [c.id, c.name]))
  return pool.map((id) => names.get(id) ?? id).join(', ')
}

/** Champions already picked or banned (greyed out in the picker). */
export function takenChampions(blue: SideView, red: SideView, series: SeriesView | null = null): Set<string> {
  const out = new Set<string>()
  for (const side of [blue, red])
    for (const slot of [...side.bans, ...side.picks]) if (slot.champion) out.add(slot.champion)
  for (const l of series?.locked ?? []) out.add(l.champion)
  return out
}

/** "Game 2 of 3 · Fearless · 1–0", or "Series over · …" once decided. */
export function seriesLabel(s: SeriesView): string {
  const head = s.over ? 'Series over' : `Game ${s.game} of ${s.best_of}`
  return [head, ...(s.fearless === 'Hard' ? ['Fearless'] : []), `${s.wins}–${s.losses}`].join(' · ')
}

export type LockedGame = { game: number; ours: LockedView[]; theirs: LockedView[] }

/** Locked champions grouped by the game they were played in. */
export function lockedByGame(locked: LockedView[]): LockedGame[] {
  const out: LockedGame[] = []
  for (const l of locked) {
    let g = out.find((x) => x.game === l.game)
    if (!g) out.push((g = { game: l.game, ours: [], theirs: [] }))
    ;(l.ours ? g.ours : g.theirs).push(l)
  }
  return out.sort((a, b) => a.game - b.game)
}

/** The one-line banner above Live mode. */
export function liveBanner(status: LcuStatus, hasView: boolean): { tone: 'ok' | 'muted' | 'error'; text: string } {
  if (hasView) return { tone: 'ok', text: 'Live from the League client (read-only).' }
  return { tone: status.state === 'Error' ? 'error' : 'muted', text: status.message }
}
