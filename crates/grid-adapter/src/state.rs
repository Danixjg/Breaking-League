//! Keeps the series state current: the latest full `seriesState` with every
//! later partial state merged in by ID, and explicit `!` removals applied.

use crate::envelope::Event;
use crate::error::GridError;
use serde_json::Value;

/// Merges `partial` into `base`. Objects merge per key; arrays whose items all
/// carry an `id` merge item by item (new IDs are appended); anything else is replaced.
/// Nothing is ever removed: GRID removals are explicit `!` events.
pub fn merge(base: &mut Value, partial: &Value) {
    match (base, partial) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(bv) => merge(bv, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (Value::Array(b), Value::Array(p)) if !p.is_empty() && has_ids(b) && has_ids(p) => {
            for item in p {
                let id = &item["id"];
                match b.iter_mut().find(|x| &x["id"] == id) {
                    Some(existing) => merge(existing, item),
                    None => b.push(item.clone()),
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}

fn has_ids(items: &[Value]) -> bool {
    items
        .iter()
        .all(|i| i.get("id").is_some_and(|id| !id.is_null()))
}

#[derive(Debug, Default)]
pub struct StateTracker {
    state: Option<Value>,
}

impl StateTracker {
    /// The current series state, if any state has been seen.
    pub fn state(&self) -> Option<&Value> {
        self.state.as_ref()
    }

    pub fn apply(&mut self, event: &Event) -> Result<(), GridError> {
        if let Some(raw) = &event.series_state {
            let v: Value = serde_json::from_str(raw.get()).map_err(GridError::State)?;
            match (&mut self.state, event.includes_full_state) {
                (Some(base), false) => merge(base, &v),
                (slot, _) => *slot = Some(v),
            }
        }
        if event.kind == "series-!started-game" {
            if let Some(games) = self
                .state
                .as_mut()
                .and_then(|s| s.get_mut("games"))
                .and_then(Value::as_array_mut)
            {
                games.retain(|g| g["id"].as_str() != Some(event.target.id.as_str()));
            }
        }
        Ok(())
    }
}
