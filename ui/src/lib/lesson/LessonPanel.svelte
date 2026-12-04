<!-- Question, reveal and controls for the current lesson step. -->
<script lang="ts">
  import type { LessonController, LessonView } from './controller'
  import { choiceLabel, HEADINGS, scoreLine } from './text'
  import type { Lesson } from '../bindings'
  import { finite } from '../video/types'

  interface Props {
    lesson: Lesson
    controller: LessonController
    view: LessonView
  }

  let { lesson, controller, view }: Props = $props()

  const step = $derived(view.run ? lesson.steps[view.run.step] : undefined)
  const answer = $derived(view.run ? view.run.answers[view.run.step] : null)
  /** What pros did here, most likely first. */
  const probs = $derived(finite(step?.reveal.predicted?.probs ?? []).toSorted((a, b) => b[1] - a[1]))
  const expected = $derived(step?.reveal.actual?.[0] ?? probs[0]?.[0] ?? null)
  const send = (kind: 'Next' | 'Back' | 'Replay' | 'Skip' | 'ToggleSlow' | 'Restart') => controller.send({ kind })
</script>

<div class="panel" data-testid="lesson-panel" data-phase={view.phase}>
  {#if view.phase === 'Ready'}
    <p>{lesson.steps.length} moments to walk through. The video pauses at each one and asks what you'd do.</p>
    <button class="primary" onclick={() => controller.start()} data-testid="lesson-start" disabled={!lesson.steps.length}>Start lesson</button>
  {:else if view.phase === 'Finished'}
    <h4>{HEADINGS.finished}</h4>
    {#if view.score}
      <p data-testid="lesson-score">{scoreLine(view.score.matched, view.score.questions)}</p>
      {#if view.score.rewatch.length}
        <p>Worth a rewatch:</p>
        <ul>
          {#each view.score.rewatch as i (i)}<li>Step {i + 1} ({lesson.steps[i].question?.prompt.split(' · ')[0]})</li>{/each}
        </ul>
      {/if}
    {/if}
    <div class="row">
      <button onclick={() => send('Back')}>Back to last step</button>
      <button onclick={() => send('Restart')}>Start over</button>
    </div>
  {:else if step}
    <p class="progress">Step {view.run!.step + 1} of {lesson.steps.length}</p>
    {#if view.phase === 'Playing'}
      <p class="muted">Watch the lead-up…</p>
    {:else if view.phase === 'Question' && step.question}
      <h4>{HEADINGS.question}</h4>
      <p data-testid="lesson-prompt">{step.question.prompt}</p>
      <div class="choices">
        {#each step.question.choices as c (c)}
          <button onclick={() => controller.answer(c)} data-testid="choice-{c}">{choiceLabel(c)}</button>
        {/each}
      </div>
    {:else if view.phase === 'Reveal'}
      <div data-testid="lesson-reveal">
        {#if answer}
          <p class="you">You chose: <strong>{choiceLabel(answer)}</strong>{#if expected}{answer === expected ? ' — same as in the game.' : ` — in the game: ${choiceLabel(expected)}.`}{/if}</p>
        {/if}
        {#if step.reveal.predicted}
          <h4>{HEADINGS.pros}</h4>
          <ul class="probs">
            {#each probs.slice(0, 3) as [a, p] (a)}
              <li><span class="bar" style:width="{Math.round(p * 100)}%"></span>{choiceLabel(a)} {Math.round(p * 100)}%</li>
            {/each}
          </ul>
        {/if}
        <p data-testid="lesson-text">{step.reveal.text}</p>
        {#if step.reveal.cards.length}
          <h4>{HEADINGS.tags}</h4>
          {#each step.reveal.cards as card (card.code)}
            <div class="card"><strong>{card.title}</strong><span>{card.detail}</span></div>
          {/each}
        {/if}
        <p class="legend"><span class="dashed"></span> what pros did here <span class="solid"></span> what happened</p>
      </div>
    {/if}
    <div class="row">
      <button onclick={() => send('Back')} title="Previous step">◀ Back</button>
      <button onclick={() => send('Replay')} title="Replay this step">↺ Replay</button>
      <button onclick={() => send('ToggleSlow')} aria-pressed={view.run?.slow}>0.5×</button>
      <button onclick={() => send('Skip')}>Skip</button>
      {#if view.phase === 'Reveal'}<button class="primary" onclick={() => send('Next')} data-testid="lesson-next">Next ▶</button>{/if}
    </div>
  {/if}
  {#if view.error}<p class="error" role="alert">{view.error}</p>{/if}
</div>

<style>
  .panel { background: rgba(1, 10, 19, 0.92); border: 1px solid var(--frame, #463714); padding: 12px 14px; display: flex; flex-direction: column; gap: 8px; max-width: 380px; font-size: 13px; }
  h4 { margin: 4px 0 0; color: var(--gold, #c8aa6e); font-size: 12px; text-transform: uppercase; letter-spacing: 0.06em; }
  p { margin: 0; }
  .progress, .muted, .legend { color: var(--muted, #a09b8c); font-size: 12px; }
  .choices, .row { display: flex; flex-wrap: wrap; gap: 6px; }
  .probs { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 3px; }
  .probs li { position: relative; padding: 2px 6px; }
  .bar { position: absolute; inset: 0 auto 0 0; background: rgba(200, 170, 110, 0.25); z-index: -1; }
  .card { display: flex; flex-direction: column; border-left: 3px solid #e84057; padding-left: 8px; }
  .dashed, .solid { display: inline-block; width: 22px; border-top: 2px dashed #c8aa6e; vertical-align: middle; }
  .solid { border-top: 2px solid #0ac8b9; margin-left: 8px; }
  .error { color: #e84057; }
  button { background: #1e2328; color: inherit; border: 1px solid var(--frame, #463714); padding: 5px 10px; cursor: pointer; }
  button.primary { border-color: var(--gold, #c8aa6e); color: var(--gold, #c8aa6e); }
  button:disabled { opacity: 0.5; }
</style>
