import { describe, expect, it, vi } from 'vitest'
import { createIconStore, type IconApi } from './iconStore.svelte'

function fakeApi(missing: string[]): IconApi & { fireReady: () => void } {
  let ready: (() => void) | null = null
  let sheets = missing
  return {
    iconIndex: vi.fn(async () => ({ version: 'v', champions: {}, items: {} })),
    iconSheets: vi.fn(async () => ({
      version: 'v',
      sheets: ['champion0.png', 'item0.png']
        .filter((s) => !sheets.includes(s))
        .map((s) => ({ sheet: s, path: `/cache/${s}`, width: 480, height: 144 })),
      missing: sheets,
    })),
    championSquare: vi.fn(async (id: string) => `/cache/${id}.png`),
    onSheetsReady: (cb) => {
      ready = cb
    },
    toUrl: (path) => `asset://${path}`,
    fireReady: () => {
      sheets = []
      ready?.()
    },
  }
}

describe('icon store', () => {
  it('loads the index and the cached sheets once, as URLs', async () => {
    const api = fakeApi(['item0.png'])
    const store = createIconStore(api)
    await store.load()
    await store.load()
    expect(api.iconIndex).toHaveBeenCalledTimes(1)
    expect(store.lookup.sheets['champion0.png']).toEqual({ url: 'asset:///cache/champion0.png', width: 480, height: 144 })
    expect(store.lookup.sheets['item0.png']).toBeUndefined()
  })
  it('reloads the sheets when the background download finishes', async () => {
    const api = fakeApi(['item0.png'])
    const store = createIconStore(api)
    await store.load()
    api.fireReady()
    await vi.waitFor(() => expect(store.lookup.sheets['item0.png']).toBeDefined())
  })
  it('fetches each large square once', async () => {
    const api = fakeApi([])
    const store = createIconStore(api)
    await Promise.all([store.square('Ahri'), store.square('Ahri')])
    expect(api.championSquare).toHaveBeenCalledTimes(1)
    expect(store.lookup.squares['Ahri']).toBe('asset:///cache/Ahri.png')
  })
  it('keeps initials when a square cannot be downloaded', async () => {
    const api = fakeApi([])
    api.championSquare = vi.fn(async () => {
      throw new Error('offline')
    })
    const store = createIconStore(api)
    await store.square('Ahri')
    expect(store.lookup.squares['Ahri']).toBeUndefined()
  })
})
