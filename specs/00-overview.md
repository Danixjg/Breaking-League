# 00 — Overview (all agents read this)

## Product
Breaking League helps any player or team win more games. It never touches the running game. It works in two places:
1. **Champ select:** ban, pick and pick-order/swap suggestions, live or in a sandbox.
2. **Builds:** item recommendations for your champion that adapt to the enemy composition and your lane opponent.
3. **Post-game review:** key moments, rule-based mistake tags, and a "what to do next minute" prediction drawn on the minimap.
4. **Guided video lesson:** plays the game recording, pauses at each key moment, asks the player what they'd do, then shows the analysis drawn over the video.

Hackathon build uses GRID pro data (LCK/LEC/LTA/LCS 2025–26). Post-hackathon, a Riot API adapter replaces it. **Everything trained on or derived from GRID is hackathon-only** (data license).

## Agents and crates

| # | Agent | Owns | Spec |
|---|---|---|---|
| 1 | Foundation | `crates/core-model`, `crates/champions`, workspace, CI, `tools/fixtures/` | 01-foundation.md |
| 2 | Data | `crates/grid-adapter` | 02-data.md |
| 3 | Draft | `crates/draft-engine`, `crates/itemization` | 03-draft.md |
| 4 | Review | `crates/moments` | 04-review.md |
| 5 | Predict | `crates/predict` | 05-predict.md |
| 6 | App | `crates/app`, `crates/lcu-client` | 06-app.md |
| 7 | Video | `crates/video`, `crates/lesson` | 07-video.md |

```
core-model ─┬─ champions ──────────────────────┐
            ├─ grid-adapter ─┬─ draft-engine ─────┐
            │                ├─ itemization ──────┤
            │                ├─ moments ──┬───────┼─ app
            │                └─ predict ──┴─ lesson ─┤
            ├─ video ────────────────────────────┤
            └─ lcu-client ───────────────────────┘
```
Every crate depends on `core-model`, never on a sibling's internals. Until `grid-adapter` is ready, Draft/Review/Predict build against synthetic test data in their own tests (invented values, safe to commit) and the golden fixtures each developer generates locally with `tools/fixtures/make_expected.py` (GRID extracts: `.cache/`, never committed).

## Data
Read from a local clone of `cloud9esports/stl-hackathon-2026-grid-starter` (sparse checkout `lol meta`, see AGENTS.md) at `STL_DATA_DIR`, default `../stl-hackathon-2026-grid-starter`. The App's Settings screen can change the path. `meta/*.csv` include VALORANT rows: always filter `title == "lol"`. Nothing from it is ever committed here.

## Shared conventions
- **Rust 2021, stable toolchain.** Workspace at repo root. `serde` on all public data types.
- **Desktop shell is Tauri 2** (Rust backend + thin TypeScript/Svelte frontend). All analysis lives in Rust crates; the frontend only renders.
- **Windows is the primary target** (`x86_64-pc-windows-msvc`); that's where League and the testing run. Linux builds must still compile and pass non-Windows tests for development. Use `std::path` everywhere; no hardcoded `/` separators.
- **IDs are `String` newtypes** (GRID IDs are strings). Never join on names.
- **Time is game time** in seconds from `game.clock.currentSeconds` (handles pauses), not wall-clock `occurredAt`.
- **Coordinates** are Summoner's Rift units, `{x, y}`. Bounds come from `game.map.bounds` (seen: min (0, −300), max (15000, 14700)). Don't hardcode.
- **Held-out split:** a series is in the test set if `fnv1a(series_id) % 5 == 0`. Split by series, never by game, so there's no leakage. Every agent uses the same function (`core_model::split::is_test`).
- **Model artifacts** go in `.cache/models/` (ignored). Never commit them.
- **No LLM in any live path.** Optional: one cached summary per review, behind the `llm-summary` feature, off by default.

## Facts verified in the data (don't re-derive)
- 745 series, 1,741 games. Every sampled game has a complete draft: 10 `team-picked-character` + 10 `team-banned-character`, actor = team, target = character (`id`, `name`).
- 2025–26 pro series use **Fearless** rules: in games 2+, teams can't repick champions they played earlier. Draft statistics for standard play must use **game 1 only** unless a spec says otherwise.
- `seriesState` is partial unless `includesFullState: true`. Merge partial states into the last full state by ID. Removals are explicit `!` events.
- Player `roles` is **always empty**. Role must be inferred (see 02-data).
- No ward-placed or damage events. Player state has `visionScore`, `damageDealt`, `netWorth`, `money`, `unitKills`, `experiencePoints`, `alive`, `position`, `respawnClock`. Use state deltas.
- Player `inventory.items[]` carries item **names** (e.g. "Kaenic Rookern"); `player-purchased-item` events mark purchases. Final inventories exist for every game. Checked: K'Sante builds Kaenic Rookern in 56% of games vs 2+ magic carries and 13% otherwise, so composition-aware builds are visible in the data.
- Positions ride on most player events; median 2 s and max ~28 s between updates within a game.
- One series (`2885343`) has two feed sessions; 18 series end `valid: false`. Skip invalid sessions in training/stats; keep them loadable.

## Definition of done (every task)
Failing test first → code → tests pass → fmt/clippy clean → PR with: what changed, tests added, any new deps, any `core-model` requests.
