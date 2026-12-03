# 01 — Foundation agent

**Owns:** workspace root, CI, `crates/core-model`, `crates/champions`, `tools/fixtures/`.
Ship `core-model` and fixtures before anything else; every other agent depends on them. Once they're frozen you are the contract keeper: review every `contract` PR.

## 1. Workspace + CI
- Cargo workspace (open the root in RustRover) with all 10 crates stubbed (`core-model`, `champions`, `grid-adapter`, `draft-engine`, `moments`, `predict`, `lcu-client`, `video`, `lesson`, `app`), plus `ui/` scaffolded with `npm create tauri-app` (TypeScript, Vite, Svelte) and wired to `crates/app` as the `src-tauri` crate.
- `.gitignore`: `target/`, `.cache/`, `*.zst`, `*.jsonl`, `*.parquet`, `*.sqlite`, `*.duckdb`, `*.mp4`, `*.mkv`, `*.webm`, `node_modules/`, `ui/dist/`, `stl-hackathon-2026-grid-starter/`.
- CI (GitHub Actions) on **`windows-latest` and `ubuntu-latest`**: fmt, clippy `-D warnings`, `cargo test`, and `npm ci && npm test` in `ui/`. Windows job also runs `cargo tauri build` and uploads the installer as an artifact. (Ubuntu needs the Tauri system packages: `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`.) Data-dependent tests are `#[ignore]` and run locally with `STL_DATA_DIR` set.
- Pre-commit check scripts `scripts/check-no-data.ps1` (Windows) and `scripts/check-no-data.sh`: fail if any staged path matches the ignore patterns above.

## 2. `core-model` (frozen once merged)
Pure types, no I/O. All `Serialize + Deserialize + Clone + Debug + PartialEq`.

