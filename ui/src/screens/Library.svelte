<!-- Champions & items library: every champion and Summoner's Rift item, with search
     and class/role filters. Clicking a champion opens its Builds page. -->
<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { commands, type Library, type Role } from '../lib/bindings'
  import { filterChampions, filterItems, groupItems } from '../lib/libraryFilter'
  import { nav } from '../lib/nav.svelte'

  let lib = $state<Library | null>(null)
  let error = $state<string | null>(null)
  let query = $state('')
  let tag = $state<string | null>(null)
  let role = $state<Role | null>(null)
  let tab = $state<'champions' | 'items'>('champions')

  commands
    .library()
    .then((l) => (lib = l))
    .catch((e) => (error = String(e)))

  const roles: Role[] = ['Top', 'Jungle', 'Mid', 'Bot', 'Support']
  const champions = $derived(lib ? filterChampions(lib.champions, query, tag, role) : [])
  const groups = $derived(lib ? groupItems(filterItems(lib.items, query)) : [])
</script>

<section class="library">
  <div class="toolbar">
    <h1>Library</h1>
    <div class="tabs" role="group" aria-label="Show">
      <button class="chip" aria-pressed={tab === 'champions'} onclick={() => (tab = 'champions')}>
        Champions {lib ? `(${lib.champions.length})` : ''}
      </button>
      <button class="chip" aria-pressed={tab === 'items'} onclick={() => (tab = 'items')}>
        Items {lib ? `(${lib.items.length})` : ''}
      </button>
    </div>
    <input type="search" placeholder={tab === 'champions' ? 'Search champions' : 'Search items'} bind:value={query} aria-label="Search" />
  </div>

  {#if error}
    <p class="muted">Could not load the library: {error}</p>
  {:else if !lib}
    <p class="muted">Loading…</p>
  {:else if tab === 'champions'}
    <div class="filters">
      <button class="chip" aria-pressed={tag === null} onclick={() => (tag = null)}>All classes</button>
      {#each lib.tags as t (t)}
        <button class="chip" aria-pressed={tag === t} onclick={() => (tag = tag === t ? null : t)}>{t}</button>
      {/each}
      <span class="sep"></span>
      {#if lib.has_roles}
        {#each roles as r (r)}
          <button class="chip" aria-pressed={role === r} onclick={() => (role = role === r ? null : r)}>{r}</button>
        {/each}
      {:else}
        <span class="muted small" title="Roles come from pro games once the draft model is built">Role filter: needs the draft model</span>
      {/if}
    </div>
    <ul class="champ-grid">
      {#each champions as c (c.id)}
        <li>
          <button class="champ" onclick={() => nav.go('builds', { champion: c.id })} title="Open {c.name} builds">
            <Icon kind="champion" name={c.id} size={56} />
            <span class="name">{c.name}</span>
          </button>
        </li>
      {:else}
        <li class="muted">No champion matches.</li>
      {/each}
    </ul>
  {:else}
    {#each groups as g (g.group)}
      <h2 class="group">{g.label} <span class="muted">({g.items.length})</span></h2>
      <ul class="item-grid">
        {#each g.items as it (it.id)}
          <li class="item">
            <Icon kind="item" name={it.id} size={40} />
            <span class="name">{it.name}</span>
            <span class="gold">{it.gold}</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">No item matches.</p>
    {/each}
  {/if}
</section>

<style>
  .toolbar { display: flex; align-items: center; gap: 20px; margin-bottom: 14px; }
  .toolbar input { margin-left: auto; width: 260px; }
  .tabs { display: flex; gap: 6px; }
  .filters { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; margin-bottom: 16px; }
  .sep { width: 14px; }
  .small { font-size: 12px; }
  ul { list-style: none; margin: 0; padding: 0; }
  .champ-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(92px, 1fr)); gap: 10px; }
  .champ {
    display: flex; flex-direction: column; align-items: center; gap: 6px; width: 100%;
    background: none; border: 1px solid transparent; padding: 8px 4px;
  }
  .champ:hover { border-color: var(--frame); background: var(--panel); }
  .champ .name { font-size: 12px; color: var(--text); text-align: center; }
  .group { margin: 18px 0 10px; }
  .item-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 6px 14px; }
  .item { display: flex; align-items: center; gap: 10px; padding: 4px 6px; border: 1px solid transparent; }
  .item:hover { border-color: var(--frame); background: var(--panel); }
  .item .name { flex: 1; font-size: 13px; }
  .gold { color: var(--gold); font-size: 12px; font-variant-numeric: tabular-nums; }
</style>
