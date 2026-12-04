<!-- Searchable champion picker. Taken champions are greyed out and can't be clicked. -->
<script lang="ts">
  import Icon from '../../lib/Icon.svelte'
  import type { LibraryChampion } from '../../lib/bindings'
  import { filterChampions } from '../../lib/libraryFilter'

  let {
    champions,
    taken = new Set<string>(),
    disabled = false,
    onpick,
  }: { champions: LibraryChampion[]; taken?: Set<string>; disabled?: boolean; onpick: (id: string) => void } = $props()

  let query = $state('')
  const shown = $derived(filterChampions(champions, query, null, null))
</script>

<div class="picker">
  <input type="search" placeholder="Search champions" bind:value={query} aria-label="Search champions" />
  <ul>
    {#each shown as c (c.id)}
      <li>
        <button disabled={disabled || taken.has(c.id)} onclick={() => onpick(c.id)} title={c.name}>
          <Icon kind="champion" name={c.id} size={44} banned={taken.has(c.id)} />
          <span>{c.name}</span>
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .picker { display: flex; flex-direction: column; gap: 8px; min-height: 0; }
  input { width: 100%; }
  ul {
    list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(70px, 1fr));
    gap: 4px; overflow-y: auto; max-height: 300px;
  }
  button {
    display: flex; flex-direction: column; align-items: center; gap: 3px; width: 100%; padding: 4px 2px;
    background: none; border: 1px solid transparent;
  }
  button:hover:not(:disabled) { border-color: var(--frame-strong); background: var(--panel); }
  span { font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
</style>
