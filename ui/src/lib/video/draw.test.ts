import { describe, expect, it } from 'vitest'
import { applyAffine, drawLayout, resizeCanvas, type Ctx2D } from './draw'
import type { OverlayLayout } from './types'

/** Records the calls a canvas context receives. */
function recorder() {
  const calls: string[] = []
  const ctx = new Proxy({} as Record<string, unknown>, {
    get(target, prop: string) {
      if (prop in target) return target[prop]
      return (...args: unknown[]) => calls.push(`${prop}(${args.map((a) => JSON.stringify(a)).join(',')})`)
    },
    set(target, prop: string, value) {
      target[prop] = value
      calls.push(`${prop}=${JSON.stringify(value)}`)
      return true
    },
  })
  return { ctx: ctx as unknown as Ctx2D, calls }
}

const layout: OverlayLayout = {
  target: { x: 0, y: 0, w: 320, h: 320 },
  affine: { sx: 0.02, tx: 0, sy: -0.02, ty: 300 },
  arrows: [
    { from: { x: 10, y: 10 }, to: { x: 90, y: 10 }, head: [{ x: 90, y: 5 }, { x: 100, y: 10 }, { x: 90, y: 15 }], style: 'Dashed' },
    { from: { x: 10, y: 20 }, to: { x: 90, y: 20 }, head: [{ x: 90, y: 15 }, { x: 100, y: 20 }, { x: 90, y: 25 }], style: 'Solid' },
  ],
  markers: [],
}

describe('drawLayout', () => {
  it('strokes predicted arrows dashed and actual arrows solid', () => {
    const { ctx, calls } = recorder()
    drawLayout(ctx, layout)
    const dashes = calls.filter((c) => c.startsWith('setLineDash'))
    // Per arrow: the shaft's dash, then a reset for the head.
    expect(dashes).toHaveLength(4)
    expect(dashes[0]).not.toBe('setLineDash([])')
    expect(dashes[2]).toBe('setLineDash([])')
    // Each arrow: shaft + filled head ending at the tip.
    expect(calls.filter((c) => c === 'stroke()').length).toBeGreaterThanOrEqual(2)
    expect(calls.filter((c) => c === 'fill()').length).toBe(2)
    expect(calls).toContain('lineTo(100,10)')
  })

  it('clears only the canvas, not more', () => {
    const { ctx, calls } = recorder()
    drawLayout(ctx, { ...layout, arrows: [] }, { clear: { w: 640, h: 360 } })
    expect(calls[0]).toBe('clearRect(0,0,640,360)')
  })
})

describe('applyAffine', () => {
  it('maps map units to pixels', () => {
    expect(applyAffine(layout.affine, { x: 1000, y: 5000 })).toEqual({ x: 20, y: 200 })
  })
})

describe('resizeCanvas', () => {
  it('matches the CSS box at device pixel ratio', () => {
    const canvas = { width: 0, height: 0 }
    const { ctx, calls } = recorder()
    expect(resizeCanvas(canvas, ctx, { w: 400, h: 225 }, 2)).toBe(true)
    expect(canvas).toEqual({ width: 800, height: 450 })
    expect(calls).toContain('setTransform(2,0,0,2,0,0)')
    expect(resizeCanvas(canvas, ctx, { w: 400, h: 225 }, 2)).toBe(false)
  })
})
