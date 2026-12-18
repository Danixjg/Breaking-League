import { describe, expect, it, vi } from 'vitest'
import type { ModelsReport, SettingsView } from './bindings'
import { createSettingsStore } from './settingsStore.svelte'

function fixture() {
  const path = { path: 'cache', source: 'Setting', explain: '', ok: true } as const
  const view: SettingsView = {
    saved: { data_dir: 'data', cache_dir: 'cache' },
    data_dir: path, cache_dir: path, models: [],
    champion_data: { patch: '1', champions: 1, sheets_cached: 0, sheets_missing: 1, snapshot_command: '' },
  }
  const api = {
    settingsView: vi.fn(async () => view),
    settingsSave: vi.fn(async (saved: SettingsView['saved']) => ({ ...view, saved })),
    modelsStatus: vi.fn(async (): Promise<ModelsReport> => ({ models: [], banner: 'Missing models' })),
  }
  return { api, view, store: createSettingsStore(api) }
}

describe('Settings', () => {
  it('updates sheet counts without overwriting either draft path', async () => {
    const { api, view, store } = fixture()
    const form = store.form()
    await form.load()
    expect(form.draft.dataDir).toBe('data')
    form.draft.dataDir = 'new data'
    form.draft.cacheDir = 'new cache'
    api.settingsView.mockResolvedValueOnce({
      ...view, champion_data: { ...view.champion_data, sheets_cached: 1, sheets_missing: 0 },
    })
    await form.refreshAssets()
    expect(form.view?.champion_data.sheets_cached).toBe(1)
    expect(form.draft).toEqual({ dataDir: 'new data', cacheDir: 'new cache' })
    await form.save()
    expect(api.settingsSave).toHaveBeenCalledWith({ data_dir: 'new data', cache_dir: 'new cache' })
  })

  it('ignores a count from the previous cache that arrives after saving', async () => {
    const { api, view, store } = fixture()
    const form = store.form()
    await form.load()
    let finish!: (v: SettingsView) => void
    api.settingsView.mockReturnValueOnce(new Promise<SettingsView>((resolve) => { finish = resolve }))
    const oldCache = form.refreshAssets()
    form.draft.cacheDir = 'new cache'
    await form.save()
    finish({ ...view, champion_data: { ...view.champion_data, sheets_cached: 42 } })
    await oldCache
    expect(form.view?.champion_data.sheets_cached).toBe(0)
    expect(form.view?.saved.cache_dir).toBe('new cache')
  })

  it('updates the shared banner when switching to populated and empty caches', async () => {
    const { api, store } = fixture()
    const form = store.form()
    await store.refreshModels()
    expect(store.banner).toBe('Missing models')
    api.modelsStatus.mockResolvedValueOnce({ models: [], banner: null })
    form.draft.cacheDir = 'trained'
    await form.save()
    expect(store.banner).toBeNull()
    form.draft.cacheDir = 'empty'
    await form.save()
    expect(store.banner).toBe('Missing models')
  })

  it('ignores a startup report that arrives after a cache change', async () => {
    const { api, store } = fixture()
    let finish!: (report: ModelsReport) => void
    api.modelsStatus.mockReturnValueOnce(new Promise<ModelsReport>((resolve) => { finish = resolve }))
    const startup = store.refreshModels()
    await store.form().save()
    finish({ models: [], banner: null })
    await startup
    expect(store.banner).toBe('Missing models')
  })
})
