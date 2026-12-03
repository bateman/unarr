//! Prowlarr's route table (`/api/v1`): the handlers every personality
//! shares, and those of this module for what is Prowlarr's alone (its
//! indexers and their definitions, applications, app profiles, indexer
//! proxies, history and statistics).
//!
//! Milestone 5b adds the search, the served Newznab and Torznab and the
//! indexer writes; the other writes answer 405 until their milestone (5e).

pub mod activity;
pub mod indexer_writes;
pub mod indexers;
pub mod newznab;
pub mod search;
pub mod system;

use axum::middleware::map_response;
use axum::routing::{delete, get, post};
use axum::Router;

use crate::http::through_mvc;
use crate::routes::{
    backup, catalog as shared_catalog, providers as shared_providers, system as shared_system,
};
use crate::state::AppState;

/// Routes under `/api/v1`.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .fallback(crate::routes::unknown_api_route)
        .route("/system/status", get(system::status))
        .route("/system/shutdown", post(shared_system::shutdown))
        .route("/system/restart", post(shared_system::restart))
        .route("/health", get(shared_system::health))
        .route("/system/task", get(shared_system::tasks))
        .route("/system/task/{id}", get(system::task))
        .route("/system/backup", get(backup::list))
        .route("/system/backup/{id}", delete(backup::delete))
        .route(
            "/system/backup/restore/upload",
            post(backup::restore_upload).layer(axum::extract::DefaultBodyLimit::max(backup::UPLOAD_LIMIT)),
        )
        .route("/system/backup/restore/{id}", post(backup::restore))
        .route(
            "/command",
            get(system::commands).post(crate::routes::command::start),
        )
        .route(
            "/command/{id}",
            get(crate::routes::command::get).delete(crate::routes::command::cancel),
        )
        .route("/log", get(shared_system::log))
        .route("/log/file", get(backup::log_files))
        .route("/log/file/update", get(backup::update_log_files))
        .route("/log/file/{filename}", get(backup::log_file))
        .route("/update", get(shared_system::update))
        .route("/localization", get(system::localization))
        .route("/localization/options", get(system::localization_options))
        .route(
            "/config/host",
            get(system::config_host).layer(map_response(through_mvc)),
        )
        .route("/config/host/{id}", get(system::config_host))
        .route("/config/ui", get(system::config_ui))
        .route("/config/ui/{id}", get(system::config_ui))
        .route("/config/development", get(system::config_development))
        .route("/config/development/{id}", get(system::config_development))
        .route("/config/downloadclient", get(system::config_download_client))
        .route("/config/downloadclient/{id}", get(system::config_download_client))
        .route("/tag", get(shared_catalog::tags))
        .route("/tag/detail", get(system::tag_details))
        .route("/tag/detail/{id}", get(system::tag_detail))
        .route("/tag/{id}", get(shared_catalog::tag))
        .route("/customfilter", get(shared_providers::custom_filters))
        .route("/customfilter/{id}", get(shared_providers::custom_filter))
        .route("/indexer", get(indexers::list).post(indexer_writes::create))
        .route("/indexer/schema", get(indexers::schema))
        .route("/indexer/categories", get(indexers::categories))
        .route("/indexer/test", post(indexer_writes::test))
        .route("/indexer/testall", post(indexer_writes::test_all))
        .route("/indexer/action/{name}", post(indexer_writes::action))
        .route(
            "/indexer/bulk",
            axum::routing::put(indexer_writes::bulk_update).delete(indexer_writes::bulk_delete),
        )
        .route(
            "/indexer/{id}",
            get(indexers::get)
                .put(indexer_writes::update)
                .delete(indexer_writes::delete),
        )
        .route("/indexer/{id}/newznab", get(newznab::served_by_api_route))
        .route("/indexer/{id}/download", get(newznab::download_by_api_route))
        .route("/search", get(search::search).post(search::grab))
        .route("/search/bulk", post(search::grab_bulk))
        .route("/indexerstatus", get(indexers::statuses))
        .route("/indexerstats", get(activity::indexer_stats))
        .route("/indexerproxy", get(indexers::proxies))
        .route("/indexerproxy/schema", get(indexers::proxy_schema))
        .route("/indexerproxy/{id}", get(indexers::proxy))
        .route("/applications", get(indexers::applications))
        .route("/applications/schema", get(indexers::application_schema))
        .route("/applications/{id}", get(indexers::application))
        .route("/appprofile", get(system::app_profiles))
        .route("/appprofile/schema", get(system::app_profile_schema))
        .route("/appprofile/{id}", get(system::app_profile))
        .route("/downloadclient", get(indexers::download_clients))
        .route("/downloadclient/schema", get(indexers::download_client_schema))
        .route("/downloadclient/{id}", get(indexers::download_client))
        .route("/notification", get(indexers::notifications))
        .route("/notification/schema", get(indexers::notification_schema))
        .route("/notification/{id}", get(indexers::notification))
        .route("/history", get(activity::history))
        .route("/history/since", get(activity::history_since))
        .route("/history/indexer", get(activity::history_indexer))
}

/// The served side, outside the API prefix and keyed by `apikey` like it:
/// each indexer's Newznab or Torznab API and its downloads.
pub fn served_router() -> Router<AppState> {
    Router::new()
        .route("/{id}/api", get(newznab::served))
        .route("/{id}/download", get(newznab::download))
}
