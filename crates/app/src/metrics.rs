//! Headline numbers from the training metrics (`<cache>/metrics/*.json`, written
//! by each `train` binary): one or two lines per model for Settings and the demo's
//! metrics slide. Read leniently from JSON: a missing or changed field drops
//! its line instead of failing.

use serde_json::Value;
use std::path::Path;

/// Metrics files, relative to the cache dir, by model name.
pub const DRAFT_METRICS_FILE: &str = "metrics/draft.json";
pub const ITEMS_METRICS_FILE: &str = "metrics/items.json";
pub const PREDICT_METRICS_FILE: &str = "metrics/predict.json";

/// `1234567` → `"1,234,567"`.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn pct(x: f64) -> String {
    format!("{:.1}%", x * 100.0)
}

fn ratio(v: &Value, hits: &str, total: &str) -> Option<f64> {
    let h = v.get(hits)?.as_f64()?;
    let t = v.get(total)?.as_f64()?;
    (t > 0.0).then(|| h / t)
}

fn hit_rate(v: &Value, key: &str) -> Option<f64> {
    ratio(v.get(key)?, "hits", "total")
}

/// Draft: how often the real ban/pick was in the top 5, against popularity.
pub fn draft_lines(m: &Value) -> Vec<String> {
    let Some(test) = m.get("test") else {
        return vec![];
    };
    let k = test.get("k").and_then(Value::as_u64).unwrap_or(5);
    let games = test.get("games").and_then(Value::as_u64).unwrap_or(0);
    let mut out = Vec::new();
    if let (Some(model), Some(base)) = (
        hit_rate(test, "pick_model"),
        hit_rate(test, "pick_baseline"),
    ) {
        let by_role = hit_rate(test, "pick_baseline_role")
            .map(|r| format!(", by role {}", pct(r)))
            .unwrap_or_default();
        out.push(format!(
            "Picks: the real pick is in the top {k} {} of the time (popularity {}{by_role}), {} test games",
            pct(model),
            pct(base),
            thousands(games)
        ));
    }
    if let (Some(model), Some(base)) = (hit_rate(test, "ban_model"), hit_rate(test, "ban_baseline"))
    {
        out.push(format!(
            "Bans: in the top {k} {} of the time (popularity {})",
            pct(model),
            pct(base)
        ));
    }
    out
}

/// Items: share of bought items the recommended build predicts.
pub fn items_lines(m: &Value) -> Vec<String> {
    let Some(test) = m.get("test") else {
        return vec![];
    };
    let mut out = Vec::new();
    if let (Some(model), Some(base)) = (
        ratio(test, "model_hits", "items"),
        ratio(test, "baseline_hits", "items"),
    ) {
        let players = test.get("players").and_then(Value::as_u64).unwrap_or(0);
        out.push(format!(
            "Items: {} of the items players bought were in the build (most-bought baseline {}), {} test players",
            pct(model),
            pct(base),
            thousands(players)
        ));
    }
    if let Some(boots) = ratio(test, "boots_hits", "boots_total") {
        out.push(format!("Boots: right {} of the time", pct(boots)));
    }
    out
}

