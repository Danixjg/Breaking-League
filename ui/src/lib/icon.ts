// Pure helpers behind <Icon>: sprite-sheet CSS, frames, fallbacks.
import type { IconIndex, Sprite } from './bindings'

export type IconKind = 'champion' | 'item'

/** A sprite sheet ready to draw: asset-protocol URL plus its real pixel size. */
export interface SheetUrl {
  url: string
  width: number
  height: number
}

/** Champions get a 2 px team-coloured ring, items a 1 px gold frame. */
export function frameWidth(kind: IconKind): number {
  return kind === 'champion' ? 2 : 1
}

/** Portraits of 64 px and up use the 120×120 square instead of the 48 px sprite. */
export function useSquare(kind: IconKind, size: number): boolean {
  return kind === 'champion' && size >= 64
}

const px = (n: number) => `${Math.round(n * 100) / 100}px`
const cssUrl = (url: string) => `url("${url.replace(/["\\]/g, (c) => `\\${c}`)}")`

/**
 * Inline style for the inner box of an icon of outer `size` px with a `border` px
 * frame: the sheet is scaled by inner / 48 so the 48 px sprite fills the box.
 */
export function iconStyle(sprite: Sprite, sheet: SheetUrl, size: number, border: number): string {
  const inner = Math.max(size - 2 * border, 1)
  const scale = inner / sprite.w
  return [
    `width: ${px(inner)}`,
    `height: ${px(inner)}`,
    `background-image: ${cssUrl(sheet.url)}`,
    `background-size: ${px(sheet.width * scale)} ${px(sheet.height * scale)}`,
    `background-position: ${px(-sprite.x * scale)} ${px(-sprite.y * scale)}`,
  ].join('; ')
}

/** "Miss Fortune" → "MF", "Kai'Sa" → "KS", "Ahri" → "Ah". Never empty. */
export function initials(name: string): string {
  const words = name.split(/[\s'.&-]+/).filter((w) => w.length > 0)
  if (words.length === 0) return '?'
  if (words.length === 1) {
    const w = words[0]
    return w.charAt(0).toUpperCase() + w.slice(1, 2).toLowerCase()
  }
  return (words[0].charAt(0) + words[1].charAt(0)).toUpperCase()
}

export function ariaLabel(name: string, banned: boolean): string {
  return banned ? `Banned ${name}` : name
}

/** Everything <Icon> needs to decide how to draw itself. */
export interface IconLookup {
  index: IconIndex | null
  /** Cached sheets by file name. */
  sheets: Record<string, SheetUrl>
  /** Cached 120×120 champion squares by champion id. */
  squares: Record<string, string>
}

export type ResolvedIcon =
  | { mode: 'sprite'; label: string; sprite: Sprite; sheet: SheetUrl }
  | { mode: 'square'; label: string; url: string }
  | { mode: 'initials'; label: string; text: string }

/**
 * Decide how to draw icon `name` (champion id or item id) at `size` px: the full
 * square (champions ≥ 64 px, once cached), the sprite (sheet cached) or initials.
 */
export function resolveIcon(lookup: IconLookup, kind: IconKind, name: string, size: number): ResolvedIcon {
  const entry = kind === 'champion' ? lookup.index?.champions[name] : lookup.index?.items[name]
  const label = entry?.name ?? name
  const square = lookup.squares[name]
  if (useSquare(kind, size) && square) return { mode: 'square', label, url: square }
  const sheet = entry ? lookup.sheets[entry.sprite.sheet] : undefined
  if (entry && sheet) return { mode: 'sprite', label, sprite: entry.sprite, sheet }
  return { mode: 'initials', label, text: initials(label) }
}
