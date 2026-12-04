<!-- One team's 5 bans and 5 picks; the slot being filled glows in the team colour.
     A ban turn used without banning (name set, no champion) shows a struck-out slot. -->
<script lang="ts">
  import Icon from '../../lib/Icon.svelte'
  import type { SideView } from '../../lib/bindings'

  let { team }: { team: SideView } = $props()
</script>

<div class="team {team.side.toLowerCase()}">
  <h2>{team.side} side {#if team.ours}<span class="you">You</span>{/if}</h2>
  <ul class="bans" aria-label="{team.side} bans">
    {#each team.bans as b, i (i)}
      <li class:active={b.active}>
        {#if b.champion}
          <Icon kind="champion" name={b.champion} size={34} banned />
        {:else if b.name}
          <span class="empty ban skipped" role="img" aria-label={b.name} title={b.name}></span>
        {:else}
          <span class="empty ban" role="img" aria-label="Empty ban slot"></span>
        {/if}
      </li>
    {/each}
  </ul>
  <ol class="picks" aria-label="{team.side} picks">
    {#each team.picks as p, i (i)}
      <li class:active={p.active}>
        {#if p.champion}
          <Icon kind="champion" name={p.champion} size={56} side={team.side} />
        {:else}
          <span class="empty pick" role="img" aria-label="Empty pick slot"></span>
        {/if}
        <span class="text">
          <span class="name">{p.name ?? (p.active ? 'Picking…' : '')}</span>
          {#if p.label}<span class="label">{p.label}</span>{/if}
        </span>
      </li>
    {/each}
  </ol>
</div>

<style>
  .team { display: flex; flex-direction: column; gap: 12px; width: 260px; flex: none; }
  .blue h2 { color: var(--blue-side); }
  .red h2 { color: var(--red-side); text-align: right; }
  .red .picks li { flex-direction: row-reverse; text-align: right; }
  .red .bans { flex-direction: row-reverse; }
  .you {
    font-family: Inter, 'Segoe UI', sans-serif; font-size: 11px; color: var(--gold); border: 1px solid var(--frame-strong);
    padding: 0 6px; margin: 0 6px; vertical-align: middle;
  }
  ul, ol { list-style: none; margin: 0; padding: 0; }
  .bans { display: flex; gap: 6px; }
  .bans li { border-radius: 50%; line-height: 0; }
  .picks { display: flex; flex-direction: column; gap: 8px; width: 100%; }
  .picks li {
    display: flex; align-items: center; gap: 12px; padding: 6px 10px; border: 1px solid var(--frame);
    background: linear-gradient(90deg, var(--panel) 0%, var(--bg) 100%); min-height: 70px;
  }
  .red .picks li { background: linear-gradient(270deg, var(--panel) 0%, var(--bg) 100%); }
  .blue li.active { border-color: var(--blue-side); box-shadow: 0 0 12px -2px var(--blue-side); }
  .red li.active { border-color: var(--red-side); box-shadow: 0 0 12px -2px var(--red-side); }
  .bans li.active { box-shadow: 0 0 0 2px var(--gold); }
  .empty { display: inline-block; border: 1px solid var(--frame-strong); border-radius: 50%; background: var(--bg); flex: none; }
  .empty.ban { width: 34px; height: 34px; }
  .empty.skipped {
    background: linear-gradient(135deg, transparent 46%, var(--muted) 46%, var(--muted) 54%, transparent 54%), var(--bg);
  }
  .empty.pick { width: 56px; height: 56px; }
  .text { display: flex; flex-direction: column; gap: 2px; }
  .name { font-weight: 600; }
  .label { color: var(--muted); font-size: 12px; }
</style>
