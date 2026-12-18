<!-- Sandbox series: start a Bo1/Bo3/Bo5 (optionally Fearless), then record each game and
     move on. Under Fearless, champions picked in earlier games are shown here and locked. -->
<script lang="ts">
  import Icon from '../../lib/Icon.svelte'
  import type { FearlessMode, SeriesView } from '../../lib/bindings'
  import { lockedByGame, seriesLabel } from '../../lib/draft'

  let {
    series,
    onstart,
    onnext,
    onend,
  }: {
    series: SeriesView | null
    onstart: (bestOf: number, fearless: FearlessMode) => void
    onnext: (weWon: boolean | null) => void
    onend: () => void
  } = $props()

  let bestOf = $state(3)
  let fearless = $state(true)
  const groups = $derived(series ? lockedByGame(series.locked) : [])
</script>

<div class="series panel" aria-label="Series">
  {#if series}
    <div class="row">
      <strong>{seriesLabel(series)}</strong>
      <span class="spacer"></span>
      {#if !series.over}
        <span class="muted">Game finished:</span>
        <button disabled={!series.can_next} onclick={() => onnext(true)}>We won</button>
        <button disabled={!series.can_next} onclick={() => onnext(false)}>We lost</button>
        <button disabled={!series.can_next} onclick={() => onnext(null)} title="Next game without a result">Next game</button>
      {/if}
      <button onclick={onend}>End series</button>
    </div>
    {#if groups.length}
      <div class="locked" aria-label="Locked by Fearless">
        {#each groups as g (g.game)}
          <div class="game">
            <span class="muted">Game {g.game}</span>
            <span class="team ours" title="Played by us">
              {#each g.ours as l (l.champion)}<span title={l.name}><Icon kind="champion" name={l.champion} size={28} banned /></span>{/each}
            </span>
            <span class="team theirs" title="Played by the opponent">
              {#each g.theirs as l (l.champion)}<span title={l.name}><Icon kind="champion" name={l.champion} size={28} banned /></span>{/each}
            </span>
          </div>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="row">
      <strong>Series</strong>
      <label>
        Best of
        <select bind:value={bestOf}>
          <option value={1}>1</option>
          <option value={3}>3</option>
          <option value={5}>5</option>
        </select>
      </label>
      <label><input type="checkbox" bind:checked={fearless} /> Fearless</label>
      <button onclick={() => onstart(bestOf, fearless ? 'Hard' : 'Off')}>Start series</button>
      <span class="muted">Starts game 1 from an empty draft.</span>
    </div>
  {/if}
</div>

<style>
  .series { display: flex; flex-direction: column; gap: 8px; }
  .row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .spacer { flex: 1; }
  label { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 13px; }
  .muted { color: var(--muted); font-size: 12px; }
  .locked { display: flex; flex-wrap: wrap; gap: 16px; }
  .game { display: flex; align-items: center; gap: 8px; }
  .team { display: flex; gap: 2px; padding: 2px 4px; border-left: 2px solid var(--frame); }
  .team.ours { border-color: var(--gold); }
</style>
