// Search and filters for the library screen (pure; the order comes from the backend).
import type { ItemGroup, LibraryChampion, LibraryItem, Role } from './bindings'

/** Same normalisation as the champions crate: lowercase letters and digits only. */
export function normalise(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9]/g, '')
}

export function filterChampions(
  list: LibraryChampion[],
  query: string,
  tag: string | null,
  role: Role | null,
): LibraryChampion[] {
  const q = normalise(query)
  return list.filter(
    (c) =>
      (q === '' || normalise(c.name).includes(q) || normalise(c.id).includes(q)) &&
      (tag === null || c.tags.includes(tag)) &&
      (role === null || c.roles.includes(role)),
  )
}

export function filterItems(list: LibraryItem[], query: string): LibraryItem[] {
  const q = normalise(query)
  return q === '' ? list : list.filter((i) => normalise(i.name).includes(q))
}

export const GROUP_LABELS: Record<ItemGroup, string> = {
  Finished: 'Finished items',
  Boots: 'Boots',
  Component: 'Components',
  Starter: 'Starters & consumables',
}

const ORDER: ItemGroup[] = ['Finished', 'Boots', 'Component', 'Starter']

export function groupItems(list: LibraryItem[]): { group: ItemGroup; label: string; items: LibraryItem[] }[] {
  return ORDER.map((group) => ({ group, label: GROUP_LABELS[group], items: list.filter((i) => i.group === group) })).filter(
    (g) => g.items.length > 0,
  )
}
