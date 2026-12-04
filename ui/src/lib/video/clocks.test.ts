import { describe, expect, it, vi } from 'vitest'
import { GameClock, VideoClock } from './clocks'
import { FakeVideo } from './fakeVideo'
import { createVideoPlayer } from './player'
import type { Segment } from './types'

const offset95: Segment[] = [
  { v_from: null, v_to: 95, v_ref: 95, g_ref: 0, slope: 1 },
  { v_from: 95, v_to: null, v_ref: 95, g_ref: 0, slope: 1 },
]

describe('VideoClock', () => {
  it('seeks through the backend mapping and reports synced game time per frame', async () => {
    const video = new FakeVideo()
    const player = createVideoPlayer(video, { toSrc: (p) => p })
    const open = player.open('a.mp4')
    video.loadMetadata(2000)
    await open
    const gameToVideo = vi.fn(async (t: number) => t + 95)
    const clock = new VideoClock(player, () => offset95, gameToVideo)

    await clock.seekGame(400)
    expect(gameToVideo).toHaveBeenCalledWith(400)
    expect(player.position()).toBe(495)

    const seen: number[] = []
    const off = clock.onGameTime((t) => seen.push(t))
    video.presentFrame(500)
    expect(seen).toEqual([405])
    off()
    clock.setSpeed(0.5)
    expect(video.playbackRate).toBe(0.5)
  })
})

describe('GameClock', () => {
  it('advances game time at the set speed while playing', () => {
    let now = 0
    let tick: (() => void) | null = null
    const clock = new GameClock({ now: () => now, every: (fn) => ((tick = fn), () => (tick = null)) })
    const seen: number[] = []
    clock.onGameTime((t) => seen.push(t))
    void clock.seekGame(100)
    clock.setSpeed(0.5)
    clock.play()
    now = 2000
    tick!()
    expect(seen.at(-1)).toBeCloseTo(101, 9)
    clock.pause()
    now = 10_000
    expect(tick).toBeNull()
    expect(clock.time()).toBeCloseTo(101, 9)
  })
})
