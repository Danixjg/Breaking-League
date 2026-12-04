<!--
  Video lab (route #/video-lab): attach a recording, sync it, and run a fixture
  lesson over it. A harness for development and the end-to-end test until the
  App's Review screen embeds <VideoLesson> with real moments.
-->
<script lang="ts">
  import { clipLesson, gameLesson, labTimeline } from '../lesson/fixtures'
  import VideoLesson from '../lesson/VideoLesson.svelte'
  import { videoApi } from './api'
  import Calibration from './Calibration.svelte'
  import type { Player } from './player'
  import type { AnchorCandidate, Point, Size, SyncState, VideoInfo } from './types'

  let info = $state<VideoInfo | null>(null)
  let sync = $state<SyncState | null>(null)
  let player = $state<Player | null>(null)
  let candidates = $state<AnchorCandidate[]>([])
  let drawing = $state(false)
  let which = $state<'clip' | 'game'>('clip')
  let error = $state<string | null>(null)
  const lesson = $derived(which === 'clip' ? clipLesson() : gameLesson())
  const gameId = $derived(lesson.game.game_id)

  videoApi
    .candidates(labTimeline())
    .then((c) => (candidates = c))
    .catch((e) => (error = String(e)))

  async function attach() {
    try {
      const picked = await videoApi.pick()
      if (!picked) return
      info = picked
      sync = await videoApi.state({ videoId: picked.video_id, gameId })
      error = null
    } catch (e) {
      error = String(e)
    }
  }

  async function minimapDrawn(a: Point, b: Point, element: Size, video: Size) {
    drawing = false
    if (!info) return
    try {
      const rect = await videoApi.normRect(element, video, a, b)
      sync = await videoApi.setMinimap({ videoId: info.video_id, gameId }, rect)
    } catch (e) {
      error = String(e)
    }
  }

  function setPlayer(p: Player | null) {
    player = p
    // Hook for the end-to-end test (tauri-driver).
    ;(window as unknown as { __videoLab?: { player: Player | null } }).__videoLab = { player: p }
  }
</script>

<section class="lab">
  <header>
    <h2>Video lab</h2>
    <button onclick={attach} data-testid="attach">Attach recording</button>
    {#if info}<span class="file" data-testid="video-file">{info.file_name}</span>{/if}
    <label>
      Fixture lesson
      <select bind:value={which} data-testid="lesson-fixture">
        <option value="clip">Test clip (one step at 0:08)</option>
        <option value="game">Full game (5:00, 7:00, 15:05)</option>
      </select>
    </label>
  </header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#key which}
    <VideoLesson {lesson} {info} {sync} drawingMinimap={drawing} onplayer={setPlayer} onminimapdrawn={minimapDrawn}>
      {#if info}
        <Calibration
          {player}
          videoId={info.video_id}
          {gameId}
          {candidates}
          {sync}
          drawingMinimap={drawing}
          onsync={(s) => (sync = s)}
          ondrawminimap={(on) => (drawing = on)}
        />
      {/if}
    </VideoLesson>
  {/key}
</section>

<style>
  .lab { display: flex; flex-direction: column; gap: 12px; }
  header { display: flex; gap: 12px; align-items: center; }
  h2 { margin: 0; font-size: 16px; }
  .file { color: var(--muted, #a09b8c); font-size: 13px; }
  .error { color: #e84057; margin: 0; }
  button, select { background: #1e2328; color: inherit; border: 1px solid var(--frame, #463714); padding: 4px 10px; cursor: pointer; }
</style>
