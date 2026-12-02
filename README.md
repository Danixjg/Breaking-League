# Sky's The Limit 2026: Cloud9 x JetBrains Hackathon — GRID Data (League of Legends)

Professional **League of Legends** matches recorded event by event by [GRID](https://grid.gg). Every match (a GRID *series*, such as a best-of-3) is one compressed [JSON Lines](https://jsonlines.org) file. This is a LoL-only fork of [`cloud9esports/stl-hackathon-2026-grid-starter`](https://github.com/cloud9esports/stl-hackathon-2026-grid-starter); the VALORANT feeds and ability supplements were removed.

> **License:** proprietary, licensed **only for building your hackathon project, during the hackathon**. No redistribution, no commercial use. See [LICENSE](LICENSE.md) and [License in plain words](#license-in-plain-words).
>
> **Never commit these data files to your own project repository.** See [Keep the data out of your project repo](#keep-the-data-out-of-your-project-repo).

AI agents: read [AGENTS.md](AGENTS.md).

## What's inside

| Path | What | Files |
|---|---|---|
| `lol/series.csv` | Index of every match | 1 |
| `lol/events_{seriesId}_grid.jsonl.zst` | GRID series event feeds | 745 |
| `meta/` | Tournament, team, player, champion, game and roster tables (CSV) | 6 |

745 series and 1,741 games from LCK, LEC, LTA North/South/Cross-Conference and LCS, 2025-01-15 to 2026-10-12. Cloud9 appears as **Cloud9 Kia**. Per-event counts: [Coverage](#coverage).

**Terminology:** a **series** is a match between two teams and is one file. A **game** is one game on Summoner's Rift within it.

## Quick start

```python
import json
from compression import zstd          # Python 3.14+; on 3.13 or older: pip install zstandard; import zstandard as zstd

with zstd.open("lol/events_2754338_grid.jsonl.zst", "rt", encoding="utf-8") as f:
    for line in f:
        envelope = json.loads(line)
        for event in envelope["events"]:
            print(envelope["occurredAt"], event["type"])
```

Stream rather than decompress: data is ~35–40× larger uncompressed (~13 GB total, up to ~50 MB per match). To peek by hand: `zstdcat file.jsonl.zst | head -n 1`; to decompress one file: `zstd -d file.jsonl.zst`. Any Zstandard library works; no special flags.

## Keep the data out of your project repo

Committing this data to your project and pushing it **redistributes it**, which the [LICENSE](LICENSE.md) prohibits, even in a private repo, and git history keeps every file ever committed.

1. **Clone this repo next to your project, not inside it,** and reference it by path:

   ```python
   import os, pathlib
   DATA_DIR = pathlib.Path(os.environ.get("STL_DATA_DIR", "../stl-hackathon-2026-grid-starter"))
   ```

2. **Add to your project's `.gitignore`:**

   ```gitignore
   # Sky's The Limit 2026 hackathon data: licensed, must not be committed
   stl-hackathon-2026-grid-starter/
   breaking-league/
   *.zst
   *.jsonl
   *.parquet
   *.sqlite
   *.duckdb
   ```

   This covers derived files that contain the data (decompressed copies, extracts, databases, caches, copies of `meta/`). Code, charts, screenshots and aggregate results are fine.

3. **Check before you push:**

   ```bash
   git ls-files | grep -Ei '\.(zst|jsonl|parquet|sqlite|duckdb)$|stl-hackathon-2026-grid-starter|breaking-league'   # should print nothing
   ```

   If data was already committed, deleting it in a new commit is not enough. Remove it from history (e.g. [`git filter-repo`](https://github.com/newren/git-filter-repo)); if already pushed, rewrite, force-push and tell the organizers.

## Metadata

`meta/` holds CSV lookup tables built from the final state of every feed, so every ID matches the data. Every table has a `title` column (always `lol`, kept for compatibility with upstream); join on `(title, id)`.

| File | One row per | Key columns |
|---|---|---|
| `tournaments.csv` | tournament stage | `tournament_id`, `tournament_name`, `event`, `event_tournament_id`, `stage`, `series_count`, `first_scheduled`, `last_scheduled` |
| `teams.csv` | team | `team_id`, `name` (latest), `other_names` (`; `-separated), `series_count`, `events`, `first_seen`, `last_seen` |
| `players.csv` | player | `player_id`, `name` (in-game, latest), `other_names`, `latest_team_id`, `latest_team_name`, `team_ids`, `series_count`, `first_seen`, `last_seen` |
| `characters.csv` | champion | `character_id` (feed ID), `name`, `games_played` |
| `games.csv` | game | `series_id`, `game_id`, `game_number`, `map`, `patch`, `started_at`, `finished`, `winner_team_id`, `team{1,2}_id/name/side/score`, `session`, `session_valid` |
| `rosters.csv` | player in a game | `series_id`, `game_id`, `game_number`, `team_id`, `team_name`, `side`, `player_id`, `player_name`, `character_id`, `character_name`, `participation_status`, `session` |

`lol/series.csv` columns: `series_id`, `event`, `stage`, `scheduled_start` (UTC), `teams` (as GRID records them), `file` (path from repo root).

Player names are in-game nicknames only; no real names or account identifiers.

## The GRID event format

A file is one **feed session**, from `grid-started-feed` to `grid-ended-feed` (one file has two; see [Caveats](#data-caveats)). Each line is an **envelope**, in `sequenceNumber` order, carrying one or more **events** that happened at the same moment.

```jsonc
{
  "id": "…", "correlationId": "…",
  "occurredAt": "2025-02-09T20:19:00.969Z",   // UTC, ms precision
  "seriesId": "2754338",
  "sequenceNumber": 400,                      // restarts at 1 in a new session
  "events": [{
    "id": "…",
    "type": "player-killed-player",           // always "{actor.type}-{action}-{target.type}"
    "actor":  { "type": "player", "id": "…", "state": { … }, "stateDelta": { … } },
    "action": "killed",
    "target": { "type": "player", "id": "…", "state": { … }, "stateDelta": { … } },
    "seriesState":      { … },                // state AFTER the event; complete only if includesFullState
    "seriesStateDelta": { … },                // only what this event changed
    "includesFullState": false
  }]
}
```

- A `!` before the action **reverses an earlier event** (`player-!purchased-item`, `series-!started-game`). Undo the matching event when replaying.
- **Full states** (`includesFullState: true`) arrive at structural moments (series/game start and end) and hold series → games (`map`, `clock`, `teams`, `draftActions`, …) → teams (`name`, `side`, `score`, `won`, `kills`, `money`, …) → players (`name`, `character`, `kills`, `deaths`, `inventory`, `position`, …). **The last full state of a session holds its final box score.**
- **Partial states** hold only what the event touched. Missing ≠ deleted. Merge partial states (or deltas) into the latest full state by ID.
- **IDs are strings** and stable across a series; join on IDs, not names.
- **Positions** are `{x, y}` in Summoner's Rift units; `map.bounds` gives the playable area.
- **Draft:** `team-picked-character` and `team-banned-character`, also in `draftActions`.

Common types: `player-purchased-item`, `player-used-ability`, `player-completed-increaseLevel`, `player-killed-player`, `game-respawned-player`, `player-multikilled-player`, `player-destroyed-tower`/`-fortifier`/`-base`, `player-completed-slayDragon` (and each drake type), `player-completed-slayBaron`/`-slayVoidGrub`/`-slayRiftHerald`, `series-started-game`, `team-won-game`, `series-ended-game`, `team-won-series`.

## Recipes

```python
import csv, json
from collections import Counter
from compression import zstd

def read_jsonl_zst(path):
    with zstd.open(path, "rt", encoding="utf-8") as f:
        for line in f:
            yield json.loads(line)

# Count event types in a match
print(Counter(e["type"] for env in read_jsonl_zst("lol/events_2754338_grid.jsonl.zst") for e in env["events"]).most_common(20))

# Final result of every game (last full state)
final = None
for env in read_jsonl_zst("lol/events_2754338_grid.jsonl.zst"):
    for e in env["events"]:
        if e.get("includesFullState") and e.get("seriesState"):
            final = e["seriesState"]
for game in final["games"]:
    print({t["name"]: t["score"] for t in game["teams"]})

# Every Cloud9 match
with open("lol/series.csv", newline="", encoding="utf-8") as f:
    c9 = [r for r in csv.DictReader(f) if "Cloud9" in r["teams"]]
```

## Data caveats

- **Not every scheduled match is here.** Matches without a GRID feed are absent, so brackets can have gaps.
- **Occasional feed gaps.** Some series miss a game or have no `team-won-series`. Derive results from per-game state.
- **Team names** are as broadcast and can change; use team IDs. `meta/teams.csv` lists earlier names.
- **Two feed sessions in `2885343`** (LCS – Split 1 2026), recorded days apart: each has its own `grid-started-feed`/`grid-ended-feed`, `sequenceNumber` restarts, and session 2 starts with an empty `games` list. Session 1 holds the real result (Team Liquid Alienware won 2–0); session 2 is an invalid fragment.
- **18 series end with `valid: false`** (`session_valid` in `meta/games.csv`). Check their games and scores before relying on results.
- **Times are UTC.**

## License in plain words

Not a substitute for the [LICENSE](LICENSE.md).

- ✅ Use the data to build, demo and submit your hackathon project, during the hackathon.
- ✅ Share it with your team; show results, charts and demos to the judges.
- ✅ Use AI assistants and coding agents on it. If a tool lets you opt out of training on or retaining your inputs, you must turn that on.
- ❌ Don't redistribute it: no re-uploading, mirroring, or sharing outside your team.
- ❌ Don't commit any data files (or decompressed or extracted copies) to your project repo, public or private.
- ❌ Don't use it commercially, including betting.
- ❌ Don't use it for any other projects after the hackathon ends.

**Copyright:** the GRID event feeds (`lol/events_*_grid.jsonl.zst`) are © GRID eSports GmbH and Riot Games, Inc. Everything else (indexes, `meta/`, documentation) is © 2026 Cloud9 Esports, Inc. League of Legends is a trademark of Riot Games, Inc. Match data is provided by GRID. Not endorsed by Riot Games.

## Coverage

| Event | Series | Games | Dates |
|---|---:|---:|---|
| LCK - LCK Cup 2025 | 38 | 109 | 2025-01-15 – 2025-02-23 |
| LEC - Winter 2025 | 59 | 84 | 2025-01-18 – 2025-03-02 |
| LTA South - Split 1 2025 | 12 | 30 | 2025-01-25 – 2025-02-09 |
| LTA North - Split 1 2025 | 12 | 26 | 2025-01-25 – 2025-02-10 |
| LTA Cross-Conference - Split 1 2025 | 7 | 18 | 2025-02-15 – 2025-02-23 |
| LEC - Spring 2025 | 54 | 139 | 2025-03-29 – 2025-06-08 |
| LCK - Split 2 2025 | 97 | 240 | 2025-04-02 – 2025-06-15 |
| LTA South - Split 2 2025 | 52 | 97 | 2025-04-05 – 2025-06-15 |
| LTA North - Split 2 2025 | 52 | 95 | 2025-04-05 – 2025-06-15 |
| LCK - Split 3 2025 | 75 | 206 | 2025-07-23 – 2025-09-28 |
| LTA South - Split 3 2025 | 22 | 67 | 2025-07-26 – 2025-09-07 |
| LTA North - Split 3 2025 | 22 | 68 | 2025-07-26 – 2025-09-07 |
| LEC - Summer 2025 | 30 | 85 | 2025-08-02 – 2025-09-28 |
| LTA Cross-Conference - Regional Championship 2025 | 6 | 22 | 2025-09-13 – 2025-09-28 |
| LEC - LEC Versus 2026 | 79 | 101 | 2026-01-17 – 2026-03-01 |
| LCS - Split 1 2026 | 21 | 60 | 2026-01-24 – 2026-03-01 |
| LEC - Spring 2026 | 53 | 141 | 2026-03-28 – 2026-06-07 |
| LCS - Split 2 2026 | 36 | 98 | 2026-04-04 – 2026-06-14 |
| LCS - Split 3 2026 | 11 | 32 | 2026-07-26 – 2026-10-03 |
| LCS - Promotion 2026 | 7 | 23 | 2026-10-05 – 2026-10-12 |
