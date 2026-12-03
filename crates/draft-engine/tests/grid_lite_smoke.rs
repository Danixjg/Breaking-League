//! Throwaway smoke test for the stopgap GRID loader. Needs the licensed data locally,
//! so it is ignored by default and prints counts only:
//! `cargo test -p draft-engine --release --test grid_lite_smoke -- --ignored --nocapture`

#[path = "support/grid_lite.rs"]
mod grid_lite;

use std::collections::{HashMap, HashSet};

use core_model::{ActionKind, Role};

const ORDER: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

/// Minimal CSV splitter (handles quoted fields with commas and doubled quotes).
fn split_csv(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// lol rows of a meta CSV as header -> value maps.
fn read_meta(name: &str) -> Result<Vec<HashMap<String, String>>, String> {
    let path = grid_lite::data_dir().join("meta").join(name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = text.lines();
    let header = split_csv(lines.next().ok_or_else(|| format!("{name} is empty"))?);
    Ok(lines
        .map(split_csv)
        .map(|f| header.iter().cloned().zip(f).collect::<HashMap<_, _>>())
        .filter(|r| r.get("title").map(String::as_str) == Some("lol"))
        .collect())
}

fn pct(n: usize, d: usize) -> String {
    format!("{n}/{d} ({:.2}%)", 100.0 * n as f64 / d.max(1) as f64)
}

#[test]
#[ignore = "needs the licensed GRID data locally"]
fn load_everything_and_print_counts() {
    let champions = champions::Champions::load_bundled().unwrap();
    let started = std::time::Instant::now();
    let (games, stats) = grid_lite::load_all_with_stats(&champions).unwrap();
    println!("loaded in {:.1?}", started.elapsed());

    let series: HashSet<_> = games.iter().map(|g| &g.record.game.series_id).collect();
    println!(
        "feeds {} sessions {} series {} games {} (rolled back skipped: {})",
        stats.feeds,
        stats.sessions,
        series.len(),
        games.len(),
        stats.rolled_back_games
    );
    let valid = games.iter().filter(|g| g.record.game.valid).count();
    let valid_g1 = games
        .iter()
        .filter(|g| g.record.game.valid && g.record.game.game_number == 1)
        .count();
    println!("valid games {valid}, valid game-1 {valid_g1}");
    let complete = games
        .iter()
        .filter(|g| {
            let a = &g.record.draft.actions;
            a.len() == 20 && a.iter().filter(|x| x.kind == ActionKind::Pick).count() == 10
        })
        .count();
    println!("10 picks + 10 bans: {}", pct(complete, games.len()));
    let incomplete_valid = games
        .iter()
        .filter(|g| g.record.game.valid && g.record.draft.actions.len() != 20)
        .count();
    println!("incomplete drafts among valid games: {incomplete_valid}");
    let mut draft_shapes: Vec<(usize, usize, bool, u8)> = games
        .iter()
        .filter(|g| g.record.draft.actions.len() != 20)
        .map(|g| {
            let a = &g.record.draft.actions;
            let picks = a.iter().filter(|x| x.kind == ActionKind::Pick).count();
            (
                a.len(),
                picks,
                g.record.game.valid,
                g.record.game.game_number,
            )
        })
        .collect();
    draft_shapes.sort();
    println!("incomplete drafts (actions, picks, valid, game_number): {draft_shapes:?}");
    let with_winner = games.iter().filter(|g| g.record.winner.is_some()).count();
    println!("with winner: {}", pct(with_winner, games.len()));
    let picks_match = games
        .iter()
        .filter(|g| {
            let picks: HashSet<_> = g
                .record
                .draft
                .actions
                .iter()
                .filter(|a| a.kind == ActionKind::Pick)
                .map(|a| &a.champion)
                .collect();
            let played: HashSet<_> = g.record.participants.iter().map(|p| &p.champion).collect();
            picks == played
        })
        .count();
    println!(
        "draft picks == participants' champions: {}",
        pct(picks_match, games.len())
    );

    let participants: usize = games.iter().map(|g| g.record.participants.len()).sum();
    let with_role = games
        .iter()
        .flat_map(|g| &g.record.participants)
        .filter(|p| p.role.is_some())
        .count();
    println!("participants with role: {}", pct(with_role, participants));
    let teams = stats.teams_with_five;
    println!(
        "roles over {teams} teams: inferred jungle listed 2nd {} | support listed 5th {} | \
         all 5 == listed order {} | support from item {} | laners missing positions {}",
        pct(stats.jungle_order_agrees, teams),
        pct(stats.support_order_agrees, teams),
        pct(stats.listed_order_agrees, teams),
        pct(stats.support_from_item, teams),
        pct(stats.no_lane_positions, teams),
    );
    let mut per_team_roles = 0;
    let mut complete_teams = 0;
    for g in &games {
        for (team, _, _) in &g.record.teams {
            let roles: HashSet<_> = g
                .record
                .participants
                .iter()
                .filter(|p| &p.team == team)
                .filter_map(|p| p.role)
                .collect();
            per_team_roles += 1;
            complete_teams += usize::from(roles.len() == 5);
        }
    }
    println!(
        "teams with 5 distinct roles: {}",
        pct(complete_teams, per_team_roles)
    );
    // Sanity: Marksman share per inferred role vs per listed slot.
    let is_marksman = |c: &core_model::ChampionId| {
        champions
            .by_id(c)
            .is_some_and(|c| c.tags.first().map(String::as_str) == Some("Marksman"))
    };
    for role in ORDER {
        let mut tags: HashMap<&str, usize> = HashMap::new();
        let mut n = 0;
        for p in games.iter().flat_map(|g| &g.record.participants) {
            if p.role == Some(role) {
                n += 1;
                let tag = champions
                    .by_id(&p.champion)
                    .and_then(|c| c.tags.first())
                    .map_or("?", String::as_str);
                *tags.entry(tag).or_default() += 1;
            }
        }
        let mut tags: Vec<_> = tags.into_iter().collect();
        tags.sort_by_key(|t| std::cmp::Reverse(t.1));
        let shown: Vec<String> = tags
            .iter()
            .take(3)
            .map(|(t, c)| format!("{t} {:.0}%", 100.0 * *c as f64 / n.max(1) as f64))
            .collect();
        println!("  inferred {role:?}: primary tags {}", shown.join(", "));
    }
    // Pros play one role: share of player-games in each player's most frequent role.
    let mut per_player: HashMap<&str, HashMap<Role, usize>> = HashMap::new();
    for p in games.iter().flat_map(|g| &g.record.participants) {
        if let Some(role) = p.role {
            *per_player
                .entry(&p.player.0)
                .or_default()
                .entry(role)
                .or_default() += 1;
        }
    }
    let modal: usize = per_player.values().filter_map(|m| m.values().max()).sum();
    let total: usize = per_player.values().flat_map(|m| m.values()).sum();
    println!(
        "role consistency (player-games in the player's modal role): {}",
        pct(modal, total)
    );
    for slot in 0..5 {
        let (mut n, mut m) = (0, 0);
        for g in &games {
            for (team, _, _) in &g.record.teams {
                let ps: Vec<_> = g
                    .record
                    .participants
                    .iter()
                    .filter(|p| &p.team == team)
                    .collect();
                if let Some(p) = ps.get(slot).filter(|_| ps.len() == 5) {
                    n += 1;
                    m += usize::from(is_marksman(&p.champion));
                }
            }
        }
        println!("  listed slot {slot}: primary-tag Marksman {}", pct(m, n));
    }
    println!(
        "unresolved champion names: {:?}",
        stats.unresolved_champion_names
    );
    println!(
        "final item names resolved {}; item events resolved {}; unresolved champions {}",
        pct(stats.final_items_resolved, stats.final_item_names),
        pct(stats.item_events_resolved, stats.item_events),
        stats.unresolved_champions
    );
    let mut unresolved: Vec<_> = stats.unresolved_items.iter().collect();
    unresolved.sort_by_key(|u| std::cmp::Reverse(*u.1));
    println!(
        "top unresolved item names: {:?}",
        &unresolved[..unresolved.len().min(15)]
    );
    let durations: Vec<u32> = games.iter().filter_map(|g| g.record.duration_s).collect();
    println!(
        "duration known {}; min {:?} max {:?}",
        pct(durations.len(), games.len()),
        durations.iter().min(),
        durations.iter().max()
    );
    let purchases: usize = games.iter().map(|g| g.timeline.events.len()).sum();
    println!("item events kept {purchases}");

    // meta/games.csv cross-check.
    let meta_games = read_meta("games.csv").unwrap();
    let by_key: HashMap<(String, String), &HashMap<String, String>> = meta_games
        .iter()
        .map(|r| ((r["session"].clone(), r["game_id"].clone()), r))
        .collect();
    let (mut found, mut number_ok, mut valid_ok, mut winner_ok) = (0, 0, 0, 0);
    for g in &games {
        let key = (
            g.record.game.session.to_string(),
            g.record.game.game_id.0.clone(),
        );
        let Some(row) = by_key.get(&key) else {
            continue;
        };
        found += 1;
        number_ok += usize::from(row["game_number"] == g.record.game.game_number.to_string());
        valid_ok += usize::from((row["session_valid"] == "True") == g.record.game.valid);
        let winner_team = g
            .record
            .winner
            .and_then(|w| g.record.teams.iter().find(|t| t.2 == w))
            .map(|t| t.0 .0.clone())
            .unwrap_or_default();
        winner_ok += usize::from(row["winner_team_id"] == winner_team);
    }
    println!(
        "games.csv: rows {} | ours found {} | game_number {} | session_valid {} | winner {}",
        meta_games.len(),
        pct(found, games.len()),
        pct(number_ok, found),
        pct(valid_ok, found),
        pct(winner_ok, found)
    );

    // meta/rosters.csv cross-check: (player, champion) sets and listed order -> role.
    let rosters = read_meta("rosters.csv").unwrap();
    let mut roster_by_game: HashMap<(String, String), Vec<&HashMap<String, String>>> =
        HashMap::new();
    // Rows without a champion are benched players (also skipped by the loader).
    for r in rosters.iter().filter(|r| !r["character_name"].is_empty()) {
        roster_by_game
            .entry((r["session"].clone(), r["game_id"].clone()))
            .or_default()
            .push(r);
    }

    let (mut games_checked, mut sets_ok, mut role_checked, mut role_ok) = (0, 0, 0, 0);
    for g in &games {
        let key = (
            g.record.game.session.to_string(),
            g.record.game.game_id.0.clone(),
        );
        let Some(rows) = roster_by_game.get(&key) else {
            continue;
        };
        games_checked += 1;
        let theirs: HashSet<(String, Option<String>)> = rows
            .iter()
            .map(|r| {
                let champ = champions
                    .resolve_name(&r["character_name"])
                    .map(|c| c.id.0.clone());
                (r["player_id"].clone(), champ)
            })
            .collect();
        let ours: HashSet<(String, Option<String>)> = g
            .record
            .participants
            .iter()
            .map(|p| (p.player.0.clone(), Some(p.champion.0.clone())))
            .collect();
        sets_ok += usize::from(theirs == ours);
        if theirs != ours {
            let statuses: HashSet<_> = rows
                .iter()
                .map(|r| r["participation_status"].as_str())
                .collect();
            println!(
                "  roster mismatch: theirs {} ours {} only-theirs {} only-ours {} | valid {} draft {} | statuses {:?}",
                theirs.len(),
                ours.len(),
                theirs.difference(&ours).count(),
                ours.difference(&theirs).count(),
                g.record.game.valid,
                g.record.draft.actions.len(),
                statuses
            );
        }
        let mut per_team: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in rows {
            per_team
                .entry(&r["team_id"])
                .or_default()
                .push(&r["player_id"]);
        }
        for players in per_team.values().filter(|p| p.len() == 5) {
            for (i, pid) in players.iter().enumerate() {
                if let Some(p) = g.record.participants.iter().find(|p| p.player.0 == *pid) {
                    role_checked += 1;
                    role_ok += usize::from(p.role == Some(ORDER[i]));
                }
            }
        }
    }
    println!(
        "rosters.csv: games {} | (player, champion) sets equal {} | role == roster order {}",
        pct(games_checked, games.len()),
        pct(sets_ok, games_checked),
        pct(role_ok, role_checked)
    );
}
