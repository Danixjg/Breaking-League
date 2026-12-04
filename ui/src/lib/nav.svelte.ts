// Which screen is showing. A tiny router: the desktop app has one window; the URL
// hash (#library) only picks the first screen (handy for dev and the smoke test).
export type ScreenId = 'draft' | 'builds' | 'scout' | 'review' | 'lessons' | 'library' | 'settings'

export const SCREENS: { id: ScreenId; label: string }[] = [
  { id: 'draft', label: 'Draft' },
  { id: 'builds', label: 'Builds' },
  { id: 'scout', label: 'Scout' },
  { id: 'review', label: 'Review' },
  { id: 'lessons', label: 'Lessons' },
  { id: 'library', label: 'Champions' },
  { id: 'settings', label: 'Settings' },
]

export interface Route {
  screen: ScreenId
  params: Record<string, string>
}

export function screenFromHash(hash: string): ScreenId {
  const id = hash.replace(/^#/, '')
  return SCREENS.find((s) => s.id === id)?.id ?? 'draft'
}

export function createNav(start: ScreenId = 'draft') {
  const current: Route = $state({ screen: start, params: {} })
  return {
    current,
    go(screen: ScreenId, params: Record<string, string> = {}) {
      current.screen = screen
      current.params = params
    },
  }
}

export type Nav = ReturnType<typeof createNav>

/** The app-wide router. */
export const nav = createNav(typeof location === 'undefined' ? 'draft' : screenFromHash(location.hash))
