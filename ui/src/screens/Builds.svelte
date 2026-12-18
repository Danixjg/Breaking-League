<!-- Builds: your champion into the enemy team. Damage-profile bar, recommended path
     (boots → core, with rates and "vs this comp" lifts), situational items, how the
     items change between comp types, and a pro example with real timings. -->
<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { commands, type BuildsView, type ItemRow, type Library, type Role } from '../lib/bindings'
  import { profileSegments, toggleEnemy } from '../lib/builds'
  import { loadLibrary } from '../lib/libraryStore'
  import { nav } from '../lib/nav.svelte'
  import ChampionGrid from './draft/ChampionGrid.svelte'

  let lib = $state<Library | null>(null)
  let champion = $state<string>(nav.current.params.champion ?? 'KSante')
  let role = $state<Role | null>(null)
  let enemies = $state<string[]>([])
  let laneOpponent = $state<string | null>(null)
  let picking = $state<'me' | 'enemy'>('enemy')
  let view = $state<BuildsView | null>(null)
  let error = $state<string | null>(null)

  loadLibrary().then((l) => (lib = l))

  $effect(() => {
    let active = true
    commands
      .buildPlan(champion, role, enemies, laneOpponent)
      .then((v) => {
        if (!active) return
        view = v
        error = null
      })
      .catch((e) => {
        if (active) error = String(e)
      })
    return () => { active = false }
  })

  const roles: Role[] = ['Top', 'Jungle', 'Mid', 'Bot', 'Support']
  const segments = $derived(view ? profileSegments(view.profile) : [])
  const taken = $derived(new Set([champion, ...enemies]))

  function setEnemies(next: string[]) {
    enemies = next
    if (laneOpponent && !next.includes(laneOpponent)) laneOpponent = null
  }

  function pick(id: string) {
    if (picking === 'me') {
      champion = id
      setEnemies(enemies.filter((e) => e !== id))
      picking = 'enemy'
    } else {
      setEnemies(toggleEnemy(enemies, id, champion))
    }
  }
</script>

