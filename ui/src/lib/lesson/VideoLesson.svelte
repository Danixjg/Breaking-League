<!--
  Guided lesson over a recording: video + synced side minimap + question/reveal
  cards. Without a recording (or before it's synced) the lesson runs on the
  minimap against a game clock. The App's Review screen embeds this.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import type { Snippet } from 'svelte'
  import { tauriLessonBackend, videoApi } from '../video/api'
  import { GameClock, VideoClock } from '../video/clocks'
  import type { Player } from '../video/player'
  import SideMinimap from '../video/SideMinimap.svelte'
  import VideoPlayer from '../video/VideoPlayer.svelte'
  import type { MapArrow, OverlayLayout, Point, Portrait, Size, SyncState, VideoInfo } from '../video/types'
  import { LessonHost, type ClockKey, type LessonBackend, type LessonController, type LessonView } from './controller'
  import LessonPanel from './LessonPanel.svelte'
  import type { Lesson } from './types'

  interface Props {
    lesson: Lesson
    info?: VideoInfo | null
    sync?: SyncState | null
    mapUrl?: string | null
    icon?: Snippet<[Portrait, number]>
    backend?: LessonBackend
    drawingMinimap?: boolean
    onplayer?: (p: Player | null) => void
    onminimapdrawn?: (a: Point, b: Point, element: Size, video: Size) => void
    /** Extra UI under the video (e.g. calibration). */
    children?: Snippet
  }

  let {
    lesson,
    info = null,
    sync = null,
    mapUrl = null,
    icon,
    backend = tauriLessonBackend,
    drawingMinimap = false,
    onplayer,
    onminimapdrawn,
    children,
  }: Props = $props()

  const CARD: Size = { w: 380, h: 260 }
  let player = $state<Player | null>(null)
  let sizes = $state<{ element: Size; video: Size } | null>(null)
  let controller = $state<LessonController | null>(null)
  let view = $state<LessonView>({ phase: 'Ready', run: null, cue: null, score: null, error: null })
  let overlay = $state<OverlayLayout | null>(null)
  let cardAt = $state<Point>({ x: 16, y: 16 })
  const host = new LessonHost((v) => (view = v))

  const synced = $derived(!!info && !!player && !!sync && sync.anchors.length > 0)
  const step = $derived(view.run ? lesson.steps[view.run.step] : undefined)
  const portraits = $derived(step?.reveal.portraits ?? lesson.steps[0]?.reveal.portraits ?? [])
  const arrows = $derived.by((): MapArrow[] => {
    const r = step?.reveal
    if (view.phase !== 'Reveal' || !r?.focus_at) return []
    const out: MapArrow[] = []
    if (r.predicted?.target) out.push({ from: r.focus_at, to: r.predicted.target, style: 'Dashed' })
    if (r.actual?.[1]) out.push({ from: r.focus_at, to: r.actual[1], style: 'Solid' })
    return out
  })

  function makeClock(key: ClockKey) {
    const p = key.video ? player : null
    return p
      ? new VideoClock(
          p,
          () => sync?.segments ?? [],
          (t) => (sync ? videoApi.gameToVideo({ videoId: sync.video_id, gameId: sync.game_id }, t) : Promise.resolve(t)),
        )
      : new GameClock()
  }

  // A new lesson (or backend) gets a new controller and starts from Ready.
  $effect(() => {
    const l = lesson
    const b = backend
    untrack(() => {
      const key: ClockKey = { video: synced, player }
      host.load(l, b, key, () => makeClock(key))
      controller = host.controller
    })
  })

  // The clock source changing (video attached, or first synced) moves the same
  // lesson to the new clock: the run and answers are kept. New anchors don't switch
  // clocks; the video clock reads the latest sync through getters.
  $effect(() => {
    const key: ClockKey = { video: synced, player }
    untrack(() => void host.useClock(key, () => makeClock(key)))
  })

  // Arrows over the video's own minimap, and where the card goes.
  $effect(() => {
    const minimap = sync?.minimap ?? null
    if (!sizes) return
    const { element, video } = sizes
    if (minimap && arrows.length) {
      videoApi
        .layout({ kind: 'InVideo', element, video, minimap }, arrows)
        .then((l) => (overlay = l))
        .catch(() => (overlay = null))
    } else {
      overlay = null
    }
    videoApi
      .cardPosition(element, video, minimap, CARD)
      .then((p) => (cardAt = p))
      .catch(() => {})
  })

  onDestroy(() => host.dispose())

  function setPlayer(p: Player | null) {
    player = p
    onplayer?.(p)
  }
</script>

<div class="lesson" data-testid="video-lesson">
  <div class="main">
    {#if info}
      <VideoPlayer
        {info}
        segments={sync?.segments ?? []}
        {overlay}
        {drawingMinimap}
        onplayer={setPlayer}
        {onminimapdrawn}
        onresize={(element, video) => (sizes = { element, video })}
      >
        {#if controller}
          <div class="card" style:left="{cardAt.x}px" style:top="{cardAt.y}px">
            <LessonPanel {lesson} {controller} {view} />
          </div>
        {/if}
      </VideoPlayer>
      {#if !synced}<p class="note">Not synced yet: the lesson runs on the minimap until you add an anchor.</p>{/if}
    {:else if controller}
      <LessonPanel {lesson} {controller} {view} />
    {/if}
    {#if children}{@render children()}{/if}
  </div>
  <SideMinimap {portraits} {arrows} {mapUrl} {icon} />
</div>

<style>
  .lesson { display: flex; gap: 16px; align-items: flex-start; }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .card { position: absolute; }
  .note { margin: 0; font-size: 12px; color: var(--muted, #a09b8c); }
</style>
