<!--
  The puzzle board: the Summoner's Rift minimap (Data Dragon map11.png), every
  champion as its portrait with the role underneath, fog of war outside what the
  side to move can see, and the champion to move, which the player drags.
-->
<script lang="ts">
  import Icon from '../Icon.svelte'
  import { CHAMPION_SIGHT, fromPx, lenPx, nudge, NUDGE, offsetText, toPx, visibleEnemies, WARD_SIGHT, type Bounds, type Piece, type Puzzle, type Run, type Vec2, type Zone } from './engine'

  interface Props {
    puzzle: Puzzle
    run: Run
    size: number
    /** Map units the minimap covers (from the backend). */
    bounds: Bounds
    mapUrl: string | null
    /** A faint ring on the answer, after the player asks for a hint. */
    hint?: Zone | null
    /** The piece that just went back after a wrong drop (shakes once). */
    shake?: string | null
    ondrop: (piece: string, at: Vec2) => void
  }

  let { puzzle, run, size, bounds, mapUrl, hint = null, shake = null, ondrop }: Props = $props()
  // Unique per board, so two boards never share a fog mask.
  const uid = $props.id()
  const maskId = `sight-${uid}`

  const PORTRAIT = $derived(Math.round(Math.max(30, Math.min(48, size / 15))))
  const toMove = $derived(run.solved ? null : (puzzle.steps[run.step]?.piece ?? null))
  const visible = $derived(new Set(visibleEnemies(puzzle, run)))
  const allies = $derived(puzzle.pieces.filter((p) => p.side === puzzle.toMove))
  const ghosts = $derived(
    puzzle.pieces.filter((p) => p.side !== puzzle.toMove && !visible.has(p.id) && run.seen[p.id]).map((p) => ({ p, at: run.seen[p.id] })),
  )
  const shown = $derived(puzzle.pieces.filter((p) => p.side === puzzle.toMove || visible.has(p.id)))

  let boardEl: HTMLDivElement
  let drag = $state<{ id: string; x: number; y: number } | null>(null)
  // Keyboard play: arrows move the piece to move (in map units), Enter drops, Escape cancels.
  // A keyboard move belongs to one step; a drag or a new step makes it stale.
  let kb = $state<{ id: string; at: Vec2; step: number } | null>(null)
  const kbAt = $derived(kb && kb.id === toMove && kb.step === run.step ? kb.at : null)
  // Screen-reader feedback for keyboard moves.
  let announce = $state('')
  // After a keyboard drop, keep focus on the piece to move (a new element after a correct move).
  let refocus = false
  $effect(() => {
    void run
    if (!refocus) return
    refocus = false
    boardEl.querySelector<HTMLElement>('.piece.movable')?.focus()
  })

  function local(e: PointerEvent): Vec2 {
    const r = boardEl.getBoundingClientRect()
    return { x: Math.min(size, Math.max(0, e.clientX - r.left)), y: Math.min(size, Math.max(0, e.clientY - r.top)) }
  }
  function down(e: PointerEvent, id: string) {
    if (id !== toMove) return
    e.preventDefault()
    kb = null
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    drag = { id, ...local(e) }
  }
  function move(e: PointerEvent) {
    if (drag) drag = { id: drag.id, ...local(e) }
  }
  function up(e: PointerEvent) {
    if (!drag) return
    const { id } = drag
    const at = fromPx(local(e), size, bounds)
    drag = null
    ondrop(id, at)
  }
  function key(e: KeyboardEvent, id: string) {
    if (id !== toMove) return
    const from = kbAt ?? run.at[id]
    const moved = nudge(from, e.key, bounds)
    if (moved) {
      kb = { id, at: moved, step: run.step }
      const name = puzzle.pieces.find((p) => p.id === id)?.name ?? id
      // Text that changes with every move, so a screen reader reads each one.
      // The clamp stopped or shortened the step: say so rather than repeat an offset.
      const step = Math.abs(moved.x - from.x) + Math.abs(moved.y - from.y)
      announce = step < NUDGE ? `${name} is at the map edge` : offsetText(name, run.at[id], moved)
    } else if (e.key === 'Enter' || e.key === ' ') {
      const at = kbAt
      kb = null
      if (at) {
        refocus = true
        ondrop(id, at)
      }
    } else if (e.key === 'Escape') {
      kb = null
    } else {
      return
    }
    e.preventDefault()
  }
  function posOf(id: string): Vec2 {
    if (drag && drag.id === id) return { x: drag.x, y: drag.y }
    if (kbAt && id === toMove) return toPx(kbAt, size, bounds)
    return toPx(run.at[id], size, bounds)
  }
</script>

