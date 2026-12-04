// Review screen helpers: game search, scrub range, marker colours.
import type { EventChoice } from './bindings'

/** Series whose title (teams) or event matches `query`; events left empty are dropped. */
export function filterTree(events: EventChoice[], query: string): EventChoice[] {
  const q = query.trim().toLowerCase()
  if (!q) return events
  return events
    .map((e) => ({
      ...e,
      series: e.event.toLowerCase().includes(q) ? e.series : e.series.filter((s) => s.title.toLowerCase().includes(q)),
    }))
    .filter((e) => e.series.length > 0)
}

/** The scrub slider's range: ±60 s around the moment, inside the game. */
export function scrubRange(t: number, duration: number): [number, number] {
  return [Math.max(0, t - 60), Math.min(duration, t + 60)]
}

/** Marker colour for a tag severity (1–5, `lesson::severity`; 0 = no tags). */
export function severityClass(severity: number): string {
  if (severity <= 0) return 'sev-none'
  if (severity <= 2) return 'sev-low'
  if (severity <= 4) return 'sev-mid'
  return 'sev-high'
}
