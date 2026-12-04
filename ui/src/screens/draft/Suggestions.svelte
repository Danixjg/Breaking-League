<!-- Top 5 bans or picks for the side to move, each with its evidence lines. -->
<script lang="ts">
  import Icon from '../../lib/Icon.svelte'
  import type { DraftView } from '../../lib/bindings'

  let { view, onpick }: { view: DraftView; onpick?: (id: string) => void } = $props()
  const what = $derived(view.turn?.kind === 'Ban' ? 'bans' : 'picks')
</script>

<div class="panel suggestions">
  <h2>
    {#if view.suggestions_for}
      Suggested {what} for {view.suggestions_for}{#if view.suggestion_role}&nbsp;· {view.suggestion_role}{/if}
    {:else}
      Draft complete
    {/if}
    {#if view.stub}<span class="stub-badge" title="No trained draft model loaded: suggestions carry no statistics. See Settings for how to build it.">no model</span>{/if}
  </h2>
  <ol>
    {#each view.suggestions as s, i (s.champion)}
      <li>
        <button class="row" disabled={!onpick} onclick={() => onpick?.(s.champion)} title={onpick ? `Add ${s.name}` : s.name}>
          <span class="rank">{i + 1}</span>
          <Icon kind="champion" name={s.champion} size={40} side={view.suggestions_for} />
          <span class="body">
            <span class="name">{s.name}</span>
            {#each s.evidence as e, j (j)}
              <span class="evidence">{e}</span>
            {:else}
              <span class="evidence">No statistics (model not built)</span>
            {/each}
          </span>
        </button>
      </li>
    {/each}
  </ol>
</div>

<style>
  h2 { margin-bottom: 10px; }
  ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; text-align: left; background: none; border: 1px solid transparent; padding: 4px 6px; }
  .row:hover:not(:disabled) { border-color: var(--frame-strong); background: var(--panel-2); }
  .row:disabled { opacity: 1; cursor: default; }
  .rank { width: 16px; color: var(--gold); font-family: var(--heading-font); }
  .body { display: flex; flex-direction: column; gap: 1px; }
  .name { font-weight: 600; }
  .evidence { font-size: 12px; color: var(--muted); }
</style>
