# 07 — Video agent

**Owns:** `crates/video` (sync + overlay geometry, Rust), `crates/lesson` (guided walkthrough, Rust), and `ui/src/lib/video/` + `ui/src/lib/lesson/` (player and lesson components, TypeScript).
**Goal:** play a recording of the game and walk the player through the analysis: jump to each key moment, pause, ask what they'd do, then show what happened, what the tags say and what pros did, drawn over the video.
Build against fixtures (`Moment`, `Prediction`) and a short test clip. The App agent embeds your components in the Review screen.

## Video sources
- **Local files only:** `.mp4` or `.webm` (`.mkv` gets a remux hint, see Playback) chosen by the user (their own recordings, e.g. from OBS or the Windows Game Bar; or a pro broadcast VOD they downloaded for the demo).
- Never download, upload or bundle videos. Add `*.mp4`, `*.mkv`, `*.webm` to `.gitignore`. The test clip is generated (see Tests), not committed footage.
- `.rofl` replay files are out of scope (they need the League client to play).

## Playback (`ui/src/lib/video/`, TypeScript)
- **Engine: the webview's HTML `<video>` element** (WebView2 on Windows). No native player, no extra DLLs.
- Open files through the Tauri dialog plugin; load them with `convertFileSrc(path)` and the asset protocol, scoped at runtime to the chosen file only (`tauri-plugin-fs` scope / `asset_protocol_scope().allow_file`).
- Supported formats on WebView2: `.mp4` (H.264/AAC) and `.webm` (VP9/AV1, Opus). For `.mkv` or HEVC files, show a clear message ("re-save as MP4 in OBS: File → Remux Recordings") instead of failing silently.
- Use `requestVideoFrameCallback` to drive overlays from the exact displayed frame; seek with `currentTime`; speed with `playbackRate` (0.25–2.0); frame step = seek ± 1/fps.
- Component API:
  ```ts
  export interface VideoPlayer {
    open(path: string): Promise<void>;
    play(): void; pause(): void;
    seek(videoS: number): Promise<void>;     // resolves on 'seeked'
    position(): number; duration(): number | null;
    setSpeed(x: number): void; stepFrame(forward: boolean): void;
    onFrame(cb: (videoS: number) => void): () => void;   // unsubscribe
  }
  ```

## Sync: game time ↔ video time
Recordings start before the game and broadcasts include pauses and replays, so a single offset isn't enough.
- `VideoSync { anchors: Vec<(f64 /*video_s*/, u32 /*game_t*/)> }`, piecewise-linear between anchors. With one anchor, slope = 1.
- **Calibration UI:** the user scrubs to a recognisable moment and picks the matching event from a list (game start 0:00, first blood, first Dragon, first tower). Two or more anchors are recommended for broadcasts; pauses (`GameEvent::Paused/Resumed`) are suggested as extra anchors.
- Save the sync per (video file hash, game id) in the app data dir (`.cache/sync/`). `VideoSync` lives in Rust; expose it through Tauri commands (`sync_add_anchor`, `sync_game_to_video`, …).
- API: `game_to_video(t) -> f64`, `video_to_game(v) -> u32`, `add_anchor`, `remove_anchor`, `residuals()` (shows the user how well anchors agree).

## Overlays
Draw on a `<canvas>` layered over the `<video>` element (same size, `pointer-events: none` except while calibrating). All geometry is computed in Rust (`crates/video`) and passed to the frontend, so it's unit-tested:
- **Side minimap (always):** our own minimap from Data Dragon `map11.png`, synced to the playhead: champion portraits (the App's `<Icon>` component, from the sprite sheets) from the nearest `Frame`, predicted arrow (dashed) and actual arrow (solid) for the focused player. Reuse the App's coordinate transform; don't duplicate it.
- **In-video minimap overlay (optional):** the user drags a rectangle over the video's own minimap once per video (saved with the sync). Arrows are then also drawn on the video's minimap. Map coordinates → rect: same transform with the rect as target.
- Text cards for tags and step instructions, placed away from the minimap rect.

## Lesson mode (`crates/lesson`)
Turns a game's analysis into a guided walkthrough. No LLM: all text comes from templates filled with tag/prediction details.
```rust
pub struct Lesson { pub game: GameRef, pub focus: PlayerId, pub steps: Vec<Step> }
pub struct Step {
    pub moment: Moment,
    pub lead_in_s: u32,               // play from t - lead_in (default 20)
    pub question: Option<Question>,   // asked while paused at t
    pub reveal: Reveal,               // shown after answering
}
pub struct Question { pub prompt: String, pub choices: Vec<MacroAction> }   // 3–4 choices
pub struct Reveal { pub actual: Option<(MacroAction, Option<Vec2>)>,
                    pub predicted: Option<Prediction>, pub tags: Vec<Tag>, pub text: String }
pub fn build_lesson(moments: &[Moment], predictor: &Predictor, tl: &Timeline,
                    rec: &GameRecord, focus: &PlayerId, max_steps: usize) -> Lesson;
pub struct LessonRun { /* step index, answers, score */ }
```
- **Step selection:** moments where the focus player is in `Moment.focus` or a tag names them; rank by tag severity and gold swing; keep the top `max_steps` (default 6) in time order.
- **Flow per step:** seek to `t - lead_in` → play at 1× → auto-pause at `t` → show question → user answers → reveal (arrows on minimaps, tag cards, template text, e.g. "Pros in this spot rotated to Dragon (62%). You were farming top; Dragon was taken 25 s later.") → user presses Next. Controls: replay step, 0.5× speed, skip, back.
- **Wording rule:** predicted actions are "what pros did here", never "the right answer".
- **Score:** answers matching the actual pro/model action; shown at the end with the steps to rewatch.
- `Lesson` and `LessonRun` are serde types, so the App can save progress.

## Tests (write first)
- `VideoSync`: one anchor = offset; two anchors interpolate; points outside the anchors extrapolate with the nearest segment's slope; `game_to_video(video_to_game(v)) ≈ v`; adding a pause anchor bends the mapping only after it.
- `build_lesson` on fixture moments: picks only moments involving the focus player, respects `max_steps`, keeps time order, never offers duplicate choices, and always includes the actual action among the choices.
- `LessonRun` state machine: play → pause at t → answer → reveal → next; back/replay/skip transitions; score counts.
- Overlay transform: rect corners and centre map correctly for an arbitrary user rectangle.
- Player component (Vitest + jsdom, mocked `HTMLVideoElement`): `seek` resolves on `seeked`; speed is clamped to 0.25–2.0; `onFrame` unsubscribes cleanly.
- End-to-end on Windows (WebdriverIO + `tauri-driver`): generate a 10 s test clip with ffmpeg during the test (skip if ffmpeg is missing), open it, seek to 5.0 s, assert position within one frame, run one lesson step to the reveal.
