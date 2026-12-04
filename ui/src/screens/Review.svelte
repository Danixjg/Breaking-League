<!-- Review: pick a game (event → series → game, searchable by team), then a timeline
     bar with moment markers coloured by tag severity, the minimap at the moment
     (portraits, events, predicted dashed / actual solid arrows for the focused
     player), the moment's tags, ±60 s scrub, Attach recording and Start lesson. -->
<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core'
  import { onDestroy } from 'svelte'
  import Icon from '../lib/Icon.svelte'
  import {
    commands,
    events,
    type FrameView,
    type GameRef,
    type Lesson,
    type MomentMarker,
    type ReviewGame,
    type ReviewIndex,
  } from '../lib/bindings'
  import { nav } from '../lib/nav.svelte'
  import { filterTree, scrubRange, severityClass } from '../lib/review'
  import { statusText } from '../lib/scout'
  import type { Lesson as LessonShape } from '../lib/lesson/types'
  import VideoLesson from '../lib/lesson/VideoLesson.svelte'
  import { videoApi } from '../lib/video/api'
  import Calibration from '../lib/video/Calibration.svelte'
  import type { Player } from '../lib/video/player'
  import SideMinimap from '../lib/video/SideMinimap.svelte'
  import type { MapArrow, Point, Portrait, Size, SyncState, VideoInfo } from '../lib/video/types'
  import VideoPlayer from '../lib/video/VideoPlayer.svelte'

  let index = $state<ReviewIndex | null>(null)
  let query = $state('')
  let game = $state<GameRef | null>(null)
  let review = $state<ReviewGame | null>(null)
  let moment = $state<MomentMarker | null>(null)
  let t = $state(0)
  let focus = $state<string | null>(null)
  let frame = $state<FrameView | null>(null)
  let error = $state<string | null>(null)
  let loading = $state(false)

  let info = $state<VideoInfo | null>(null)
  let sync = $state<SyncState | null>(null)
  let player = $state<Player | null>(null)
  let drawing = $state(false)
  let lesson = $state<Lesson | null>(null)

  function loadIndex() {
    commands
      .reviewGames()
      .then((i) => (index = i))
      .catch((e) => (error = String(e)))
  }
  loadIndex()
  const unlisten = events.gamesReady.listen(loadIndex)
  onDestroy(() => void unlisten.then((f) => f()))

  const tree = $derived(index ? filterTree(index.events, query) : [])
  const mapUrl = $derived(index?.minimap ? convertFileSrc(index.minimap) : null)
  const range = $derived(moment && review ? scrubRange(moment.t, review.duration) : null)
  const ids = $derived(info && game ? { videoId: info.video_id, gameId: game.game_id } : null)

  // Opening another game before the last one loaded: the last click wins.
  let openSeq = 0
  async function open(g: GameRef) {
    const seq = ++openSeq
    game = g
    review = null
    moment = null
    frame = null
    lesson = null
    sync = null
    error = null
    loading = true
    try {
      const r = await commands.reviewMoments(g)
      if (seq !== openSeq) return
      review = r
      focus = review.moments[0]?.focus[0] ?? review.players[0]?.player ?? null
      if (review.moments.length) select(review.moments[0])
      if (info) sync = await videoApi.state({ videoId: info.video_id, gameId: g.game_id })
    } catch (e) {
      if (seq === openSeq) error = String(e)
    } finally {
      if (seq === openSeq) loading = false
    }
  }

  function select(m: MomentMarker) {
    moment = m
    t = m.t
    if (m.focus.length && !(focus && m.focus.includes(focus))) focus = m.focus[0]
  }

  // The minimap follows the scrub position and the focused player. Scrubbing
  // fires many requests: only the latest one's answer is shown.
  let frameSeq = 0
  $effect(() => {
    if (!game || !review) return
    const [g, at, who] = [game, t, focus]
    const seq = ++frameSeq
    commands
      .reviewFrame(g, at, who)
      .then((f) => {
        if (seq === frameSeq) frame = f
      })
      .catch((e) => {
        if (seq === frameSeq) error = String(e)
      })
  })

  // With a synced recording, the video follows the scrub position too.
  $effect(() => {
    const [p, s, at] = [player, sync, t]
    if (!p || !s || !s.anchors.length || !ids) return
    videoApi
      .gameToVideo(ids, at)
      .then((v) => p.seek(v))
      .catch(() => {})
  })

  async function attach() {
    try {
      const picked = await videoApi.pick()
      if (!picked) return
      info = picked
      if (game) sync = await videoApi.state({ videoId: picked.video_id, gameId: game.game_id })
    } catch (e) {
      error = String(e)
    }
  }

  async function minimapDrawn(a: Point, b: Point, element: Size, video: Size) {
    drawing = false
    if (!ids) return
    try {
      sync = await videoApi.setMinimap(ids, await videoApi.normRect(element, video, a, b))
    } catch (e) {
      error = String(e)
    }
  }

  async function startLesson() {
    if (!game || !focus) return
    try {
      lesson = await commands.lessonBuild(game, focus)
    } catch (e) {
      error = String(e)
    }
  }

  // The lesson types in lib/lesson are hand-written (same JSON as bindings.ts but
  // GameEvent is typed looser); cast until the Video lane moves to bindings.ts.
  const lessonShape = $derived(lesson as unknown as LessonShape | null)
  const arrows = $derived((frame?.arrows ?? []) as MapArrow[])
  const portraits = $derived((frame?.portraits ?? []) as Portrait[])
  const nameOf = (id: string) => review?.players.find((p) => p.player === id)?.name ?? id
