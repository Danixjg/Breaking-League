/**
 * Mirrors of the serde types in crates/video (field names as Rust serializes them).
 * Replace with tauri-specta output once the App agent generates bindings.
 */

export interface Vec2 {
  x: number
  y: number
}
export interface Point {
  x: number
  y: number
}
export interface Size {
  w: number
  h: number
}
/** CSS pixels, (x, y) = top-left. */
export interface Rect {
  x: number
  y: number
  w: number
  h: number
}
/** Fractions (0–1) of the video frame. */
export type NormRect = Rect

/** `VideoSync::segments()`: game = g_ref + (video − v_ref) · slope for v_from ≤ video < v_to. */
export interface Segment {
  v_from: number | null
  v_to: number | null
  v_ref: number
  g_ref: number
  slope: number
}

export interface Residual {
  index: number
  video_s: number
  game_t: number
  residual_s: number
}

export interface SyncState {
  video_id: string
  game_id: string
  /** `[video_s, game_t]`, sorted by video time. */
  anchors: [number, number][]
  residuals: Residual[]
  segments: Segment[]
  minimap: NormRect | null
}

export type Playability =
  | { kind: 'Supported' }
  | { kind: 'Warn'; message: string }
  | { kind: 'NeedsRemux'; message: string }
  | { kind: 'Unsupported'; message: string }

export interface VideoInfo {
  video_id: string
  path: string
  file_name: string
  probe: { container: 'Mp4' | 'WebM' | 'Matroska' | 'Unknown'; hevc: boolean }
  playability: Playability
}

export type AnchorKind = 'GameStart' | 'FirstBlood' | 'FirstTower' | 'FirstDragon' | 'Pause' | 'Resume'

export interface AnchorCandidate {
  kind: AnchorKind
  game_t: number
  label: string
  suggested: boolean
}

export type ArrowStyle = 'Dashed' | 'Solid'

export interface ArrowPx {
  from: Point
  to: Point
  /** `[wing, tip, wing]`. */
  head: [Point, Point, Point]
  style: ArrowStyle
}

export interface Affine {
  sx: number
  tx: number
  sy: number
  ty: number
}

export interface OverlayLayout {
  target: Rect
  affine: Affine
  arrows: ArrowPx[]
  markers: { key: string; at: Point }[]
}

export interface MapArrow {
  from: Vec2
  to: Vec2
  style: ArrowStyle
}

export interface MapMarker {
  key: string
  at: Vec2
}

export type OverlayTarget =
  | { kind: 'Side'; rect: Rect }
  | { kind: 'InVideo'; element: Size; video: Size; minimap: NormRect }

export type Side = 'Blue' | 'Red'

/** crates/video `scene::Portrait`. */
export interface Portrait {
  player: string
  champion: string
  side: Side
  at: Vec2
  alive: boolean
  stale: boolean
  focus: boolean
}
