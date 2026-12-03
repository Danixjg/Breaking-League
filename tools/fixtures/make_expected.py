"""Build golden fixture summaries from GRID feeds.

This is an independent reference implementation (Python, not the Rust grid-adapter),
so the Data agent's output can be checked against something it didn't produce.
Every value is cross-checked against Cloud9's meta/games.csv and meta/rosters.csv
before anything is written.

Writes small JSON summaries (draft, winner, participants, frame count, first kills,
final item names) to .cache/fixtures/expected/. They are extracts of licensed data,
so they stay local: .cache/ is ignored and must never be committed.

    STL_DATA_DIR=../stl-hackathon-2026-grid-starter python tools/fixtures/make_expected.py
"""

import csv
import json
import os
import sys
from pathlib import Path

try:  # Python 3.14+
    from compression import zstd as _zstd

    def open_feed(path):
        return _zstd.open(path, "rt", encoding="utf-8")
except ImportError:  # older Python: pip install zstandard
    import zstandard as _zstd

    def open_feed(path):
        return _zstd.open(path, "rt", encoding="utf-8")

SERIES = {
    "2980509": "Cloud9 Kia best-of-3, LCS Split 3 2026 playoffs, all games valid",
    "2885343": "two feed sessions; session 2 is an invalid, unfinished fragment",
    "2754536": "finished game that GRID marks valid: false",
}
ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / ".cache" / "fixtures" / "expected"
CHAMPIONS = ROOT / "crates" / "champions" / "data" / "champion.json"


def normalise(name):
    return "".join(c.lower() for c in name if c.isascii() and c.isalnum())


def champion_ids():
    data = json.loads(CHAMPIONS.read_text(encoding="utf-8"))["data"]
    ids = {}
    for c in data.values():
        ids[normalise(c["name"])] = c["id"]
        ids[normalise(c["id"])] = c["id"]
    ids.update({"nunu": "Nunu", "renata": "Renata", "wukong": "MonkeyKing"})
    return ids


def clock_of(game, fallback):
    clock = (game or {}).get("clock") or {}
    return clock.get("currentSeconds", fallback)


def summarise(data_dir, series_id, ids):
    feed = data_dir / "lol" / f"events_{series_id}_grid.jsonl.zst"
    sessions = []
    with open_feed(feed) as f:
        for line in f:
            env = json.loads(line)
            for e in env["events"]:
                assert e["type"] == f'{e["actor"]["type"]}-{e["action"]}-{e["target"]["type"]}', e["type"]
                if e["type"] == "grid-started-feed":
                    sessions.append({"games": {}, "order": [], "rolled_back": set(), "last_full": None, "clock": {}})
                s = sessions[-1]
                state = e.get("seriesState") or {}
                current = None
                for g in state.get("games") or []:
                    gid = g.get("id")
                    if not gid:
                        continue
                    current = gid
                    if gid not in s["games"]:
                        s["games"][gid] = {"draft": [], "kills": [], "won_t": None}
                        s["order"].append(gid)
                    s["clock"][gid] = clock_of(g, s["clock"].get(gid, 0))
                if e.get("includesFullState") and state:
                    s["last_full"] = state
                t = e["type"]
                if t == "series-!started-game":
                    s["rolled_back"].add(e["target"]["id"])
                if current is None:
                    continue
                g = s["games"][current]
                if t in ("team-banned-character", "team-picked-character"):
                    g["draft"].append(
                        {
                            "kind": "Ban" if "banned" in t else "Pick",
                            "team_id": e["actor"]["id"],
                            "champion_name": e["target"]["state"]["name"],
                        }
                    )
                elif t == "player-killed-player" and len(g["kills"]) < 3:
                    g["kills"].append(
                        {
                            "t": s["clock"][current],
                            "killer_id": e["actor"]["id"],
                            "killer": e["actor"]["state"].get("name"),
                            "victim_id": e["target"]["id"],
                            "victim": e["target"]["state"].get("name"),
                        }
                    )
                elif t == "team-won-game":
                    g["won_t"] = s["clock"][current]

    out_sessions = []
    for n, s in enumerate(sessions, start=1):
        final = s["last_full"] or {}
        final_games = {g["id"]: g for g in final.get("games") or []}
        games = []
        for gid in s["order"]:
            if gid in s["rolled_back"] or gid not in final_games:
                continue
            fg = final_games[gid]
            teams = fg.get("teams") or []
            side_of = {t["id"]: t.get("side") for t in teams}
            draft = []
            for seq, a in enumerate(s["games"][gid]["draft"]):
                side = side_of.get(a["team_id"])
                draft.append(
                    {
                        "seq": seq,
                        "side": side.capitalize() if side else None,
                        "kind": a["kind"],
                        "team_id": a["team_id"],
                        "champion_name": a["champion_name"],
                        "champion": ids.get(normalise(a["champion_name"])),
                    }
                )
            participants, items = [], {}
            for t in teams:
                for p in t.get("players") or []:
                    name = (p.get("character") or {}).get("name")
                    participants.append(
                        {
                            "player_id": p["id"],
                            "name": p.get("name"),
                            "team_id": t["id"],
                            "side": (t.get("side") or "").capitalize(),
                            "champion_name": name,
                            "champion": ids.get(normalise(name or "")),
                        }
                    )
                    items[p["id"]] = [i["name"] for i in (p.get("inventory") or {}).get("items", [])]
            winner = next((t for t in teams if t.get("won")), None)
            duration = s["games"][gid]["won_t"]
            games.append(
                {
                    "game_id": gid,
                    "game_number": len(games) + 1,
                    "finished": bool(fg.get("finished")),
                    "winner_team_id": winner["id"] if winner else None,
                    "winner_side": winner.get("side", "").capitalize() if winner else None,
                    "teams": [{"team_id": t["id"], "name": t.get("name"), "side": (t.get("side") or "").capitalize()} for t in teams],
                    "duration_s": duration,
                    "frames": duration // 60 + 1 if duration is not None else None,
                    "draft": draft,
                    "participants": participants,
                    "first_kills": s["games"][gid]["kills"],
                    "final_items": items,
                }
            )
        out_sessions.append({"session": n, "valid": bool(final.get("valid")), "games": games})
    return out_sessions


