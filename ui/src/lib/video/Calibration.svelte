<!--
  Sync calibration: scrub to a moment you recognise, pick the matching event.
  Shows how well the anchors agree (residuals) and lets the user draw the video's
  own minimap once.
-->
<script lang="ts">
  import { videoApi } from './api'
  import type { Player } from './player'
  import { clock } from './sync'
  import type { AnchorCandidate, SyncState } from './types'

  interface Props {
    player: Player | null
    videoId: string
    gameId: string
    candidates: AnchorCandidate[]
    sync: SyncState | null
    drawingMinimap: boolean
    onsync: (s: SyncState) => void
    ondrawminimap: (on: boolean) => void
  }

  let { player, videoId, gameId, candidates, sync, drawingMinimap, onsync, ondrawminimap }: Props = $props()
  let error = $state<string | null>(null)
  let manual = $state('')

  const ids = $derived({ videoId, gameId })
  const regular = $derived(candidates.filter((c) => !c.suggested))
  const suggested = $derived(candidates.filter((c) => c.suggested))
  /** Residuals above this are worth a look (misclick, or a pause between anchors). */
  const WARN_S = 2

  async function run(p: Promise<SyncState>) {
    try {
      onsync(await p)
      error = null
    } catch (e) {
      error = String(e)
    }
  }

  function pick(c: AnchorCandidate) {
    if (!player) return
    void run(videoApi.addAnchor(ids, player.position(), c.game_t))
  }

  function addManual() {
    const m = /^(\d+):([0-5]\d)$/.exec(manual.trim())
    if (!m || !player) {
      error = 'Type the game clock as m:ss, e.g. 14:05.'
      return
    }
    void run(videoApi.addAnchor(ids, player.position(), Number(m[1]) * 60 + Number(m[2])))
  }

  function residual(i: number): number | null {
    return sync?.residuals.find((r) => r.index === i)?.residual_s ?? null
  }
</script>

<section class="calibration" data-testid="calibration">
  <h3>Sync the recording</h3>
  <p class="hint">Pause on a moment you recognise, then pick it below. Two or more anchors are best for broadcasts.</p>

  <ul class="candidates">
    {#each regular as c (c.kind + c.game_t)}
      <li><button onclick={() => pick(c)} disabled={!player} data-testid="anchor-{c.kind}">{c.label}</button></li>
    {/each}
  </ul>
  {#if suggested.length}
    <p class="hint">Pauses make the video run while the game clock stops; anchor both ends:</p>
    <ul class="candidates">
      {#each suggested as c (c.kind + c.game_t)}
        <li><button onclick={() => pick(c)} disabled={!player}>{c.label}</button></li>
      {/each}
    </ul>
  {/if}
  <form class="manual" onsubmit={(e) => (e.preventDefault(), addManual())}>
    <label>Game clock on screen <input bind:value={manual} placeholder="14:05" size="6" /></label>
    <button type="submit" disabled={!player}>Anchor here</button>
  </form>

  {#if sync && sync.anchors.length}
    <table>
      <thead><tr><th>Video</th><th>Game</th><th title="How far this anchor is from where the others put it">Off by</th><th></th></tr></thead>
      <tbody>
        {#each sync.anchors as [v, g], i (v)}
          {@const r = residual(i)}
          <tr>
            <td><button class="link" onclick={() => player?.seek(v)}>{clock(v)}</button></td>
            <td>{clock(g)}</td>
            <td class:bad={r !== null && Math.abs(r) > WARN_S}>{r === null ? '–' : `${r > 0 ? '+' : ''}${r.toFixed(1)} s`}</td>
            <td><button onclick={() => run(videoApi.removeAnchor(ids, i))} aria-label="Remove anchor">✕</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}

  <div class="minimap-rect">
    <button onclick={() => ondrawminimap(!drawingMinimap)} aria-pressed={drawingMinimap}>
      {drawingMinimap ? 'Drag over the video’s minimap…' : sync?.minimap ? 'Redraw video minimap' : 'Mark video minimap (optional)'}
    </button>
    {#if sync?.minimap}<button onclick={() => run(videoApi.setMinimap(ids, null))}>Clear</button>{/if}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  .calibration { display: flex; flex-direction: column; gap: 8px; }
  h3 { margin: 0; font-size: 14px; color: var(--gold, #c8aa6e); text-transform: uppercase; letter-spacing: 0.06em; }
  .hint { margin: 0; font-size: 12px; color: var(--muted, #a09b8c); }
  .candidates { display: flex; flex-wrap: wrap; gap: 6px; list-style: none; margin: 0; padding: 0; }
  table { border-collapse: collapse; font-size: 13px; font-variant-numeric: tabular-nums; }
  td, th { padding: 2px 8px; text-align: left; }
  .bad { color: #e84057; }
  .manual { display: flex; gap: 6px; align-items: center; font-size: 13px; }
  .minimap-rect { display: flex; gap: 6px; }
  .link { background: none; border: none; color: #0ac8b9; padding: 0; text-decoration: underline; }
  .error { color: #e84057; margin: 0; font-size: 13px; }
  button, input { background: #1e2328; color: inherit; border: 1px solid var(--frame, #463714); padding: 4px 8px; cursor: pointer; }
</style>
