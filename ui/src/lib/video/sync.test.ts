import { describe, expect, it } from 'vitest'
import { clock, videoToGame } from './sync'
import type { Segment } from './types'

// Output of VideoSync::segments() for anchors (100, 0), (400, 300), (460, 300):
// slope 1, then a 60 s pause, then slope 1 again.
const segments: Segment[] = [
  { v_from: null, v_to: 100, v_ref: 100, g_ref: 0, slope: 1 },
  { v_from: 100, v_to: 400, v_ref: 100, g_ref: 0, slope: 1 },
  { v_from: 400, v_to: 460, v_ref: 400, g_ref: 300, slope: 0 },
  { v_from: 460, v_to: null, v_ref: 460, g_ref: 300, slope: 1 },
]

describe('videoToGame', () => {
  it('evaluates the segment containing the video time', () => {
    expect(videoToGame(segments, 50)).toBe(-50)
    expect(videoToGame(segments, 250)).toBe(150)
    expect(videoToGame(segments, 430)).toBe(300)
    expect(videoToGame(segments, 560)).toBe(400)
  })

  it('uses the later segment on a boundary', () => {
    expect(videoToGame(segments, 400)).toBe(300)
    expect(videoToGame(segments, 460)).toBe(300)
  })

  it('is null without anchors', () => {
    expect(videoToGame([], 10)).toBeNull()
  })
})

describe('clock', () => {
  it('formats game time as m:ss and handles before-start', () => {
    expect(clock(0)).toBe('0:00')
    expect(clock(905.7)).toBe('15:05')
    expect(clock(-12)).toBe('-0:12')
  })
})
