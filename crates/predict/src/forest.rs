//! A small, deterministic random forest classifier with class probabilities.
//!
//! Why not `smartcore`: its `RandomForestClassifier` (0.7) only returns hard
//! votes, and its per-tree `predict_proba` is one-hot, while `Prediction.probs`
//! needs real probabilities. This is a standard Breiman forest: bootstrap rows,
//! `sqrt(features)` candidates per split, Gini impurity, leaves store class
//! distributions. Features are pre-binned into ≤ 64 quantile bins, so a split
//! search is a histogram scan. Same data + same seed ⇒ identical model, even
//! when trees are fitted on several threads.

use serde::{Deserialize, Serialize};

/// SplitMix64: tiny, fast, good enough for bootstrap sampling. Deterministic.
#[derive(Clone, Debug)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        SplitMix64(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, n)`.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next_u64() >> 11) as f64 / (1u64 << 53) as f64 * n as f64) as usize % n.max(1)
    }

    /// Uniform in `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassWeight {
    /// Every sample counts once.
    Uniform,
    /// `n / (k * n_c)`: every class weighs the same in total.
    Balanced,
    /// Square root of `Balanced`: halfway between the two.
    SqrtBalanced,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ForestParams {
    pub n_trees: usize,
    pub max_depth: usize,
    pub min_samples_leaf: usize,
    /// Candidate features per split; `None` = `sqrt(n_features)`.
    pub mtry: Option<usize>,
    /// Bins per feature, at most 255.
    pub n_bins: usize,
    pub class_weight: ClassWeight,
    pub seed: u64,
    /// Worker threads for fitting (doesn't change the result).
    pub threads: usize,
}

