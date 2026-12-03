# AGENTS.md — Breaking League (app repo)

Draft assistant + post-game review for League of Legends. Rust workspace + Tauri 2 desktop app (thin TypeScript/Svelte UI), built by 7 agents in parallel (JetBrains Air). Primary target: Windows.

## Read first
1. `specs/00-overview.md` — architecture, contracts, rules for all agents.
2. Your own spec: `specs/0N-<agent>.md`. Edit only what it says you own.

## Getting the data (once per machine)
Clone Cloud9's data repo **next to** this repo, never inside it, League files only:
```bash
git clone --filter=blob:none --sparse https://github.com/cloud9esports/stl-hackathon-2026-grid-starter.git
git -C stl-hackathon-2026-grid-starter sparse-checkout set lol meta
```
`git -C stl-hackathon-2026-grid-starter pull` brings in new data. Never copy, upload or re-host it; the license allows local use only, until the hackathon ends. `meta/*.csv` also holds VALORANT rows: filter on `title == "lol"`.

## Rules (all agents)
- **Never commit GRID data or anything derived from it** (`.zst`, `.jsonl`, `meta/` copies, extracts, trained models, caches), and never commit video files. Data lives in a sibling clone of Cloud9's repo; read it via `STL_DATA_DIR` (default `../stl-hackathon-2026-grid-starter`). Derived output goes in `target/` or `.cache/` (both ignored). Check `git diff --cached --name-only` before every commit; never `git add -A`.
- **Test data:** synthetic fixtures with invented values can be committed. Anything derived from GRID (golden summaries, labels, excerpts) lives in `.cache/` and is never committed; tests that need it are `#[ignore]` and run locally.
- **TDD.** Write the failing test first, then the code. No PR without tests.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `npm --prefix ui test` must pass. The project opens and builds in RustRover (`cargo tauri dev`).
- No `unwrap()`/`expect()` in library code; use `thiserror` errors. Binaries may use `anyhow`.
- Change `core-model` only through the Foundation agent (open an issue/PR tagged `contract`).
- New dependencies must be listed in your PR description with the reason.
- Branch `agent/<name>`; small PRs into `main`.
