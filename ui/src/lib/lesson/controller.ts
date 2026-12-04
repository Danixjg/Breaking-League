/**
 * Drives a lesson: sends events to the Rust state machine (`lesson_apply`) and
 * carries out the cue it returns on a clock (the synced video, or a plain game
 * clock when there's no recording).
 */
import type { Cue as RawCue, Lesson, LessonRun, MacroAction, Phase, RunEvent, Score } from '../bindings'
import type { Finite } from '../video/types'

/** What the UI does next; `speed` is a finite playback rate. */
export type Cue = Finite<RawCue>

export interface LessonBackend {
  newRun(lesson: Lesson): Promise<LessonRun>
  apply(lesson: Lesson, run: LessonRun, ev: RunEvent): Promise<{ run: LessonRun; cue: Cue }>
  score(lesson: Lesson, run: LessonRun): Promise<Score>
}

/** Playback in game seconds. */
export interface LessonClock {
  seekGame(t: number): Promise<void>
  play(): void
  pause(): void
  setSpeed(x: number): void
  /** Called with the game time of each displayed frame / tick. Returns an unsubscribe. */
  onGameTime(cb: (t: number) => void): () => void
}

export interface LessonView {
  phase: Phase
  run: LessonRun | null
  cue: Cue | null
  score: Score | null
  error: string | null
}

export class LessonController {
  view: LessonView = { phase: 'Ready', run: null, cue: null, score: null, error: null }
  private watcher: (() => void) | null = null
  /** Bumped on every Play cue so an old watcher can't pause a newer step. */
  private generation = 0
  private subscribers = new Set<(v: LessonView) => void>()
  private queue: Promise<void> = Promise.resolve()
  private disposed = false

  constructor(
    readonly lesson: Lesson,
    private backend: LessonBackend,
    private clock: LessonClock,
  ) {}

  subscribe(cb: (v: LessonView) => void): () => void {
    this.subscribers.add(cb)
    cb(this.view)
    return () => this.subscribers.delete(cb)
  }

  start(): Promise<void> {
    return this.send({ kind: 'Start' })
  }

  answer(choice: MacroAction): Promise<void> {
    return this.send({ kind: 'Answer', choice })
  }

  /** Events are applied one at a time, in order. */
  send(ev: RunEvent): Promise<void> {
    this.queue = this.queue.then(() => this.apply(ev))
    return this.queue
  }

  /**
   * Moves the lesson to another clock (e.g. the video once it is first synced)
   * without losing the run: a playing step restarts its lead-in on the new clock,
   * a question or reveal shows the step's moment, paused.
   */
  setClock(clock: LessonClock): Promise<void> {
    this.queue = this.queue.then(async () => {
      if (this.disposed || clock === this.clock) return
      this.stopWatching()
      this.generation++
      this.clock.pause()
      this.clock = clock
      const { run, cue, phase } = this.view
      if (!run) return
      if (phase === 'Playing' && cue?.cue === 'Play') {
        await this.carryOut(cue, run)
      } else if (phase === 'Question' || phase === 'Reveal') {
        const step = this.lesson.steps[run.step]
        clock.pause()
        if (step) await clock.seekGame(step.moment.t)
      }
    })
    return this.queue
  }

  /** Stops for good: pending seeks and queued events no longer touch the clock. */
  dispose() {
    this.disposed = true
    this.generation++
    this.stopWatching()
    this.clock.pause()
    this.subscribers.clear()
  }

  private async apply(ev: RunEvent) {
    if (this.disposed) return
    try {
      const run = this.view.run ?? (await this.backend.newRun(this.lesson))
      const { run: next, cue } = await this.backend.apply(this.lesson, run, ev)
      if (this.disposed) return
      this.update({ run: next, phase: next.phase, cue, error: null })
      await this.carryOut(cue, next)
    } catch (e) {
      this.update({ error: e instanceof Error ? e.message : String(e) })
    }
  }

  private async carryOut(cue: Cue, run: LessonRun) {
    switch (cue.cue) {
      case 'Play': {
        this.stopWatching()
        const gen = ++this.generation
        this.clock.pause()
        await this.clock.seekGame(cue.from_t)
        if (gen !== this.generation) return
        this.clock.setSpeed(cue.speed)
        let fired = false
        this.watcher = this.clock.onGameTime((t) => {
          if (fired || gen !== this.generation || t < cue.pause_at_t) return
          fired = true
          this.clock.pause()
          this.stopWatching()
          void this.send({ kind: 'ReachedPause' })
        })
        this.clock.play()
        break
      }
      case 'SetSpeed':
        this.clock.setSpeed(cue.speed)
        break
      case 'ShowQuestion':
      case 'ShowReveal':
        this.stopWatching()
        this.clock.pause()
        break
      case 'Finished':
        this.stopWatching()
        this.clock.pause()
        this.update({ score: await this.backend.score(this.lesson, run) })
        break
    }
  }

  private stopWatching() {
    this.watcher?.()
    this.watcher = null
  }

  private update(patch: Partial<LessonView>) {
    this.view = { ...this.view, ...patch }
    for (const cb of this.subscribers) cb(this.view)
  }
}

/** What a clock is built from: the synced video (and its player), or a game clock. */
export interface ClockKey {
  video: boolean
  player: object | null
}

/**
 * VideoLesson's lifecycle without the DOM: one controller per lesson, moved (not
 * rebuilt) when the clock source changes, so the run and its answers survive the
 * first sync anchor.
 */
export class LessonHost {
  controller: LessonController | null = null
  private key: ClockKey | null = null
  private unsubscribe: (() => void) | null = null

  constructor(private onView: (v: LessonView) => void) {}

  /** A new lesson (or backend): a fresh controller, starting from Ready. */
  load(lesson: Lesson, backend: LessonBackend, key: ClockKey, clock: () => LessonClock) {
    this.dispose()
    this.key = key
    const c = new LessonController(lesson, backend, clock())
    this.controller = c
    this.unsubscribe = c.subscribe(this.onView)
  }

  /** Moves the current lesson to the clock for `key`, if that's a different source. */
  useClock(key: ClockKey, clock: () => LessonClock): Promise<void> {
    const same = this.key && this.key.video === key.video && this.key.player === key.player
    if (!this.controller || same) return Promise.resolve()
    this.key = key
    return this.controller.setClock(clock())
  }

  dispose() {
    this.unsubscribe?.()
    this.unsubscribe = null
    this.controller?.dispose()
    this.controller = null
  }
}
