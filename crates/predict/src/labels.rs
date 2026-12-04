//! What a player actually did in `(t, t + 60]` (specs/05-predict.md, Labels).
//!
//! First matching rule wins: Objective, Fight, Rotate, Vision, Farm; no match
//! drops the sample. GRID refreshes CS and vision only with full states (a few
//! per game), so the Vision and Farm rules use values interpolated between
//! refreshes ([`interpolated_stat`]); after the last refresh they hold. **Poke is never produced**: GRID's `damageDealtTargets`
//! is always empty and there are no `player-damaged-player` events, so
//! `damage_dealt` (which includes minions and monsters) can't be split into
//! champion damage. Checked on series 2748702, 2754536, 2885343, 2980509.

use crate::view::{
    interpolated_stat, involved_in_kill, mean, objective_location, player_frame, position_at,
    position_samples, respawn_estimate, stat_refreshes, within, Roster, View,
};
use crate::zones::{Zone, Zones};
use core_model::{GameEvent, MacroAction, Objective, PlayerId, Timeline, Vec2};
use serde::{Deserialize, Serialize};

/// Length of the prediction window, seconds.
pub const WINDOW: u32 = 60;
/// First labelled frame (laning has started).
pub const FIRST_T: u32 = 120;
/// "Near the objective" radius.
pub const OBJECTIVE_RADIUS: f32 = 3000.0;
/// Positions older than this at the start frame aren't trusted.
pub const STALE_S: f32 = 10.0;
pub const VISION_MIN: f32 = 1.5;
pub const CS_MIN: u32 = 4;

/// The classes the model can output, in a fixed order.
pub const CLASSES: [MacroAction; 5] = [
    MacroAction::Farm,
    MacroAction::Objective,
    MacroAction::Fight,
    MacroAction::Rotate,
    MacroAction::Vision,
];

pub fn class_index(a: MacroAction) -> Option<usize> {
    CLASSES.iter().position(|c| *c == a)
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Label {
    pub action: MacroAction,
    /// Where it happened (arrow end point).
    pub target: Option<Vec2>,
}

/// Frame times `t` at which a sample exists: from 2:00 while the frame at `t + 60` exists.
pub fn label_times(tl: &Timeline) -> Vec<u32> {
    let view = View::full(tl);
    tl.frames
        .iter()
        .map(|f| f.t)
        .filter(|t| *t >= FIRST_T && view.frame_at(t + WINDOW).is_some())
        .collect()
}

fn excluded_objective(kind: &Objective) -> bool {
    matches!(kind, Objective::Scuttle | Objective::TurretPlate)
}

/// Label of `player` for the window `(t, t + 60]`, using only data in `view`.
/// `None` if no rule matches or the frames at `t` / `t + 60` are missing.
pub fn label(
    view: &View,
    roster: &Roster,
    zones: &Zones,
    player: &PlayerId,
    t: u32,
) -> Option<Label> {
    let end = t + WINDOW;
    let start_frame = view.frame_at(t)?;
    let end_frame = view.frame_at(end)?;
    let side = roster.side(player)?;
    let p0 = player_frame(start_frame, player)?;
    player_frame(end_frame, player)?;
    let samples = position_samples(view, player, t as f32 - 90.0, end as f32 + 90.0);

    // Deaths of this player in the window (for "can't be near it while dead").
    let deaths: Vec<u32> = view
        .events_in(t, end)
        .filter_map(|e| match e {
            GameEvent::Kill { t, victim, .. } if victim == player => Some(*t),
            _ => None,
        })
        .collect();
    let respawn = respawn_estimate(p0.level, t);
    let dead_at = |when: u32| {
        deaths
            .iter()
            .any(|d| *d <= when && ((when - d) as f32) < respawn)
    };

    // 1. Objective.
    for e in view.events_in(t, end) {
        if let GameEvent::Objective {
            t: te,
            kind,
            side: taker,
            player: last_hit,
            at,
        } = e
        {
            if *taker != side || excluded_objective(kind) {
                continue;
            }
            let loc = objective_location(zones, kind, *at);
            let near =
                !dead_at(*te) && within(position_at(&samples, *te as f32), loc, OBJECTIVE_RADIUS);
            if last_hit.as_ref() == Some(player) || near {
                let target = loc.or_else(|| position_at(&samples, *te as f32));
                return Some(Label {
                    action: MacroAction::Objective,
                    target,
                });
            }
        }
    }

    // 2. Fight.
    if let Some(e) = view.events_in(t, end).find(|e| involved_in_kill(e, player)) {
        let target = match e {
            GameEvent::Kill { at: Some(at), .. } => Some(*at),
            _ => position_at(&samples, e.t() as f32),
        };
        return Some(Label {
            action: MacroAction::Fight,
            target,
        });
    }

    // 3. Rotate: mean position over the last 20 s differs in zone from the start.
    let start_pos = samples
        .iter()
        .filter(|s| (s.t - t as f32).abs() <= STALE_S)
        .min_by(|a, b| (a.t - t as f32).abs().total_cmp(&(b.t - t as f32).abs()))
        .map(|s| s.pos);
    let late: Vec<Vec2> = samples
        .iter()
        .filter(|s| s.t > (end - 20) as f32 && s.t <= end as f32)
        .map(|s| s.pos)
        .collect();
    if let (Some(a), Some(b)) = (start_pos, mean(&late)) {
        let za = zones.zone_of(a);
        let zb = zones.zone_of(b);
        if za != zb && !zb.is_base_of(side) {
            return Some(Label {
                action: MacroAction::Rotate,
                target: Some(b),
            });
        }
    }

    let here = start_pos
        .or(p0.position)
        .map(|p| zones.anchor(zones.zone_of(p)));

    // CS and vision only refresh a few times per game in GRID: estimate the
    // change over the window by interpolating between refreshes.
    let refreshes = stat_refreshes(view.frames);
    let delta = |stat: fn(&core_model::PlayerFrame) -> f32| -> f32 {
        match (
            interpolated_stat(&refreshes, player, t, stat),
            interpolated_stat(&refreshes, player, end, stat),
        ) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        }
    };

    // 4. Vision.
    if delta(|p| p.vision_score) >= VISION_MIN {
        return Some(Label {
            action: MacroAction::Vision,
            target: here,
        });
    }

    // 5. Poke: not separable in GRID data (see module docs).

    // 6. Farm.
    if delta(|p| p.cs as f32) >= CS_MIN as f32 - 1e-3 {
        return Some(Label {
            action: MacroAction::Farm,
            target: here,
        });
    }
    None
}

