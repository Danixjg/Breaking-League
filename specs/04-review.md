# 04 — Review agent

**Owns:** `crates/moments`.
**Goal:** find the key moments of a game and tag what went wrong with simple, testable rules. No ML here.

## API
```rust
pub struct ReviewConfig { /* all thresholds below, with defaults */ }
pub fn detect(timeline: &Timeline, record: &GameRecord, cfg: &ReviewConfig) -> Vec<Moment>;
pub fn for_player(moments: &[Moment], player: &PlayerId) -> Vec<&Moment>; // focus filter
```

## Moment triggers
A moment is created for:
- every **objective** event except Scuttle and TurretPlate (Dragon, Elder, Baron, Herald, Void Grubs, Atakhan, Tower, Inhibitor, Nexus),
- every **fight**: kills clustered within 15 s and 2,000 units, with ≥ 2 kills total,
- **solo deaths:** a death with no other kill within 10 s.

`window` = (t − 45, t + 15). Merge moments whose windows overlap and keep the larger trigger.

## Tags (each is one pure function + its tests)

| Code | Rule (defaults in `ReviewConfig`) |
|---|---|
| `DIED_BEFORE_OBJECTIVE` | A player died in the 60 s before their team lost an objective, and was still dead when it was taken. |
| `OUTNUMBERED_FIGHT` | Fight where the losing side had ≥ 2 fewer players within 2,500 units of the fight centre at its start. |
| `NO_SETUP_OBJECTIVE` | Objective lost where the losing team had 0 players within 3,000 units of the pit in the 30 s before. |
| `CROSS_MAP_TRADE` | Team lost an objective while taking a different one within 30 s (neutral tag: report the gold value of each side). |
| `THROW_AFTER_LEAD` | Team ahead by ≥ 2,000 gold loses a fight costing ≥ 1,500 gold swing. |
| `ISOLATED_DEATH` | Solo death more than 4,000 units from all teammates. |
| `LATE_ROTATION` | Player arrived (entered the 2,500-unit radius) after the fight's first kill. |

Distances use frame positions; if `position_age_s > 10`, skip the rule for that player (don't guess). Each tag fills `detail` with the numbers that triggered it ("Baron taken 18 s after jungler died, 3 of 5 alive").

## Quality bar
- Hand-label ~50 moments across 3 games (save as `.cache/fixtures/moments_labels.json`: game id, t, expected tags). The labels point into licensed games, so they stay local and the precision test is `#[ignore]`.
- `#[ignore]` test reports precision per tag. Target ≥ 0.8 precision overall; drop or fix any tag below 0.6.

## Tests (write first)
Build small synthetic `Timeline`s in test code (no data needed) for every trigger and every tag: one positive and one negative case each. Then fixture-based tests on real games.

## Optional (feature `llm-summary`, off by default)
`summarise(moments) -> String` with one LLM call per game, cached by game id in `.cache/summaries/`. The rest of the crate must not depend on it.
