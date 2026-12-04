//! Accuracy, macro-F1 and confusion matrices, plus the two baselines.

use crate::dataset::Sample;
use crate::labels::CLASSES;
use core_model::Role;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClassReport {
    pub class: String,
    pub support: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Report {
    pub n: usize,
    pub accuracy: f64,
    /// Mean F1 over classes that occur in the truth.
    pub macro_f1: f64,
    /// `confusion[actual][predicted]`, classes in `labels::CLASSES` order.
    pub confusion: Vec<Vec<usize>>,
    pub per_class: Vec<ClassReport>,
}

impl Report {
    pub fn from_pairs(pairs: impl IntoIterator<Item = (usize, usize)>) -> Report {
        let k = CLASSES.len();
        let mut confusion = vec![vec![0usize; k]; k];
        let mut n = 0;
        for (actual, predicted) in pairs {
            if actual < k && predicted < k {
                confusion[actual][predicted] += 1;
                n += 1;
            }
        }
        let correct: usize = (0..k).map(|i| confusion[i][i]).sum();
        let mut per_class = Vec::with_capacity(k);
        for (c, class) in CLASSES.iter().enumerate() {
            let tp = confusion[c][c] as f64;
            let support: usize = confusion[c].iter().sum();
            let predicted: usize = (0..k).map(|a| confusion[a][c]).sum();
            let precision = if predicted > 0 {
                tp / predicted as f64
            } else {
                0.0
            };
            let recall = if support > 0 {
                tp / support as f64
            } else {
                0.0
            };
            let f1 = if precision + recall > 0.0 {
                2.0 * precision * recall / (precision + recall)
            } else {
                0.0
            };
            per_class.push(ClassReport {
                class: format!("{class:?}"),
                support,
                precision,
                recall,
                f1,
            });
        }
        let present: Vec<&ClassReport> = per_class.iter().filter(|c| c.support > 0).collect();
        let macro_f1 = if present.is_empty() {
            0.0
        } else {
            present.iter().map(|c| c.f1).sum::<f64>() / present.len() as f64
        };
        Report {
            n,
            accuracy: if n > 0 {
                correct as f64 / n as f64
            } else {
                0.0
            },
            macro_f1,
            confusion,
            per_class,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Breakdown {
    pub model: Report,
    pub majority: Report,
    pub last_minute: Report,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Metrics {
    pub classes: Vec<String>,
    pub n_train: usize,
    pub n_test: usize,
    /// Class counts in the training set.
    pub train_distribution: Vec<usize>,
    pub majority_class: String,
    pub overall: Breakdown,
    pub by_role: BTreeMap<String, Breakdown>,
    pub by_phase: BTreeMap<String, Breakdown>,
    pub notes: Vec<String>,
}

impl Breakdown {
    /// The model has higher accuracy **and** macro-F1 than both baselines.
    pub fn beats_baselines(&self) -> bool {
        let m = &self.model;
        [&self.majority, &self.last_minute]
            .iter()
            .all(|b| m.accuracy > b.accuracy && m.macro_f1 > b.macro_f1)
    }
}

impl Metrics {
    /// Overall, the model beats both baselines on accuracy and macro-F1.
    pub fn beats_baselines(&self) -> bool {
        self.overall.beats_baselines()
    }
}

pub fn phase(t: u32) -> &'static str {
    match t {
        0..840 => "00-14",
        840..1500 => "14-25",
        _ => "25+",
    }
}

pub fn role_name(r: Option<Role>) -> String {
    r.map(|r| format!("{r:?}"))
        .unwrap_or_else(|| "Unknown".into())
}

/// The class seen most often.
pub fn majority(ys: impl IntoIterator<Item = usize>) -> usize {
    let mut counts = vec![0usize; CLASSES.len()];
    for y in ys {
        if let Some(c) = counts.get_mut(y) {
            *c += 1;
        }
    }
    crate::forest::argmax(&counts.iter().map(|c| *c as f32).collect::<Vec<_>>())
}

/// `predicted[i]` is the model's class for `test[i]`.
pub fn breakdown(test: &[&Sample], predicted: &[usize], majority_class: usize) -> Breakdown {
    let pairs = || test.iter().zip(predicted);
    Breakdown {
        model: Report::from_pairs(pairs().map(|(s, p)| (s.y, *p))),
        majority: Report::from_pairs(test.iter().map(|s| (s.y, majority_class))),
        last_minute: Report::from_pairs(
            test.iter().map(|s| (s.y, s.prev.unwrap_or(majority_class))),
        ),
    }
}

pub fn evaluate(
    train: &[&Sample],
    test: &[&Sample],
    predicted: &[usize],
    notes: Vec<String>,
) -> Metrics {
    let mut dist = vec![0usize; CLASSES.len()];
    for s in train {
        dist[s.y] += 1;
    }
    let maj = majority(train.iter().map(|s| s.y));
    let group = |key: &dyn Fn(&Sample) -> String| -> BTreeMap<String, Breakdown> {
        let mut groups: BTreeMap<String, (Vec<&Sample>, Vec<usize>)> = BTreeMap::new();
        for (s, p) in test.iter().zip(predicted) {
            let g = groups.entry(key(s)).or_default();
            g.0.push(s);
            g.1.push(*p);
        }
        groups
            .into_iter()
            .map(|(k, (s, p))| (k, breakdown(&s, &p, maj)))
            .collect()
    };
    Metrics {
        classes: CLASSES.iter().map(|c| format!("{c:?}")).collect(),
        n_train: train.len(),
        n_test: test.len(),
        train_distribution: dist,
        majority_class: format!("{:?}", CLASSES[maj]),
        overall: breakdown(test, predicted, maj),
        by_role: group(&|s| role_name(s.role)),
        by_phase: group(&|s| phase(s.t).to_string()),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_and_constant_predictions() {
        let perfect = Report::from_pairs([(0, 0), (1, 1), (2, 2), (2, 2)]);
        assert_eq!(perfect.accuracy, 1.0);
        assert_eq!(perfect.macro_f1, 1.0);
        assert_eq!(perfect.confusion[2][2], 2);

        let constant = Report::from_pairs([(0, 0), (0, 0), (1, 0), (2, 0)]);
        assert_eq!(constant.accuracy, 0.5);
        // F1(class 0) = 2 * 0.5 * 1 / 1.5 = 2/3; classes 1 and 2 are 0. Mean over 3 present classes.
        assert!((constant.macro_f1 - (2.0 / 3.0) / 3.0).abs() < 1e-9);
        assert_eq!(constant.confusion[1][0], 1);
    }

    #[test]
    fn phases() {
        assert_eq!(phase(0), "00-14");
        assert_eq!(phase(839), "00-14");
        assert_eq!(phase(840), "14-25");
        assert_eq!(phase(1500), "25+");
    }

    #[test]
    fn beating_baselines_needs_accuracy_and_f1_over_both() {
        let truth = [0, 0, 0, 1, 2, 2];
        let r = |pred: [usize; 6]| Report::from_pairs(truth.iter().copied().zip(pred));
        let good = r([0, 0, 0, 1, 2, 2]);
        let maj = r([0; 6]);
        let last = r([0, 0, 1, 1, 2, 0]);
        let b = Breakdown {
            model: good.clone(),
            majority: maj.clone(),
            last_minute: last.clone(),
        };
        assert!(b.beats_baselines());
        // Equal to a baseline isn't beating it.
        let tie = Breakdown {
            model: last.clone(),
            majority: maj.clone(),
            last_minute: last.clone(),
        };
        assert!(!tie.beats_baselines());
        // Worse than majority on accuracy.
        let worse = Breakdown {
            model: r([1, 1, 1, 1, 2, 2]),
            majority: maj,
            last_minute: r([1; 6]),
        };
        assert!(!worse.beats_baselines());
    }

    #[test]
    fn majority_class() {
        assert_eq!(majority([1, 1, 0, 2, 1]), 1);
    }
}