/// The zone a label's start position is in, if known (for reports).
pub fn start_zone(view: &View, zones: &Zones, player: &PlayerId, t: u32) -> Option<Zone> {
    let f = view.frame_at(t)?;
    let p = player_frame(f, player)?.position?;
    Some(zones.zone_of(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{self, kill, pf_mut, pid, push_event};
    use core_model::{GameRecord, Side};

    fn run(tl: &Timeline, rec: &GameRecord, who: &str, t: u32) -> Option<Label> {
        label(
            &View::full(tl),
            &Roster::new(rec),
            &Zones::default(),
            &pid(who),
            t,
        )
    }

    fn action(tl: &Timeline, rec: &GameRecord, who: &str, t: u32) -> Option<MacroAction> {
        run(tl, rec, who, t).map(|l| l.action)
    }

    fn setup() -> (Timeline, GameRecord) {
        (synth::timeline("s1", 20), synth::record("s1"))
    }

    fn objective(t: u32, kind: Objective, side: Side, last_hit: Option<&str>) -> GameEvent {
        GameEvent::Objective {
            t,
            kind,
            side,
            player: last_hit.map(pid),
            at: None,
        }
    }

    #[test]
    fn quiet_minute_has_no_label() {
        let (tl, rec) = setup();
        assert_eq!(action(&tl, &rec, "b1", 300), None);
    }

    #[test]
    fn label_times_start_at_two_minutes_and_leave_room_for_the_window() {
        let (tl, _) = setup();
        let ts = label_times(&tl);
        assert_eq!(ts.first(), Some(&120));
        assert_eq!(ts.last(), Some(&(19 * 60)));
    }

    #[test]
    fn farm_needs_four_cs() {
        let (mut tl, rec) = setup();
        pf_mut(&mut tl, 360, "b1").cs = 3;
        assert_eq!(action(&tl, &rec, "b1", 300), None);
        pf_mut(&mut tl, 360, "b1").cs = 4;
        let l = run(&tl, &rec, "b1", 300);
        assert_eq!(l.map(|l| l.action), Some(MacroAction::Farm));
        // Target is the current zone's anchor.
        let z = Zones::default();
        assert_eq!(l.and_then(|l| l.target), Some(z.anchor(Zone::TopLane)));
    }

    #[test]
    fn vision_beats_farm_and_needs_one_and_a_half() {
        let (mut tl, rec) = setup();
        pf_mut(&mut tl, 360, "b5").cs = 10;
        pf_mut(&mut tl, 360, "b5").vision_score = 1.4;
        assert_eq!(action(&tl, &rec, "b5", 300), Some(MacroAction::Farm));
        pf_mut(&mut tl, 360, "b5").vision_score = 1.5;
        assert_eq!(action(&tl, &rec, "b5", 300), Some(MacroAction::Vision));
    }

    #[test]
    fn fight_on_kill_death_or_assist_inside_the_window_only() {
        let (mut tl, rec) = setup();
        let at = Zones::default().anchor(Zone::MidLane);
        push_event(&mut tl, kill(330, "b3", "r3", &["b2"], at));
        for who in ["b3", "r3", "b2"] {
            assert_eq!(
                action(&tl, &rec, who, 300),
                Some(MacroAction::Fight),
                "{who}"
            );
        }
        assert_eq!(action(&tl, &rec, "b1", 300), None);
        // Window is (t, t+60]: a kill at exactly t belongs to the previous one.
        let (mut tl2, _) = setup();
        push_event(&mut tl2, kill(300, "b3", "r3", &[], at));
        assert_eq!(action(&tl2, &rec, "b3", 300), None);
        assert_eq!(action(&tl2, &rec, "b3", 240), Some(MacroAction::Fight));
        // And t+60 is inside.
        let (mut tl3, _) = setup();
        push_event(&mut tl3, kill(360, "b3", "r3", &[], at));
        assert_eq!(action(&tl3, &rec, "b3", 300), Some(MacroAction::Fight));
        let l = run(&tl3, &rec, "b3", 300);
        assert_eq!(l.and_then(|l| l.target), Some(at));
    }

    #[test]
    fn objective_when_near_or_last_hit() {
        let z = Zones::default();
        let (mut tl, rec) = setup();
        // Blue mid stands next to the dragon pit at both ends of the window.
        for t in [300, 360] {
            pf_mut(&mut tl, t, "b3").position = Some(z.dragon_pit());
        }
        push_event(
            &mut tl,
            objective(
                330,
                Objective::Dragon("Ocean".into()),
                Side::Blue,
                Some("b2"),
            ),
        );
        let l = run(&tl, &rec, "b3", 300);
        assert_eq!(l.map(|l| l.action), Some(MacroAction::Objective));
        assert_eq!(l.and_then(|l| l.target), Some(z.dragon_pit()));
        // Last hitter counts wherever they stand.
        assert_eq!(action(&tl, &rec, "b2", 300), Some(MacroAction::Objective));
        // Top laner is far away: no objective.
        assert_eq!(action(&tl, &rec, "b1", 300), None);
        // Red mid next to it, but Red didn't take it.
        for t in [300, 360] {
            pf_mut(&mut tl, t, "r3").position = Some(z.dragon_pit());
        }
        assert_eq!(action(&tl, &rec, "r3", 300), None);
    }

    #[test]
    fn objective_beats_fight() {
        let z = Zones::default();
        let (mut tl, rec) = setup();
        push_event(&mut tl, kill(320, "b2", "r2", &[], z.dragon_pit()));
        push_event(
            &mut tl,
            objective(
                330,
                Objective::Dragon("Ocean".into()),
                Side::Blue,
                Some("b2"),
            ),
        );
        assert_eq!(action(&tl, &rec, "b2", 300), Some(MacroAction::Objective));
    }

    #[test]
    fn scuttle_and_plates_are_not_objectives() {
        let (mut tl, rec) = setup();
        push_event(
            &mut tl,
            objective(330, Objective::Scuttle, Side::Blue, Some("b2")),
        );
        push_event(
            &mut tl,
            objective(340, Objective::TurretPlate, Side::Blue, Some("b1")),
        );
        assert_eq!(action(&tl, &rec, "b2", 300), None);
        assert_eq!(action(&tl, &rec, "b1", 300), None);
    }

    #[test]
    fn dead_players_are_not_near_objectives() {
        let z = Zones::default();
        let (mut tl, rec) = setup();
        for t in [300, 360] {
            pf_mut(&mut tl, t, "b3").position = Some(z.dragon_pit());
        }
        // b3 dies at 325 next to the pit; dragon taken at 330 while b3 is dead.
        push_event(&mut tl, kill(325, "r2", "b3", &[], z.dragon_pit()));
        push_event(
            &mut tl,
            objective(
                330,
                Objective::Dragon("Ocean".into()),
                Side::Blue,
                Some("b2"),
            ),
        );
        // Not Objective, but the death makes it a Fight.
        assert_eq!(action(&tl, &rec, "b3", 300), Some(MacroAction::Fight));
    }

    #[test]
    fn rotate_when_end_zone_differs_and_is_not_own_base() {
        let z = Zones::default();
        let (mut tl, rec) = setup();
        pf_mut(&mut tl, 300, "b3").position = Some(z.anchor(Zone::MidLane));
        pf_mut(&mut tl, 360, "b3").position = Some(z.anchor(Zone::BotRiver));
        pf_mut(&mut tl, 360, "b3").position_age_s = Some(5);
        let l = run(&tl, &rec, "b3", 300);
        assert_eq!(l.map(|l| l.action), Some(MacroAction::Rotate));
        assert_eq!(l.and_then(|l| l.target), Some(z.anchor(Zone::BotRiver)));

        // End position observed 30 s before the window ends: not "the last 20 s".
        pf_mut(&mut tl, 360, "b3").position_age_s = Some(30);
        assert_eq!(action(&tl, &rec, "b3", 300), None);

        // Going home isn't a rotation.
        pf_mut(&mut tl, 360, "b3").position = Some(z.fountain(Side::Blue));
        pf_mut(&mut tl, 360, "b3").position_age_s = Some(1);
        assert_eq!(action(&tl, &rec, "b3", 300), None);

        // Walking into the enemy base is.
        pf_mut(&mut tl, 360, "b3").position = Some(z.fountain(Side::Red));
        assert_eq!(action(&tl, &rec, "b3", 300), Some(MacroAction::Rotate));
    }

    #[test]
    fn rotate_needs_a_fresh_start_position() {
        let z = Zones::default();
        let (mut tl, rec) = setup();
        pf_mut(&mut tl, 300, "b3").position_age_s = Some(25);
        pf_mut(&mut tl, 360, "b3").position = Some(z.anchor(Zone::BotRiver));
        assert_eq!(action(&tl, &rec, "b3", 300), None);
    }

    #[test]
    fn fight_beats_rotate() {
        let z = Zones::default();
        let (mut tl, rec) = setup();
        pf_mut(&mut tl, 360, "b3").position = Some(z.anchor(Zone::BotRiver));
        push_event(
            &mut tl,
            kill(350, "b3", "r4", &[], z.anchor(Zone::BotRiver)),
        );
        assert_eq!(action(&tl, &rec, "b3", 300), Some(MacroAction::Fight));
    }

    /// GRID refreshes CS and vision only with full states (a few per game), so
    /// a minute between two refreshes shows no change in the frames.
    fn snapshot_stats(tl: &mut Timeline, every_min: u32, cs_per_min: u32, vis_per_min: f32) {
        for f in tl.frames.iter_mut() {
            let m = f.t / 60;
            let known = m - m % every_min;
            for p in f.players.iter_mut() {
                p.cs = known * cs_per_min;
                p.vision_score = known as f32 * vis_per_min;
                p.xp = known * 400;
                p.damage_dealt = known * 1000;
            }
        }
    }

    #[test]
    fn farm_between_stat_refreshes_is_interpolated() {
        let (mut tl, rec) = setup();
        snapshot_stats(&mut tl, 5, 6, 0.0);
        // Minute 6-7: frames show no CS change, but 30 CS came in over minutes 5-10.
        let (a, b) = (pf_mut(&mut tl, 360, "b1").cs, pf_mut(&mut tl, 420, "b1").cs);
        assert_eq!(a, b);
        assert_eq!(action(&tl, &rec, "b1", 360), Some(MacroAction::Farm));
        // Too slow to farm: 1 CS a minute.
        snapshot_stats(&mut tl, 5, 1, 0.0);
        assert_eq!(action(&tl, &rec, "b1", 360), None);
    }

    #[test]
    fn vision_between_stat_refreshes_is_interpolated() {
        let (mut tl, rec) = setup();
        snapshot_stats(&mut tl, 5, 0, 2.0);
        assert_eq!(action(&tl, &rec, "b5", 360), Some(MacroAction::Vision));
        snapshot_stats(&mut tl, 5, 0, 1.0);
        assert_eq!(action(&tl, &rec, "b5", 360), None);
    }

    #[test]
    fn after_the_last_refresh_stats_hold() {
        let (mut tl, rec) = setup();
        // Last refresh at 15:00, game frames run to 20:00.
        snapshot_stats(&mut tl, 15, 6, 0.0);
        assert_eq!(action(&tl, &rec, "b1", 960), None);
    }

    #[test]
    fn never_poke() {
        let (mut tl, rec) = setup();
        pf_mut(&mut tl, 360, "b3").damage_dealt += 5000;
        assert_eq!(action(&tl, &rec, "b3", 300), None);
    }

    #[test]
    fn missing_frames_give_no_label() {
        let (tl, rec) = setup();
        assert_eq!(action(&tl, &rec, "b3", 20 * 60), None);
        assert_eq!(action(&tl, &rec, "nobody", 300), None);
    }
}
