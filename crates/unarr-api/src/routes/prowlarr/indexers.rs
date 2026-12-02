//! Prowlarr's providers: the indexers, built from their definitions, and
//! the applications, indexer proxies, download clients and notifications,
//! read through the recorded schemas as the other personalities' are.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use serde_json::{json, Value};
use unarr_core::model::ProviderKind;
use unarr_core::store;

use crate::error::{ApiError, ApiResult};
use crate::routes::providers::provider_resource;
use crate::schemas::{self, SchemaKind};
use crate::state::AppState;

/// The model each kind is stored as, which a `ModelNotFoundException` names.
fn model_name(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Indexer => "IndexerDefinition",
        ProviderKind::Application => "ApplicationDefinition",
        ProviderKind::IndexerProxy => "IndexerProxyDefinition",
        ProviderKind::DownloadClient => "DownloadClientDefinition",
        ProviderKind::Notification => "NotificationDefinition",
        ProviderKind::ImportList => "ImportListDefinition",
        ProviderKind::Metadata => "MetadataDefinition",
    }
}

/// `ModelNotFoundException`, as `ProviderFactory.Get` throws it.
pub fn not_found(kind: ProviderKind, id: i64) -> ApiError {
    ApiError::ModelNotFound(format!("{} with ID {id} does not exist", model_name(kind)))
}

async fn list_kind(state: &AppState, kind: ProviderKind) -> ApiResult<Json<Vec<Value>>> {
    let mut providers = state
        .db()
        .call(move |conn| store::providers::list_providers(conn, kind))
        .await?;
    // The originals list providers by name.
    providers.sort_by(|a, b| unarr_core::collation::compare(&a.name, &b.name));
    Ok(Json(
        providers
            .iter()
            .map(|p| provider_resource(state.personality(), p))
            .collect(),
    ))
}

async fn get_kind(state: &AppState, kind: ProviderKind, id: i64) -> ApiResult<Json<Value>> {
    let p = state
        .db()
        .call(move |conn| store::providers::get_provider(conn, kind, id))
        .await?
        .ok_or_else(|| not_found(kind, id))?;
    Ok(Json(provider_resource(state.personality(), &p)))
}

macro_rules! provider_routes {
    ($list:ident, $get:ident, $schema:ident, $kind:expr) => {
        pub async fn $list(State(state): State<AppState>) -> ApiResult<Json<Vec<Value>>> {
            list_kind(&state, $kind).await
        }
        pub async fn $get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
            get_kind(&state, $kind, id).await
        }
        /// The implementations available, with their field schemas.
        pub async fn $schema(State(state): State<AppState>) -> Json<Vec<Value>> {
            Json(schemas::all(state.personality(), SchemaKind::Provider($kind)).to_vec())
        }
    };
}

provider_routes!(
    applications,
    application,
    application_schema,
    ProviderKind::Application
);
provider_routes!(proxies, proxy, proxy_schema, ProviderKind::IndexerProxy);
provider_routes!(
    download_clients,
    download_client,
    download_client_schema,
    ProviderKind::DownloadClient
);
provider_routes!(
    notifications,
    notification,
    notification_schema,
    ProviderKind::Notification
);

// --- indexers

/// `GET /indexer`: every indexer, by name. A Cardigann indexer whose
/// definition is missing is listed as stored (`IndexerFactory.All`).
pub async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<Value>>> {
    let indexers = state
        .db()
        .call(|conn| store::providers::list_providers(conn, ProviderKind::Indexer))
        .await?;
    let definitions = state.prowlarr_definitions();
    let resources = tokio::task::spawn_blocking(move || definitions.resources(&indexers))
        .await
        .map_err(anyhow::Error::from)?;
    Ok(Json(resources))
}

/// `GET /indexer/{id}`: a Cardigann indexer whose definition is missing is
/// not found, as `IndexerFactory.Get` throws.
pub async fn get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let p = state
        .db()
        .call(move |conn| store::providers::get_provider(conn, ProviderKind::Indexer, id))
        .await?
        .ok_or_else(|| not_found(ProviderKind::Indexer, id))?;
    let definitions = state.prowlarr_definitions();
    tokio::task::spawn_blocking(move || definitions.resource_by_id(&p))
        .await
        .map_err(anyhow::Error::from)?
        .map(Json)
        .ok_or_else(|| not_found(ProviderKind::Indexer, id))
}

/// `GET /indexer/schema`: the native indexers and every definition. Built
/// on each call and dropped: the definitions are many, and parsed they
/// weigh more than the rest of the personality at rest.
pub async fn schema(State(state): State<AppState>) -> ApiResult<Json<Vec<Value>>> {
    let definitions = state.prowlarr_definitions();
    let schema = tokio::task::spawn_blocking(move || definitions.schema())
        .await
        .map_err(anyhow::Error::from)?;
    Ok(Json(schema))
}

/// `GET /indexer/categories`: the standard category tree.
pub async fn categories(State(state): State<AppState>) -> Json<Value> {
    Json(state.prowlarr_definitions().standard_categories())
}

/// `GET /indexerstatus`: the indexers left alone for now
/// (`GetBlockedProviders`), with their failures.
pub async fn statuses(State(state): State<AppState>) -> ApiResult<Json<Vec<Value>>> {
    let now = state.now();
    let all = state
        .db()
        .call(|conn| store::provider_status::provider_statuses(conn, ProviderKind::Indexer))
        .await?;
    let fmt = |t: Option<chrono::DateTime<Utc>>| t.map(unarr_core::time::format_utc);
    Ok(Json(
        all.iter()
            .filter(|(_, s)| s.is_disabled(now))
            .map(|(id, s)| {
                let mut out = json!({"indexerId": id});
                for (key, value) in [
                    ("disabledTill", fmt(s.disabled_till)),
                    ("mostRecentFailure", fmt(s.most_recent_failure)),
                    ("initialFailure", fmt(s.initial_failure)),
                ] {
                    if let Some(v) = value {
                        out[key] = json!(v);
                    }
                }
                out
            })
            .collect(),
    ))
}
