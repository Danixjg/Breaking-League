<!--
  Our own minimap next to the video: Data Dragon map11.png, champion portraits
  (the App's <Icon>) and the predicted (dashed) / actual (solid) arrows. Geometry
  comes from Rust (`overlay_layout`).
-->
<script lang="ts">
  import Icon from '../Icon.svelte'
  import { videoApi } from './api'
  import { drawLayout, resizeCanvas } from './draw'
  import type { MapArrow, OverlayLayout, Portrait } from './types'

  interface Props {
    portraits?: Portrait[]
    arrows?: MapArrow[]
    size?: number
    /** `map11.png` through the asset protocol; a plain background without it. */
    mapUrl?: string | null
    /** For tests and previews: compute the layout without Tauri. */
    layoutFn?: typeof videoApi.layout
  }

  let { portraits = [], arrows = [], size = 320, mapUrl = null, layoutFn = videoApi.layout }: Props = $props()

  let canvasEl: HTMLCanvasElement
  let layout = $state<OverlayLayout | null>(null)
  let error = $state<string | null>(null)

  $effect(() => {
    const markers = portraits.map((p) => ({ key: p.player, at: p.at }))
    const rect = { x: 0, y: 0, w: size, h: size }
    layoutFn({ kind: 'Side', rect }, arrows, markers)
      .then((l) => {
        layout = l
        error = null
      })
      .catch((e) => (error = String(e)))
  })

  $effect(() => {
    const ctx = canvasEl?.getContext('2d')
    if (!ctx) return
    resizeCanvas(canvasEl, ctx, { w: size, h: size }, window.devicePixelRatio || 1)
    ctx.clearRect(0, 0, size, size)
    if (layout) drawLayout(ctx, layout)
  })

  const placed = $derived(
    portraits.flatMap((p) => {
      const at = layout?.markers.find((m) => m.key === p.player)?.at
      return at ? [{ p, at, px: p.focus ? 34 : 26 }] : []
    }),
  )
</script>

<div class="minimap" style:width="{size}px" style:height="{size}px" data-testid="side-minimap">
  {#if mapUrl}<img src={mapUrl} alt="" width={size} height={size} />{/if}
  {#each placed as { p, at, px } (p.player)}
    <div
      class="portrait"
      class:focus={p.focus}
      class:dead={!p.alive}
      class:stale={p.stale}
      style:left="{at.x - px / 2}px"
      style:top="{at.y - px / 2}px"
      style:width="{px}px"
      style:height="{px}px"
    >
      <Icon kind="champion" name={p.champion} size={px} side={p.side} />
    </div>
  {/each}
  <canvas bind:this={canvasEl} style:width="{size}px" style:height="{size}px" aria-hidden="true"></canvas>
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .minimap { position: relative; background: #0a1428; border: 1px solid var(--frame, #463714); overflow: hidden; flex: none; }
  img, canvas { position: absolute; inset: 0; }
  canvas { pointer-events: none; }
  .portrait { position: absolute; border-radius: 50%; display: grid; place-items: center; }
  .portrait.focus { box-shadow: 0 0 0 2px #f0e6d2, 0 0 0 4px #c8aa6e; z-index: 1; }
  .portrait.dead { filter: grayscale(1); opacity: 0.6; }
  .portrait.stale { opacity: 0.55; }
  .error { position: absolute; bottom: 0; margin: 4px; font-size: 11px; color: #e84057; }
</style>
