//! Prowlarr's indexer catalogue as the API reads it: the definitions of the
//! personality's data folder (`<data>/Definitions`, as the original keeps
//! them) or, when it holds none, the copy built in (decision 7's floor);
//! and the resources of `GET /indexer` made from them
//! (`unarr_core::prowlarr::indexers`).

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use unarr_core::model::{Protocol, Provider};
use unarr_core::prowlarr::definitions::Definitions;
use unarr_core::prowlarr::indexers::{self, IndexerRow};

/// The indexer definitions a Prowlarr personality reads.
#[derive(Clone, Debug)]
pub struct Catalogue(Arc<Definitions>);

impl Catalogue {
    /// The definitions of `app_data/Definitions` when the folder holds any,
    /// else those built in.
    pub fn for_app_data(app_data: &Path) -> Catalogue {
        let dir = app_data.join("Definitions");
        let has_any = std::fs::read_dir(&dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("yml"))
            })
        });
        let definitions = if has_any {
            tracing::debug!(dir = %dir.display(), "Prowlarr's definitions read from the data folder");
            Definitions::from_dir(dir)
        } else {
            Definitions::embedded()
        };
        Catalogue(Arc::new(definitions))
    }

    pub fn definitions(&self) -> &Definitions {
        &self.0
    }

    /// An indexer as `GET /indexer` lists it; `None` for an implementation
    /// Unarr does not know.
    pub fn resource(&self, p: &Provider) -> Option<Value> {
        indexers::resources(&self.0, &[row(p)]).into_iter().next()
    }

    /// An indexer as `GET /indexer/{id}` shows it; `None` for a Cardigann
    /// indexer whose definition is missing.
    pub fn resource_by_id(&self, p: &Provider) -> Option<Value> {
        indexers::resource(&self.0, &row(p))
    }

    /// Every indexer as `GET /indexer` lists them, by name.
    pub fn resources(&self, all: &[Provider]) -> Vec<Value> {
        let rows: Vec<IndexerRow> = all.iter().map(row).collect();
        indexers::resources(&self.0, &rows)
    }

    /// `GET /indexer/schema`.
    pub fn schema(&self) -> Vec<Value> {
        indexers::schema(&self.0)
    }

    /// The protocol of an indexer, as its resource gives it.
    pub fn protocol_of(&self, p: &Provider) -> Protocol {
        self.resource(p)
            .and_then(|r| r["protocol"].as_str().and_then(Protocol::parse))
            .unwrap_or(Protocol::Unknown)
    }

    /// `GET /indexer/categories`.
    pub fn standard_categories(&self) -> Value {
        serde_json::to_value(unarr_core::prowlarr::categories::standard_tree()).unwrap_or_default()
    }
}

/// A stored indexer as the definitions' builder reads it.
fn row(p: &Provider) -> IndexerRow {
    let a = &p.attributes;
    let int = |key: &str, default: i64| a[key].as_i64().unwrap_or(default) as i32;
    IndexerRow {
        id: p.id as i32,
        name: p.name.clone(),
        implementation: p.implementation.clone(),
        settings: p.settings.clone(),
        config_contract: p.config_contract.clone(),
        enable: a["enable"].as_bool().unwrap_or(false),
        priority: int("priority", 25),
        added: a["added"]
            .as_str()
            .and_then(unarr_core::time::parse_utc)
            .unwrap_or(chrono::DateTime::<chrono::Utc>::MIN_UTC),
        redirect: a["redirect"].as_bool().unwrap_or(false),
        app_profile_id: int("appProfileId", 1),
        tags: p.tags.iter().map(|&t| t as i32).collect(),
        download_client_id: int("downloadClientId", 0),
    }
}
