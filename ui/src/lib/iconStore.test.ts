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

describe('icon store retries', () => {
  it('retries a failed square after a backoff, then shows it', async () => {
    const api = fakeApi([])
    let fail = true
    api.championSquare = vi.fn(async (id: string) => {
      if (fail) throw new Error('offline')
      return `/cache/${id}.png`
    })
    let now = 0
    const store = createIconStore(api, () => now)
    await store.square('Ahri')
    // Inside the backoff window: no new request.
    now = 1_000
    await store.square('Ahri')
    expect(api.championSquare).toHaveBeenCalledTimes(1)
    // After it: asks again; the connection is back.
    fail = false
    now = 5_000
    await store.square('Ahri')
    expect(api.championSquare).toHaveBeenCalledTimes(2)
    expect(store.lookup.squares['Ahri']).toBe('asset:///cache/Ahri.png')
  })
  it('doubles the backoff after each failure', async () => {
    const api = fakeApi([])
    api.championSquare = vi.fn(async () => {
      throw new Error('offline')
    })
    let now = 0
    const store = createIconStore(api, () => now)
    await store.square('Ahri') // fails at 0: next try from 5 s
    now = 5_000
    await store.square('Ahri') // fails at 5 s: next try from 15 s
    now = 14_000
    await store.square('Ahri')
    expect(api.championSquare).toHaveBeenCalledTimes(2)
    now = 15_000
    await store.square('Ahri')
    expect(api.championSquare).toHaveBeenCalledTimes(3)
  })
})
