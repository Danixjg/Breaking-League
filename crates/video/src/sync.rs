//! Game time ↔ video time.
//!
//! Recordings start before the game, and broadcasts include pauses and replays, so
//! one offset isn't enough. [`VideoSync`] is piecewise-linear between anchors the
//! user picks (`video seconds ↔ game seconds`). A flat segment (two anchors with the
//! same game time) is a pause: the video runs, the game clock doesn't.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Two video times closer than this are the same anchor (the newer one replaces it).
const SAME_VIDEO_TIME_S: f64 = 1e-3;

#[derive(Debug, Error, PartialEq)]
pub enum SyncError {
    #[error("no anchors yet: pick a moment you recognise (e.g. game start) first")]
    Empty,
    #[error("video time {0} must be a finite number of seconds, at least 0")]
    InvalidVideoTime(f64),
    #[error(
        "an anchor at video {video_s:.2} s / game {game_t} s would make game time run backwards"
    )]
    NotMonotonic { video_s: f64, game_t: u32 },
    #[error("there is no anchor number {0}")]
    NoSuchAnchor(usize),
}

/// `(video_s, game_t)` anchors, sorted by video time, game time never decreasing.
///
/// The invariant is checked on every change and when deserializing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(try_from = "RawSync")]
pub struct VideoSync {
    anchors: Vec<(f64, u32)>,
}

#[derive(Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
struct RawSync {
    anchors: Vec<(f64, u32)>,
}

impl TryFrom<RawSync> for VideoSync {
    type Error = SyncError;

    fn try_from(raw: RawSync) -> Result<Self, SyncError> {
        let mut sync = VideoSync::default();
        for (v, g) in raw.anchors {
            validate_video_time(v)?;
            if let Some(&(pv, pg)) = sync.anchors.last() {
                if v - pv < SAME_VIDEO_TIME_S || g < pg {
                    return Err(SyncError::NotMonotonic {
                        video_s: v,
                        game_t: g,
                    });
                }
            }
            sync.anchors.push((v, g));
        }
        Ok(sync)
    }
}

/// How far one anchor is from where the other anchors put it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Residual {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub index: usize,
    pub video_s: f64,
    pub game_t: u32,
    /// `video_s` minus the video time the other anchors predict for `game_t`.
    /// Large values mean a misclick, or a pause/replay between anchors.
    pub residual_s: f64,
}

/// One linear piece of the mapping, for evaluating `video → game` every frame in the
/// UI without a round trip: `game = g_ref + (video - v_ref) * slope` for
/// `v_from <= video < v_to` (`None` = unbounded).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Segment {
    pub v_from: Option<f64>,
    pub v_to: Option<f64>,
    pub v_ref: f64,
    pub g_ref: f64,
    /// Game seconds per video second (1 = real time, 0 = paused).
    pub slope: f64,
}

fn validate_video_time(v: f64) -> Result<(), SyncError> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err(SyncError::InvalidVideoTime(v))
    }
}

impl VideoSync {
    /// The anchors, sorted by video time.
    pub fn anchors(&self) -> &[(f64, u32)] {
        &self.anchors
    }

    /// Adds (or, at the same video time, replaces) an anchor. Returns its index.
    pub fn add_anchor(&mut self, video_s: f64, game_t: u32) -> Result<usize, SyncError> {
        validate_video_time(video_s)?;
        let mut next = self.anchors.clone();
        next.retain(|&(v, _)| (v - video_s).abs() >= SAME_VIDEO_TIME_S);
        let index = next.partition_point(|&(v, _)| v < video_s);
        let backwards = (index > 0 && next[index - 1].1 > game_t)
            || next.get(index).is_some_and(|&(_, g)| g < game_t);
        if backwards {
            return Err(SyncError::NotMonotonic { video_s, game_t });
        }
        next.insert(index, (video_s, game_t));
        self.anchors = next;
        Ok(index)
    }

    pub fn remove_anchor(&mut self, index: usize) -> Result<(f64, u32), SyncError> {
        if index < self.anchors.len() {
            Ok(self.anchors.remove(index))
        } else {
            Err(SyncError::NoSuchAnchor(index))
        }
    }

    /// Game second shown at `video_s`, rounded, 0 before the game starts.
    pub fn video_to_game(&self, video_s: f64) -> Result<u32, SyncError> {
        let g = self.video_to_game_f(video_s)?;
        // Clamped to the u32 range, so the cast can't truncate.
        Ok(g.round().clamp(0.0, f64::from(u32::MAX)) as u32)
    }

