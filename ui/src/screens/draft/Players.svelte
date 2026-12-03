<!-- Sandbox: each of our players' role and champion pool (comma-separated names). -->
<script lang="ts">
  import type { LibraryChampion, PlayerView, Role } from '../../lib/bindings'
  import { parsePool, poolText } from '../../lib/draft'

  let {
    players,
    champions,
    onchange,
  }: {
    players: PlayerView[]
    champions: LibraryChampion[]
    onchange: (slot: number, role: Role, pool: string[] | null) => Promise<void>
  } = $props()

  const roles: Role[] = ['Top', 'Jungle', 'Mid', 'Bot', 'Support']
  let errors = $state<Record<number, string>>({})

  async function setPool(p: PlayerView, text: string) {
    const { ids, unknown } = parsePool(text, champions)
    errors[p.pick_slot] = unknown.length ? `Unknown: ${unknown.join(', ')}` : ''
    await onchange(p.pick_slot, p.role, ids.length ? ids : null)
  }
</script>

<div class="panel">
  <h2>Our players</h2>
  <table>
    <thead><tr><th>Slot</th><th>Role</th><th>Champion pool (empty = any)</th></tr></thead>
    <tbody>
      {#each players as p (p.pick_slot)}
        <tr>
          <td>{p.pick_slot}</td>
          <td>
            <select value={p.role} aria-label="Role of slot {p.pick_slot}" onchange={(e) => onchange(p.pick_slot, e.currentTarget.value as Role, p.pool)}>
              {#each roles as r (r)}<option value={r}>{r}</option>{/each}
            </select>
          </td>
          <td>
            <input
              type="text"
              value={poolText(p.pool, champions)}
              placeholder="e.g. Gnar, Jax"
              aria-label="Champion pool of slot {p.pick_slot}"
              onchange={(e) => setPool(p, e.currentTarget.value)}
            />
            {#if errors[p.pick_slot]}<span class="err">{errors[p.pick_slot]}</span>{/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  h2 { margin-bottom: 10px; }
  table { width: 100%; border-collapse: collapse; }
  th { text-align: left; font-weight: 500; color: var(--muted); font-size: 12px; padding-bottom: 4px; }
  td { padding: 3px 6px 3px 0; vertical-align: top; }
  td:first-child { color: var(--gold); width: 36px; padding-top: 8px; }
  input { width: 100%; }
  .err { display: block; color: var(--red-side); font-size: 12px; }
</style>
