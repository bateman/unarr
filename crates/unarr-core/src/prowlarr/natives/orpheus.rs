//! Orpheus (`Definitions/Orpheus.cs`): Redacted's twin, ported with it in
//! `redacted.rs`.

use serde_json::Value;

use super::Site;

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "Orpheus" {
        return None;
    }
    super::redacted::site(implementation, settings)
}
