/**
 * Video ↔ game time on the frontend. The mapping (anchors, extrapolation, pauses)
 * is built in Rust (`VideoSync::segments`); this only evaluates it per frame.
 */
import type { Segment } from './types'

/** Game seconds shown at `videoS`, or null without anchors. */
export function videoToGame(segments: Segment[], videoS: number): number | null {
  const seg =
    segments.find((s) => (s.v_from === null || videoS >= s.v_from) && (s.v_to === null || videoS < s.v_to)) ??
    segments[segments.length - 1]
  if (!seg) return null
  return seg.g_ref + (videoS - seg.v_ref) * seg.slope
}

/** `m:ss`, with a minus sign before the game starts. */
export function clock(t: number): string {
  const sign = t < 0 ? '-' : ''
  const s = Math.floor(Math.abs(t))
  return `${sign}${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}
