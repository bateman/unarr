//! Placeholder of a native class not ported yet (milestone 5d).

use serde_json::Value;

use super::Site;

pub fn site(_implementation: &str, _settings: &Value) -> Option<Box<dyn Site>> {
    None
}
