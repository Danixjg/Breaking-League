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

## Worktree per lane
Each lane works in its own git worktree next to the main checkout, never by switching branches in it:
```bash
git worktree add ../Breaking-League-<lane> -b agent/<lane>-<topic> origin/main
```
`Breaking-League/` (main) is for integration only. One branch per PR, cut from fresh `origin/main`; after a merge, start the next branch from the new `main`. All worktrees share `../stl-hackathon-2026-grid-starter`. The git stash is shared too: don't use bare `git stash`.

## Commands
| What | Command |
|---|---|
| Desktop app (dev) | `cargo tauri dev` |
| **Green check** | `scripts/check.ps1` (Windows) or `scripts/check.sh`; `-Installer` / `--installer` adds the NSIS build |
| Windows installer | `npm --prefix ui ci` then `cargo tauri build` |
| Data Dragon sheets, minimap | `cargo run -p champions --features refresh --bin refresh` (`-- --snapshot` also updates the vendored JSON) |
| GRID census | `cargo run --release -p grid-adapter --bin census` → `.cache/census.json` |
| Golden fixtures | `python tools/fixtures/make_expected.py` → `.cache/fixtures/expected/` |
| Data tests | `cargo test --workspace -- --ignored` (after the fixtures; `STL_DATA_DIR` if the clone isn't the sibling) |
| Demo rehearsal (`docs/demo.md`) | `cargo test --release -p app --test demo_rehearsal -- --ignored --nocapture` (data + trained models) |
| Pre-commit check | `scripts/check-no-data.sh` or `scripts/check-no-data.ps1` |

Lanes that add a binary (e.g. Draft/Predict `train`) add a row here in the same PR.

## Rules (all agents)
- **Never commit GRID data or anything derived from it** (`.zst`, `.jsonl`, `meta/` copies, extracts, trained models, caches), and never commit video files. Data lives in a sibling clone of Cloud9's repo; read it via `STL_DATA_DIR` (default `../stl-hackathon-2026-grid-starter`). Derived output goes in `target/` or `.cache/` (both ignored). Check `git diff --cached --name-only` before every commit; never `git add -A`.
- **Test data:** synthetic fixtures with invented values can be committed. Anything derived from GRID (golden summaries, labels, excerpts) lives in `.cache/` and is never committed; tests that need it are `#[ignore]` and run locally.
- **TDD.** Write the failing test first, then the code. No PR without tests.
- **Green = `scripts/check.ps1` (or `check.sh`) passes on your branch merged with the latest `main`.** It runs the no-data check, the UI build, type check and tests, `cargo fmt --check`, clippy `-D warnings` (default and `--all-features`) and `cargo test`. Add `-Installer` when you touch `crates/app`, `ui/` or the Cargo files. There is no hosted CI: GitHub Actions is off for this repo (`.github/workflows/ci.yml` runs only by hand), so put the script's result in the PR description. The project opens and builds in RustRover (`cargo tauri dev`).
- No `unwrap()`/`expect()` in library code; use `thiserror` errors. Binaries may use `anyhow`.
- Change `core-model` only through the Foundation agent (open an issue/PR tagged `contract`).
- New dependencies must be listed in your PR description with the reason.
- Branch `agent/<lane>-<topic>`, one per PR; small PRs into `main`. Merge your own PR (`gh pr merge --merge`) once the check script is green on the latest `main` and no review thread is unresolved; don't wait for a bot review. Fix real findings with a test; bot comments that arrive after the merge go in a follow-up PR.