impl Default for ForestParams {
    fn default() -> Self {
        ForestParams {
            n_trees: 100,
            max_depth: 14,
            min_samples_leaf: 20,
            mtry: None,
            n_bins: 64,
            class_weight: ClassWeight::SqrtBalanced,
            seed: 0x00B1_EA6E,
            threads: 8,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ForestError {
    #[error("{0} rows but {1} labels")]
    LenMismatch(usize, usize),
    #[error("no training samples")]
    Empty,
    #[error("row {0} has {1} features, expected {2}")]
    Ragged(usize, usize, usize),
    #[error("label {0} is out of range for {1} classes")]
    BadLabel(usize, usize),
    #[error("feature {0} of row {1} is not finite")]
    NotFinite(usize, usize),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum Node {
    /// `x[feature] <= threshold` goes to `left`.
    Split {
        feature: u16,
        threshold: f32,
        left: u32,
        right: u32,
    },
    Leaf {
        probs: Vec<f32>,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn leaf<'a>(&'a self, x: &[f32]) -> Option<&'a [f32]> {
        let mut i = 0usize;
        loop {
            match self.nodes.get(i)? {
                Node::Leaf { probs } => return Some(probs),
                Node::Split {
                    feature,
                    threshold,
                    left,
                    right,
                } => {
                    let v = x.get(usize::from(*feature)).copied().unwrap_or(0.0);
                    i = if v <= *threshold { *left } else { *right } as usize;
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Forest {
    pub n_features: usize,
    pub n_classes: usize,
    pub params: ForestParams,
    trees: Vec<Tree>,
}

/// Column-major binned features.
struct Binned {
    cols: Vec<Vec<u8>>,
    edges: Vec<Vec<f32>>,
}

fn bin_features(x: &[Vec<f32>], n_features: usize, n_bins: usize) -> Binned {
    let n = x.len();
    let n_bins = n_bins.clamp(2, 255);
    let stride = (n / 200_000).max(1);
    let mut cols = Vec::with_capacity(n_features);
    let mut edges = Vec::with_capacity(n_features);
    for f in 0..n_features {
        let mut vals: Vec<f32> = x.iter().step_by(stride).map(|r| r[f]).collect();
        vals.sort_by(f32::total_cmp);
        vals.dedup();
        let e: Vec<f32> = if vals.len() <= n_bins {
            // One bin per distinct value; the last edge is unnecessary.
            vals.iter()
                .take(vals.len().saturating_sub(1))
                .copied()
                .collect()
        } else {
            let mut e: Vec<f32> = (1..n_bins)
                .map(|q| vals[q * (vals.len() - 1) / n_bins])
                .collect();
            e.dedup();
            e
        };
        let col = x
            .iter()
            .map(|r| e.partition_point(|edge| *edge < r[f]) as u8)
            .collect();
        cols.push(col);
        edges.push(e);
    }
    Binned { cols, edges }
}

struct Ctx<'a> {
    binned: &'a Binned,
    y: &'a [usize],
    class_w: &'a [f64],
    n_classes: usize,
    params: &'a ForestParams,
    mtry: usize,
}

fn gini(counts: &[f64], total: f64) -> f64 {
    if total <= 0.0 {
        return 0.0;
    }
    1.0 - counts.iter().map(|c| (c / total).powi(2)).sum::<f64>()
}

fn fit_tree(ctx: &Ctx, seed: u64) -> Tree {
    let n = ctx.y.len();
    let mut rng = SplitMix64::new(seed);
    let mut mult = vec![0u32; n];
    for _ in 0..n {
        mult[rng.below(n)] += 1;
    }
    let rows: Vec<u32> = (0..n as u32).filter(|i| mult[*i as usize] > 0).collect();
    let n_features = ctx.binned.cols.len();
    let k = ctx.n_classes;
    let mut nodes: Vec<Node> = Vec::new();
    // (rows, depth, node slot)
    let mut stack: Vec<(Vec<u32>, usize, usize)> = vec![(rows, 0, 0)];
    nodes.push(Node::Leaf { probs: vec![] });
    let mut feats: Vec<usize> = (0..n_features).collect();
    let mut hist_w = vec![0f64; 256 * k];
    let mut hist_n = vec![0u64; 256];

    while let Some((rows, depth, slot)) = stack.pop() {
        let mut counts = vec![0f64; k];
        let mut count_n = 0u64;
        for &r in &rows {
            let r = r as usize;
            let m = f64::from(mult[r]);
            counts[ctx.y[r]] += m * ctx.class_w[ctx.y[r]];
            count_n += u64::from(mult[r]);
        }
        let total: f64 = counts.iter().sum();
        let leaf = |counts: &[f64]| Node::Leaf {
            probs: counts
                .iter()
                .map(|c| if total > 0.0 { (c / total) as f32 } else { 0.0 })
                .collect(),
        };
        let min_leaf = ctx.params.min_samples_leaf.max(1) as u64;
        let pure = counts.iter().filter(|c| **c > 0.0).count() <= 1;
        if depth >= ctx.params.max_depth || count_n < 2 * min_leaf || pure {
            nodes[slot] = leaf(&counts);
            continue;
        }
        let parent_gini = gini(&counts, total);

        // Pick mtry candidate features (partial Fisher-Yates).
        for i in 0..ctx.mtry.min(n_features) {
            let j = i + rng.below(n_features - i);
            feats.swap(i, j);
        }
        let mut best: Option<(f64, usize, usize)> = None; // (gain, feature, bin)
        for &f in feats.iter().take(ctx.mtry.min(n_features)) {
            let n_bins = ctx.binned.edges[f].len() + 1;
            if n_bins < 2 {
                continue;
            }
            hist_w[..n_bins * k].iter_mut().for_each(|v| *v = 0.0);
            hist_n[..n_bins].iter_mut().for_each(|v| *v = 0);
            let col = &ctx.binned.cols[f];
            for &r in &rows {
                let r = r as usize;
                let b = usize::from(col[r]);
                let m = mult[r];
                hist_w[b * k + ctx.y[r]] += f64::from(m) * ctx.class_w[ctx.y[r]];
                hist_n[b] += u64::from(m);
            }
            let mut left = vec![0f64; k];
            let mut left_n = 0u64;
            for b in 0..n_bins - 1 {
                for c in 0..k {
                    left[c] += hist_w[b * k + c];
                }
                left_n += hist_n[b];
                let right_n = count_n - left_n;
                if left_n < min_leaf || right_n < min_leaf {
                    continue;
                }
                let lt: f64 = left.iter().sum();
                let rt = total - lt;
                let right: Vec<f64> = (0..k).map(|c| counts[c] - left[c]).collect();
                let gain =
                    parent_gini - (lt / total) * gini(&left, lt) - (rt / total) * gini(&right, rt);
                if gain > 1e-9 && best.is_none_or(|(g, _, _)| gain > g) {
                    best = Some((gain, f, b));
                }
            }
        }
        let Some((_, f, b)) = best else {
            nodes[slot] = leaf(&counts);
            continue;
        };
        let col = &ctx.binned.cols[f];
        let (l, r): (Vec<u32>, Vec<u32>) = rows
            .iter()
            .partition(|&&i| usize::from(col[i as usize]) <= b);
        let li = nodes.len();
        nodes.push(Node::Leaf { probs: vec![] });
        let ri = nodes.len();
        nodes.push(Node::Leaf { probs: vec![] });
        nodes[slot] = Node::Split {
            feature: f as u16,
            threshold: ctx.binned.edges[f][b],
            left: li as u32,
            right: ri as u32,
        };
        stack.push((r, depth + 1, ri));
        stack.push((l, depth + 1, li));
    }
    Tree { nodes }
}

impl Forest {
    /// Fit on rows `x` (all the same length) with labels `y` in `0..n_classes`.
    pub fn fit(
        x: &[Vec<f32>],
        y: &[usize],
        n_classes: usize,
        params: &ForestParams,
    ) -> Result<Forest, ForestError> {
        let n_features = x.first().map(Vec::len).ok_or(ForestError::Empty)?;
        if y.len() != x.len() {
            return Err(ForestError::LenMismatch(x.len(), y.len()));
        }
        for (i, row) in x.iter().enumerate() {
            if row.len() != n_features {
                return Err(ForestError::Ragged(i, row.len(), n_features));
            }
            if let Some(f) = row.iter().position(|v| !v.is_finite()) {
                return Err(ForestError::NotFinite(f, i));
            }
        }
        if let Some(bad) = y.iter().find(|c| **c >= n_classes) {
            return Err(ForestError::BadLabel(*bad, n_classes));
        }
        let mut per_class = vec![0usize; n_classes];
        for c in y {
            per_class[*c] += 1;
        }
        let n = y.len() as f64;
        let class_w: Vec<f64> = per_class
            .iter()
            .map(|nc| {
                let balanced = if *nc == 0 {
                    0.0
                } else {
                    n / (n_classes as f64 * *nc as f64)
                };
                match params.class_weight {
                    ClassWeight::Uniform => 1.0,
                    ClassWeight::Balanced => balanced,
                    ClassWeight::SqrtBalanced => balanced.sqrt(),
                }
            })
            .collect();
        let binned = bin_features(x, n_features, params.n_bins);
        let mtry = params
            .mtry
            .unwrap_or(((n_features as f64).sqrt().round() as usize).max(1));
        let ctx = Ctx {
            binned: &binned,
            y,
            class_w: &class_w,
            n_classes,
            params,
            mtry,
        };
        let seeds: Vec<u64> = (0..params.n_trees as u64)
            .map(|i| {
                SplitMix64::new(params.seed ^ i.wrapping_mul(0x9E37_79B9_7F4A_7C15)).next_u64()
            })
            .collect();
        let threads = params.threads.clamp(1, 64);
        let chunk = seeds.len().div_ceil(threads).max(1);
        let mut trees: Vec<Tree> = Vec::with_capacity(seeds.len());
        std::thread::scope(|s| {
            let handles: Vec<_> = seeds
                .chunks(chunk)
                .map(|c| {
                    let ctx = &ctx;
                    s.spawn(move || {
                        c.iter()
                            .map(|seed| fit_tree(ctx, *seed))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for h in handles {
                // A panicking worker would be a bug; skip its trees rather than abort.
                if let Ok(t) = h.join() {
                    trees.extend(t);
                }
            }
        });
        Ok(Forest {
            n_features,
            n_classes,
            params: params.clone(),
            trees,
        })
    }

    /// Mean of the leaf class distributions over all trees.
    pub fn predict_proba(&self, x: &[f32]) -> Vec<f32> {
        let mut out = vec![0f32; self.n_classes];
        let mut used = 0usize;
        for t in &self.trees {
            if let Some(p) = t.leaf(x) {
                for (o, v) in out.iter_mut().zip(p) {
                    *o += v;
                }
                used += 1;
            }
        }
        if used > 0 {
            out.iter_mut().for_each(|o| *o /= used as f32);
        }
        out
    }

    pub fn predict(&self, x: &[f32]) -> usize {
        argmax(&self.predict_proba(x))
    }

    pub fn n_trees(&self) -> usize {
        self.trees.len()
    }
}

pub fn argmax(v: &[f32]) -> usize {
    v.iter()
        .enumerate()
        .fold((0, f32::NEG_INFINITY), |(bi, bv), (i, x)| {
            if *x > bv {
                (i, *x)
            } else {
                (bi, bv)
            }
        })
        .0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two noisy blobs plus a third class on a stripe; feature 2 is noise.
    fn toy(n: usize, seed: u64) -> (Vec<Vec<f32>>, Vec<usize>) {
        let mut rng = SplitMix64::new(seed);
        let mut x = Vec::new();
        let mut y = Vec::new();
        for _ in 0..n {
            let a = rng.next_f32();
            let b = rng.next_f32();
            let c = if a > 0.8 {
                2
            } else if a + 0.2 * (b - 0.5) > 0.4 {
                1
            } else {
                0
            };
            x.push(vec![a, b, rng.next_f32()]);
            y.push(c);
        }
        (x, y)
    }

    fn small() -> ForestParams {
        ForestParams {
            n_trees: 20,
            min_samples_leaf: 2,
            threads: 3,
            ..ForestParams::default()
        }
    }

    #[test]
    fn learns_a_simple_rule() {
        let (x, y) = toy(3000, 1);
        let f = Forest::fit(&x, &y, 3, &small()).unwrap();
        let (tx, ty) = toy(1000, 2);
        let acc = tx
            .iter()
            .zip(&ty)
            .filter(|(r, c)| f.predict(r) == **c)
            .count() as f32
            / 1000.0;
        assert!(acc > 0.93, "accuracy {acc}");
        let p = f.predict_proba(&[0.95, 0.5, 0.5]);
        assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        assert_eq!(argmax(&p), 2);
    }

    #[test]
    fn deterministic_with_a_fixed_seed_regardless_of_threads() {
        let (x, y) = toy(1500, 3);
        let a = Forest::fit(&x, &y, 3, &small()).unwrap();
        let b = Forest::fit(
            &x,
            &y,
            3,
            &ForestParams {
                threads: 1,
                ..small()
            },
        )
        .unwrap();
        assert_eq!(a.trees, b.trees);
        let c = Forest::fit(&x, &y, 3, &ForestParams { seed: 7, ..small() }).unwrap();
        assert_ne!(a.trees, c.trees);
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            Forest::fit(&[], &[], 2, &small()).err(),
            Some(ForestError::Empty)
        );
        assert_eq!(
            Forest::fit(&[vec![1.0], vec![1.0, 2.0]], &[0, 1], 2, &small()).err(),
            Some(ForestError::Ragged(1, 2, 1))
        );
        assert_eq!(
            Forest::fit(&[vec![f32::NAN]], &[0], 2, &small()).err(),
            Some(ForestError::NotFinite(0, 0))
        );
        assert_eq!(
            Forest::fit(&[vec![1.0]], &[5], 2, &small()).err(),
            Some(ForestError::BadLabel(5, 2))
        );
    }

    #[test]
    fn balanced_weights_raise_minority_probability() {
        // 95% class 0 regardless of x; class 1 slightly more likely when x > 0.5.
        let mut rng = SplitMix64::new(9);
        let mut x = Vec::new();
        let mut y = Vec::new();
        for _ in 0..4000 {
            let a = rng.next_f32();
            let p1 = if a > 0.5 { 0.08 } else { 0.02 };
            y.push(usize::from(rng.next_f32() < p1));
            x.push(vec![a]);
        }
        let uni = Forest::fit(
            &x,
            &y,
            2,
            &ForestParams {
                class_weight: ClassWeight::Uniform,
                ..small()
            },
        )
        .unwrap();
        let bal = Forest::fit(
            &x,
            &y,
            2,
            &ForestParams {
                class_weight: ClassWeight::Balanced,
                ..small()
            },
        )
        .unwrap();
        assert!(bal.predict_proba(&[0.9])[1] > uni.predict_proba(&[0.9])[1]);
    }
}
