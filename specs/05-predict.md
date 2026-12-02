# 05 — Predict agent

**Owns:** `crates/predict`.
**Goal:** given the game state at minute *t*, predict what a player does in the next 60 s (`MacroAction`), plus a target point to draw on the minimap. Framing in the UI: **"what pros did here"**, not "the correct move".

## Labels (the most important part; get these right before modelling)
For each player and each frame `t` (from 2:00 until the end − 60 s), look at `(t, t + 60]` and pick the **first** rule that matches:

| Label | Rule |
|---|---|
| `Objective` | Player's team takes an objective (not Scuttle/plate) and the player is within 3,000 units of it at the time, or the player gets the last hit. |
| `Fight` | Player gets a kill, death or assist. |
| `Rotate` | Player's mean position in the last 20 s of the window is in a different map zone from the start, and it isn't their base. |
| `Vision` | `vision_score` increases by ≥ 1.5 and none of the above. |
| `Poke` | `damage_dealt` to champions increases by ≥ 300 with no kill/death/assist. Verify `damageDealtTargets` lets you separate champion damage; if not, drop `Poke` and document it. |
| `Farm` | Otherwise, if CS increased by ≥ 4. |
| (drop) | No match: exclude the sample. |

Zones: base, top/mid/bot lane, top/bot river, four jungle quadrants. Define polygons in `zones.rs` from `map.bounds`; unit-test the polygons on known spots (fountains, pits).

**Target point** (for drawing): Objective → pit centre; Fight → the event location; Rotate → mean position at the end of the window; Farm/Vision/Poke → current lane or zone centroid.

## Features (per player, per frame)
Game time; role (one-hot); level, xp, net worth and CS diff vs lane opponent; alive and respawn time; zone (one-hot) and distance to each pit; team gold diff; allies/enemies alive; allies/enemies within 3,000 units; seconds until next Dragon/Baron/Herald-or-Grubs spawn; objectives taken so far by each team; whether the player died in the last 60 s. Everything from `Frame` + `Timeline.events` up to `t` only (**no peeking past t**; write a test that fails if a feature reads from the future).

## Model
- Pure Rust: `smartcore` random forest or `linfa` gradient boosting. Train on valid sessions, excluding the test split. Save to `.cache/models/predict.bin` (serde/bincode). Never commit.
- Fallback only if the pure-Rust model underperforms by a wide margin: train LightGBM offline in `tools/train/` (Python), export ONNX, infer with `ort`. Discuss in a PR before switching.

## API
```rust
pub struct Predictor { /* loaded model + zone geometry */ }
impl Predictor {
    pub fn load(path: &Path) -> Result<Self, PredictError>;
    pub fn predict(&self, tl: &Timeline, rec: &GameRecord, player: &PlayerId, t: u32) -> Prediction;
    pub fn actual(&self, tl: &Timeline, rec: &GameRecord, player: &PlayerId, t: u32) -> Option<(MacroAction, Option<Vec2>)>;
}
```
The App draws both arrows: predicted (dashed) vs actual (solid).

## Metrics (held-out series, `.cache/metrics/predict.json`)
- Accuracy and macro-F1 over labels; per-label confusion matrix.
- Baselines: majority class, and "same as last minute's label". **Must beat both.**
- Report results by role and by game phase (0–14 min, 14–25, 25+).

## Tests (write first)
- Each label rule on a synthetic timeline (positive and negative).
- No-future-leak test (mutating frames after `t` doesn't change features at `t`).
- Zone polygons cover the whole map without overlap (sample a grid of points).
- Training is deterministic with a fixed seed; model round-trips.
