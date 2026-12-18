// Which screen is showing. A tiny router: the desktop app has one window; the URL
// hash (#library or #/library) picks the screen (handy for dev and the smoke test).
export type ScreenId = 'draft' | 'builds' | 'scout' | 'review' | 'lessons' | 'puzzles' | 'library' | 'settings' | 'video-lab'

type Screen = { id: ScreenId; label: string }

export const SCREENS: Screen[] = [
  { id: 'draft', label: 'Draft' },
  { id: 'builds', label: 'Builds' },
  { id: 'scout', label: 'Scout' },
  { id: 'review', label: 'Review' },
  { id: 'lessons', label: 'Lessons' },
  { id: 'puzzles', label: 'Puzzles' },
  { id: 'library', label: 'Champions' },
  { id: 'settings', label: 'Settings' },
]

/** Development builds only: the Video agent's lab (its end-to-end test opens #/video-lab). */
const DEV_SCREENS: Screen[] = [{ id: 'video-lab', label: 'Video lab' }]

/** The tabs to show: dev-only screens are listed only when `dev` is true. */
export function visibleScreens(dev: boolean): Screen[] {
  return dev ? [...SCREENS, ...DEV_SCREENS] : SCREENS
}

export interface Route {
  screen: ScreenId
  params: Record<string, string>
}

export function screenFromHash(hash: string, dev = false): ScreenId {
  const id = hash.replace(/^#\/?/, '')
  return visibleScreens(dev).find((s) => s.id === id)?.id ?? 'draft'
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

/**
 * True in `vite dev` (`cargo tauri dev`) and in debug app builds
 * (`tauri build --debug`, used by the end-to-end tests); false in release builds.
 */
export function isDevBuild(env: { DEV: boolean; TAURI_ENV_DEBUG?: string }): boolean {
  return env.DEV || env.TAURI_ENV_DEBUG === 'true'
}

export const DEV = isDevBuild(import.meta.env)

/** The app-wide router. */
export const nav = createNav(typeof location === 'undefined' ? 'draft' : screenFromHash(location.hash, DEV))
