<!-- Slot → champion assignments and trades from the pick-order planner. -->
<script lang="ts">
  import Icon from '../../lib/Icon.svelte'
  import type { DraftView } from '../../lib/bindings'

  let { view }: { view: DraftView } = $props()
</script>

<div class="panel">
  <h2>Pick order {#if view.stub}<span class="stub-badge" title="No trained draft model: see Settings">no model</span>{/if}</h2>
  {#if view.plan.rows.length === 0}
    <p class="muted">No open pick slots.</p>
  {:else}
    <ol>
      {#each view.plan.rows as r (r.slot)}
        <li class:trade={r.slot !== r.for_slot}>
          <Icon kind="champion" name={r.champion} size={32} side={view.our_side} />
          <span>{r.text}</span>
        </li>
      {/each}
    </ol>
  {/if}
  {#each view.plan.trades as t (t)}<p class="trade-line">{t}</p>{/each}
  {#each view.plan.notes as n (n)}<p class="muted note">{n}</p>{/each}
</div>

<style>
  h2 { margin-bottom: 10px; }
  ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  li { display: flex; align-items: center; gap: 10px; }
  li.trade span { color: var(--blue-side); }
  .trade-line { color: var(--blue-side); margin: 8px 0 0; }
  .note { font-size: 12px; margin: 4px 0 0; }
</style>
