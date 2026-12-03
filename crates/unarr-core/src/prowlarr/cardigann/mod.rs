//! The Cardigann engine (`Indexers/Definitions/Cardigann`): a definition
//! run against a tracker, as Prowlarr 3.1.0 runs it.

pub mod budget;
pub mod css;
pub mod dates;
pub mod dom;
pub mod engine;
pub mod http;
pub mod jsonpath;
pub mod magnet;
pub mod model;
pub mod parseutil;
pub mod template;

/// The machine's clock in its own zone, as `DateTime.Now` reads it.
pub fn dates_now() -> chrono::DateTime<chrono::FixedOffset> {
    chrono::Local::now().fixed_offset()
}