```rust
// ids.rs — String newtypes
pub struct SeriesId(pub String); pub struct GameId(pub String);
pub struct TeamId(pub String);   pub struct PlayerId(pub String);
pub struct ChampionId(pub String); // canonical = Data Dragon id, e.g. "MonkeyKing"
pub struct ItemId(pub u32);        // Data Dragon item id, e.g. 2504 (resolved from GRID item names)

pub enum Side { Blue, Red }
pub enum Role { Top, Jungle, Mid, Bot, Support }

// draft.rs
pub enum DraftFormat { RankedSolo, Tournament }
pub enum ActionKind { Ban, Pick }
pub struct DraftAction { pub seq: u8, pub side: Side, pub kind: ActionKind,
                         pub champion: ChampionId, pub team: Option<TeamId> }
pub struct Draft { pub format: DraftFormat, pub actions: Vec<DraftAction> }

// game.rs
pub struct GameRef { pub series_id: SeriesId, pub game_id: GameId,
                     pub game_number: u8, pub session: u8, pub valid: bool }
pub struct Participant { pub player: PlayerId, pub name: String, pub team: TeamId,
                         pub side: Side, pub champion: ChampionId, pub role: Option<Role> }
pub struct GameRecord { pub game: GameRef, pub patch: Option<String>,
                        pub teams: [(TeamId, String, Side); 2], pub draft: Draft,
                        pub participants: Vec<Participant>, pub winner: Option<Side>,
                        pub final_items: Vec<(PlayerId, Vec<ItemId>)>,
                        pub duration_s: Option<u32> }

// timeline.rs
pub struct Vec2 { pub x: f32, pub y: f32 }
pub struct PlayerFrame { pub player: PlayerId, pub alive: bool,
                         pub position: Option<Vec2>, pub position_age_s: Option<u32>,
                         pub level: u8, pub xp: u32, pub net_worth: u32, pub cs: u32,
                         pub kills: u16, pub deaths: u16, pub assists: u16,
                         pub vision_score: f32, pub damage_dealt: u32 }
pub struct Frame { pub t: u32, pub players: Vec<PlayerFrame>,
                   pub team_gold: [u32; 2], pub objectives: ObjectiveTimers }
pub struct ObjectiveTimers { pub dragon_spawn_t: Option<u32>, pub baron_spawn_t: Option<u32>,
                             pub herald_or_grubs_spawn_t: Option<u32> }
pub enum Objective { Dragon(String), ElderDragon, Baron, RiftHerald, VoidGrub, Atakhan(String),
                     Scuttle, Tower, TurretPlate, Inhibitor, Nexus }
pub enum GameEvent {
    Kill { t: u32, killer: Option<PlayerId>, victim: PlayerId,
           assists: Vec<PlayerId>, at: Option<Vec2> },
    Objective { t: u32, kind: Objective, side: Side, player: Option<PlayerId>, at: Option<Vec2> },
    ItemPurchased { t: u32, player: PlayerId, item: ItemId },
    ItemUndone { t: u32, player: PlayerId, item: ItemId },   // player-!purchased-item / sold
    Paused { t: u32 }, Resumed { t: u32 },
}
pub struct Timeline { pub game: GameRef, pub frames: Vec<Frame> /* every 60 s from t=0 */,
                      pub events: Vec<GameEvent> /* sorted by t */ }

// moment.rs + prediction.rs (shared by moments, predict, app)
pub enum MacroAction { Farm, Objective, Fight, Poke, Rotate, Vision }
pub struct Moment { pub game: GameRef, pub t: u32, pub window: (u32, u32),
                    pub trigger: GameEvent, pub tags: Vec<Tag>, pub focus: Vec<PlayerId> }
pub struct Tag { pub code: String /* e.g. "DIED_BEFORE_OBJECTIVE" */,
                 pub side: Side, pub players: Vec<PlayerId>, pub detail: String }
pub struct Prediction { pub player: PlayerId, pub t: u32,
                        pub probs: Vec<(MacroAction, f32)>, pub target: Option<Vec2> }

// source.rs — the swap point between GRID now and Riot API later
pub trait MatchSource {
    type Error: std::error::Error;
    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Self::Error>> + '_>;
    fn timeline(&self, game: &GameRef) -> Result<Timeline, Self::Error>;
}

// split.rs
pub fn is_test(series: &SeriesId) -> bool; // fnv1a-64(series.0) % 5 == 0
```
(`Tag::code` is a `String`: `&'static str` can't be deserialized. Decided when `core-model` was frozen.)

**Tests:** serde round-trip for every type; `is_test` is stable (golden values for 5 IDs); roughly 20% of the 745 series IDs are test.

## 3. Fixtures
Golden summaries of three real series, used to check the Data agent's output against an independent implementation:
- `2980509`: a Cloud9 Kia best-of-3 (LCS Split 3 2026 playoffs), all games valid,
- `2885343`: two feed sessions; session 2 is an invalid, unfinished fragment,
- `2754536`: a finished game that GRID marks `valid: false`.

`tools/fixtures/make_expected.py` (Python, committed) reads the feeds and writes per game: 20-action draft order, winner, participants with champions, frame count, first 3 kills and final item names. Before writing it asserts every game, winner, roster and draft against `meta/games.csv` and `meta/rosters.csv`.

**The fixtures are extracts of licensed data, so they are never committed.** The script writes them to `.cache/fixtures/expected/` (ignored); every developer and CI-with-data runs it locally. Tests that read them are `#[ignore]`:
```bash
STL_DATA_DIR=../stl-hackathon-2026-grid-starter python tools/fixtures/make_expected.py
cargo test --workspace -- --ignored
```
Synthetic fixtures with invented values (hand-built `GameRecord`s in test code) are fine to commit.

## 4. `champions` (champions + items)
Base of all champions, used to map GRID names and LCU numeric keys to `ChampionId`.
- Source: Riot Data Dragon. `https://ddragon.leagueoflegends.com/api/versions.json` → latest → `/cdn/{v}/data/en_US/champion.json`. Fields: `id` ("MonkeyKing"), `key` ("62", the LCU numeric id), `name` ("Wukong"), `tags`, `image`.
- Vendor one snapshot in `crates/champions/data/champion.json` (Riot static data, OK to commit) for offline tests. A `refresh` binary updates it.
- API:
  ```rust
  pub struct Champion { pub id: ChampionId, pub key: u32, pub name: String, pub tags: Vec<String> }
  pub struct Champions { /* ... */ }
  impl Champions {
      pub fn load_bundled() -> Result<Self, ChampionsError>; // no unwrap in library code
      pub fn by_id(&self, id: &ChampionId) -> Option<&Champion>;
      pub fn by_key(&self, key: u32) -> Option<&Champion>;          // LCU
      pub fn resolve_name(&self, name: &str) -> Option<&Champion>;  // GRID
      pub fn all(&self) -> impl Iterator<Item = &Champion>;
  }
  ```
- `resolve_name`: normalise (lowercase, strip spaces/'/./&) then an explicit alias table (Wukong↔MonkeyKing, Nunu & Willump↔Nunu, Renata Glasc↔Renata, etc.).
- **Test:** every `name` in the data repo's `meta/characters.csv` (155 champions) resolves. Read the CSV in an `#[ignore]` test; don't copy it.
- **Items:** same source, `/cdn/{v}/data/en_US/item.json` (vendored snapshot too). `Item { id: ItemId, name, gold_total, tags, from, into, is_completed }` where completed = legendary or boots tier 2 (no `into`, or boots). API: `items_by_id`, `resolve_item_name(&str)` (GRID names → `ItemId`, alias table for renamed items), `completed_items()`. Test: every item name in the final inventories of the fixture games resolves. Snapshots come from `ddragon.leagueoflegends.com`; in cloud sessions use the `breaking-league` environment, which allows that host.
- **Icons: sprite sheets, not one file per icon.** Data Dragon packs every 48×48 icon into a few sheets, and `champion.json` / `item.json` give each icon's sheet and offset in `image { sprite, x, y, w, h }`. Checked on 16.23.1: 173 champions on 6 sheets (`champion0–5.png`, 480×144 each) and 221 Summoner's Rift items on 8 sheets (`item0–6.png` at 480×480, `item8.png` at 480×336). Use them:
  - `refresh` binary downloads the sheets from `/cdn/{v}/img/sprite/{sheet}.png` into `.cache/ddragon/{v}/sprite/` and writes nothing else. Sheets are Riot assets: never commit them (`.cache/` is already ignored); the app downloads them on first run and when the patch changes.
  - API: `Champion.icon` and `Item.icon` are `SpriteRef { sheet: String, x: u16, y: u16, w: u16, h: u16 }` straight from the JSON. `Champions::sprite_sheets() -> Vec<(String, PathBuf)>` lists the sheets for the current patch.
  - Item filter for the library: `maps["11"] == true`, `gold.purchasable`, no `requiredChampion`, `inStore != false`, not `hideFromAll`, `gold.total > 0`, **one item per name**. Data Dragon repeats names for mode and role-quest variants (e.g. Thornmail 3075 and 323075); `resolve_item_name` and the library both pick the Summoner's Rift shop item, then anything on the Rift map, then the lowest id. Role-quest rewards ("Top Lane Quest Reward", id 1221) resolve but aren't shop items.
  - Large portraits (≥ 64 px, e.g. the Builds hero) use the full square instead: `/cdn/{v}/img/champion/{id}.png` (120×120), downloaded lazily into `.cache/ddragon/{v}/champion/`. Items stay on sheets (their full images are also 64×64).
  - Minimap: `/cdn/{v}/img/map/map11.png`, same cache folder.
  - Tests: every champion and item in the vendored JSON has a `SpriteRef` inside its sheet's bounds (sheet sizes read from the PNG header in an `#[ignore]` test after `refresh`); the patch folder is versioned so two patches can coexist.
