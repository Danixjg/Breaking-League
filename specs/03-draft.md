# 03 — Draft agent

**Owns:** `crates/draft-engine` and `crates/itemization`.
**Goal:** one scoring core and three views: bans, picks, and pick order/swaps. Live (via App/LCU) or sandbox.

## Draft formats (both must work)
- `RankedSolo` (default, for everyday players): 10 bans in the ban phase (5 per team, revealed together), then picks **B1, R1 R2, B2 B3, R3 R4, B4 B5, R5**. Roles are assigned before champ select; each player has a fixed pick slot. Teammates can **trade** champions after picks if both own them.
- `Tournament` (pro): bans B R B R B R, picks B R R B B R, bans R B R B, picks R B B R.
- A `locked: HashSet<ChampionId>` input is empty by default. Champions in it can't be banned or picked by either team. A `Series` fills it for Fearless (below).

## Series and Fearless
`Series { format, best_of, fearless, games }` (`src/series.rs`) is plain data like `DraftState`: the App's sandbox keeps one and asks it for each game's starting state. Its fields are private (read them with `format()`, `best_of()`, `fearless()`, `games()`), and deserialising checks them like `Series::new`, so every series obeys the rules below.
- `best_of` is 1, 3 or 5. The series is over when a team has won the majority of games (results are optional) or every game was played.
- `Fearless::Hard` (the 2025–26 pro rule): every champion **picked** in an earlier game is in the next game's `locked`, for both teams. Bans don't carry over. `Fearless::Off`: every game starts empty.
- `next_game(our_side)` → the next game's empty `DraftState` with `locked` filled. `finish_game(&draft, we_won)` records a complete draft of the series' format. `reopen_last_game()` takes the last game back (the sandbox's undo on an empty game, or on the deciding game once the series is over). When a game decides the series, the sandbox keeps its draft on screen rather than opening an empty next game; resetting a decided series ends it.
- `used()` lists the champions played so far with their game and whether we picked them, for the UI.
- Suggestions need nothing new: `suggest_bans`/`suggest_picks` already skip `locked`. The model still trains on game 1 only, so Fearless doesn't skew its statistics.

## API
```rust
pub struct PlayerSlot { pub pick_slot: u8, pub role: Role, pub pool: Option<Vec<ChampionId>> }
pub struct DraftState { pub format: DraftFormat, pub our_side: Side,
                        pub actions: Vec<DraftAction>, pub locked: HashSet<ChampionId>,
                        pub our_players: Vec<PlayerSlot> }
pub struct Evidence { pub kind: EvidenceKind, pub value: f32, pub sample: u32 }
pub enum EvidenceKind { Presence, WinRate, RoleShare, ResponseTo(ChampionId), Flex }
pub struct Suggestion { pub champion: ChampionId, pub score: f32, pub evidence: Vec<Evidence> }
pub struct PickPlan { pub assignments: Vec<(u8 /*slot*/, ChampionId)>,
                      pub trades: Vec<(u8, u8)>, pub rationale: Vec<Evidence> }

pub struct DraftModel { /* serializable */ }
impl DraftModel {
    pub fn train(games: &[GameRecord], champions: &Champions) -> Self; // skip test split + invalid
    pub fn suggest_bans(&self, s: &DraftState, n: usize) -> Vec<Suggestion>;
    pub fn suggest_picks(&self, s: &DraftState, role: Option<Role>, n: usize) -> Vec<Suggestion>;
    pub fn plan_pick_order(&self, s: &DraftState) -> PickPlan;
}
```
Every `Suggestion` carries evidence with sample sizes. The UI shows evidence, not just scores.

## Scoring core (v1; tune against the metric, keep it explainable)
Train on **game 1 of each valid series** (Fearless-free), excluding the test split.
- `presence(c)` = (picks + bans of c) / games.
- `win(c)` = smoothed win rate: (wins + 5·0.5) / (picks + 5).
- `role_share(c, r)` from inferred roles (`Participant.role`). `flex(c)` = number of roles with share ≥ 0.2.
- `response(c | x)` = lift of c being picked/banned after x was picked by the opponent. Weight by sample; ignore pairs with fewer than 5 samples.
- **Value for our team:** `v(c) = a·presence + b·(win−0.5) + c·Σ response(c | enemy picks) + d·role_fit(open roles)`, zero if c is picked, banned or locked.
- **Bans:** maximise the enemy's `v` (score from their side), minus a penalty if it's in our own players' pools.
- **Picks:** our `v`, filtered to `role` and the player's `pool` if given.
- **Pick order:** for each open slot in pick sequence, estimate `p_taken(c)` = probability the enemy picks/bans c before our next turn (use the enemy's `v` rank). Greedy/beam search (width 8) over assignments maximising Σ v − risk. Rules: lock contested champions first; delay flex champions to hide intent; in `RankedSolo`, allow a teammate in an earlier slot to lock a champion for a later teammate and record a `trade` (only if both slots' players have it in their pool or pool is `None`).
- Start with a = 1, b = 0.5, c = 0.3, d = 1. Fit weights by grid search on train only.

## Metrics (CI, `#[ignore]`, on held-out series, game 1 only)
- **Ban top-5 hit:** for each real ban, is it in `suggest_bans(state_before, 5)` for that side?
- **Pick top-5 hit:** same for picks, with `role` = the picker's inferred role.
- Compare to a baseline of "global presence ranking". Must beat it. Report both in the PR and in `.cache/metrics/draft.json`.

## Tests (write first)
- Format sequences: given N actions, `next_turn()` returns the right side/kind for both formats.
- Never suggests a picked, banned or locked champion.
- Role filter: suggestions for `Role::Jungle` have jungle `role_share` > 0.
- Pick order: in a constructed scenario where champion A is highly contested and B is a flex pick, A is locked before B.
- Trade: in `RankedSolo`, if the slot-5 player's best champion is contested at slot 2, plan assigns it to slot 2 and records trade (2, 5).
- Model round-trips through serde; `train` is deterministic.

## Sandbox (requirement: "test different scenarios")
`DraftState` is plain data. Expose `apply(&mut self, action)` and `undo()` so the App can let users try what-ifs. No hidden state in the engine.

## Itemization (`crates/itemization`)
Recommend items for a champion that adapt to the **enemy composition** and the **lane opponent**. Same principle as the draft engine: statistics with evidence, no black box.

### Composition features (pure functions, unit-tested)
- `damage_profile(enemy: &[ChampionId]) -> DamageProfile { magic_threats, physical_threats, utility }`. Source: a hand-tagged table in `itemization/data/damage.toml` (champion → magic | physical | mixed | utility). Data Dragon tags (Mage, Marksman…) seed it; a human reviews it. Keep it versioned with the patch.
- Other flags from the same table: `healing_heavy` (≥ 2 champions with sustain), `crit_carry` (enemy marksman), `tank_count`.
- Buckets: `MagicHeavy` (≥ 2 magic threats), `PhysicalHeavy` (≥ 3 physical threats), `Mixed`.

### Model
Train on every valid game (Fearless doesn't affect items), excluding the test split:
- For each champion (and role), count completed items in `final_items`, overall and per composition bucket and flag.
- `lift(item | bucket) = rate_in_bucket / overall_rate`, with a minimum sample of 20 games per bucket (below that, fall back to overall and say so).
- Order: median purchase time from `ItemPurchased` events → build path (boots, then core items in order).
- Lane-opponent view: rates when the opponent in the same role is a specific champion (min 10 games), else the opponent's damage type.

### API
```rust
pub struct ItemPick { pub item: ItemId, pub rate: f32, pub overall_rate: f32, pub sample: u32,
                      pub median_t: Option<u32>, pub reason: ItemReason }
pub enum ItemReason { Core, VsMagicHeavy, VsPhysicalHeavy, VsHealing, VsCrit, VsLaneOpponent(ChampionId) }
pub struct BuildPlan { pub champion: ChampionId, pub role: Role, pub profile: DamageProfile,
                       pub boots: ItemPick, pub core: Vec<ItemPick>, pub situational: Vec<ItemPick>,
                       pub pro_example: Option<(GameRef, PlayerId, Vec<(u32, ItemId)>)> }
pub struct ItemModel { /* serializable */ }
impl ItemModel {
    pub fn train(games: &[GameRecord], timelines: &dyn Fn(&GameRef) -> Option<Timeline>, champions: &Champions) -> Self;
    pub fn plan(&self, me: &ChampionId, role: Role, enemy: &[ChampionId], lane_opponent: Option<&ChampionId>) -> BuildPlan;
}
```
- Works with a **partial** enemy team during champ select (the Draft screen shows "your build so far" and updates as picks lock).
- `pro_example`: a held-in game where a pro played this champion into the most similar enemy comp (Jaccard on champions, then damage profile), with their real item timings.

### Metrics (held-out series)
- **Core top-4 hit:** share of each player's real completed items that appear in `plan(...).core ∪ situational`.
- Compare against the champion's overall top items (ignoring composition). The comp-aware plan must beat it.

### Tests (write first)
- `damage_profile` buckets on hand-made comps (e.g. Syndra + Gwen + Lucian + Xin Zhao + Milio → `MagicHeavy`).
- With a synthetic dataset where item X appears only vs magic-heavy comps, `plan` recommends X vs magic-heavy and not vs physical-heavy.
- Minimum-sample fallback triggers below 20 games and marks the reason.
- Partial enemy team (2 of 5) still returns a plan; adding a magic carry changes the boots when the data says so.
- Model round-trips; training is deterministic.
