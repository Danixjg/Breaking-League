# AGENTS.md

GRID event data for the **Sky's The Limit 2026 – Cloud9 x JetBrains Hackathon**, **League of Legends only** (fork of `cloud9esports/stl-hackathon-2026-grid-starter`, with VALORANT removed). Human docs: [README.md](README.md). License: [LICENSE.md](LICENSE.md).

## Rules and facts

- **🚫 Never commit the data (the most important rule).** Don't add any file from this repository to the user's project repository. That covers `.zst` files, decompressed `.jsonl` files, `meta/` or `series.csv` copies, and any extract, cache or database built from the data. Committing and pushing it is redistribution under the [LICENSE](LICENSE.md), even in a private repo. When you set up a project:
  - Keep this data repository outside the project directory and reference it by path, for example `STL_DATA_DIR`, defaulting to `../stl-hackathon-2026-grid-starter`.
  - Add the `.gitignore` entries from [Keep the data out of your project repo](README.md#keep-the-data-out-of-your-project-repo).
  - Write derived data to an ignored directory.
  - Before every commit, check the staged files (`git diff --cached --name-only`). Don't stage everything blindly with `git add -A`/`git add .` if data files might be present.
  - If data was committed, stop and tell the user rather than pushing.
- **Data contract.** Files are `lol/events_{seriesId}_grid.jsonl.zst` (one GRID series each). Format: zstd-compressed UTF-8 JSON Lines, standard frame, no dictionary, default decoder settings. One envelope per line, ordered by `sequenceNumber` within each feed session. One file (`2885343`) contains two sessions; `sequenceNumber` restarts at 1 at each `grid-started-feed`. Envelope keys: `id, correlationId, occurredAt, seriesId, sequenceNumber, events[]`. Event keys: `id, type, actor, action, target, seriesState, seriesStateDelta, includesFullState` (the state keys can be absent, e.g. on `grid-*-feed` events). Invariant: `type == f"{actor.type}-{action}-{target.type}"`.
- **Index first.** Read `lol/series.csv` to choose series, and `meta/*.csv` for teams, players, tournaments, champions, per-game results and rosters. Many questions (who played which champion, game results, head-to-heads) can be answered from `meta/` alone, without opening a feed. Don't list or glob directories to discover matches, and don't open every file to find one. IDs in `meta/` are unique per `title` (always `lol` here).
- **Prefer streaming in code; decompress files when someone wants to read them.** Uncompressed data is ~35–40× the compressed size (about 13 GB for the corpus, up to about 50 MB per match). In code, iterate line by line with `compression.zstd.open(path, "rt")` (Python 3.14+) or `zstandard.open` (`pip install zstandard`) rather than loading whole files into memory. Decompressing individual files to plain `.jsonl` (for example `zstd -d file.jsonl.zst`) is fine whenever the user wants to inspect them or a tool needs plain text. Check with the user before decompressing many files or the whole corpus, because of the disk space involved. Keep any decompressed copies out of git (see the first rule).
- **Inspect cheaply.** To learn the schema, read the first few envelopes and the last one of a single file. Don't print whole envelopes, because a full `seriesState` can be large.
- **`seriesState` is partial unless `includesFullState` is `true`.** Partial states hold only what the event touched, usually just the current game and some of its fields. Never treat a game or field that is missing from a partial state as deleted; removals are explicit `!` events such as `series-!started-game`. To track state, merge partial states (or `seriesStateDelta`) by ID into the latest full state.
- **Final results** come from the last event with `includesFullState: true` in each feed session, or from `meta/games.csv`, which lists every session with `session` and `session_valid` columns. Check GRID's `valid` flag (`session_valid`) before counting a result; 18 series end with `valid: false`.
- **Joins.** `player_id`/`game_id`/`team_id` in `meta/` are GRID IDs. All IDs are strings.
- **Other license constraints.** Don't upload, publish or mirror the data, or derived datasets containing it, anywhere outside the user's machine. Don't add the data to model-training pipelines that outlive the hackathon. The license to use the data ends when the hackathon ends (copies don't have to be deleted unless Cloud9 asks in writing, but must not be used). Projects should read data from a local clone of this repository. Small excerpts are acceptable only to demonstrate the project to judges. See [LICENSE](LICENSE.md).

## Repository map

```
lol/series.csv                      745 series: series_id,event,stage,scheduled_start,teams,file
lol/events_{seriesId}_grid.jsonl.zst  one feed per series (745 files, ~356 MB, max ~1.3 MB each)
meta/{tournaments,teams,players,characters,games,rosters}.csv   LoL rows only, join on (title, id)
README.md  LICENSE.md  .gitattributes (*.zst binary; csv/md LF)
```

Coverage: LCK, LEC, LTA North/South/Cross-Conference, LCS; 2025-01-15 to 2026-10-12; 1,741 games. Cloud9 appears as **Cloud9 Kia**.

## Notes for agents

- This repo **is** the data. Build projects in a separate repo next to it; never add app code here. If the clone isn't named `stl-hackathon-2026-grid-starter`, set `STL_DATA_DIR` to its real path (e.g. `../breaking-league`).
- `meta/` columns: see [README § Metadata](README.md#metadata). `title` is kept for schema compatibility with upstream; filtering on it is a no-op.
- Draft: `team-picked-character` / `team-banned-character` events, also `seriesState.games[].draftActions`.
- Positions are Summoner's Rift units `{x, y}`; bounds in `games[].map.bounds`.
- Container default is Python 3.13: use `zstandard` (no `zstd` CLI preinstalled).
- Caveats worth remembering: feeds may miss a game or `team-won-series` (derive from per-game state); team names change, so key on IDs; `2885343` session 2 is an invalid fragment (session 1: Team Liquid Alienware won 2–0).
