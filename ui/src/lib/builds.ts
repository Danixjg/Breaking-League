// Builds screen helpers (pure, tested).
import type { ProfileBar } from './bindings'

/** Add or remove an enemy champion; at most five, never your own champion. */
export function toggleEnemy(enemies: string[], id: string, me: string): string[] {
  if (enemies.includes(id)) return enemies.filter((e) => e !== id)
  if (id === me || enemies.length >= 5) return enemies
  return [...enemies, id]
}

export type Segment = { label: 'Magic' | 'Physical' | 'Utility'; count: number; width: number }

/** The damage-profile bar: one segment per non-zero class, widths in percent. */
export function profileSegments(bar: ProfileBar): Segment[] {
  const parts: Omit<Segment, 'width'>[] = [
    { label: 'Magic', count: bar.magic },
    { label: 'Physical', count: bar.physical },
    { label: 'Utility', count: bar.utility },
  ]
  const total = parts.reduce((n, p) => n + p.count, 0)
  if (total === 0) return []
  return parts.filter((p) => p.count > 0).map((p) => ({ ...p, width: Math.round((p.count / total) * 100) }))
}
