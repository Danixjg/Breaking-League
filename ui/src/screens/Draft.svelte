<!-- Draft: two team columns, suggestions with evidence, pick order. Sandbox mode lets
     you click picks/bans, undo, reset, switch format and set players' roles/pools. -->
<script lang="ts">
  import { commands, type DraftFormat, type DraftView, type Library, type Role, type Side } from '../lib/bindings'
  import { takenChampions } from '../lib/draft'
  import { loadLibrary } from '../lib/libraryStore'
  import ChampionGrid from './draft/ChampionGrid.svelte'
  import PickOrder from './draft/PickOrder.svelte'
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
  loadLibrary().then((l) => (lib = l))

  const rankedBans = $derived(view?.format === 'RankedSolo' && view.turn?.kind === 'Ban')
  const taken = $derived(view ? takenChampions(view.blue, view.red) : new Set<string>())

  function add(champion: string) {
    run(commands.draftApply(champion, rankedBans ? banSide : null))
  }
  function reset(format: DraftFormat, side: Side) {
    run(commands.draftReset(format, side))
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
    <div class="panel">
      <h2>Live champ select</h2>
      <p class="muted">Reading the League client arrives with the lcu-client crate. Use Sandbox meanwhile.</p>
    </div>
  {:else if view}
    <div class="turn {view.turn?.side.toLowerCase() ?? ''}">
      {view.turn?.text ?? 'Draft complete'}
      {#if rankedBans}
        <span class="ban-for" role="group" aria-label="Ban for">
          Ban for
          <button class="chip" aria-pressed={banSide === 'Blue'} onclick={() => (banSide = 'Blue')}>Blue</button>
          <button class="chip" aria-pressed={banSide === 'Red'} onclick={() => (banSide = 'Red')}>Red</button>
        </span>
      {/if}
    </div>
    <div class="board">
      <TeamColumn team={view.blue} />
      <div class="center">
        <Suggestions {view} onpick={view.complete ? undefined : add} />
        {#if lib && !view.complete}
          <div class="panel">
            <ChampionGrid champions={lib.champions} {taken} onpick={add} />
          </div>
        {/if}
      </div>
      <TeamColumn team={view.red} />
    </div>
    <div class="lower">
      <PickOrder {view} />
      {#if lib}<Players players={view.players} champions={lib.champions} onchange={setPlayer} />{/if}
    </div>
  {:else}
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
  .lower { display: grid; grid-template-columns: 1fr 1fr; gap: 18px; }
</style>
