# 09 — Opponent puzzles (App agent, turns the Puzzles tab into scouting)

**Status:** the generator (`crates/app/src/opponent_puzzles.rs`), the
`scout_puzzles` command and the UI adapter (`ui/src/lib/puzzle/opponent.ts`) are in
place and tested on synthetic games. The Puzzles screen doesn't list them yet (see
*Wiring*).

## Goal
The Puzzles prototype teaches general macro: hand-made spots with a "right"
answer. For match preparation, a team learns more from **its next opponent's**
habits. So the puzzles are cut from the scouted team's own games: "you are
T1 at 14:00, dragon spawns in a minute: where does T1's jungler go?" The
answer is what that team actually did, not a textbook move.

Framing in the UI: **"What would {team} do?"**, never "the correct move". It's
the same framing as Review's "what pros did here".

## Where puzzles come from
For one team and its games that have a timeline:
- **Spots:** the minute before each Dragon, Baron, Rift Herald or Void Grubs
  kill in that team's games (by either team), from 2:00 on. The board is the
  frame `t0 = (objective_t − 60)` rounded down to a minute.
- **Board:** all ten champions at `t0`. A piece goes on the board only with a
  known position (alive, at most 60 s old). Enemies whose position is more than
  10 s old are drawn at their last known spot as a ghost (`lastSeen`). Positions
  are read with `crate::positions::seen_at`, the helper macro scouting uses.
- **Side to move:** the scouted team. The player moves its pieces.
- **Steps:** up to two of the scouted team's players who moved the furthest by
  `t0 + 60` (at least 1,500 units), jungler first if they qualify. The target
  is a circle of 1,200 units around where that player was at `t0 + 60`.
- **Wrong zones:** the anchors (`predict::zones::Zones::anchor`) of up to three
  other zones, ordered by distance from the piece, that don't overlap the
  target. Reason: "{team}'s {role} went to {target zone}, not {this zone}."
- **Then:** after a correct move, every other piece moves to its `t0 + 60`
  position.
- **Solution line:** what happened: "{side} took the {objective} at {clock};
  {team} had {n} players at the pit."
- **Rating:** none yet (`null`; the screen hides it). Later: by how far the answer was from the zone a
  generic model (`predict`) expected, so surprising habits rate higher.

A spot with no qualifying step is skipped. Each game gives at most one puzzle
per objective type (its first spot that makes one), in game order. Across games
(`team_puzzles`), the team's newest games come first, and a game whose timeline
can't be read is skipped.

## Why this teaches playstyle
Played over a handful of puzzles, the same answer keeps coming back: their
jungler shows up topside before every Herald, or their support always leaves lane
early for dragon. The macro-scouting rows (`specs/08-scout-macro.md`) give the
numbers. The puzzles make the coach and players predict them before they see
them.

## Wiring (after PR #44 merges)
1. Done: `opponent_puzzles::Puzzle` serialises to the same JSON keys as
   `ui/src/lib/puzzle/engine.ts`'s `Puzzle` (tested), and a piece's role is the
   engine's `RoleTag` (`PuzzleRole` in the bindings). In `bindings.ts` its parts are
   `PuzzlePiece`, `PuzzleStep`, `PuzzleCircle` and `PuzzleWrong`, to avoid clashing
   with the lesson's `Step`. The bindings allow null numbers (Rust's NaN), so
   `fromBindings` (`ui/src/lib/puzzle/opponent.ts`) checks them once and returns the
   engine's `Puzzle`, or null for a puzzle with a missing number.
2. Done: command `scout_puzzles(team, games)` reads the team's newest `games` games
   (at most 20, one timeline at a time, like Review) and returns their puzzles.
3. To do: Puzzles screen gets a team picker (the Scout screen's list) next to the
   hand-made set, and Scout gets a "Practise against {team}" button.
4. To do: an `#[ignore]` data test that real GRID games give at least one puzzle
   for most teams. Tune `MIN_MOVE` and `TARGET_RADIUS` against it.
