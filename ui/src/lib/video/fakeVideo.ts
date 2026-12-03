/**
 * Test double for the parts of HTMLVideoElement the player uses. Seeks complete
 * asynchronously ('seeking' now, 'seeked' on the next tick) like a real element.
 */
import type { VideoLike } from './player'

export class FakeVideo extends EventTarget implements VideoLike {
  src = ''
  paused = true
  playbackRate = 1
  duration = Number.NaN
  videoWidth = 0
  videoHeight = 0
  seeking = false
  error: { code: number } | null = null
  private time = 0
  private nextHandle = 1
  frameCallbacks = new Map<number, (now: number, meta: { mediaTime: number; presentedFrames: number }) => void>()
  presentedFrames = 0
  loads = 0

  get currentTime(): number {
    return this.time
  }
  set currentTime(v: number) {
    this.time = v
    this.seeking = true
    this.dispatchEvent(new Event('seeking'))
    setTimeout(() => {
      this.seeking = false
      this.dispatchEvent(new Event('seeked'))
    }, 0)
  }

  load(): void {
    this.loads++
  }
  play(): Promise<void> {
    this.paused = false
    this.dispatchEvent(new Event('play'))
    return Promise.resolve()
  }
  pause(): void {
    this.paused = true
    this.dispatchEvent(new Event('pause'))
  }

  requestVideoFrameCallback(cb: (now: number, meta: { mediaTime: number; presentedFrames: number }) => void): number {
    const h = this.nextHandle++
    this.frameCallbacks.set(h, cb)
    return h
  }
  cancelVideoFrameCallback(h: number): void {
    this.frameCallbacks.delete(h)
  }

  /** Simulates the element presenting a frame at `mediaTime`. */
  presentFrame(mediaTime: number): void {
    this.time = mediaTime
    this.presentedFrames++
    const cbs = [...this.frameCallbacks.values()]
    this.frameCallbacks.clear()
    for (const cb of cbs) cb(0, { mediaTime, presentedFrames: this.presentedFrames })
  }

  /** Simulates metadata arriving for a playable file. */
  loadMetadata(duration: number, w = 1920, h = 1080): void {
    this.duration = duration
    this.videoWidth = w
    this.videoHeight = h
    this.dispatchEvent(new Event('loadedmetadata'))
  }

  fail(code: number): void {
    this.error = { code }
    this.dispatchEvent(new Event('error'))
  }
}
