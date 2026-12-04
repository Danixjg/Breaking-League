import { describe, expect, it, vi } from 'vitest'
import { FakeVideo } from './fakeVideo'
import { clampSpeed, createVideoPlayer, formatHint, PlaybackError, REMUX_HINT } from './player'

function setup() {
  const video = new FakeVideo()
  const player = createVideoPlayer(video, { toSrc: (p) => `asset://localhost/${encodeURIComponent(p)}` })
  return { video, player }
}

async function opened() {
  const s = setup()
  const p = s.player.open('C:\\Videos\\game1.mp4')
  s.video.loadMetadata(600)
  await p
  return s
}

describe('open', () => {
  it('loads the file through the asset protocol and resolves on metadata', async () => {
    const { video, player } = setup()
    const p = player.open('C:\\Videos\\game1.mp4')
    expect(video.src).toBe('asset://localhost/C%3A%5CVideos%5Cgame1.mp4')
    expect(video.loads).toBe(1)
    video.loadMetadata(600)
    await p
    expect(player.duration()).toBe(600)
  })

  it('refuses MKV with the remux hint before trying', async () => {
    const { video, player } = setup()
    await expect(player.open('D:\\OBS\\2026-12-01 20-00-00.mkv')).rejects.toThrow(REMUX_HINT)
    expect(video.src).toBe('')
  })

  it('turns a decode error into the remux hint instead of failing silently', async () => {
    const { video, player } = setup()
    const p = player.open('C:\\Videos\\hevc.mp4')
    video.fail(4) // MEDIA_ERR_SRC_NOT_SUPPORTED
    await expect(p).rejects.toBeInstanceOf(PlaybackError)
    await expect(p).rejects.toThrow(REMUX_HINT)
  })

  it('treats audio-only playback (HEVC without the extension) as unplayable', async () => {
    const { video, player } = setup()
    const p = player.open('C:\\Videos\\hevc.mp4')
    video.loadMetadata(600, 0, 0)
    await expect(p).rejects.toThrow(/H\.264/)
  })
})

describe('seek', () => {
  it("resolves on 'seeked', not before", async () => {
    const { video, player } = await opened()
    let done = false
    const p = player.seek(5).then(() => (done = true))
    expect(video.currentTime).toBe(5)
    await Promise.resolve()
    expect(done).toBe(false)
    await p
    expect(done).toBe(true)
    expect(player.position()).toBe(5)
  })

  it('clamps to the video and resolves at once when already there', async () => {
    const { player } = await opened()
    await player.seek(9999)
    expect(player.position()).toBe(600)
    await player.seek(-3)
    expect(player.position()).toBe(0)
    await player.seek(0) // no 'seeked' would fire; must not hang
  })
})

describe('speed', () => {
  it('is clamped to 0.25–2.0', async () => {
    const { video, player } = await opened()
    player.setSpeed(0.1)
    expect(video.playbackRate).toBe(0.25)
    player.setSpeed(8)
    expect(video.playbackRate).toBe(2)
    player.setSpeed(0.5)
    expect(video.playbackRate).toBe(0.5)
    expect(clampSpeed(Number.NaN)).toBe(1)
  })
})

describe('frames', () => {
  it('onFrame reports every presented frame and unsubscribes cleanly', async () => {
    const { video, player } = await opened()
    const a = vi.fn()
    const b = vi.fn()
    const offA = player.onFrame(a)
    const offB = player.onFrame(b)
    video.presentFrame(1.0)
    expect(a).toHaveBeenCalledWith(1.0)
    expect(b).toHaveBeenCalledWith(1.0)
    offA()
    video.presentFrame(1.5)
    expect(a).toHaveBeenCalledTimes(1)
    expect(b).toHaveBeenCalledTimes(2)
    offB()
    expect(video.frameCallbacks.size).toBe(0)
    video.presentFrame(2.0)
    expect(b).toHaveBeenCalledTimes(2)
    offB() // twice is harmless
  })

  it('steps one frame at the measured frame rate and pauses', async () => {
    const { video, player } = await opened()
    player.onFrame(() => {})
    video.presentFrame(1.0)
    video.presentFrame(1.0 + 1 / 60)
    expect(player.fps()).toBeCloseTo(60, 5)
    await player.play()
    player.stepFrame(true)
    expect(video.paused).toBe(true)
    expect(video.currentTime).toBeCloseTo(1.0 + 2 / 60, 9)
    player.stepFrame(false)
    expect(video.currentTime).toBeCloseTo(1.0 + 1 / 60, 9)
  })

  it('assumes 30 fps until frames have been measured', async () => {
    const { player } = await opened()
    expect(player.fps()).toBe(30)
  })
})

describe('formatHint', () => {
  it('passes the Rust message through, with the remux hint for MKV', () => {
    expect(formatHint({ kind: 'Supported' })).toBeNull()
    expect(formatHint({ kind: 'NeedsRemux', message: `MKV. ${REMUX_HINT}.` })).toContain(REMUX_HINT)
  })
})
