/**
 * Video player over the webview's own <video> element (WebView2 on Windows).
 * No native player, no extra DLLs. Formats: MP4 (H.264/AAC) and WebM.
 */
import type { Playability } from './types'

export const MIN_SPEED = 0.25
export const MAX_SPEED = 2
/** Same text as `video::probe::REMUX_HINT` in Rust. */
export const REMUX_HINT = 'Re-save as MP4 in OBS: File → Remux Recordings'
const DEFAULT_FPS = 30
const MEDIA_ERR_SRC_NOT_SUPPORTED = 4
const MEDIA_ERR_DECODE = 3

export interface VideoPlayer {
  open(path: string): Promise<void>
  play(): void
  pause(): void
  /** Resolves on 'seeked'. */
  seek(videoS: number): Promise<void>
  position(): number
  duration(): number | null
  setSpeed(x: number): void
  stepFrame(forward: boolean): void
  /** Called with the media time of each displayed frame. Returns an unsubscribe. */
  onFrame(cb: (videoS: number) => void): () => void
}

/** What the player needs from HTMLVideoElement (a fake implements it in tests). */
export interface VideoLike extends EventTarget {
  src: string
  currentTime: number
  readonly duration: number
  readonly paused: boolean
  readonly seeking: boolean
  readonly videoWidth: number
  readonly videoHeight: number
  readonly error: { code: number } | null
  playbackRate: number
  load(): void
  play(): Promise<void>
  pause(): void
  requestVideoFrameCallback?(cb: (now: number, meta: { mediaTime: number; presentedFrames: number }) => void): number
  cancelVideoFrameCallback?(handle: number): void
}

export interface PlayerDeps {
  /** `convertFileSrc` from @tauri-apps/api/core (asset protocol URL). */
  toSrc(path: string): string
}

export class PlaybackError extends Error {}

export function clampSpeed(x: number): number {
  if (!Number.isFinite(x)) return 1
  return Math.min(MAX_SPEED, Math.max(MIN_SPEED, x))
}

/** Message to show for a probed file, or null if it should just play. */
export function formatHint(p: Playability): string | null {
  return p.kind === 'Supported' ? null : p.message
}

function extension(path: string): string {
  const m = /\.([^.\\/]+)$/.exec(path)
  return m ? m[1].toLowerCase() : ''
}

export interface Player extends VideoPlayer {
  /** Measured from displayed frames; 30 until known. */
  fps(): number
}

export function createVideoPlayer(video: VideoLike, deps: PlayerDeps): Player {
  const listeners = new Set<(v: number) => void>()
  let handle: number | null = null
  let rafHandle: number | null = null
  let fps = DEFAULT_FPS
  let last: { mediaTime: number; frames: number } | null = null

  const onVideoFrame = (_now: number, meta: { mediaTime: number; presentedFrames: number }) => {
    handle = null
    if (last && meta.presentedFrames === last.frames + 1) {
      const dt = meta.mediaTime - last.mediaTime
      if (dt > 1 / 241 && dt < 1 / 9) fps = 1 / dt
    }
    last = { mediaTime: meta.mediaTime, frames: meta.presentedFrames }
    for (const cb of [...listeners]) cb(meta.mediaTime)
    schedule()
  }

  // requestVideoFrameCallback fires once per displayed frame (including after a
  // seek while paused). Older webviews fall back to animation frames.
  const schedule = () => {
    if (listeners.size === 0 || handle !== null || rafHandle !== null) return
    if (video.requestVideoFrameCallback) {
      handle = video.requestVideoFrameCallback(onVideoFrame)
    } else if (typeof requestAnimationFrame === 'function') {
      rafHandle = requestAnimationFrame(() => {
        rafHandle = null
        for (const cb of [...listeners]) cb(video.currentTime)
        schedule()
      })
    }
  }

  const unschedule = () => {
    if (handle !== null) video.cancelVideoFrameCallback?.(handle)
    if (rafHandle !== null && typeof cancelAnimationFrame === 'function') cancelAnimationFrame(rafHandle)
    handle = null
    rafHandle = null
  }

  const seek = (videoS: number): Promise<void> => {
    const d = Number.isFinite(video.duration) ? video.duration : Infinity
    const target = Math.min(d, Math.max(0, videoS))
    if (!video.seeking && Math.abs(video.currentTime - target) < 1e-6) return Promise.resolve()
    return new Promise((resolve) => {
      video.addEventListener('seeked', () => resolve(), { once: true })
      video.currentTime = target
    })
  }

  return {
    open(path: string): Promise<void> {
      if (extension(path) === 'mkv') {
        return Promise.reject(new PlaybackError(`MKV recordings can't be played here. ${REMUX_HINT}.`))
      }
      last = null
      fps = DEFAULT_FPS
      return new Promise((resolve, reject) => {
        const cleanup = () => {
          video.removeEventListener('loadedmetadata', onMeta)
          video.removeEventListener('error', onError)
        }
        const onMeta = () => {
          cleanup()
          // HEVC without the Windows extension loads as audio only.
          if (video.videoWidth === 0 || video.videoHeight === 0) {
            reject(new PlaybackError(`No picture: this recording's video codec isn't supported. Record with H.264 in OBS, or ${REMUX_HINT.toLowerCase()}.`))
          } else {
            resolve()
          }
        }
        const onError = () => {
          cleanup()
          const code = video.error?.code
          const why = code === MEDIA_ERR_SRC_NOT_SUPPORTED || code === MEDIA_ERR_DECODE ? "This file's format or codec isn't supported." : "The recording couldn't be loaded."
          reject(new PlaybackError(`${why} Use an MP4 (H.264) or WebM file. ${REMUX_HINT}.`))
        }
        video.addEventListener('loadedmetadata', onMeta)
        video.addEventListener('error', onError)
        video.src = deps.toSrc(path)
        video.load()
      })
    },
    play() {
      void video.play().catch(() => {})
    },
    pause() {
      video.pause()
    },
    seek,
    position: () => video.currentTime,
    duration: () => (Number.isFinite(video.duration) ? video.duration : null),
    setSpeed(x: number) {
      video.playbackRate = clampSpeed(x)
    },
    stepFrame(forward: boolean) {
      video.pause()
      void seek(video.currentTime + (forward ? 1 : -1) / fps)
    },
    onFrame(cb) {
      listeners.add(cb)
      schedule()
      return () => {
        listeners.delete(cb)
        if (listeners.size === 0) unschedule()
      }
    },
    fps: () => fps,
  }
}
