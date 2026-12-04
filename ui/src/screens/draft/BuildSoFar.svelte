<!-- "Your build so far": the build for one of our picked champions into the enemy
     picks locked so far; updates as picks lock. Opens the full Builds page. -->
<script lang="ts">
  import Icon from '../../lib/Icon.svelte'
  import { commands, type BuildsView, type DraftView } from '../../lib/bindings'
  import { buildSoFar } from '../../lib/builds'
  import { nav } from '../../lib/nav.svelte'

  let { view }: { view: DraftView } = $props()
  let chosen = $state<string | null>(null)
  let build = $state<BuildsView | null>(null)

  const input = $derived(buildSoFar(view, chosen))
  const key = $derived(`${input.champion}|${input.enemies.join(',')}`)

  $effect(() => {
    void key
    const { champion, enemies } = input
    if (!champion) {
      build = null
      return
    }
    commands
      .buildPlan(champion, null, enemies, null)
      .then((b) => (build = b))
      .catch(() => (build = null))
  })
</script>

<div class="panel build-so-far">
  <h2>Your build so far</h2>
  {#if !input.champion}
    <p class="muted small">Pick a champion to see its build into the enemy team.</p>
  {:else}
    <div class="mine" role="radiogroup" aria-label="Build for">
      {#each input.mine as c (c)}
        <button class="pick" role="radio" aria-checked={c === input.champion} onclick={() => (chosen = c)}>
          <Icon kind="champion" name={c} size={28} side={view.our_side} />
        </button>
      {/each}
    </div>
    {#if build}
      <p class="small">
        {build.champion.name} ({build.role}) into
        {#if input.enemies.length}<span class="bucket">{build.profile.bucket}</span>
          ({input.enemies.length}/5 enemies){:else}an unknown comp{/if}
      </p>
      <div class="items">
        {#if build.boots}<Icon kind="item" name={String(build.boots.item)} size={28} />{/if}
        {#each build.core.slice(0, 3) as it (it.item)}
          <span title="{it.name}: {it.rate}%{it.lift ? ` (${it.lift})` : ''}"><Icon kind="item" name={String(it.item)} size={28} /></span>
        {/each}
      </div>
      {#if build.model_missing}<p class="muted small">No item model loaded.</p>{/if}
      <button class="link" onclick={() => nav.go('builds', { champion: input.champion! })}>Full build</button>
    {/if}
  {/if}
</div>

<style>
  .build-so-far { display: flex; flex-direction: column; gap: 6px; }
  h2 { margin: 0; }
  .mine, .items { display: flex; gap: 6px; align-items: center; }
  .pick { background: none; border: 2px solid transparent; padding: 0; border-radius: 50%; }
  .pick[aria-checked='true'] { border-color: var(--gold); }
  .bucket { color: var(--gold); }
  .small { font-size: 12px; margin: 0; }
  .link { align-self: flex-start; background: none; border: none; padding: 0; color: var(--gold-bright); text-decoration: underline; cursor: pointer; font-size: 12px; }
</style>
