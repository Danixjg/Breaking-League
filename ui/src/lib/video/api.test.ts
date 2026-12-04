import { beforeEach, describe, expect, expectTypeOf, it, vi } from 'vitest'

const invoke = vi.hoisted(() => vi.fn())
vi.mock('@tauri-apps/api/core', () => ({ invoke, convertFileSrc: (p: string) => p }))

import type * as B from '../bindings'
import { tauriLessonBackend, videoApi } from './api'
import type { Finite, Point, Segment, SyncState } from './types'

const ids = { videoId: 'v1', gameId: 'g1' }

describe('video api over the generated bindings', () => {
  beforeEach(() => {
    invoke.mockReset()
  })

  it('calls the generated commands with their argument names', async () => {
    invoke.mockResolvedValue({ anchors: [], residuals: [], segments: [], minimap: null })
    await videoApi.addAnchor(ids, 12.5, 61.4)
    expect(invoke).toHaveBeenLastCalledWith('sync_add_anchor', { videoId: 'v1', gameId: 'g1', videoS: 12.5, gameT: 61 }, undefined)

    await videoApi.addAnchor(ids, 3, -4)
    expect(invoke).toHaveBeenLastCalledWith('sync_add_anchor', { videoId: 'v1', gameId: 'g1', videoS: 3, gameT: 0 }, undefined)

    await videoApi.removeAnchor(ids, 2)
    expect(invoke).toHaveBeenLastCalledWith('sync_remove_anchor', { videoId: 'v1', gameId: 'g1', index: 2 }, undefined)

    const rect = { kind: 'Side' as const, rect: { x: 0, y: 0, w: 320, h: 320 } }
    invoke.mockResolvedValue({ target: rect.rect, affine: { sx: 1, tx: 0, sy: 1, ty: 0 }, arrows: [], markers: [] })
    await videoApi.layout(rect, [])
    expect(invoke).toHaveBeenLastCalledWith('overlay_layout', { bounds: null, target: rect, arrows: [], markers: [] }, undefined)
  })

  it('passes backend errors through as rejections', async () => {
    invoke.mockImplementation(() => Promise.reject('no anchors yet'))
    let caught: unknown = null
    try {
      await videoApi.state(ids)
    } catch (e) {
      caught = e
    }
    expect(caught).toBe('no anchors yet')
  })

  it('lesson backend unwraps the transition', async () => {
    const run = { lesson_id: 'l', step: 0, phase: 'Playing', answers: [null], slow: false }
    const cue = { cue: 'Play', from_t: 0, pause_at_t: 20, speed: 1 }
    invoke.mockResolvedValue({ run, cue })
    const lesson = { game: {}, focus: 'p', steps: [] } as unknown as B.Lesson
    await expect(tauriLessonBackend.apply(lesson, run as B.LessonRun, { kind: 'Start' })).resolves.toEqual({ run, cue })
    expect(invoke).toHaveBeenLastCalledWith('lesson_apply', { lesson, run, event: { kind: 'Start' } }, undefined)
  })

  it('narrows Rust floats to numbers but keeps real options nullable', () => {
    expectTypeOf<Point>().toEqualTypeOf<{ x: number; y: number }>()
    expectTypeOf<Segment['v_from']>().toEqualTypeOf<number | null>()
    expectTypeOf<Segment['slope']>().toEqualTypeOf<number>()
    expectTypeOf<SyncState['anchors']>().toEqualTypeOf<[number, number][]>()
    expectTypeOf<SyncState['minimap']>().toEqualTypeOf<Finite<B.NormRect> | null>()
    // Narrowed values go back to the generated commands unchanged.
    expectTypeOf<Finite<B.Lesson>>().toMatchTypeOf<B.Lesson>()
    expectTypeOf<Finite<B.Cue>>().toMatchTypeOf<B.Cue>()
  })
})
