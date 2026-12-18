# Breaking League

A desktop app that helps League of Legends players and teams win more games. It never touches the running game.

- **Champ select:** ban, pick and pick-order suggestions, live from the League client or in a sandbox. Every suggestion shows its evidence and sample size.
- **Builds:** item paths for your champion that adapt to the enemy composition and your lane opponent, with a pro example and real item timings.
- **Scout:** a team's most-picked and most-banned champions and first-objective timings.
- **Post-game review:** key moments, rule-based mistake tags, and "what pros did here" for the next minute, drawn on the minimap.
- **Guided video lesson:** plays your recording, pauses at each key moment, asks what you'd do, then shows the analysis over the video.

Built with Rust and Tauri 2, with a thin Svelte UI. Windows is the primary target.

> Breaking League isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

## Quick start (Windows)

### 1. Install the tools

- [Rust](https://rustup.rs/) (stable, MSVC toolchain)
- [Node.js](https://nodejs.org/) LTS
- The Tauri CLI: `cargo install tauri-cli --version "^2" --locked`

WebView2 ships with Windows 10 and 11.

### 2. Get the data

The hackathon build uses GRID pro match data (LCK, LEC, LTA and LCS, 2025–26). Clone it **next to** this repo, League files only:

```powershell
git clone --filter=blob:none --sparse https://github.com/cloud9esports/stl-hackathon-2026-grid-starter.git
git -C stl-hackathon-2026-grid-starter sparse-checkout set lol meta
```

The app looks for it at `../stl-hackathon-2026-grid-starter`. Set `STL_DATA_DIR`, or the path in **Settings**, if it's elsewhere.

### 3. Train the models

Run these from the repo root. Each takes a minute or two. Models go to `.cache/models/` and their metrics to `.cache/metrics/`.

```powershell
cargo run --release -p draft-engine --bin train
cargo run --release -p itemization --bin train
cargo run --release -p predict --bin train
```

Without them the app still starts, and shows how to build them.

### 4. Run the app

```powershell
npm --prefix ui ci
cargo tauri dev
```

To build the installer instead, run `cargo tauri build`. It writes `target/release/bundle/nsis/Breaking League_0.1.0_x64-setup.exe` and the portable `target/release/breaking-league.exe`. The installed app needs the data and cache paths set in **Settings**.

Champion icons and the minimap download in the background on first start. To fetch them up front, run `cargo run -p champions --features refresh --bin refresh`.

## Model quality

Measured on held-out series (a series is held out if `fnv1a(series_id) % 5 == 0`, so no game leaks between train and test):

| Model | Result | Baseline |
|---|---|---|
| Draft bans (real ban in the top 5) | 32.7% | 28.1% (global presence) |
| Draft picks (real pick in the top 5) | 65.1% | 22.7% (global presence) |
| Item builds (real items in the plan) | 80.2% | 79.7% (champion's overall top items) |
| Next-minute action, accuracy | 0.543 | 0.425 (majority class), 0.339 (same as last minute) |
| Next-minute action, macro-F1 | 0.466 | 0.119, 0.291 |
| Review tags, precision on hand-labelled moments | 0.97 | target ≥ 0.8 |

Retraining writes the current numbers to `.cache/metrics/*.json`, and **Settings → Models** shows them.

## Repository layout

| Crate | What it does |
|---|---|
| `crates/core-model` | Shared types and the `MatchSource` trait every data source implements |
| `crates/champions` | Champion and item data, name resolution, Data Dragon sprite sheets |
| `crates/grid-adapter` | Reads the GRID files: drafts, timelines, inferred roles, items |
| `crates/draft-engine` | Ban, pick and pick-order suggestions |
| `crates/itemization` | Composition-aware item builds |
| `crates/moments` | Key moments and mistake tags for the review |
| `crates/predict` | Next-minute "what pros did here" model |
| `crates/video` | Game-time to video-time sync and overlay geometry |
| `crates/lesson` | Guided lesson built from moments and predictions |
| `crates/lcu-client` | Read-only connection to the League client's champ select |
| `crates/app` | The Tauri backend: commands and view models |
| `ui/` | The Svelte frontend |

`specs/` holds the design: start with `specs/00-overview.md`. `docs/demo.md` is a 10-minute demo script.

## Development

Read [`AGENTS.md`](AGENTS.md) before contributing. In short:

- Write the failing test first. Library code uses `thiserror`, never `unwrap()` or `expect()`.
- **Green** means `scripts/check.ps1` (or `scripts/check.sh`) passes on your branch merged with the latest `main`. Add `-Installer` when you touch `crates/app`, `ui/` or the Cargo files. The GitHub Actions workflow checks PRs targeting `main` when Actions is enabled. GRID-dependent tests stay local.
- Tests that need GRID data are `#[ignore]`. Run them with `cargo test --workspace -- --ignored`.
- Rehearse the demo on real data with `cargo test --release -p app --test demo_rehearsal -- --ignored --nocapture`.

## Data and licensing

- **Never commit GRID data or anything derived from it:** raw files, extracts, labels, caches or trained models. All of it lives in `.cache/` or `target/`, which git ignores. `scripts/check-no-data.ps1` checks this.
- The GRID data license allows local use only, until the hackathon ends. Everything trained on it is hackathon-only. After the hackathon, a Riot API adapter replaces the GRID source.
- Never commit video files. The app only plays recordings you choose from your own disk.
- The League client connection is read-only: it never locks in, hovers, bans or sends anything but GET requests.
