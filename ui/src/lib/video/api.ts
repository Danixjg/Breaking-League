/**
 * The Video lane's commands, from the generated `../bindings`: ids grouped,
 * defaults filled in and float results narrowed (see `./types`). Errors reject
 * with the Rust message.
 */
import { commands } from '../bindings'
import type { MapArrow, MapMarker, OverlayTarget, SyncState as RawSyncState, Timeline } from '../bindings'
import type { LessonBackend } from '../lesson/controller'
import { finite, type NormRect, type Point, type Size, type SyncState } from './types'

type Ids = { videoId: string; gameId: string }

/** Every float in a sync is finite; `segments` keep their open ends (`null`). */
const sync = async (p: Promise<RawSyncState>): Promise<SyncState> => finite(await p)

export const videoApi = {
  /** File dialog; `null` if cancelled. The asset scope then allows that file only. */
  pick: () => commands.videoPick(),
  state: ({ videoId, gameId }: Ids) => sync(commands.syncState(videoId, gameId)),
  addAnchor: ({ videoId, gameId }: Ids, videoS: number, gameT: number) =>
    sync(commands.syncAddAnchor(videoId, gameId, videoS, Math.max(0, Math.round(gameT)))),
  removeAnchor: ({ videoId, gameId }: Ids, index: number) =>
    sync(commands.syncRemoveAnchor(videoId, gameId, index)),
  setMinimap: ({ videoId, gameId }: Ids, rect: NormRect | null) =>
    sync(commands.syncSetMinimap(videoId, gameId, rect)),
  gameToVideo: async ({ videoId, gameId }: Ids, gameT: number) =>
    finite(await commands.syncGameToVideo(videoId, gameId, gameT)),
  candidates: (timeline: Timeline) => commands.syncCandidates(timeline),
  normRect: async (element: Size, video: Size, a: Point, b: Point) =>
    finite(await commands.overlayNormRect(element, video, a, b)),
  layout: async (target: OverlayTarget, arrows: MapArrow[], markers: MapMarker[] = []) =>
    finite(await commands.overlayLayout(null, target, arrows, markers)),
  cardPosition: async (element: Size, video: Size, minimap: NormRect | null, card: Size) =>
    finite(await commands.overlayCardPosition(element, video, minimap, card)),
}

export const tauriLessonBackend: LessonBackend = {
  newRun: (lesson) => commands.lessonNewRun(lesson),
  apply: async (lesson, run, event) => finite(await commands.lessonApply(lesson, run, event)),
  score: (lesson, run) => commands.lessonScore(lesson, run),
}
