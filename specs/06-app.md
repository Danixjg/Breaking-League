# 06 — App agent

**Owns:** `crates/app` (Tauri backend: commands + view models), `ui/` (frontend, except `ui/src/lib/video/` and `ui/src/lib/lesson/`, which belong to the Video agent) and `crates/lcu-client` (live champ select).
Build the shell against fixtures and stub engines first, then swap in real crates as they land.

## Stack
- **Tauri 2.** `crates/app` is the `src-tauri` crate: it owns all state and calls the engine crates. `ui/` is TypeScript + Vite + Svelte, kept thin: it renders what the backend returns. Minimap and arrows are `<canvas>`/SVG.
- **Icons from sprite sheets.** The backend serves the cached sheets through Tauri's asset protocol (`convertFileSrc`, scope `.cache/ddragon/**`) and an `icon_sheets` command returns `{ sheet → url, width, height }` once per session. One Svelte component renders every icon: `<Icon kind="champion|item" name=… size=…>` → a `<span>` with the sheet as `background-image` and `background-size` / `background-position` scaled by `size / 48` from its `SpriteRef`. Circles for champions (team-coloured 2 px ring), squares for items (1 px gold frame); account for the border so the icon fills the inner box. Always set `aria-label` to the name (or `"Banned <name>"`); banned champions render in greyscale, never struck through. Sizes ≥ 64 px use the full square image instead. Missing icon (new champion before refresh): show initials in the same frame, never a broken image.
- **Backend → frontend contract:** `#[tauri::command]`s returning serde types (`draft_suggest`, `draft_apply`, `build_plan`, `icon_sheets`, `library`, `draft_undo`, `scout_team`, `review_games`, `review_moments`, `review_frame`, `predict_at`, `lesson_build`, `lcu_status`), plus Tauri events for live updates (`lcu://draft`). Generate TypeScript types from the Rust types with `specta`/`tauri-specta` so the two sides can't drift.
- Platforms: **Windows is the primary target and test machine.** macOS is nice-to-have. Linux builds for development only; League can't run on Linux (Vanguard), so LCU is tested against the mock there and against the real client on Windows.
- Windows packaging: `cargo tauri build` → NSIS installer + portable `.exe`. WebView2 ships with Windows 10/11; set the bundler's `webviewInstallMode` to `downloadBootstrapper` for older machines.
- Development: open the workspace root in **RustRover**; add run configurations for `cargo tauri dev` and `npm --prefix ui run dev`. Everything must build with `cargo tauri build` from a clean clone.
- Startup: load `Champions`, `DraftModel` and `Predictor` from `.cache/`. If the models are missing, show how to build them (`cargo run -p ... --bin train`), don't crash. If the sprite sheets for the current patch aren't cached, download them in the background (14 files, about 5 MB) and show initials until they arrive.

## Screens
1. **Draft:**
   - Two columns (blue/red), 5 bans + 5 picks each, the current turn highlighted.
   - Suggestions panel: top 5 bans or picks, each with its evidence line ("Picked or banned in 68% of games, n = 412").
   - Pick-order panel: slot → champion assignments and any trades ("Slot 2 locks Ahri for Slot 5, then trade").
   - **Mode toggle:** Live (from LCU) / Sandbox (click to add picks/bans, undo, reset, switch format `RankedSolo`/`Tournament`, set each player's role and pool).
2. **Builds:** your champion, the enemy team with a damage-profile bar (magic / physical / utility), the recommended path (boots → core items, each with its rate and "vs this comp" lift), a comparison table of how key items change between comp types, situational items with when to buy them, and a pro example with real item timings. Also shown compactly on the Draft screen ("your build so far"), updating as enemy picks lock.
3. **Scout:** choose a team → most-picked and most-banned champions, first-objective timings, from `GameRecord`s. Filters: event, date range.
4. **Review:**
   - Game picker (event → series → game; searchable by team).
   - Timeline bar with moment markers coloured by tag.
   - Minimap (Data Dragon `map11.png` scaled to `map.bounds`): champion portraits (`<Icon>`, 26 px; focus player 34 px with a highlight ring) at the moment's frame, events marked, and arrows: **predicted** (dashed) and **actual** (solid) for the focused player.
   - Side panel: tags with their `detail` text; scrub ±60 s.
   - **Video:** "Attach recording" opens a local video file, then the Video agent's calibration and player widget. With a video attached, the Review screen shows video + synced minimap side by side.
   - **"Start lesson"** (focus player picker → `lesson::build_lesson`) hands control to the Video agent's lesson flow. Without a video, the lesson runs on the minimap only.
5. **Champions & items library:** every champion (portrait + name) and every Summoner's Rift item (icon + gold cost), finished items first, then boots, components and starters; search and role filter. Clicking a champion opens its Builds page.
6. **Settings:** data path (`STL_DATA_DIR`), cache path, champion data refresh.

Footer on every screen (required by Riot's developer policy): *"Breaking League isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc."*

## `lcu-client` (read-only; never automate client actions)
- Find the lockfile: Windows `C:\Riot Games\League of Legends\lockfile`, macOS `/Applications/League of Legends.app/Contents/LoL/lockfile`, or a user-set path. Format `name:pid:port:password:protocol`.
- Windows fallback when the game is installed elsewhere: read the `LeagueClientUx.exe` process command line (`sysinfo` crate) for `--app-port=` and `--remoting-auth-token=`.
- HTTPS `https://127.0.0.1:{port}` with basic auth `riot:{password}`; accept the client's self-signed certificate **for 127.0.0.1 only**.
- `GET /lol-champ-select/v1/session`; then WebSocket (WAMP) subscribe to `OnJsonApiEvent_lol-champ-select_v1_session` for updates.
- Map the session to `DraftState`: `myTeam[].cellId/assignedPosition/championId`, `theirTeam[]`, `actions[][]` (`type` ban/pick, `completed`, `isInProgress`, `actorCellId`, `championId`). `championId` is the numeric Data Dragon `key` → `Champions::by_key`.
- API: `LcuClient::connect() -> Result<Self>`, `fn session(&self) -> Result<Option<DraftState>>`, `fn subscribe(&self) -> impl Stream<Item = DraftState>`.
- **Tests:** record 3 sanitised session JSONs (ban phase, mid-pick, finalisation) as fixtures; mock server (`wiremock` or `axum`) serves them; assert the mapping. Strip summoner names and account IDs from fixtures.
- Disallowed: lock-in, hovering, banning or any POST/PATCH to the client. Add a test that the client only ever sends GET.

## Tests (write first)
- Pure view-model functions in `crates/app` (state → what's displayed, incl. minimap pixel coordinates) are unit-tested in Rust; keep Svelte components thin.
- Frontend: Vitest for component logic; one WebdriverIO + `tauri-driver` smoke test on Windows that opens each screen.
- Coordinate transform: `map.bounds` ↔ minimap pixels round-trips (corners and centre).
- Snapshot test for one review moment's arrow endpoints.

## Demo script (with Foundation and Video)
1. Sandbox: ranked draft, show bans → picks → pick order with a trade.
2. Live: open a real champ select on the Windows machine; suggestions update as picks lock.
3. Builds: K'Sante into LYON's comp; compare with Thanatos's real build.
4. Scout: Cloud9 Kia.
5. Review: one Cloud9 Kia game, three moments, predicted vs actual arrows.
6. Lesson: same game with its VOD attached; two steps of question → reveal over the video.
7. Metrics slide from `.cache/metrics/*.json`.
