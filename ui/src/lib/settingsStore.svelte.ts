import { commands, type SettingsView } from './bindings'

type SettingsApi = Pick<typeof commands, 'modelsStatus' | 'settingsView' | 'settingsSave'>

export function createSettingsStore(api: SettingsApi) {
  let banner = $state<string | null>(null)
  let reportId = 0

  async function refreshModels() {
    const id = ++reportId
    try {
      const report = await api.modelsStatus()
      if (id === reportId) banner = report.banner
    } catch {
      // A failed status check must not turn a successful settings save into a failure.
      if (id === reportId) banner = 'Could not check model availability.'
    }
  }

  // The banner belongs to the app. Each mounted Settings screen owns its edits.
  function form() {
    let view = $state<SettingsView | null>(null)
    const draft = $state({ dataDir: '', cacheDir: '' })
    let assetId = 0
    let lastApplied = 0

    function populate(next: SettingsView) {
      view = next
      draft.dataDir = next.saved.data_dir ?? ''
      draft.cacheDir = next.saved.cache_dir ?? ''
    }

    async function refreshAssets() {
      const id = ++assetId
      const next = await api.settingsView()
      if (id < lastApplied) return
      lastApplied = id
      if (view) view.champion_data = next.champion_data
      else populate(next)
    }

    async function save() {
      const next = await api.settingsSave({
        data_dir: draft.dataDir || null,
        cache_dir: draft.cacheDir || null,
      })
      lastApplied = ++assetId
      populate(next)
      await refreshModels()
    }

    return { get view() { return view }, draft, load: refreshAssets, refreshAssets, save }
  }

  return { get banner() { return banner }, refreshModels, form }
}

export const settings = createSettingsStore(commands)