{#snippet row(it: ItemRow)}
  <li class="item-row">
    <Icon kind="item" name={String(it.item)} size={32} />
    <span class="name">{it.name}</span>
    <span class="stat">{it.rate}%{#if it.lift}<span class="lift"> {it.lift}</span>{/if}</span>
    <span class="muted small">n = {it.sample}{#if it.when} · ~{it.when}{/if} · {it.reason}</span>
  </li>
{/snippet}

<section class="builds">
  <div class="topbar">
    <h1>Builds</h1>
    {#if view}
      <button class="me" onclick={() => (picking = 'me')} aria-pressed={picking === 'me'} title="Change champion">
        <Icon kind="champion" name={view.champion.champion} size={40} />
        <span>{view.champion.name}</span>
      </button>
    {/if}
    <label>
      Role
      <select value={role ?? ''} onchange={(e) => (role = (e.currentTarget.value || null) as Role | null)}>
        <option value="">Most played{view ? ` (${view.role})` : ''}</option>
        {#each roles as r (r)}<option value={r}>{r}</option>{/each}
      </select>
    </label>
    <label>
      Lane opponent
      <select aria-label="Lane opponent" disabled={!enemies.length} value={laneOpponent ?? ''}
        onchange={(e) => (laneOpponent = e.currentTarget.value || null)}>
        <option value="">None selected</option>
        {#each enemies as id (id)}
          <option value={id}>{lib?.champions.find((c) => c.id === id)?.name ?? id}</option>
        {/each}
      </select>
    </label>
    <span class="spacer"></span>
    <span class="enemies" aria-label="Enemy team">
      {#each enemies as e (e)}
        <button class="enemy" onclick={() => setEnemies(toggleEnemy(enemies, e, champion))} title="Remove">
          <Icon kind="champion" name={e} size={32} side="Red" />
        </button>
      {/each}
      {#if enemies.length < 5}<span class="muted small">{5 - enemies.length} enemy slot{enemies.length === 4 ? '' : 's'} open</span>{/if}
    </span>
  </div>

  {#if error}<p class="error">{error}</p>{/if}

  {#if view}
    <div class="profile">
      <div class="bar" role="img" aria-label="Enemy damage profile: {view.profile.bucket}">
        {#each segments as s (s.label)}
          <span class="seg {s.label.toLowerCase()}" style="width: {s.width}%">{s.label} {s.count}</span>
        {:else}
          <span class="seg empty">Add enemy champions</span>
        {/each}
      </div>
      <span class="bucket">{view.profile.bucket}</span>
      {#each view.profile.traits as t (t)}<span class="chip static">{t}</span>{/each}
    </div>

    {#each view.notes as n (n)}<p class="muted">{n}</p>{/each}

    <div class="columns">
      <div class="panel">
        <h2>Recommended path</h2>
        <ol class="items">
          {#if view.boots}{@render row(view.boots)}{/if}
          {#each view.core as it (it.item)}{@render row(it)}{/each}
        </ol>
        {#if view.situational.length}
          <h2>Situational</h2>
          <ul class="items">{#each view.situational as it (it.item)}{@render row(it)}{/each}</ul>
        {/if}
      </div>

      <div class="panel">
        <h2>By enemy comp</h2>
        <table class="compare">
          <thead><tr>{#each view.comparison as c (c.bucket)}<th class:current={c.current}>{c.bucket}</th>{/each}</tr></thead>
          <tbody>
            <tr>
              {#each view.comparison as c (c.bucket)}
                <td class:current={c.current}>
                  {#each c.items as it (it.item)}
                    <div class="cmp-item" title="{it.name}: {it.rate}% (n = {it.sample})"><Icon kind="item" name={String(it.item)} size={28} /> {it.name}</div>
                  {/each}
                </td>
              {/each}
            </tr>
          </tbody>
        </table>

        {#if view.pro_example}
          <h2>Pro example</h2>
          <p class="muted small">{view.pro_example.game}</p>
          <ol class="timeline">
            {#each view.pro_example.items as t (t.at + t.item)}
              <li><span class="at">{t.at}</span><Icon kind="item" name={String(t.item)} size={28} /> {t.name}</li>
            {/each}
          </ol>
        {/if}
      </div>
    </div>

    {#if lib}
      <div class="panel">
        <h2>{picking === 'me' ? 'Choose your champion' : 'Add enemy champions'}</h2>
        <ChampionGrid champions={lib.champions} {taken} onpick={pick} />
      </div>
    {/if}
  {:else if !error}
    <p class="muted">Loading…</p>
  {/if}
</section>

<style>
  .builds { display: flex; flex-direction: column; gap: 14px; }
  .topbar { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  .me { display: flex; align-items: center; gap: 8px; background: none; border: 1px solid var(--frame); padding: 4px 10px 4px 4px; }
  .me[aria-pressed='true'] { border-color: var(--gold); }
  label { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 13px; }
  .spacer { flex: 1; }
  .enemies { display: flex; align-items: center; gap: 6px; }
  .enemy { background: none; border: none; padding: 0; }
  .profile { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .bar { display: flex; width: 360px; height: 22px; border: 1px solid var(--frame); }
  .seg { display: flex; align-items: center; justify-content: center; font-size: 11px; white-space: nowrap; overflow: hidden; }
  .seg.magic { background: #3a5fcd; }
  .seg.physical { background: #b5452f; }
  .seg.utility { background: #4d7a5a; }
  .seg.empty { width: 100%; color: var(--muted); }
  .bucket { color: var(--gold); font-weight: 600; }
  .chip.static { cursor: default; }
  .columns { display: grid; grid-template-columns: 1fr 1fr; gap: 18px; }
  .items, .timeline { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .item-row { display: grid; grid-template-columns: 32px 1fr auto; grid-template-rows: auto auto; column-gap: 10px; align-items: center; }
  .item-row .small { grid-column: 2 / 4; }
  .stat { color: var(--gold-bright); }
  .lift { color: var(--gold); font-size: 12px; }
  .compare { width: 100%; border-collapse: collapse; font-size: 12px; }
  .compare th, .compare td { border: 1px solid var(--frame); padding: 6px; vertical-align: top; text-align: left; }
  .compare .current { background: rgba(200, 155, 60, 0.08); }
  .cmp-item { display: flex; align-items: center; gap: 6px; margin-bottom: 4px; }
  .timeline li { display: flex; align-items: center; gap: 8px; }
  .at { width: 44px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .small { font-size: 12px; }
  .error { color: var(--red-side); }
</style>
