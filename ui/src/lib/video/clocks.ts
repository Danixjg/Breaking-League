/** `LessonClock`s: the synced video, or a plain game clock when there's no recording. */
import type { LessonClock } from '../lesson/controller'
import type { Player } from './player'
import { videoToGame } from './sync'
import type { Segment } from './types'

/** Plays the recording; game time comes from the sync segments. */
export class VideoClock implements LessonClock {
  constructor(
    private player: Player,
    private segments: () => Segment[],
    /** `sync_game_to_video` (Rust owns the inverse, incl. pauses). */
    private gameToVideo: (t: number) => Promise<number>,
  ) {}

  async seekGame(t: number) {
    await this.player.seek(await this.gameToVideo(t))
  }
  play() {
    this.player.play()
  }
  pause() {
    this.player.pause()
  }
  setSpeed(x: number) {
    this.player.setSpeed(x)
  }
  onGameTime(cb: (t: number) => void) {
    return this.player.onFrame((v) => {
      const g = videoToGame(this.segments(), v)
      if (g !== null) cb(g)
    })
  }
}

export interface Ticker {
  now(): number
  /** Calls `fn` repeatedly until the returned stop function runs. */
  every(fn: () => void): () => void
}

const browserTicker: Ticker = {
  now: () => performance.now(),
  every(fn) {
    let id = requestAnimationFrame(function loop() {
      fn()
      id = requestAnimationFrame(loop)
    })
    return () => cancelAnimationFrame(id)
  },
}

/** No recording: the lesson runs on the minimap against a game clock. */
export class GameClock implements LessonClock {
  private t = 0
  private speed = 1
  private startedAt: number | null = null
  private stop: (() => void) | null = null
  private listeners = new Set<(t: number) => void>()

  constructor(private ticker: Ticker = browserTicker) {}

  time(): number {
    if (this.startedAt === null) return this.t
    return this.t + ((this.ticker.now() - this.startedAt) / 1000) * this.speed
  }

  async seekGame(t: number) {
    this.t = t
    if (this.startedAt !== null) this.startedAt = this.ticker.now()
    this.emit()
  }
  play() {
    if (this.startedAt !== null) return
    this.startedAt = this.ticker.now()
    this.stop = this.ticker.every(() => this.emit())
  }
  pause() {
    if (this.startedAt === null) return
    this.t = this.time()
    this.startedAt = null
    this.stop?.()
    this.stop = null
  }
  setSpeed(x: number) {
    this.t = this.time()
    if (this.startedAt !== null) this.startedAt = this.ticker.now()
    this.speed = x
  }
  onGameTime(cb: (t: number) => void) {
    this.listeners.add(cb)
    return () => {
      this.listeners.delete(cb)
    }
  }
  private emit() {
    const t = this.time()
    for (const cb of [...this.listeners]) cb(t)
  }
}