/// Predict: next-action accuracy against the majority and "same as last
/// minute" baselines.
pub fn predict_lines(m: &Value) -> Vec<String> {
    let Some(overall) = m.get("overall") else {
        return vec![];
    };
    let acc = |k: &str| overall.get(k)?.get("accuracy")?.as_f64();
    let Some(model) = acc("model") else {
        return vec![];
    };
    let f1 = overall
        .get("model")
        .and_then(|v| v.get("macro_f1"))
        .and_then(Value::as_f64)
        .map(|f| format!(", macro-F1 {f:.2}"))
        .unwrap_or_default();
    let n = overall
        .get("model")
        .and_then(|v| v.get("n"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut baselines = Vec::new();
    if let Some(a) = acc("majority") {
        let class = m
            .get("majority_class")
            .and_then(Value::as_str)
            .unwrap_or("the most common action");
        baselines.push(format!("always {class} {}", pct(a)));
    }
    if let Some(a) = acc("last_minute") {
        baselines.push(format!("same as last minute {}", pct(a)));
    }
    let baselines = if baselines.is_empty() {
        String::new()
    } else {
        format!(" ({})", baselines.join(", "))
    };
    vec![format!(
        "Next action: {} accuracy{f1} on {} test frames{baselines}",
        pct(model),
        thousands(n)
    )]
}

/// The lines for one model (by its file), or none if the file is missing or
/// unreadable.
pub fn read_lines(path: &Path, lines: fn(&Value) -> Vec<String>) -> Vec<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| lines(&v))
        .unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn thousands_are_grouped() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(105_246), "105,246");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn draft_lines_compare_the_model_with_popularity() {
        let m = json!({ "test": {
            "k": 5, "games": 100,
            "ban_model": { "hits": 30, "total": 100 },
            "ban_baseline": { "hits": 25, "total": 100 },
            "pick_model": { "hits": 60, "total": 100 },
            "pick_baseline": { "hits": 20, "total": 100 },
            "pick_baseline_role": { "hits": 40, "total": 100 }
        }});
        assert_eq!(
            draft_lines(&m),
            vec![
                "Picks: the real pick is in the top 5 60.0% of the time (popularity 20.0%, by role 40.0%), 100 test games",
                "Bans: in the top 5 30.0% of the time (popularity 25.0%)",
            ]
        );
    }

    #[test]
    fn items_lines_compare_the_build_with_the_most_bought_items() {
        let m = json!({ "test": {
            "players": 2000, "items": 400, "model_hits": 320, "baseline_hits": 300,
            "boots_hits": 50, "boots_total": 100
        }});
        assert_eq!(
            items_lines(&m),
            vec![
                "Items: 80.0% of the items players bought were in the build (most-bought baseline 75.0%), 2,000 test players",
                "Boots: right 50.0% of the time",
            ]
        );
    }

    #[test]
    fn predict_lines_give_accuracy_and_baselines() {
        let m = json!({
            "majority_class": "Rotate",
            "overall": {
                "model": { "n": 1000, "accuracy": 0.54, "macro_f1": 0.466 },
                "majority": { "n": 1000, "accuracy": 0.42 },
                "last_minute": { "n": 1000, "accuracy": 0.34 }
            }
        });
        assert_eq!(
            predict_lines(&m),
            vec!["Next action: 54.0% accuracy, macro-F1 0.47 on 1,000 test frames (always Rotate 42.0%, same as last minute 34.0%)"]
        );
    }

    #[test]
    fn missing_or_changed_fields_drop_lines_without_failing() {
        assert!(draft_lines(&json!({})).is_empty());
        assert!(items_lines(&json!({ "test": {} })).is_empty());
        assert!(predict_lines(&json!({ "overall": {} })).is_empty());
        // A zero total is not a 0% (or NaN) line.
        let m = json!({ "test": { "pick_model": { "hits": 0, "total": 0 }, "pick_baseline": { "hits": 0, "total": 0 } } });
        assert!(draft_lines(&m).is_empty());
    }

    #[test]
    fn unreadable_files_give_no_lines() {
        let dir = crate::test_support::temp_dir("metrics-read");
        assert!(read_lines(&dir.join("nope.json"), draft_lines).is_empty());
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "not json").unwrap();
        assert!(read_lines(&bad, draft_lines).is_empty());
        let good = dir.join("draft.json");
        std::fs::write(
            &good,
            r#"{"test":{"k":5,"games":1,"pick_model":{"hits":1,"total":2},"pick_baseline":{"hits":1,"total":4}}}"#,
        )
        .unwrap();
        assert_eq!(read_lines(&good, draft_lines).len(), 1);
    }

    /// Reads the real training metrics (the workspace's `.cache`, or
    /// `BL_CACHE_DIR`); run locally with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn prints_the_real_metrics() {
        let cache = std::env::var_os("BL_CACHE_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache"));
        for (file, f) in [
            (DRAFT_METRICS_FILE, draft_lines as fn(&Value) -> Vec<String>),
            (ITEMS_METRICS_FILE, items_lines),
            (PREDICT_METRICS_FILE, predict_lines),
        ] {
            let lines = read_lines(&cache.join(file), f);
            println!("{file}: {lines:#?}");
            assert!(!lines.is_empty(), "{file}");
        }
    }
}
