<!-- Settings: GRID data path, cache path, trained models and champion data. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { commands, events } from '../lib/bindings'
  import { settings } from '../lib/settingsStore.svelte'

  const form = settings.form()
  const view = $derived(form.view)
  let saving = $state(false)
  let error = $state<string | null>(null)
  let saved = $state(false)
  let downloading = $state(false)

  form.load().catch((e) => (error = String(e)))

  async function save() {
    saving = true
    saved = false
    error = null
    try {
      await form.save()
      saved = true
    } catch (e) {
      error = String(e)
    } finally {
      saving = false
    }
  }

  async function download() {
    downloading = true
    try {
      await commands.assetsDownload()
    } catch (e) {
      error = String(e)
      downloading = false
    }
  }
  const unlisten = events.sheetsReady.listen(() => {
    downloading = false
    form.refreshAssets().catch((e) => { if (!view) error = String(e) })
  })
  onDestroy(() => void unlisten.then((f) => f()))
</script>

<section class="settings">
  <h1>Settings</h1>
  {#if error}<p class="error">{error}</p>{/if}

  {#if view}
    <div class="panel">
      <h2>Paths</h2>
      <label>
        GRID data (STL_DATA_DIR)
        <input disabled={saving} oninput={() => (saved = false)} bind:value={form.draft.dataDir} placeholder={view.data_dir.path || 'Path to stl-hackathon-2026-grid-starter'} />
      </label>
      <p class="hint" class:bad={!view.data_dir.ok}>
        {view.data_dir.path || 'Not set'} · {view.data_dir.explain}{#if view.data_dir.path && !view.data_dir.ok} · no lol/ folder here{/if}
      </p>
      <label>
        Cache (images, models)
        <input disabled={saving} oninput={() => (saved = false)} bind:value={form.draft.cacheDir} placeholder={view.cache_dir.path} />
      </label>
      <p class="hint">{view.cache_dir.path} · {view.cache_dir.explain}{#if !view.cache_dir.ok} · will be created{/if}</p>
      <div class="row">
        <button disabled={saving} onclick={save}>Save</button>
        {#if saved}<span class="muted small">Saved. Models reloaded from the cache.</span>{/if}
        <span class="muted small">Leave a field blank to use the default.</span>
      </div>
    </div>

    <div class="panel">
      <h2>Models</h2>
      <table>
        <tbody>
          {#each view.models as m (m.name)}
            <tr>
              <td>{m.name}</td>
              <td class:ok={m.loaded} class:bad={!m.loaded}>{m.loaded ? 'Loaded' : m.problem}</td>
              <td class="path">{m.path}</td>
            </tr>
            {#if !m.loaded}
              <tr><td></td><td colspan="2"><code>{m.build}</code></td></tr>
            {/if}
            {#each m.metrics as line (line)}
              <tr><td></td><td colspan="2" class="metric">{line}</td></tr>
            {/each}
          {/each}
        </tbody>
      </table>
      <p class="muted small">Build a model from the repo root with <code>STL_DATA_DIR</code> set, then restart or press Save.</p>
    </div>

    <div class="panel">
      <h2>Champion data</h2>
      <p>Patch {view.champion_data.patch} · {view.champion_data.champions} champions · {view.champion_data.sheets_cached} image sheets cached{#if view.champion_data.sheets_missing}, {view.champion_data.sheets_missing} missing{/if}</p>
      <div class="row">
        <button onclick={download} disabled={downloading}>{downloading ? 'Downloading…' : 'Download missing images'}</button>
      </div>
      <p class="muted small">To move to a newer patch, a developer runs <code>{view.champion_data.snapshot_command}</code> and rebuilds the app.</p>
    </div>
  {:else if !error}
    <p class="muted">Loading…</p>
  {/if}
</section>

<style>
  .settings { display: flex; flex-direction: column; gap: 14px; max-width: 900px; }
  .metric { font-size: 13px; color: var(--text); }
  label { display: flex; flex-direction: column; gap: 4px; color: var(--muted); font-size: 13px; margin-top: 8px; }
  input { width: 100%; }
  .hint { margin: 2px 0 0; font-size: 12px; color: var(--muted); }
  .bad { color: var(--red-side); }
  .ok { color: var(--gold); }
  .row { display: flex; align-items: center; gap: 12px; margin-top: 10px; }
  table { border-collapse: collapse; font-size: 13px; }
  td { padding: 4px 12px 4px 0; vertical-align: top; }
  .path { color: var(--muted); font-size: 12px; word-break: break-all; }
  code { font-size: 12px; }
  .small { font-size: 12px; }
  .error { color: var(--red-side); }
</style>
