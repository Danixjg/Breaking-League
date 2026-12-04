/**
 * Video and lesson types, all derived from the generated `../bindings` so they
 * can't drift from Rust.
 *
 * tauri-specta renders every Rust float as `number | null`, because serde_json
 * writes NaN and ±Infinity as `null`. The video and lesson crates only send
 * finite numbers (sync and geometry reject non-finite input, see
 * crates/video/tests), so values that come back from those commands are
 * narrowed with {@link Finite}. Types the App passes in (lessons, portraits,
 * arrows) stay exactly as generated.
 */
import type * as B from '../bindings'

/** `T` with every `number | null` (a Rust float) narrowed to `number`. */
export type Finite<T> = [T] extends [never]
  ? never
  : [T] extends [number | null]
    ? number
    : T extends readonly unknown[]
      ? { [K in keyof T]: Finite<T[K]> }
      : T extends object
        ? { [K in keyof T]: Finite<T[K]> }
        : T

/**
 * Treats a value from a video/lesson command as {@link Finite}. A type-level
 * step only: Rust guarantees the floats are finite.
 */
export function finite<T>(value: T): Finite<T> {
  return value as Finite<T>
}

// Passed through unchanged (no arithmetic on their floats in the UI).
export type {
  AnchorCandidate,
  AnchorKind,
  ArrowStyle,
  MapArrow,
  MapMarker,
  OverlayTarget,
  Playability,
  Portrait,
  Side,
  Vec2,
  VideoInfo,
} from '../bindings'

export type Point = Finite<B.Point>
export type Size = Finite<B.Size>
/** CSS pixels, (x, y) = top-left. */
export type Rect = Finite<B.Rect>
/** Fractions (0–1) of the video frame. */
export type NormRect = Finite<B.NormRect>
export type Affine = Finite<B.Affine>
export type ArrowPx = Finite<B.ArrowPx>
export type OverlayLayout = Finite<B.OverlayLayout>
export type Residual = Finite<B.Residual>

/**
 * `VideoSync::segments()`: game = g_ref + (video − v_ref) · slope for
 * v_from ≤ video < v_to. `v_from`/`v_to` are real options (unbounded ends).
 */
export type Segment = Omit<Finite<B.Segment>, 'v_from' | 'v_to'> & Pick<B.Segment, 'v_from' | 'v_to'>

export type SyncState = Omit<Finite<B.SyncState>, 'segments'> & { segments: Segment[] }
