//! XSpeeds (`XSpeeds.cs`): the same scraper as ImmortalSeed's, which
//! `immortalseed` holds for both.

use serde_json::Value;

use super::Site;

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "XSpeeds" {
        return None;
    }
    super::immortalseed::site(implementation, settings)
}
