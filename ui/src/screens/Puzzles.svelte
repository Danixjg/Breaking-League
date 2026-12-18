<!--
  Puzzles: macro positions on Summoner's Rift, played like chess puzzles.
  Drag the champion to move; a wrong move goes back, a right one stays and the
  other champions answer, until the puzzle is solved.
-->
<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core'
  import { onDestroy } from 'svelte'
  import { commands } from '../lib/bindings'
  import Board from '../lib/puzzle/Board.svelte'
  import { boundsFrom, drop, start, type Bounds, type Vec2, type Zone } from '../lib/puzzle/engine'
  import { PUZZLES } from '../lib/puzzle/puzzles'

  const puzzle = PUZZLES[0]
  let run = $state(start(puzzle))
  let feedback = $state<{ ok: boolean; text: string } | null>(null)
  let hint = $state<Zone | null>(null)
  let shake = $state<string | null>(null)
  let mapUrl = $state<string | null>(null)
  let bounds = $state<Bounds | null>(null)
  let w = $state(0)
  let h = $state(0)
  const size = $derived(Math.max(280, Math.floor(Math.min(w, h))))

  let boardError = $state<string | null>(null)
  commands
    .puzzleBoard()
    .then((b) => {
      mapUrl = b.minimap ? convertFileSrc(b.minimap) : null
      bounds = boundsFrom(b.bounds)
      if (!bounds) boardError = 'The map area for the board is unusable.'
    })
    .catch((e) => {
      console.error(e)
      boardError = 'Could not load the board.'
    })

  let timer: ReturnType<typeof setTimeout> | undefined
  onDestroy(() => clearTimeout(timer))

  const step = $derived(puzzle.steps[run.step])

  // Once solved, the board has nothing to move: focus "Play again".
  let playAgain = $state<HTMLButtonElement | null>(null)
  $effect(() => {
    if (run.solved) playAgain?.focus()
  })

  function onDrop(piece: string, at: Vec2) {
    const out = drop(puzzle, run, piece, at)
    if (out.kind === 'ignored') return
    run = out.run
    hint = null
    clearTimeout(timer)
    if (out.kind === 'wrong') {
      feedback = { ok: false, text: out.reason }
      shake = piece
      timer = setTimeout(() => (shake = null), 450)
    } else {
      feedback = out.run.solved ? null : { ok: true, text: 'Correct' }
    }
  }

  function restart() {
    run = start(puzzle)
    feedback = null
    hint = null
  }
</script>

<div class="puzzles">
  <div class="stage" bind:clientWidth={w} bind:clientHeight={h}>
    {#if bounds}
      <Board {puzzle} {run} {size} {bounds} {mapUrl} {hint} {shake} ondrop={onDrop} />
    {:else if boardError}
      <p class="muted" role="alert">{boardError}</p>
    {:else}
      <p class="muted">Loading the board…</p>
    {/if}
  </div>

  <aside class="side panel">
    <p class="meta">{puzzle.title}{#if puzzle.rating !== null} · <span class="rating">{puzzle.rating}</span>{/if}</p>
    <p class="tomove"><span class="dot" class:red={puzzle.toMove === 'Red'}></span>{puzzle.toMove} to move</p>
    <p class="clock">{puzzle.clock} · {puzzle.objective}</p>

    <ol class="steps" aria-label="Moves">
      {#each puzzle.steps as s, i (i)}
        <li class:done={i < run.step} class:now={i === run.step && !run.solved}>{i < run.step ? '✓' : i + 1}</li>
      {/each}
    </ol>

    {#if run.solved}
      <div class="solved" role="status">
        <h2>Solved</h2>
        <p>{run.mistakes === 0 ? 'No mistakes.' : `${run.mistakes} ${run.mistakes === 1 ? 'mistake' : 'mistakes'}.`}</p>
        <p class="lesson">{puzzle.solution}</p>
        <button class="action" bind:this={playAgain} onclick={restart}>Play again</button>
      </div>
    {:else}
      <p class="prompt">{step.prompt}</p>
      <p class="feedback" class:ok={feedback?.ok} class:bad={feedback && !feedback.ok} role="status">{feedback?.text ?? ''}</p>
      <div class="row">
        <button onclick={() => (hint = step.target)} disabled={hint !== null}>Hint</button>
        <button onclick={restart}>Restart</button>
      </div>
    {/if}

    <p class="note">Example puzzle. Real ones come from pro games.</p>
  </aside>
</div>

<style>
  .puzzles { display: flex; gap: 22px; height: 100%; min-height: 480px; }
  .stage { flex: 1; min-width: 0; display: grid; place-items: center; overflow: hidden; }
  .side { width: 250px; flex: none; display: flex; flex-direction: column; gap: 12px; align-self: flex-start; }
  .meta { margin: 0; color: var(--muted); font-size: 12px; letter-spacing: 0.06em; text-transform: uppercase; }
  .rating { color: var(--gold); }
  .tomove { margin: 0; display: flex; align-items: center; gap: 8px; font-family: var(--heading-font); font-size: 18px; color: var(--gold-bright); }
  .dot { width: 12px; height: 12px; border-radius: 50%; background: var(--blue-side); }
  .dot.red { background: var(--red-side); }
  .clock { margin: 0; color: var(--muted); font-variant-numeric: tabular-nums; }
  .steps { display: flex; gap: 8px; margin: 0; padding: 0; list-style: none; }
  .steps li { width: 26px; height: 26px; display: grid; place-items: center; border: 1px solid var(--frame-strong); border-radius: 50%; font-size: 12px; color: var(--muted); }
  .steps li.now { border-color: var(--gold); color: var(--gold-bright); }
  .steps li.done { background: var(--blue-side); border-color: var(--blue-side); color: #010a13; font-weight: 700; }
  .prompt { margin: 0; font-size: 17px; font-weight: 600; color: var(--text); }
  .feedback { margin: 0; min-height: 40px; font-size: 13px; }
  .feedback.ok { color: #3ec98d; }
  .feedback.bad { color: var(--red-side); }
  .row { display: flex; gap: 8px; }
  .solved { display: flex; flex-direction: column; gap: 8px; }
  .solved p { margin: 0; }
  .lesson { color: var(--muted); }
  .note { margin: 6px 0 0; font-size: 11px; color: var(--muted); }
</style>
