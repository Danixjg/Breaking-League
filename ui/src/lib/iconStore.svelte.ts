// One icon store per session: the sprite index, the cached sheets (as asset URLs)
// and the large champion squares. Reloads the sheets when the background download
// announces `sheets-ready`.
import { convertFileSrc } from '@tauri-apps/api/core'
import { commands, events, type IconIndex, type IconSheets } from './bindings'
import type { IconLookup, SheetUrl } from './icon'

/** The backend calls the store needs (injected so it can be tested without Tauri). */
export interface IconApi {
  iconIndex(): Promise<IconIndex>
  iconSheets(): Promise<IconSheets>
  championSquare(champion: string): Promise<string>
  onSheetsReady(cb: () => void): void
  toUrl(path: string): string
}

export const tauriIconApi: IconApi = {
  iconIndex: () => commands.iconIndex(),
  iconSheets: () => commands.iconSheets(),
  championSquare: (champion) => commands.championSquare(champion),
  onSheetsReady: (cb) => {
    void events.sheetsReady.listen(() => cb())
  },
  toUrl: (path) => convertFileSrc(path),
}

export function createIconStore(api: IconApi) {
  const lookup: IconLookup = $state({ index: null, sheets: {}, squares: {} })
  let loading: Promise<void> | null = null
  const pendingSquares = new Map<string, Promise<void>>()

  async function loadSheets() {
    const s = await api.iconSheets()
    const sheets: Record<string, SheetUrl> = {}
    for (const info of s.sheets) sheets[info.sheet] = { url: api.toUrl(info.path), width: info.width, height: info.height }
    lookup.sheets = sheets
  }

  return {
    lookup,
    /** Load once; later calls return the same promise. */
    load(): Promise<void> {
      loading ??= (async () => {
        api.onSheetsReady(() => void loadSheets())
        const [index] = await Promise.all([api.iconIndex(), loadSheets()])
        lookup.index = index
      })()
      return loading
    },
    /** Fetch (once) the full square for a champion; failures keep the sprite/initials. */
    square(champion: string): Promise<void> {
      const pending = pendingSquares.get(champion)
      if (pending) return pending
      const p = api
        .championSquare(champion)
        .then((path) => {
          lookup.squares[champion] = api.toUrl(path)
        })
        .catch(() => {})
      pendingSquares.set(champion, p)
      return p
    },
  }
}

export type IconStore = ReturnType<typeof createIconStore>

let shared: IconStore | null = null

/** The app-wide store, backed by Tauri commands. */
export function iconStore(): IconStore {
  shared ??= createIconStore(tauriIconApi)
  return shared
}
