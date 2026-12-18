# 08 — Macro scouting (App agent, extends the Scout screen)

**Status:** wired. `crates/app/src/scout_macro.rs` holds the per-game rules
(one function each) and the aggregation; `crates/app/src/positions.rs` holds the
frame-position helpers it shares with the opponent puzzles. The Scout screen
shows a "Map habits" table (see *Wiring*).

## Goal
Add a team's early-game map habits to the Scout screen, next to the draft and
first-objective tables: how its jungler starts, whether it invades, where it
ganks first, whether it lane-swaps, and how many players it brings to dragons.
As with draft suggestions, every number shows its sample size.

## What the data allows
`Timeline` has one `Frame` every 60 s, with each player's last known position and
its age (`position_age_s`), plus kill and objective events with locations.
There are no per-second positions, so every rule reads **one frame** or **one
event**. Rules don't try to reconstruct full jungle paths.

A position counts only if the player is alive and the position is at most
`FRESH_S = 10` s old. A rule that can't find the positions it needs answers
"unknown" (`None`), and unknown games are left out of that row's sample. They
are never counted as "no".

Zones and pits come from `predict::zones` (`Zones`, `Zone::relative_to`), so
"own top jungle" means the same thing for both sides.

## Per-game rules (`game_macro`, one call per team per game)

| Field | Rule | Unknown when |
|---|---|---|
| `jungle_start` | Jungler's zone at the 2:00 frame, seen from their side: own top jungle → `TopSide`, own bottom jungle → `BotSide`, anywhere else → `Other` | No jungler role, or no fresh position at 2:00 |
| `level1_invade` | At the 1:00 frame, at least `INVADERS = 3` of the team are in the enemy jungle | Fewer than 3 fresh positions at 1:00 |
| `first_gank` | First kill before 8:00 where the jungler is the killer or an assister, the victim is an enemy and the location is a lane or the river → `(time, Top/Mid/Bot/River)`. Kills in a jungle or a base are skipped (invades, dives) | Never unknown: `None` means no gank before 8:00 |
| `lane_swap` | The team's Bot-role player is in the top lane at the 3:00 frame | No Bot role, no fresh position, or not in a lane |
| `dragon_setup` | For each dragon (either team, Elder included): how many of the team are within 3,000 units of the pit at the last frame before it dies | — (players with unknown positions count as absent, so this reads low) |

## Aggregation (`macro_view`)
Rows in the same shape as `ObjectiveRow`, `{label, value, sample}`, and only
rows with a sample of at least 1:

- Jungler starts top side / bot side: % of games where the start is known
- Level-1 invade: % of known games
- First gank before 8:00: % of games, with the median time
- First gank lane (top, mid, bot, river): % of ganks
- Early lane swap: % of known games
- Players at dragon: median count, over all dragons

When no game has a timeline, `note` explains why the section is empty, like
`objectives_note` does.

## Memory and cost
`GameMacro` is a few dozen bytes plus one byte per dragon. Two per game (one per
team) for about 3,000 games is under 1 MB. It's computed in the existing
first-objective pass (`games::with_first_objectives`), which already streams one
series of timelines at a time, so peak memory doesn't change. The work is
linear in events and frames.

## Wiring
Steps 1–3 are done; step 4 is still to do.
1. `ScoutGame` gains `macros: Option<[GameMacro; 2]>` (`[blue, red]`), set next
   to `firsts` in `games::with_first_objectives`.
2. `ScoutView` gains `macro_rows: Vec<MacroRow>` and `macro_note: Option<String>`:
   in `scout_view`, collect the team's `GameMacro` from each kept game (by
   side) and call `macro_view`.
3. Regenerate `ui/src/lib/bindings.ts` and add a "Map habits" table under
   "First objectives" in `ui/src/screens/Scout.svelte`.
4. `#[ignore]` data test: on real GRID games, at least 80% of games with a
   timeline have a known `jungle_start`. If not, revisit `FRESH_S`.

## Later
- Jungle start by side (blue and red starts differ in pro play).
- Herald, grubs and Baron setup with `zones.baron_pit()`.
- Recall timings and vision habits once `vision_score` per frame is checked.
