# 02 — Data agent

**Owns:** `crates/grid-adapter`. Others build on fixtures until this lands, so ship drafts first.
**Implements:** `core_model::MatchSource` for the GRID files.

## Inputs
`$STL_DATA_DIR/lol/series.csv`, `$STL_DATA_DIR/lol/events_{id}_grid.jsonl.zst`, `$STL_DATA_DIR/meta/*.csv`. Stream with the `zstd` crate line by line; never load a whole file into memory.

## Tasks (in order)
1. **Census binary** (`cargo run -p grid-adapter --bin census`): event-type counts, games, sessions, invalid sessions, games with incomplete drafts. Write to `.cache/census.json`. Share the summary in the PR. (Prior sample: 91 event types; see 00-overview facts.)
2. **Envelope reader:** iterate envelopes; split into feed sessions at `grid-started-feed` (`sequenceNumber` restarts); assert the `type == actor.type-action-target.type` invariant in debug builds.
3. **State tracker:** keep the latest full `seriesState`; merge each partial state by ID (games by `id`, teams by `id`, players by `id`, recursively per field). Apply `!` events: `series-!started-game` drops that game id and everything for it.
4. **Drafts → `GameRecord`:**
   - Picks and bans from `team-picked-character` / `team-banned-character`, in event order → `DraftAction { seq: 0..19 }`. `champion` via `champions::resolve_name(target.state.name)`. `format = Tournament`.
   - Side from the team's side in the game state. Winner from the last full state (`teams[].won`) or `team-won-game`. `valid` from series `valid` at the end of the session.
   - Cross-check against `meta/games.csv` and `meta/rosters.csv`. Mismatches fail the test.
5. **Role inference** (GRID `roles` is always empty). Assign each team's 5 players to 5 roles:
   - Jungle: holds Smite (check `inventory`/summoner spells in state; else most `player-killed-*TierNPC` events before 3:00).
   - Support: holds a support item (World Atlas line) in `inventory`.
   - Top / Mid / Bot: mean position between 2:00 and 8:00 vs lane geometry (top = high y/low x corner, bot = low y/high x, mid = near the diagonal).
   - Solve as an assignment (Hungarian or brute force over 120 permutations) with a cost per player/role. Record a confidence score.
   - **Test:** on fixtures, roles match a hand-labelled answer. Report overall confidence distribution in the census.
6. **Timeline:** `Frame` every 60 s of game time from `t = 0` to the end. For each player, carry forward the last known position and set `position_age_s`. CS = `unitKills` (verify whether it counts minions only; document what you find). `ObjectiveTimers` from `game-*-npcRespawnClock` events. Events → `GameEvent` (kills, every objective type incl. drake variants, Atakhan, plates, towers, inhibitors (`fortifier`), nexus, pauses).
7. **Items:** `GameRecord.final_items` from each player's `inventory.items[].name` in the last full state; `GameEvent::ItemPurchased` from `player-purchased-item` (and `ItemUndone` from `player-!purchased-item` / `player-sold-item`), with game time. Names → `ItemId` via `champions::resolve_item_name`; unresolved names go to the census report, never silently dropped.
8. **`GridSource`** implementing `MatchSource`; plus `GridSource::series(&SeriesId)` and an index from `series.csv`.

## Tests (write first)
- Fixture series: exact 20-action draft order per game, winner, participants and champions, frame count, first 3 kills (match `.cache/fixtures/expected/`, generated locally by `tools/fixtures/make_expected.py`; `#[ignore]` test).
- `2885343` yields two sessions; only session 1 is valid and contains the 2–0.
- A rolled-back game (`series-!started-game`) doesn't appear in output.
- Property test: frame `t` values strictly increase by 60; at most 10 players per frame; positions inside `map.bounds`.
- `#[ignore]` full-corpus test: all 745 series parse; game count = 1,741 (all sessions) and drafts complete; runs in < 2 min on a laptop (release build).

## Not yours
Feature engineering (Predict), moment rules (Review), stats (Draft). Expose clean data; don't interpret it.