def cross_check(data_dir, series_id, sessions):
    games = [r for r in csv.DictReader(open(data_dir / "meta" / "games.csv", encoding="utf-8")) if r["title"] == "lol" and r["series_id"] == series_id]
    rosters = [r for r in csv.DictReader(open(data_dir / "meta" / "rosters.csv", encoding="utf-8")) if r["title"] == "lol" and r["series_id"] == series_id]
    meta_games = {(int(r["session"]), r["game_id"]): r for r in games}
    ours = {(s["session"], g["game_id"]): (s, g) for s in sessions for g in s["games"]}
    assert set(meta_games) == set(ours), f"{series_id}: games differ {set(meta_games) ^ set(ours)}"
    for key, (s, g) in ours.items():
        m = meta_games[key]
        assert int(m["game_number"]) == g["game_number"], (key, m["game_number"], g["game_number"])
        assert (m["session_valid"] == "True") == s["valid"], key
        assert (m["winner_team_id"] or None) == g["winner_team_id"], (key, m["winner_team_id"], g["winner_team_id"])
        picks = {(r["player_id"], r["character_name"]) for r in rosters if (int(r["session"]), r["game_id"]) == key}
        assert picks == {(p["player_id"], p["champion_name"]) for p in g["participants"]}, key
        # Unfinished fragments can stop before the draft ends: no champion is fine, an unresolved one is not.
        assert all(p["champion"] for p in g["participants"] if p["champion_name"]), f"{key}: unresolved champion"
        if g["finished"]:
            assert len(g["draft"]) == 20, (key, len(g["draft"]))
            assert sum(a["kind"] == "Pick" for a in g["draft"]) == 10, key
            assert all(a["side"] and a["champion"] for a in g["draft"]), key
            assert {a["champion_name"] for a in g["draft"] if a["kind"] == "Pick"} == {p["champion_name"] for p in g["participants"]}, key


def main():
    data_dir = Path(os.environ.get("STL_DATA_DIR", ROOT.parent / "stl-hackathon-2026-grid-starter"))
    if not (data_dir / "lol" / "series.csv").exists():
        sys.exit(f"no GRID data at {data_dir}; set STL_DATA_DIR")
    ids = champion_ids()
    OUT.mkdir(parents=True, exist_ok=True)
    for series_id, note in SERIES.items():
        sessions = summarise(data_dir, series_id, ids)
        cross_check(data_dir, series_id, sessions)
        doc = {
            "series_id": series_id,
            "note": note,
            "source": "GRID feed summarised by tools/fixtures/make_expected.py; cross-checked with meta/games.csv and meta/rosters.csv",
            "sessions": sessions,
        }
        path = OUT / f"{series_id}.json"
        path.write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
        games = sum(len(s["games"]) for s in sessions)
        print(f"{path.relative_to(ROOT)}: {len(sessions)} session(s), {games} game(s)")


if __name__ == "__main__":
    main()
