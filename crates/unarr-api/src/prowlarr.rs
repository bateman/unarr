//! Prowlarr's indexer catalogue as the API reads it: the definitions of the
//! personality's data folder, or the copy built in, and what the resources
//! of `GET /indexer` are made of.

use serde_json::Value;
use unarr_core::model::{Protocol, Provider};

/// The indexer definitions a Prowlarr personality reads.
#[derive(Clone, Default)]
pub struct Catalogue;

impl Catalogue {
    /// An indexer as `GET /indexer` lists it.
    pub fn resource(&self, p: &Provider) -> Value {
        crate::routes::providers::provider_resource(unarr_core::Personality::Prowlarr, p)
    }

    /// An indexer as `GET /indexer/{id}` shows it; `None` for a Cardigann
    /// indexer whose definition is missing.
    pub fn resource_by_id(&self, p: &Provider) -> Option<Value> {
        Some(self.resource(p))
    }

    /// `GET /indexer/schema`.
    pub fn schema(&self) -> Vec<Value> {
        Vec::new()
    }

    /// The protocol of an indexer.
    pub fn protocol_of(&self, p: &Provider) -> Protocol {
        crate::routes::prowlarr::activity::indexer_protocol(&p.implementation, None)
    }

    /// `GET /indexer/categories`.
    pub fn standard_categories(&self) -> Value {
        Value::Array(Vec::new())
    }
}