<div class="board" bind:this={boardEl} style:width="{size}px" style:height="{size}px" data-testid="puzzle-board">
  <p class="announce" role="status">{announce}</p>
  {#if mapUrl}
    <img src={mapUrl} alt="Summoner's Rift minimap" width={size} height={size} draggable="false" />
  {:else}
    <div class="nomap">The Summoner's Rift minimap downloads on first start.</div>
  {/if}

  <svg width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
    <defs>
      <mask id={maskId}>
        <rect width={size} height={size} fill="white" />
        {#each allies as a (a.id)}
          {@const c = toPx(run.at[a.id], size, bounds)}
          <circle cx={c.x} cy={c.y} r={lenPx(CHAMPION_SIGHT, size, bounds)} fill="black" />
        {/each}
        {#each run.wards as w, i (i)}
          {@const c = toPx(w, size, bounds)}
          <circle cx={c.x} cy={c.y} r={lenPx(WARD_SIGHT, size, bounds)} fill="black" />
        {/each}
      </mask>
    </defs>
    <rect class="fog" width={size} height={size} mask="url(#{maskId})" />
    {#each run.wards as w, i (i)}
      {@const c = toPx(w, size, bounds)}
      <circle class="ward-sight" cx={c.x} cy={c.y} r={lenPx(WARD_SIGHT, size, bounds)} />
      <circle class="ward" cx={c.x} cy={c.y} r={Math.max(4, PORTRAIT / 7)} />
    {/each}
    {#if hint}
      {@const c = toPx(hint.at, size, bounds)}
      <circle class="hint" cx={c.x} cy={c.y} r={lenPx(hint.r, size, bounds)} />
    {/if}
  </svg>

  {#each ghosts as { p, at } (p.id)}
    {@const c = toPx(at, size, bounds)}
    <div class="piece ghost" style:left="{c.x}px" style:top="{c.y}px" style:--s="{PORTRAIT}px" title="{p.name}, last seen here">
      <Icon kind="champion" name={p.champion} size={PORTRAIT} side={p.side} />
      <span class="q">?</span>
      <span class="role">{p.role}</span>
    </div>
  {/each}

  {#snippet face(p: Piece)}
    <Icon kind="champion" name={p.champion} size={PORTRAIT} side={p.side} />
    <span class="role" class:red={p.side === 'Red'}>{p.id === puzzle.you ? 'YOU' : p.role}</span>
  {/snippet}

  {#each shown as p (p.id)}
    {@const c = posOf(p.id)}
    {#if p.id === toMove}
      <!-- The piece to move: drag it, or arrows + Enter (Escape cancels). -->
      <div
        class="piece movable"
        class:you={p.id === puzzle.you}
        class:dragging={drag?.id === p.id || kbAt !== null}
        class:shake={shake === p.id}
        style:left="{c.x}px"
        style:top="{c.y}px"
        style:--s="{PORTRAIT}px"
        role="button"
        tabindex="0"
        aria-label="Drag {p.name}, or move with the arrow keys and press Enter"
        onkeydown={(e) => key(e, p.id)}
        onblur={() => (kb = null)}
        onpointerdown={(e) => down(e, p.id)}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={() => (drag = null)}
      >
        {@render face(p)}
      </div>
    {:else}
      <div
        class="piece"
        class:you={p.id === puzzle.you}
        class:shake={shake === p.id}
        style:left="{c.x}px"
        style:top="{c.y}px"
        style:--s="{PORTRAIT}px"
        role="img"
        aria-label="{p.name}, {p.role}"
      >
        {@render face(p)}
      </div>
    {/if}
  {/each}
</div>

<style>
  .announce { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; margin: 0; }
  .board { position: relative; flex: none; overflow: hidden; background: #0a1428; border: 1px solid var(--frame-strong); user-select: none; touch-action: none; }
  img, svg { position: absolute; inset: 0; }
  img { pointer-events: none; }
  svg { pointer-events: none; }
  .nomap { position: absolute; inset: 0; display: grid; place-items: center; color: var(--muted); padding: 24px; text-align: center; }
  .fog { fill: #010a13; opacity: 0.55; }
  .ward-sight { fill: rgba(240, 230, 210, 0.08); stroke: rgba(240, 230, 210, 0.5); stroke-dasharray: 4 4; }
  .ward { fill: #f0e6d2; stroke: #010a13; stroke-width: 2; }
  .hint { fill: rgba(200, 170, 110, 0.15); stroke: var(--gold); stroke-width: 2; stroke-dasharray: 6 4; }

  .piece {
    position: absolute; width: var(--s); height: var(--s); margin-left: calc(var(--s) / -2); margin-top: calc(var(--s) / -2);
    border-radius: 50%; transition: left 0.6s ease, top 0.6s ease, opacity 0.3s; z-index: 1;
  }
  .piece.you :global(.icon) { box-shadow: 0 0 0 2px var(--gold-bright); }
  .piece.movable { cursor: grab; z-index: 3; }
  .piece.movable::before {
    content: ''; position: absolute; inset: -6px; border-radius: 50%; border: 2px solid var(--gold);
    animation: pulse 1.4s ease-in-out infinite;
  }
  .piece.movable:focus-visible { outline: 2px solid var(--gold-bright); outline-offset: 4px; }
  .piece.dragging { cursor: grabbing; transition: none; z-index: 4; transform: scale(1.12); }
  .piece.ghost { opacity: 0.45; filter: grayscale(1); z-index: 0; }
  .q { position: absolute; inset: 0; display: grid; place-items: center; font-weight: 700; font-size: calc(var(--s) * 0.5); color: #fff; text-shadow: 0 0 4px #000; }
  .role {
    position: absolute; top: calc(100% + 1px); left: 50%; transform: translateX(-50%);
    padding: 0 4px; font-size: 10px; font-weight: 700; letter-spacing: 0.06em; line-height: 14px;
    background: #010a13; color: var(--blue-side); border: 1px solid currentColor; white-space: nowrap;
  }
  .role.red { color: var(--red-side); }
  .piece.you .role { color: var(--gold-bright); }
  .shake { animation: shake 0.4s; }
  @keyframes pulse { 0%, 100% { opacity: 0.35; transform: scale(0.96); } 50% { opacity: 1; transform: scale(1.06); } }
  @keyframes shake { 0%, 100% { translate: 0; } 25% { translate: -6px; } 75% { translate: 6px; } }
  @media (prefers-reduced-motion: reduce) {
    .piece { transition: none; }
    .piece.movable::before, .shake { animation: none; }
  }
</style>