    /// Exact game time at `video_s`; negative before the game starts.
    pub fn video_to_game_f(&self, video_s: f64) -> Result<f64, SyncError> {
        let seg = self.segment_at(video_s)?;
        Ok(seg.g_ref + (video_s - seg.v_ref) * seg.slope)
    }

    /// Video time where game second `game_t` is shown. During a pause that's where
    /// the pause began.
    pub fn game_to_video(&self, game_t: u32) -> Result<f64, SyncError> {
        self.game_to_video_f(f64::from(game_t))
    }

    pub fn game_to_video_f(&self, game_t: f64) -> Result<f64, SyncError> {
        let (&(v0, g0), &(vn, gn)) = match (self.anchors.first(), self.anchors.last()) {
            (Some(first), Some(last)) => (first, last),
            _ => return Err(SyncError::Empty),
        };
        let (g0, gn) = (f64::from(g0), f64::from(gn));
        if game_t < g0 {
            return Ok(v0 + (game_t - g0) / self.edge_slope(true));
        }
        if game_t > gn {
            return Ok(vn + (game_t - gn) / self.edge_slope(false));
        }
        for w in self.anchors.windows(2) {
            let ((va, ga), (vb, gb)) = (w[0], w[1]);
            let (ga, gb) = (f64::from(ga), f64::from(gb));
            if game_t <= gb {
                if gb == ga {
                    return Ok(va);
                }
                return Ok(va + (game_t - ga) * (vb - va) / (gb - ga));
            }
        }
        // game_t == g0 == gn with a single anchor.
        Ok(v0)
    }

    /// Per anchor: how far it is from where all the other anchors put it
    /// (leave-one-out). Empty with fewer than two anchors.
    pub fn residuals(&self) -> Vec<Residual> {
        if self.anchors.len() < 2 {
            return Vec::new();
        }
        self.anchors
            .iter()
            .enumerate()
            .filter_map(|(index, &(video_s, game_t))| {
                let mut others = self.clone();
                others.anchors.remove(index);
                let predicted = others.game_to_video(game_t).ok()?;
                Some(Residual {
                    index,
                    video_s,
                    game_t,
                    residual_s: video_s - predicted,
                })
            })
            .collect()
    }

    /// The whole mapping as linear pieces covering every video time, in order.
    pub fn segments(&self) -> Vec<Segment> {
        let Some(&(v0, g0)) = self.anchors.first() else {
            return Vec::new();
        };
        let mut out = vec![Segment {
            v_from: None,
            v_to: Some(v0),
            v_ref: v0,
            g_ref: f64::from(g0),
            slope: self.edge_slope(true),
        }];
        for w in self.anchors.windows(2) {
            let ((va, ga), (vb, gb)) = (w[0], w[1]);
            out.push(Segment {
                v_from: Some(va),
                v_to: Some(vb),
                v_ref: va,
                g_ref: f64::from(ga),
                slope: (f64::from(gb) - f64::from(ga)) / (vb - va),
            });
        }
        if let Some(&(vn, gn)) = self.anchors.last() {
            out.push(Segment {
                v_from: Some(vn),
                v_to: None,
                v_ref: vn,
                g_ref: f64::from(gn),
                slope: self.edge_slope(false),
            });
        }
        out
    }

    fn segment_at(&self, video_s: f64) -> Result<Segment, SyncError> {
        let segs = self.segments();
        segs.iter()
            .find(|s| s.v_from.is_none_or(|a| video_s >= a) && s.v_to.is_none_or(|b| video_s < b))
            .or(segs.last())
            .cloned()
            .ok_or(SyncError::Empty)
    }

    /// Slope used beyond the first (`start`) or last anchor: the nearest segment that
    /// isn't a pause, or real time (1) if there is none.
    fn edge_slope(&self, start: bool) -> f64 {
        let slopes = self.anchors.windows(2).map(|w| {
            let ((va, ga), (vb, gb)) = (w[0], w[1]);
            (f64::from(gb) - f64::from(ga)) / (vb - va)
        });
        let found = if start {
            {
                let mut s = slopes;
                s.find(|s| *s > 0.0)
            }
        } else {
            slopes.rev().find(|s| *s > 0.0)
        };
        found.unwrap_or(1.0)
    }
}
