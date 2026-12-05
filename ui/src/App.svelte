<script lang="ts">
  import { commands } from './lib/bindings'
  import { describe, RIOT_NOTICE } from './lib/appInfo'
  import { DEV, nav, screenFromHash, visibleScreens } from './lib/nav.svelte'
  import VideoLab from './lib/video/VideoLab.svelte'
  import Builds from './screens/Builds.svelte'
  import Draft from './screens/Draft.svelte'
  import Library from './screens/Library.svelte'
  import Placeholder from './screens/Placeholder.svelte'
  import Puzzles from './screens/Puzzles.svelte'
  import Review from './screens/Review.svelte'
  import Scout from './screens/Scout.svelte'
  import Settings from './screens/Settings.svelte'

  const screens = visibleScreens(DEV)
  let status = $state('Starting…')

  commands
    .appInfo()
    .then((info) => (status = describe(info)))
    .catch((err) => (status = `Backend not reachable: ${err}`))

  // Follow hash changes too (the Video agent's e2e test switches to #/video-lab).
  function onHash() {
    nav.go(screenFromHash(location.hash, DEV))
  }
  // Startup check: trained models in the cache (Settings explains how to build them).
  let modelsBanner = $state<string | null>(null)
  commands
    .modelsStatus()
    .then((r) => (modelsBanner = r.banner))
    .catch(() => {})
</script>

<svelte:window onhashchange={onHash} />

<div class="shell">
  <header>
    <span class="brand">Breaking League</span>
    <nav aria-label="Screens">
      {#each screens as s (s.id)}
        <button class="tab" class:active={nav.current.screen === s.id} aria-current={nav.current.screen === s.id ? 'page' : undefined} onclick={() => nav.go(s.id)}>
          {s.label}
        </button>
      {/each}
    </nav>
    <span class="status" title={status}>{status}</span>
  </header>

  {#if modelsBanner}
    <p class="models-banner" role="status">
      {modelsBanner}
      <button class="link" onclick={() => nav.go('settings')}>Open Settings</button>
    </p>
  {/if}

  <main>
    {#if nav.current.screen === 'draft'}
      <Draft />
    {:else if nav.current.screen === 'builds'}
      {#key nav.current.params.champion}<Builds />{/key}
    {:else if nav.current.screen === 'review'}
      <Review />
    {:else if nav.current.screen === 'scout'}
      <Scout />
    {:else if nav.current.screen === 'settings'}
      <Settings />
    {:else if nav.current.screen === 'puzzles'}
      <Puzzles />
    {:else if nav.current.screen === 'library'}
      <Library />
    {:else if DEV && nav.current.screen === 'video-lab'}
      <VideoLab />
    {:else}
      <Placeholder title={screens.find((s) => s.id === nav.current.screen)?.label ?? ''} note="Coming next." />
    {/if}
  </main>

  <footer>{RIOT_NOTICE}</footer>
</div>

<style>
  .shell { display: flex; flex-direction: column; height: 100vh; }
  header {
    display: flex; align-items: stretch; gap: 28px; padding: 0 28px; height: 56px; flex: none;
    border-bottom: 1px solid var(--frame);
    background: linear-gradient(180deg, #0a1428 0%, #010a13 100%);
  }
  .brand {
    align-self: center; color: var(--gold); font-family: var(--heading-font); font-weight: 700;
    font-size: 17px; letter-spacing: 0.08em; text-transform: uppercase; white-space: nowrap;
  }
  nav { display: flex; gap: 2px; }
  .tab {
    background: none; border: none; border-bottom: 2px solid transparent; padding: 0 14px;
    color: var(--muted); font-family: var(--heading-font); font-weight: 600; font-size: 13px;
    letter-spacing: 0.08em; text-transform: uppercase;
  }
  .tab:hover:not(:disabled) { color: var(--text); border-color: transparent; border-bottom-color: var(--frame-strong); }
  .tab.active { color: var(--gold-bright); border-bottom-color: var(--gold); }
  .status {
    align-self: center; margin-left: auto; color: var(--muted); font-size: 12px;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0;
  }
  main { flex: 1; padding: 22px 28px; overflow: auto; }
  .models-banner {
    margin: 0; padding: 8px 28px; font-size: 12px; color: var(--gold);
    border-bottom: 1px solid var(--frame); background: rgba(200, 155, 60, 0.08);
  }
  .link { background: none; border: none; padding: 0 0 0 8px; color: var(--gold-bright); text-decoration: underline; cursor: pointer; }
  footer { padding: 12px 28px; font-size: 11px; color: var(--muted); border-top: 1px solid var(--frame); }
</style>
