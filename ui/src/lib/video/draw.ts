/**
 * Strokes a Rust-computed `OverlayLayout` on a canvas. No geometry here: every
 * point comes from crates/video, which is unit-tested.
 */
import type { Affine, ArrowPx, OverlayLayout, Point, Size } from './types'

/** The CanvasRenderingContext2D calls used (a recorder implements it in tests). */
export type Ctx2D = Pick<
  CanvasRenderingContext2D,
  'beginPath' | 'moveTo' | 'lineTo' | 'closePath' | 'stroke' | 'fill' | 'setLineDash' | 'clearRect' | 'setTransform' | 'save' | 'restore'
> & {
  strokeStyle: string | CanvasGradient | CanvasPattern
  fillStyle: string | CanvasGradient | CanvasPattern
  lineWidth: number
  lineCap: CanvasLineCap
  shadowColor: string
  shadowBlur: number
}

export const ARROW_COLOURS = {
  /** What pros did here. */
  Dashed: '#c8aa6e',
  /** What actually happened. */
  Solid: '#0ac8b9',
} as const

export interface DrawOptions {
  /** Clear this CSS-pixel area first. */
  clear?: Size
  lineWidth?: number
}

function drawArrow(ctx: Ctx2D, a: ArrowPx, lineWidth: number) {
  const colour = ARROW_COLOURS[a.style]
  ctx.save()
  ctx.strokeStyle = colour
  ctx.fillStyle = colour
  ctx.lineWidth = lineWidth
  ctx.lineCap = 'round'
  ctx.shadowColor = 'rgba(0,0,0,0.8)'
  ctx.shadowBlur = 3
  ctx.setLineDash(a.style === 'Dashed' ? [lineWidth * 3, lineWidth * 2] : [])
  ctx.beginPath()
  ctx.moveTo(a.from.x, a.from.y)
  ctx.lineTo(a.to.x, a.to.y)
  ctx.stroke()
  ctx.setLineDash([])
  ctx.beginPath()
  ctx.moveTo(a.head[0].x, a.head[0].y)
  ctx.lineTo(a.head[1].x, a.head[1].y)
  ctx.lineTo(a.head[2].x, a.head[2].y)
  ctx.closePath()
  ctx.fill()
  ctx.restore()
}

export function drawLayout(ctx: Ctx2D, layout: OverlayLayout, opts: DrawOptions = {}) {
  if (opts.clear) ctx.clearRect(0, 0, opts.clear.w, opts.clear.h)
  const lw = opts.lineWidth ?? Math.max(2, Math.min(layout.target.w, layout.target.h) / 90)
  for (const a of layout.arrows) drawArrow(ctx, a, lw)
}

/** Map units → pixels with the affine the backend returned. */
export function applyAffine(a: Affine, p: Point): Point {
  return { x: a.sx * p.x + a.tx, y: a.sy * p.y + a.ty }
}

/**
 * Sizes the canvas backing store to `css` × `dpr` and scales the context so
 * drawing uses CSS pixels. Returns true if it changed.
 */
export function resizeCanvas(canvas: { width: number; height: number }, ctx: Ctx2D, css: Size, dpr: number): boolean {
  const w = Math.max(1, Math.round(css.w * dpr))
  const h = Math.max(1, Math.round(css.h * dpr))
  if (canvas.width === w && canvas.height === h) return false
  canvas.width = w
  canvas.height = h
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  return true
}
