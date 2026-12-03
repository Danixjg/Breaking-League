//! Precision of the tags against hand labels.
//!
//! Labels live in `.cache/fixtures/moments_labels.json` (local only: they point into
//! licensed games). A label says which tags a person expects at second `t` of a game.
//! A detected moment is scored when a label's `t` falls inside its window; each tag on
//! it is a true positive if the label lists that code, otherwise a false positive.
//! Moments with no label aren't scored (precision only, not recall).

use core_model::{GameId, Moment};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Labels {
    pub games: Vec<GameLabels>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GameLabels {
    pub game_id: GameId,
    pub moments: Vec<Label>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Label {
    /// Game time of the moment, in seconds.
    pub t: u32,
    /// Tag codes a reviewer expects there (empty = nothing went wrong).
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub true_pos: u32,
    pub false_pos: u32,
}

impl Counts {
    /// `None` when the tag never fired on a labelled moment.
    pub fn precision(&self) -> Option<f64> {
        let n = self.true_pos + self.false_pos;
        (n > 0).then(|| f64::from(self.true_pos) / f64::from(n))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub per_tag: BTreeMap<String, Counts>,
    /// Labels that matched a detected moment.
    pub matched_labels: u32,
    /// Labels no detected moment covered.
    pub unmatched_labels: u32,
}

impl Report {
    pub fn overall(&self) -> Counts {
        self.per_tag
            .values()
            .fold(Counts::default(), |a, c| Counts {
                true_pos: a.true_pos + c.true_pos,
                false_pos: a.false_pos + c.false_pos,
            })
    }

    /// One line per tag plus the total.
    pub fn table(&self) -> String {
        let fmt = |p: Option<f64>| p.map_or("  n/a".to_string(), |p| format!("{p:.2}"));
        let mut out = String::from("tag                     TP  FP  precision\n");
        for (code, c) in &self.per_tag {
            out.push_str(&format!(
                "{code:<22} {:>3} {:>3}  {}\n",
                c.true_pos,
                c.false_pos,
                fmt(c.precision())
            ));
        }
        let o = self.overall();
        out.push_str(&format!(
            "{:<22} {:>3} {:>3}  {}\nlabels matched {}, unmatched {}\n",
            "OVERALL",
            o.true_pos,
            o.false_pos,
            fmt(o.precision()),
            self.matched_labels,
            self.unmatched_labels
        ));
        out
    }

    /// Adds one game's moments, scored against its labels.
    /// A moment with several labels in its window is scored once, against all of them.
    pub fn add_game(&mut self, moments: &[Moment], labels: &GameLabels) {
        let inside = |m: &Moment, l: &Label| m.window.0 <= l.t && l.t <= m.window.1;
        for label in &labels.moments {
            if moments.iter().any(|m| inside(m, label)) {
                self.matched_labels += 1;
            } else {
                self.unmatched_labels += 1;
            }
        }
        for m in moments {
            let expected: Vec<&str> = labels
                .moments
                .iter()
                .filter(|l| inside(m, l))
                .flat_map(|l| l.tags.iter().map(String::as_str))
                .collect();
            if !labels.moments.iter().any(|l| inside(m, l)) {
                continue;
            }
            let mut codes: Vec<&str> = m.tags.iter().map(|t| t.code.as_str()).collect();
            codes.sort_unstable();
            codes.dedup();
            for code in codes {
                let c = self.per_tag.entry(code.to_string()).or_default();
                if expected.contains(&code) {
                    c.true_pos += 1;
                } else {
                    c.false_pos += 1;
                }
            }
        }
    }
}
