<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { describe, RIOT_NOTICE, type AppInfo } from './lib/appInfo'

  let status = $state('Starting…')

  invoke<AppInfo>('app_info')
    .then((info) => (status = describe(info)))
    .catch((err) => (status = `Backend not reachable: ${err}`))
</script>

<header>
  <span class="brand">Breaking League</span>
  <span class="status">{status}</span>
</header>
<main>
  <p>Foundation scaffold. Screens (Draft, Builds, Scout, Review, Lessons, Champions) arrive with the App agent.</p>
</main>
<footer>{RIOT_NOTICE}</footer>

<style>
  header { display: flex; gap: 24px; align-items: center; padding: 16px 28px; border-bottom: 1px solid var(--frame); }
  .brand { color: var(--gold); font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase; }
  .status { color: var(--muted); font-size: 13px; }
  main { padding: 24px 28px; }
  footer { padding: 16px 28px; font-size: 11px; color: var(--muted); }
</style>
