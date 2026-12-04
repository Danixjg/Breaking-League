<!--
  Recording player: <video> + an overlay <canvas> of the same size. The canvas
  ignores the pointer except while the user draws the minimap rectangle.
-->
<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core'
  import { onDestroy, onMount } from 'svelte'
  import type { Snippet } from 'svelte'
  import { drawLayout, resizeCanvas } from './draw'
  import { createVideoPlayer, formatHint, MAX_SPEED, MIN_SPEED, PlaybackError, type Player } from './player'
  import { clock, videoToGame } from './sync'
  import type { OverlayLayout, Point, Segment, Size, VideoInfo } from './types'

  interface Props {
    info: VideoInfo | null
    segments?: Segment[]
    /** Arrows over the video's own minimap (computed in Rust). */
    overlay?: OverlayLayout | null
    /** While true, dragging on the video draws the minimap rectangle. */
    drawingMinimap?: boolean
    onplayer?: (p: Player | null) => void
    onminimapdrawn?: (a: Point, b: Point, element: Size, video: Size) => void
    /** Element/frame size changes, for recomputing overlays. */
    onresize?: (element: Size, video: Size) => void
    /** Cards placed over the video (e.g. lesson question/reveal). */
    children?: Snippet
  }

  let { info, segments = [], overlay = null, drawingMinimap = false, onplayer, onminimapdrawn, onresize, children }: Props = $props()

  let videoEl: HTMLVideoElement
  let canvasEl: HTMLCanvasElement
  let player: Player | null = null
  let status = $state<string | null>(null)
  let error = $state<string | null>(null)
  let position = $state(0)
  let duration = $state<number | null>(null)
  let paused = $state(true)
  let speed = $state(1)
  let drag = $state<{ a: Point; b: Point } | null>(null)
  let unsubscribeFrame: (() => void) | null = null
  let resizeObserver: ResizeObserver | null = null
  let loadedPath: string | null = null

  const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2].filter((s) => s >= MIN_SPEED && s <= MAX_SPEED)
  const gameNow = $derived(videoToGame(segments, position))

  function sizes(): { element: Size; video: Size } {
    return {
      element: { w: videoEl.clientWidth, h: videoEl.clientHeight },
      video: { w: videoEl.videoWidth, h: videoEl.videoHeight },
    }
  }

  function redraw() {
    const ctx = canvasEl?.getContext('2d')
    if (!ctx || !videoEl) return
    const { element } = sizes()
    resizeCanvas(canvasEl, ctx, element, window.devicePixelRatio || 1)
    ctx.clearRect(0, 0, element.w, element.h)
    if (overlay) drawLayout(ctx, overlay)
    if (drag) {
      ctx.save()
      ctx.strokeStyle = '#c8aa6e'
      ctx.lineWidth = 2
      ctx.setLineDash([6, 4])
      ctx.strokeRect(Math.min(drag.a.x, drag.b.x), Math.min(drag.a.y, drag.b.y), Math.abs(drag.a.x - drag.b.x), Math.abs(drag.a.y - drag.b.y))
      ctx.restore()
    }
  }

  async function load(next: VideoInfo) {
    if (!player || loadedPath === next.path) return
    loadedPath = next.path
    error = null
    status = formatHint(next.playability)
    if (next.playability.kind === 'NeedsRemux' || next.playability.kind === 'Unsupported') {
      error = next.playability.message
      return
    }
    try {
      await player.open(next.path)
      duration = player.duration()
      const { element, video } = sizes()
      onresize?.(element, video)
    } catch (e) {
      error = e instanceof PlaybackError ? e.message : `Couldn't open the recording: ${e}`
    }
  }

  $effect(() => {
    if (info) void load(info)
  })

  $effect(() => {
    void overlay
    void drag
    redraw()
  })

  onMount(() => {
    player = createVideoPlayer(videoEl, { toSrc: convertFileSrc })
    unsubscribeFrame = player.onFrame((v) => (position = v))
    videoEl.addEventListener('timeupdate', () => (position = videoEl.currentTime))
    videoEl.addEventListener('play', () => (paused = false))
    videoEl.addEventListener('pause', () => (paused = true))
    videoEl.addEventListener('ratechange', () => (speed = videoEl.playbackRate))
    resizeObserver = new ResizeObserver(() => {
      redraw()
      if (videoEl.videoWidth > 0) {
        const { element, video } = sizes()
        onresize?.(element, video)
      }
    })
    resizeObserver.observe(videoEl)
    onplayer?.(player)
    if (info) void load(info)
  })

  onDestroy(() => {
    unsubscribeFrame?.()
    resizeObserver?.disconnect()
    onplayer?.(null)
  })

  function local(e: PointerEvent): Point {
    const r = canvasEl.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }
  function down(e: PointerEvent) {
    if (!drawingMinimap) return
    canvasEl.setPointerCapture(e.pointerId)
    const p = local(e)
    drag = { a: p, b: p }
  }
  function move(e: PointerEvent) {
    if (drag) drag = { a: drag.a, b: local(e) }
  }
  function up() {
    if (!drag) return
    const { a, b } = drag
    drag = null
    const { element, video } = sizes()
    onminimapdrawn?.(a, b, element, video)
  }

  function toggle() {
    if (!player) return
    if (paused) player.play()
    else player.pause()
  }
  function scrub(e: Event) {
    void player?.seek(Number((e.target as HTMLInputElement).value))
  }
  function onKey(e: KeyboardEvent) {
    if (!player || (e.target as HTMLElement)?.tagName === 'INPUT') return
    if (e.key === ' ') {
      e.preventDefault()
      toggle()
    } else if (e.key === ',') player.stepFrame(false)
    else if (e.key === '.') player.stepFrame(true)
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="player" data-testid="video-player">
  <div class="stage">
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={videoEl} preload="metadata" playsinline data-testid="video"></video>
    <canvas
      bind:this={canvasEl}
      class:drawing={drawingMinimap}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      aria-hidden="true"
    ></canvas>
    {#if children}<div class="cards">{@render children()}</div>{/if}
    {#if !info}
      <p class="empty">Attach a recording (MP4 or WebM) to watch the moments.</p>
    {/if}
  </div>

  {#if error}<p class="error" role="alert" data-testid="video-error">{error}</p>{/if}
  {#if status && !error}<p class="warn" role="status">{status}</p>{/if}

  <div class="controls">
    <button onclick={toggle} disabled={!duration} aria-label={paused ? 'Play' : 'Pause'}>{paused ? '▶' : '❚❚'}</button>
    <button onclick={() => player?.stepFrame(false)} disabled={!duration} aria-label="Previous frame" title="Previous frame (,)">⟨</button>
    <button onclick={() => player?.stepFrame(true)} disabled={!duration} aria-label="Next frame" title="Next frame (.)">⟩</button>
    <input
      type="range"
      min="0"
      max={duration ?? 0}
      step="0.01"
      value={position}
      oninput={scrub}
      disabled={!duration}
      aria-label="Seek"
    />
    <span class="time" data-testid="video-time">
      {clock(position)}{#if gameNow !== null} · game {clock(gameNow)}{/if}
    </span>
    <select bind:value={speed} onchange={() => player?.setSpeed(speed)} aria-label="Speed" disabled={!duration}>
      {#each SPEEDS as s (s)}<option value={s}>{s}×</option>{/each}
    </select>
  </div>
</div>

<style>
  .player { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .stage { position: relative; background: #010a13; aspect-ratio: 16 / 9; border: 1px solid var(--frame, #463714); }
  video, canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  video { object-fit: contain; }
  canvas { pointer-events: none; }
  canvas.drawing { pointer-events: auto; cursor: crosshair; }
  .cards { position: absolute; inset: 0; pointer-events: none; }
  .cards :global(> *) { pointer-events: auto; }
  .empty { position: absolute; inset: 0; display: grid; place-items: center; color: var(--muted, #a09b8c); margin: 0; }
  .controls { display: flex; gap: 8px; align-items: center; }
  .controls input[type='range'] { flex: 1; }
  .time { font-variant-numeric: tabular-nums; font-size: 13px; color: var(--muted, #a09b8c); white-space: nowrap; }
  .error { color: #e84057; margin: 0; }
  .warn { color: #c8aa6e; margin: 0; }
  button, select { background: #1e2328; color: inherit; border: 1px solid var(--frame, #463714); padding: 4px 10px; cursor: pointer; }
  button:disabled, select:disabled { opacity: 0.5; cursor: default; }
</style>
