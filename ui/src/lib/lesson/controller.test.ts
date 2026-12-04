import { describe, expect, it } from 'vitest'
import { LessonController, LessonHost, type LessonBackend, type LessonClock } from './controller'
import { clipLesson } from './fixtures'
import { choiceLabel } from './text'
import type { Lesson, LessonRun, RunEvent, Score } from '../bindings'
import type { Cue } from './controller'

/**
 * Minimal stand-in for the Rust state machine (crates/lesson/src/run.rs is the
 * real one and is tested there). Enough for the controller's wiring.
 */
class FakeBackend implements LessonBackend {
  events: RunEvent['kind'][] = []
  async newRun(lesson: Lesson): Promise<LessonRun> {
    return { lesson_id: 'clip', step: 0, phase: 'Ready', answers: lesson.steps.map(() => null), slow: false }
  }
  async apply(lesson: Lesson, run: LessonRun, ev: RunEvent): Promise<{ run: LessonRun; cue: Cue }> {
    this.events.push(ev.kind)
    const r = { ...run, answers: [...run.answers] }
    const play = (i: number): Cue => {
      const s = lesson.steps[i]
      if (!s) {
        r.phase = 'Finished'
        r.step = lesson.steps.length
        return { cue: 'Finished' }
      }
      r.step = i
      r.phase = 'Playing'
      return { cue: 'Play', from_t: Math.max(0, s.moment.t - s.lead_in_s), pause_at_t: s.moment.t, speed: r.slow ? 0.5 : 1 }
    }
    switch (ev.kind) {
      case 'Start':
        return { run: r, cue: play(0) }
      case 'ReachedPause':
        r.phase = lesson.steps[r.step].question && !r.answers[r.step] ? 'Question' : 'Reveal'
        return { run: r, cue: { cue: r.phase === 'Question' ? 'ShowQuestion' : 'ShowReveal' } }
      case 'Answer':
        r.answers[r.step] = ev.choice
        r.phase = 'Reveal'
        return { run: r, cue: { cue: 'ShowReveal' } }
      case 'Next':
      case 'Skip':
        return { run: r, cue: play(r.step + 1) }
      case 'Replay':
        return { run: r, cue: play(r.step) }
      case 'ToggleSlow':
        r.slow = !r.slow
        return { run: r, cue: { cue: 'SetSpeed', speed: r.slow ? 0.5 : 1 } }
      default:
        throw new Error(`${ev.kind} can't happen`)
    }
  }
  async score(): Promise<Score> {
    return { matched: 1, answered: 1, questions: 1, rewatch: [] }
  }
}

/** Game clock driven by the test. */
class FakeClock implements LessonClock {
  t = 0
  speed = 1
  playing = false
  seeks: number[] = []
  private listeners = new Set<(t: number) => void>()
  async seekGame(t: number) {
    this.seeks.push(t)
    this.t = t
  }
  play() {
    this.playing = true
  }
  pause() {
    this.playing = false
  }
  setSpeed(x: number) {
    this.speed = x
  }
  onGameTime(cb: (t: number) => void) {
    this.listeners.add(cb)
    return () => this.listeners.delete(cb)
  }
  advance(to: number) {
    this.t = to
    for (const cb of [...this.listeners]) cb(to)
  }
  get listening() {
    return this.listeners.size
  }
}

async function settle() {
  for (let i = 0; i < 5; i++) await Promise.resolve()
}

