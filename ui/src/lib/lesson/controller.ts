/**
 * Drives a lesson: sends events to the Rust state machine (`lesson_apply`) and
 * carries out the cue it returns on a clock (the synced video, or a plain game
 * clock when there's no recording).
 */
import type { Cue, Lesson, LessonRun, MacroAction, Phase, RunEvent, Score } from './types'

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

  dispose() {
    this.stopWatching()
    this.clock.pause()
    this.subscribers.clear()
  }

  private async apply(ev: RunEvent) {
    try {
      const run = this.view.run ?? (await this.backend.newRun(this.lesson))
      const { run: next, cue } = await this.backend.apply(this.lesson, run, ev)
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
