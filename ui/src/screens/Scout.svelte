<!-- Scout: one team's most-picked and most-banned champions, what opponents ban
     against them, and first-objective timings. Filters: event and date range. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import Icon from '../lib/Icon.svelte'
  import { commands, events, type ChampionCount, type ScoutIndex, type ScoutView } from '../lib/bindings'
  import { nav } from '../lib/nav.svelte'
  import { scoutFilter, statusText, winRate } from '../lib/scout'

  let index = $state<ScoutIndex | null>(null)
  let team = $state('')
  let event = $state('')
  let from = $state('')
  let to = $state('')
  let view = $state<ScoutView | null>(null)
  let error = $state<string | null>(null)

  function loadIndex() {
    commands
      .scoutIndex()
      .then((i) => {
        index = i
        if (!team && i.teams.length) team = i.teams[0].id
      })
      .catch((e) => (error = String(e)))
  }
  loadIndex()
  const unlisten = events.gamesReady.listen(loadIndex)
  onDestroy(() => void unlisten.then((f) => f()))

  $effect(() => {
    if (!team || index?.status.state !== 'Ready') return
    commands
      .scoutTeam(team, scoutFilter(event, from, to))
      .then((v) => {
        view = v
        error = null
      })
      .catch((e) => (error = String(e)))
  })
</script>

{#snippet column(title: string, rows: ChampionCount[], showWins: boolean)}
  <div class="panel">
    <h2>{title}</h2>
    <ol class="counts">
      {#each rows as c (c.champion)}
        <li>
          <button class="champ" onclick={() => nav.go('builds', { champion: c.champion })} title="Open {c.name} in Builds">
            <Icon kind="champion" name={c.champion} size={32} />
            <span class="name">{c.name}</span>
          </button>
          <span class="stat">{c.count} · {c.share}%</span>
          {#if showWins}<span class="muted small">Win rate {winRate(c.wins, c.known_results, c.count)}</span>{/if}
        </li>
      {:else}
        <li class="muted">None in these games.</li>
      {/each}
    </ol>
  </div>
{/snippet}

<section class="scout">
  <div class="topbar">
    <h1>Scout</h1>
    {#if index}
      <label>
        Team
        <select bind:value={team} disabled={!index.teams.length}>
          {#each index.teams as t (t.id)}<option value={t.id}>{t.name} ({t.games})</option>{/each}
        </select>
      </label>
      <label>
        Event
        <select bind:value={event}>
          <option value="">All events</option>
          {#each index.events as e (e)}<option value={e}>{e}</option>{/each}
        </select>
      </label>
      <label>From <input type="date" bind:value={from} /></label>
      <label>To <input type="date" bind:value={to} /></label>
      <span class="muted small">{statusText(index.status)}</span>
    {/if}
  </div>

  {#if error}<p class="error">{error}</p>{/if}
  {#if index?.status.state === 'NoData'}
    <p>No GRID data folder is set. <button class="link" onclick={() => nav.go('settings')}>Open Settings</button></p>
  {/if}

  {#if view}
    <p class="summary">
      <strong>{view.team.name}</strong> · {view.games} games · {view.wins} wins ({winRate(view.wins, view.known_results, view.games)}) · blue side in {view.blue_games}
    </p>
    <div class="columns">
      {@render column('Most picked', view.most_picked, true)}
      {@render column('Most banned', view.most_banned, false)}
      {@render column('Banned against them', view.banned_against, false)}
    </div>
    <div class="panel">
      <h2>First objectives</h2>
      {#if view.objectives.length}
        <table>
          <thead><tr><th>Objective</th><th>Taken first</th><th>Median time</th><th>Games</th></tr></thead>
          <tbody>
            {#each view.objectives as o (o.objective)}
              <tr><td>{o.objective}</td><td>{o.taken_first}%</td><td>{o.median}</td><td>{o.sample}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
      {#if view.objectives_note}<p class="muted">{view.objectives_note}</p>{/if}
    </div>
    <div class="panel">
      <h2>Map habits</h2>
      {#if view.macro_rows.length}
        <table>
          <thead><tr><th>Habit</th><th>Value</th><th>Sample</th></tr></thead>
          <tbody>
            {#each view.macro_rows as r (r.label)}
              <tr><td>{r.label}</td><td>{r.value}</td><td>{r.sample}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
      {#if view.macro_note}<p class="muted">{view.macro_note}</p>{/if}
    </div>
  {:else if index?.status.state === 'Ready' && team}
    <p class="muted">No games for this team with these filters.</p>
  {/if}
</section>

<style>
  .scout { display: flex; flex-direction: column; gap: 14px; }
  .topbar { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  label { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 13px; }
  .summary { margin: 0; }
  .columns { display: grid; grid-template-columns: repeat(3, 1fr); gap: 18px; }
  .counts { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .counts li { display: grid; grid-template-columns: 1fr auto; align-items: center; column-gap: 8px; }
  .counts li .small { grid-column: 1 / 3; padding-left: 40px; }
  .champ { display: flex; align-items: center; gap: 8px; background: none; border: none; padding: 0; color: inherit; text-align: left; }
  .stat { color: var(--gold-bright); font-variant-numeric: tabular-nums; }
  table { border-collapse: collapse; font-size: 13px; }
  th, td { padding: 4px 16px 4px 0; text-align: left; }
  th { color: var(--muted); font-weight: 500; }
  .small { font-size: 12px; }
  .link { background: none; border: none; padding: 0; color: var(--gold-bright); text-decoration: underline; cursor: pointer; }
  .error { color: var(--red-side); }
</style>