</script>

{#snippet portraitIcon(p: Portrait, px: number)}
  <Icon kind="champion" name={p.champion} size={px} side={p.side} />
{/snippet}

{#snippet calibration()}
  {#if info && game}
    <Calibration
      {player}
      videoId={info.video_id}
      gameId={game.game_id}
      candidates={[]}
      {sync}
      drawingMinimap={drawing}
      onsync={(s) => (sync = s)}
      ondrawminimap={(on) => (drawing = on)}
    />
  {/if}
{/snippet}

<section class="review">
  <aside class="picker panel">
    <h2>Games</h2>
    <input placeholder="Search team or event" bind:value={query} aria-label="Search games" />
    {#if index}<p class="muted small">{statusText(index.status)}</p>{/if}
    {#if index?.status.state === 'NoData'}
      <button class="link" onclick={() => nav.go('settings')}>Set the GRID data folder</button>
    {/if}
    {#each tree as e (e.event)}
      <details open={!!query}>
        <summary>{e.event} <span class="muted small">({e.series.length})</span></summary>
        {#each e.series as s (s.series_id)}
          <div class="series">
            <div class="small">{s.title} <span class="muted">· {s.date}</span></div>
            <div class="games">
              {#each s.games as g (g.game.game_id + g.game.session)}
                <button
                  class="game"
                  class:active={game?.game_id === g.game.game_id && game?.session === g.game.session}
                  onclick={() => open(g.game)}
                  title={g.winner ? `${g.winner} won` : ''}>{g.label}</button
                >
              {/each}
            </div>
          </div>
        {/each}
      </details>
    {/each}
  </aside>

  <div class="main">
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if loading}<p class="muted">Loading the game…</p>{/if}

    {#if review}
      <div class="topbar">
        <h1>{review.title}</h1>
        <span class="spacer"></span>
        <button onclick={attach}>Attach recording</button>
        {#if info}<span class="muted small">{info.file_name}</span>{/if}
        <button onclick={startLesson} disabled={!focus}>Start lesson</button>
      </div>

      <div class="players" role="radiogroup" aria-label="Focus player">
        {#each review.players as p (p.player)}
          <button
            class="chip"
            role="radio"
            aria-checked={focus === p.player}
            class:selected={focus === p.player}
            onclick={() => (focus = p.player)}
          >
            <Icon kind="champion" name={p.champion} size={24} side={p.side} />
            {p.name}
          </button>
        {/each}
      </div>

      <div class="timeline" aria-label="Moments">
        {#each review.moments as m (m.t + m.title)}
          <button
            class="marker {severityClass(m.severity)}"
            class:current={moment === m}
            style:left="{m.left}%"
            title="{m.clock} · {m.title}"
            aria-label="{m.clock} {m.title}"
            onclick={() => select(m)}
          ></button>
        {:else}
          <span class="muted small">No moments found in this game.</span>
        {/each}
      </div>

      {#if lesson && lessonShape}
        <div class="lesson-bar">
          <span>Lesson for {nameOf(lesson.focus)} · {lesson.steps.length} steps</span>
          <button onclick={() => (lesson = null)}>Back to review</button>
        </div>
        <VideoLesson
          lesson={lessonShape}
          {info}
          {sync}
          {mapUrl}
          icon={portraitIcon}
          drawingMinimap={drawing}
          onplayer={(p) => (player = p)}
          onminimapdrawn={minimapDrawn}
        >
          {@render calibration()}
        </VideoLesson>
      {:else}
        <div class="stage">
          {#if info}
            <div class="video">
              <VideoPlayer
                {info}
                segments={sync?.segments ?? []}
                drawingMinimap={drawing}
                onplayer={(p) => (player = p)}
                onminimapdrawn={minimapDrawn}
              />
              {@render calibration()}
            </div>
          {/if}
          <div class="map">
            <SideMinimap {portraits} {arrows} {mapUrl} size={info ? 320 : 440} icon={portraitIcon} />
            {#if range}
              <label class="scrub">
                <span>{frame?.clock ?? ''}</span>
                <input type="range" min={range[0]} max={range[1]} step="1" bind:value={t} aria-label="Scrub ±60 s" />
              </label>
            {/if}
            <p class="legend small"><span class="dash"></span> what pros did · <span class="solid"></span> what happened</p>
          </div>

          <aside class="side panel">
            {#if moment}
              <h2>{moment.clock} · {moment.title}</h2>
              {#each moment.tags as tag (tag.code + tag.side)}
                <div class="tag {severityClass(tag.severity)}">
                  <strong>{tag.title}</strong>
                  <p class="small">{tag.detail}</p>
                  {#if tag.players.length}<p class="muted small">{tag.players.join(', ')}</p>{/if}
                </div>
              {:else}
                <p class="muted small">No tags on this moment.</p>
              {/each}
            {/if}
            {#if frame}
              {#if frame.predicted.length}
                <h2>Pros here ({focus ? nameOf(focus) : ''})</h2>
                <ul class="odds">
                  {#each frame.predicted as o (o.action)}<li>{o.action} <span class="stat">{o.pct}%</span></li>{/each}
                </ul>
              {/if}
              {#if frame.actual}<p><span class="muted">Actually:</span> {frame.actual}</p>{/if}
              {#if frame.note}<p class="muted small">{frame.note}</p>{/if}
              {#each frame.events as ev (ev.t + ev.label)}<p class="small">{ev.label}</p>{/each}
            {/if}
          </aside>
        </div>
      {/if}
    {:else if !loading && !error}
      <p class="muted">Pick a game on the left.</p>
    {/if}
  </div>
</section>

<style>
  .review { display: grid; grid-template-columns: 280px 1fr; gap: 16px; align-items: start; }
  .picker { max-height: calc(100vh - 160px); overflow: auto; display: flex; flex-direction: column; gap: 6px; }
  .picker input { width: 100%; }
  summary { cursor: pointer; padding: 4px 0; }
  .series { margin: 4px 0 8px 12px; }
  .games { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 2px; }
  .game { font-size: 12px; padding: 2px 8px; }
  .game.active { border-color: var(--gold); color: var(--gold-bright); }
  .main { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .topbar { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .topbar h1 { margin: 0; font-size: 20px; }
  .spacer { flex: 1; }
  .players { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { display: flex; align-items: center; gap: 6px; padding: 2px 8px 2px 2px; font-size: 12px; }
  .chip.selected { border-color: var(--gold); }
  .timeline { position: relative; height: 26px; border: 1px solid var(--frame); background: rgba(255, 255, 255, 0.03); }
  .marker { position: absolute; top: 3px; width: 10px; height: 18px; margin-left: -5px; padding: 0; border: 1px solid #000; cursor: pointer; }
  .marker.current { outline: 2px solid var(--gold-bright); }
  .sev-none { background: #5b5a56; }
  .sev-low { background: #3a8fc8; }
  .sev-mid { background: #d1a13b; }
  .sev-high { background: #d13c3c; }
  .stage { display: flex; gap: 16px; align-items: flex-start; flex-wrap: wrap; }
  .video { flex: 1 1 480px; min-width: 0; display: flex; flex-direction: column; gap: 8px; }
  .map { display: flex; flex-direction: column; gap: 6px; }
  .scrub { display: flex; align-items: center; gap: 8px; font-size: 13px; font-variant-numeric: tabular-nums; }
  .scrub input { flex: 1; }
  .legend { color: var(--muted); display: flex; align-items: center; gap: 6px; }
  .dash, .solid { display: inline-block; width: 24px; border-top: 2px dashed var(--gold-bright); }
  .solid { border-top-style: solid; }
  .side { flex: 0 1 300px; display: flex; flex-direction: column; gap: 8px; }
  .side h2 { font-size: 14px; margin: 0; }
  .tag { border-left: 4px solid; padding: 2px 0 2px 8px; background: none; }
  .tag.sev-low { border-color: #3a8fc8; }
  .tag.sev-mid { border-color: #d1a13b; }
  .tag.sev-high { border-color: #d13c3c; }
  .tag p { margin: 2px 0; }
  .odds { list-style: none; margin: 0; padding: 0; }
  .stat { color: var(--gold-bright); }
  .lesson-bar { display: flex; align-items: center; gap: 12px; }
  .small { font-size: 12px; }
  .link { background: none; border: none; padding: 0; color: var(--gold-bright); text-decoration: underline; cursor: pointer; }
  .error { color: var(--red-side); }
</style>
