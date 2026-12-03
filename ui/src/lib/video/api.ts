/** Typed wrappers over the Video agent's Tauri commands (crates/video, crates/lesson). */
import { invoke } from '@tauri-apps/api/core'
import type { LessonBackend } from '../lesson/controller'
import type { Cue, Lesson, LessonRun, RunEvent, Score } from '../lesson/types'
import type {
  AnchorCandidate,
  MapArrow,
  MapMarker,
  NormRect,
  OverlayLayout,
  OverlayTarget,
  Point,
  Size,
  SyncState,
  VideoInfo,
} from './types'

type Ids = { videoId: string; gameId: string }

export const videoApi = {
  /** File dialog; `null` if cancelled. The asset scope then allows that file only. */
  pick: () => invoke<VideoInfo | null>('video_pick'),
  state: (ids: Ids) => invoke<SyncState>('sync_state', ids),
  addAnchor: (ids: Ids, videoS: number, gameT: number) =>
    invoke<SyncState>('sync_add_anchor', { ...ids, videoS, gameT: Math.max(0, Math.round(gameT)) }),
  removeAnchor: (ids: Ids, index: number) => invoke<SyncState>('sync_remove_anchor', { ...ids, index }),
  setMinimap: (ids: Ids, rect: NormRect | null) => invoke<SyncState>('sync_set_minimap', { ...ids, rect }),
  gameToVideo: (ids: Ids, gameT: number) => invoke<number>('sync_game_to_video', { ...ids, gameT }),
  candidates: (timeline: unknown) => invoke<AnchorCandidate[]>('sync_candidates', { timeline }),
  normRect: (element: Size, video: Size, a: Point, b: Point) =>
    invoke<NormRect | null>('overlay_norm_rect', { element, video, a, b }),
  layout: (target: OverlayTarget, arrows: MapArrow[], markers: MapMarker[] = []) =>
    invoke<OverlayLayout>('overlay_layout', { bounds: null, target, arrows, markers }),
  cardPosition: (element: Size, video: Size, minimap: NormRect | null, card: Size) =>
    invoke<Point>('overlay_card_position', { element, video, minimap, card }),
}

export const tauriLessonBackend: LessonBackend = {
  newRun: (lesson: Lesson) => invoke<LessonRun>('lesson_new_run', { lesson }),
  apply: (lesson: Lesson, run: LessonRun, event: RunEvent) =>
    invoke<{ run: LessonRun; cue: Cue }>('lesson_apply', { lesson, run, event }),
  score: (lesson: Lesson, run: LessonRun) => invoke<Score>('lesson_score', { lesson, run }),
}