describe('LessonController', () => {
  it('plays the lead-in, pauses at the moment, asks, then reveals', async () => {
    const lesson = clipLesson()
    const clock = new FakeClock()
    const backend = new FakeBackend()
    const c = new LessonController(lesson, backend, clock)
    await c.start()
    expect(clock.seeks).toEqual([5])
    expect(clock.playing).toBe(true)
    expect(c.view.phase).toBe('Playing')

    clock.advance(7.9)
    await settle()
    expect(c.view.phase).toBe('Playing')
    clock.advance(8.02)
    await settle()
    expect(clock.playing).toBe(false)
    expect(c.view.phase).toBe('Question')
    expect(clock.listening).toBe(0)

    const choice = lesson.steps[0].question!.choices[0]
    await c.answer(choice)
    expect(c.view.phase).toBe('Reveal')
    expect(c.view.run?.answers[0]).toBe(choice)
    expect(backend.events).toEqual(['Start', 'ReachedPause', 'Answer'])
  })

  it('reports ReachedPause once even if frames keep coming', async () => {
    const clock = new FakeClock()
    const backend = new FakeBackend()
    const c = new LessonController(clipLesson(), backend, clock)
    await c.start()
    clock.advance(8.1)
    clock.advance(8.2)
    await settle()
    expect(backend.events.filter((e) => e === 'ReachedPause')).toHaveLength(1)
  })

  it('a replay while playing replaces the old pause watcher', async () => {
    const clock = new FakeClock()
    const backend = new FakeBackend()
    const c = new LessonController(clipLesson(), backend, clock)
    await c.start()
    await c.send({ kind: 'Replay' })
    expect(clock.listening).toBe(1)
    expect(clock.seeks).toEqual([5, 5])
  })

  it('slow mode changes the clock speed', async () => {
    const clock = new FakeClock()
    const c = new LessonController(clipLesson(), new FakeBackend(), clock)
    await c.start()
    await c.send({ kind: 'ToggleSlow' })
    expect(clock.speed).toBe(0.5)
  })

  it('finishing pauses and fetches the score', async () => {
    const clock = new FakeClock()
    const c = new LessonController(clipLesson(), new FakeBackend(), clock)
    await c.start()
    await c.send({ kind: 'Skip' })
    expect(c.view.phase).toBe('Finished')
    expect(c.view.score?.matched).toBe(1)
    expect(clock.playing).toBe(false)
  })

  it('backend errors are shown, not thrown', async () => {
    const clock = new FakeClock()
    const c = new LessonController(clipLesson(), new FakeBackend(), clock)
    await c.send({ kind: 'Back' })
    expect(c.view.error).toMatch(/can't happen/)
  })

  it('notifies subscribers on every change', async () => {
    const seen: string[] = []
    const c = new LessonController(clipLesson(), new FakeBackend(), new FakeClock())
    c.subscribe((v) => seen.push(v.phase))
    await c.start()
    expect(seen).toContain('Playing')
  })
})


/** A clock whose seeks finish only when the test says so. */
class SlowSeekClock extends FakeClock {
  private pending: (() => void)[] = []
  async seekGame(t: number) {
    this.seeks.push(t)
    await new Promise<void>((resolve) => this.pending.push(resolve))
    this.t = t
  }
  finishSeeks() {
    for (const r of this.pending.splice(0)) r()
  }
}

describe('LessonController lifecycle', () => {
  it('a controller disposed during a pending seek never starts playback', async () => {
    const clock = new SlowSeekClock()
    const c = new LessonController(clipLesson(), new FakeBackend(), clock)
    const started = c.start()
    await settle()
    expect(clock.seeks).toEqual([5])
    c.dispose()
    clock.finishSeeks()
    await started
    await settle()
    expect(clock.playing).toBe(false)
    expect(clock.listening).toBe(0)
  })

  it('events sent after dispose do nothing', async () => {
    const clock = new FakeClock()
    const backend = new FakeBackend()
    const c = new LessonController(clipLesson(), backend, clock)
    c.dispose()
    await c.start()
    expect(backend.events).toEqual([])
    expect(clock.playing).toBe(false)
  })

  it('switching to another clock keeps the run, answers and phase', async () => {
    const lesson = clipLesson()
    const gameClock = new FakeClock()
    const backend = new FakeBackend()
    const c = new LessonController(lesson, backend, gameClock)
    await c.start()
    gameClock.advance(8.1)
    await settle()
    const choice = lesson.steps[0].question!.choices[0]
    await c.answer(choice)
    expect(c.view.phase).toBe('Reveal')

    const videoClock = new FakeClock()
    await c.setClock(videoClock)
    expect(c.view.phase).toBe('Reveal')
    expect(c.view.run?.answers[0]).toBe(choice)
    expect(backend.events).toEqual(['Start', 'ReachedPause', 'Answer'])
    // The new clock shows the step's moment, paused.
    expect(videoClock.seeks).toEqual([8])
    expect(videoClock.playing).toBe(false)
  })

  it('switching clocks while playing resumes the step on the new clock only', async () => {
    const gameClock = new FakeClock()
    const backend = new FakeBackend()
    const c = new LessonController(clipLesson(), backend, gameClock)
    await c.start()
    const videoClock = new FakeClock()
    await c.setClock(videoClock)
    expect(gameClock.playing).toBe(false)
    expect(gameClock.listening).toBe(0)
    expect(videoClock.seeks).toEqual([5])
    expect(videoClock.playing).toBe(true)
    gameClock.advance(9)
    await settle()
    expect(c.view.phase).toBe('Playing')
    videoClock.advance(8.1)
    await settle()
    expect(c.view.phase).toBe('Question')
    expect(backend.events).toEqual(['Start', 'ReachedPause'])
  })
})

describe('choiceLabel', () => {
  it('names every action in plain words', () => {
    expect(choiceLabel('Objective')).toBe('Play for the objective')
    expect(choiceLabel('Farm')).toBe('Keep farming')
  })
})

describe('fixtures', () => {
  it('never claim a right answer', () => {
    const json = JSON.stringify(clipLesson()).toLowerCase()
    for (const banned of ['right answer', 'correct', 'wrong']) expect(json).not.toContain(banned)
  })
})

describe('LessonHost (VideoLesson without the DOM)', () => {
  it('the first sync anchor moves the same lesson to the video clock, keeping answers', async () => {
    const lesson = clipLesson()
    const views: string[] = []
    const host = new LessonHost((v) => views.push(v.phase))
    const gameClock = new FakeClock()
    host.load(lesson, new FakeBackend(), { video: false, player: null }, () => gameClock)
    const c = host.controller!
    await c.start()
    gameClock.advance(8.1)
    await settle()
    const choice = lesson.steps[0].question!.choices[0]
    await c.answer(choice)

    const player = {}
    const videoClock = new FakeClock()
    await host.useClock({ video: true, player }, () => videoClock)
    expect(host.controller).toBe(c)
    expect(host.controller!.view.phase).toBe('Reveal')
    expect(host.controller!.view.run?.answers[0]).toBe(choice)
    expect(videoClock.seeks).toEqual([8])
  })

  it('more anchors on the same video keep the clock', async () => {
    const host = new LessonHost(() => {})
    const player = {}
    host.load(clipLesson(), new FakeBackend(), { video: true, player }, () => new FakeClock())
    let made = 0
    await host.useClock({ video: true, player }, () => {
      made++
      return new FakeClock()
    })
    expect(made).toBe(0)
  })

  it('a new lesson replaces and disposes the old controller', async () => {
    const host = new LessonHost(() => {})
    const clock = new FakeClock()
    host.load(clipLesson(), new FakeBackend(), { video: false, player: null }, () => clock)
    const first = host.controller!
    await first.start()
    host.load(clipLesson(), new FakeBackend(), { video: false, player: null }, () => new FakeClock())
    expect(host.controller).not.toBe(first)
    expect(clock.playing).toBe(false)
    expect(clock.listening).toBe(0)
  })
})
