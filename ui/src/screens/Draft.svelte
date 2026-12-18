<!-- Draft: two team columns, suggestions with evidence, pick order. Sandbox mode lets
     you click picks/bans, undo, reset, switch format, set players' roles/pools and draft
     a best-of series with Fearless locks. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { commands, events, type DraftFormat, type FearlessMode, type DraftView, type LcuStatus, type Library, type Role, type Side } from '../lib/bindings'
  import { liveBanner, takenChampions } from '../lib/draft'
  import { loadLibrary } from '../lib/libraryStore'
  import ChampionGrid from './draft/ChampionGrid.svelte'
  import BuildSoFar from './draft/BuildSoFar.svelte'
  import PickOrder from './draft/PickOrder.svelte'
  import SeriesBar from './draft/SeriesBar.svelte'
  import Players from './draft/Players.svelte'
  import Suggestions from './draft/Suggestions.svelte'
  import TeamColumn from './draft/TeamColumn.svelte'

  let mode = $state<'sandbox' | 'live'>('sandbox')
  let view = $state<DraftView | null>(null)
  let lib = $state<Library | null>(null)
  let error = $state<string | null>(null)
  /** Ranked Solo's ban phase is simultaneous: which team the next click bans for. */
  let banSide = $state<Side>('Blue')

  async function run(p: Promise<DraftView>) {
    try {
      view = await p
      error = null
      if (view.turn) banSide = view.turn.side
    } catch (e) {
      error = String(e)
    }
  }

  run(commands.draftSuggest(null))

  // Live mode: read-only view of the League client's champ select, refreshed
  // whenever the backend poller reports a change.
  let liveView = $state<DraftView | null>(null)
  let lcu = $state<LcuStatus>({ state: 'NotRunning', message: 'Looking for the League client…' })
  async function refreshLive() {
    try {
      lcu = await commands.lcuStatus()
      liveView = await commands.draftLive(null)
    } catch (e) {
      lcu = { state: 'Error', message: String(e) }
    }
  }
  refreshLive()
  const unlisten = events.liveDraftChanged.listen(() => refreshLive())
  onDestroy(() => void unlisten.then((f) => f()))
  const banner = $derived(liveBanner(lcu, liveView !== null))
  loadLibrary().then((l) => (lib = l))

  const rankedBans = $derived(view?.format === 'RankedSolo' && view.turn?.kind === 'Ban')
  const shown = $derived(mode === 'live' ? liveView : view)
  const sandbox = $derived(mode === 'sandbox')
  const taken = $derived(shown ? takenChampions(shown.blue, shown.red, shown.series) : new Set<string>())

  function add(champion: string) {
    run(commands.draftApply(champion, rankedBans ? banSide : null))
  }
  function reset(format: DraftFormat, side: Side) {
    run(commands.draftReset(format, side))
  }
  function startSeries(bestOf: number, fearless: FearlessMode) {
    run(commands.draftSeriesStart(bestOf, fearless))
  }
  function nextGame(weWon: boolean | null) {
    if (view) run(commands.draftSeriesNext(weWon, view.our_side))
  }
  function endSeries() {
    run(commands.draftSeriesEnd())
  }
  async function setPlayer(slot: number, role: Role, pool: string[] | null) {
    await run(commands.draftSetPlayer(slot, role, pool))
  }
</script>

<section class="draft">
  <div class="topbar">
    <h1>Draft</h1>
    <div class="modes" role="group" aria-label="Mode">
      <button class="chip" aria-pressed={mode === 'sandbox'} onclick={() => (mode = 'sandbox')}>Sandbox</button>
      <button class="chip" aria-pressed={mode === 'live'} onclick={() => (mode = 'live')}>Live</button>
    </div>
    {#if view && mode === 'sandbox'}
      <label>
        Format
        <select value={view.format} onchange={(e) => reset(e.currentTarget.value as DraftFormat, view!.our_side)}>
          <option value="RankedSolo">Ranked Solo/Duo</option>
          <option value="Tournament">Tournament</option>
        </select>
      </label>
      <label>
        We are
        <select value={view.our_side} onchange={(e) => reset(view!.format, e.currentTarget.value as Side)}>
          <option value="Blue">Blue side</option>
          <option value="Red">Red side</option>
        </select>
      </label>
      <span class="spacer"></span>
      <button onclick={() => run(commands.draftUndo())} disabled={!view.can_undo}>Undo</button>
      <button onclick={() => reset(view!.format, view!.our_side)} disabled={!view.can_undo}>Reset</button>
    {/if}
  </div>

  {#if error}<p class="error">{error}</p>{/if}

  {#if mode === 'live'}
    <p class="banner {banner.tone}" role="status">{banner.text}</p>
  {/if}

  {#if view && sandbox}
    <SeriesBar series={view.series} onstart={startSeries} onnext={nextGame} onend={endSeries} />
  {/if}

  {#if shown}
    <div class="turn {shown.turn?.side.toLowerCase() ?? ''}">
      {shown.turn?.text ?? (shown.complete ? 'Draft complete' : 'Waiting for the next turn')}
      {#if sandbox && rankedBans}
        <span class="ban-for" role="group" aria-label="Ban for">
          Ban for
          <button class="chip" aria-pressed={banSide === 'Blue'} onclick={() => (banSide = 'Blue')}>Blue</button>
          <button class="chip" aria-pressed={banSide === 'Red'} onclick={() => (banSide = 'Red')}>Red</button>
        </span>
      {/if}
    </div>
    <div class="board">
      <TeamColumn team={shown.blue} />
      <div class="center">
        <Suggestions view={shown} onpick={sandbox && !shown.complete ? add : undefined} />
        {#if sandbox && lib && !shown.complete}
          <div class="panel">
            <ChampionGrid champions={lib.champions} {taken} onpick={add} />
          </div>
        {/if}
      </div>
      <TeamColumn team={shown.red} />
    </div>
    <div class="lower">
      <PickOrder view={shown} />
      <BuildSoFar view={shown} />
      {#if sandbox && lib}<Players players={shown.players} champions={lib.champions} onchange={setPlayer} />{/if}
    </div>
  {:else if sandbox}
    <p class="muted">Loading…</p>
  {/if}
</section>

<style>
  .draft { display: flex; flex-direction: column; gap: 14px; }
  .topbar { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  .modes { display: flex; gap: 4px; }
  label { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 13px; }
  .spacer { flex: 1; }
  .error { color: var(--red-side); margin: 0; }
  .banner { margin: 0; font-size: 13px; color: var(--muted); }
  .banner.ok { color: var(--gold); }
  .banner.error { color: var(--red-side); }
  .turn {
    display: flex; align-items: center; justify-content: center; gap: 18px; padding: 8px;
    font-family: var(--heading-font); font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase;
    border-top: 1px solid var(--frame); border-bottom: 1px solid var(--frame); color: var(--gold);
  }
  .turn.blue { color: var(--blue-side); }
  .turn.red { color: var(--red-side); }
  .ban-for { display: flex; align-items: center; gap: 6px; font-family: Inter, 'Segoe UI', sans-serif; font-size: 12px; text-transform: none; letter-spacing: 0; color: var(--muted); }
  .board { display: flex; gap: 18px; align-items: flex-start; }
  .center { flex: 1; display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .lower { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 18px; }
</style>
