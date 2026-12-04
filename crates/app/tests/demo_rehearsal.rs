//! Rehearses `docs/demo.md` on the real data and trained models, printing what
//! each demo step will show. Needs the GRID clone (`STL_DATA_DIR`) and the
//! trained models (`BL_CACHE_DIR`, default the workspace `.cache`):
//!
//! ```text
//! cargo test --release -p app --test demo_rehearsal -- --ignored --nocapture
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used)]

use app_lib::builds::build_view;
use app_lib::draft_view::{draft_view, DraftSource};
use app_lib::games::{grid_first_objectives, load_games};
use app_lib::models::load_models;
use app_lib::review::{grid_timeline, load_game, review_game};
use app_lib::sandbox::Sandbox;
use app_lib::scout::{scout_view, teams, ScoutFilter};
use app_lib::vm::{DraftFormat, Side};
use champions::Champions;
use core_model::{ChampionId, Role};
use std::path::{Path, PathBuf};

fn cache_dir() -> PathBuf {
    std::env::var_os("BL_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache"))
}

#[test]
#[ignore]
fn demo_rehearsal() {
    let champions = Champions::load_bundled().unwrap();
    let models = load_models(&cache_dir(), &champions);
    for s in &models.status {
        assert!(s.loaded, "{} model: {} ({})", s.name, s.problem, s.build);
    }

    // 1. Sandbox: ranked, click the top suggestion each turn until the plan
    //    shows a trade.
    println!("== 1. Sandbox (Ranked Solo, blue)");
    let mut sb = Sandbox::new(DraftFormat::RankedSolo, Side::Blue);
    let mut trade_shown = false;
    for _ in 0..20 {
        let v = draft_view(
            &sb.state,
            &models.draft,
            &champions,
            DraftSource::Sandbox,
            None,
            false,
        );
        if !v.plan.trades.is_empty() && !trade_shown {
            trade_shown = true;
            println!(
                "   after {} actions the pick order shows:",
                sb.state.actions.len()
            );
            for r in &v.plan.rows {
                println!("     {}", r.text);
            }
            for t in &v.plan.trades {
                println!("     trade: {t}");
            }
        }
        let Some(top) = v.suggestions.first() else {
            break;
        };
        let side = v.suggestions_for.map(Into::into);
        println!(
            "   {:?} {}: {}",
            v.suggestions_for.unwrap(),
            v.turn
                .as_ref()
                .map_or("-".into(), |t| format!("{:?}", t.kind)),
            top.name
        );
        sb.apply(&champions, &top.champion, side).unwrap();
    }
    if !trade_shown {
        println!("   (no trade planned with the top suggestions; set roles/pools by hand)");
    }

    // 3–5 need the pro games.
    let data = grid_adapter::data_dir_from_env();
    let (games, errors) = load_games(&data).unwrap();
    assert!(errors.is_empty(), "{errors:?}");

    // 3. Builds: K'Sante into LYON's comp, against Thanatos's real build.
    println!("== 3. Builds");
    let ksante = ChampionId("KSante".into());
    let thanatos = games.iter().find(|g| {
        g.record
            .participants
            .iter()
            .any(|p| p.name.contains("Thanatos") && p.champion == ksante)
            && g.record.teams.iter().any(|(_, n, _)| n.contains("LYON"))
    });
    match thanatos {
        Some(g) => {
            let me = g
                .record
                .participants
                .iter()
                .find(|p| p.champion == ksante)
                .unwrap();
            let enemy: Vec<ChampionId> = g
                .record
                .participants
                .iter()
                .filter(|p| p.side != me.side)
                .map(|p| p.champion.clone())
                .collect();
            let lane = g
                .record
                .participants
                .iter()
                .find(|p| p.side != me.side && p.role == Some(Role::Top))
                .map(|p| p.champion.clone());
            println!(
                "   {} · {} game {}: {} vs {:?} (lane {:?})",
                g.event,
                g.date,
                g.record.game.game_number,
                me.name,
                enemy.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
                lane.as_ref().map(|c| c.0.as_str())
            );
            let v = build_view(
                models.items.as_ref(),
                &champions,
                &ksante,
                Role::Top,
                &enemy,
                lane.as_ref(),
                &games,
            );
            println!("   profile: {}", v.profile.bucket);
            for i in v.boots.iter().chain(&v.core) {
                println!(
                    "   path: {} ({}%, lift {:?}, n = {})",
                    i.name, i.rate, i.lift, i.sample
                );
            }
            if let Some(p) = &v.pro_example {
                println!("   pro example: {} — {}", p.player, p.game);
                for t in &p.items {
                    println!("     {} {}", t.at, t.name);
                }
            }
            let finals = g
                .record
                .final_items
                .iter()
                .find(|(pl, _)| pl == &me.player)
                .map(|(_, items)| items.iter().map(|i| i.0.to_string()).collect::<Vec<_>>());
            println!("   Thanatos's final items: {finals:?}");
        }
        None => println!("   (no game with Thanatos on K'Sante against LYON)"),
    }

    // 4. Scout: Cloud9 Kia.
    println!("== 4. Scout");
    let c9 = teams(&games)
        .into_iter()
        .find(|t| t.name.contains("Cloud9"))
        .expect("a Cloud9 team");
    let mut timed = grid_first_objectives(&data, games.clone()).0;
    timed.retain(|g| g.record.teams.iter().any(|(id, _, _)| id.0 == c9.id));
    let v = scout_view(&timed, &c9.id, &ScoutFilter::default(), &champions).unwrap();
    println!("   {}: {} games, {} wins", v.team.name, v.games, v.wins);
    let top = |l: &[app_lib::scout::ChampionCount]| {
        l.iter()
            .take(5)
            .map(|c| format!("{} {}", c.name, c.count))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!("   most picked: {}", top(&v.most_picked));
    println!("   most banned: {}", top(&v.most_banned));
    for o in &v.objectives {
        println!("   {o:?}");
    }

    // 5. Review: the Cloud9 game against LYON, three moments.
    println!("== 5. Review");
    let game = thanatos.map_or_else(
        || {
            timed
                .iter()
                .find(|g| g.record.teams.iter().any(|(_, n, _)| n.contains("LYON")))
                .unwrap_or(&timed[0])
                .record
                .game
                .clone()
        },
        |g| g.record.game.clone(),
    );
    let loaded = load_game(&games, &game, &|g| grid_timeline(&data, g)).unwrap();
    let rv = review_game(&loaded.timeline, &loaded.record, &loaded.moments);
    println!("   {} ({} moments)", rv.title, rv.moments.len());
    let mut by_severity: Vec<_> = rv.moments.iter().collect();
    by_severity.sort_by_key(|m| std::cmp::Reverse(m.severity));
    for m in by_severity.iter().take(3) {
        println!(
            "   {} {} (severity {}): {}",
            m.clock,
            m.title,
            m.severity,
            {
                let mut t: Vec<&str> = m.tags.iter().map(|t| t.title.as_str()).collect();
                t.dedup();
                t.join(", ")
            }
        );
    }
    assert!(rv.moments.len() >= 3);

    // 7. Metrics.
    println!("== 7. Metrics");
    for s in &models.status {
        for line in &s.metrics {
            println!("   {}: {line}", s.name);
        }
    }
}
