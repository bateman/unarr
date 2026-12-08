//! Lidarr's route table (`/api/v1`): the handlers every personality
//! shares, and those of this module for the music library and what is
//! shaped otherwise in Lidarr (its profiles, root folders, settings).
//!
//! Milestone 6a is read-only: a write answers 405 (no handler for the
//! method), as Radarr's did in 4a; the commands and the queue are empty
//! until the acquisition (6b).

pub mod activity;
pub mod catalog;
pub mod config;
pub mod feed;
pub mod library;
pub mod resources;
pub mod system;

use axum::middleware::map_response;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;

use crate::http::through_mvc;
use crate::routes::{
    backup, catalog as shared_catalog, config as shared_config, providers as shared_providers, radarr,
    system as shared_system,
};
use crate::state::AppState;

/// Lidarr's strings, as its `LocalizationResource` writes them.
const LOCALIZATION_EN: &str = include_str!("../../../schemas/lidarr/localization-en.json");

/// The strings as `LocalizationService` loads them: into a dictionary that
/// ignores case, the first of two keys that differ only in case kept
/// (`CustomFormat` and `Customformat`). The file has one key a line.
fn strings() -> &'static str {
    static STRINGS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    STRINGS.get_or_init(|| {
        let mut seen = std::collections::HashSet::new();
        let mut kept: Vec<&str> = Vec::new();
        for line in LOCALIZATION_EN.lines() {
            let t = line.trim();
            if let Some(key) = t.strip_prefix('"').and_then(|k| k.split('"').next()) {
                if !seen.insert(key.to_lowercase()) {
                    continue;
                }
            }
            kept.push(line);
        }
        // A dropped last entry leaves the one before with its comma.
        let text = kept.join("\n");
        let text = text.trim_end();
        let body = text
            .strip_suffix('}')
            .unwrap_or(text)
            .trim_end()
            .trim_end_matches(',');
        format!("{body}\n}}")
    })
}

async fn localization() -> Response {
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
        format!("{{\"strings\":{}}}", strings()),
    )
        .into_response()
}

/// A shared handler's missing id, as Lidarr's repositories answer it:
/// `ModelNotFoundException` naming the entity, where the handlers shared
/// with Sonarr answer the framework's 404.
async fn named_not_found(
    entity: &'static str,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let id = request.uri().path().rsplit('/').next().unwrap_or("").to_string();
    let response = next.run(request).await;
    if response
        .extensions()
        .get::<crate::error::NotFoundProblem>()
        .is_some()
    {
        return crate::error::ApiError::ModelNotFound(format!("{entity} with ID {id} does not exist"))
            .into_response();
    }
    response
}

/// `GET` by id of a shared handler, its missing id named after `entity`.
fn by_id<H, T>(handler: H, entity: &'static str) -> axum::routing::MethodRouter<AppState>
where
    H: axum::handler::Handler<T, AppState>,
    T: 'static,
{
    get(handler).layer(axum::middleware::from_fn(move |req, next| {
        named_not_found(entity, req, next)
    }))
}

/// A provider kind's reads.
macro_rules! provider_reads {
    ($router:expr, $base:literal, $list:ident, $one:ident, $schema:ident, $entity:literal) => {
        $router
            .route($base, get(shared_providers::$list))
            .route(concat!($base, "/schema"), get(shared_providers::$schema))
            .route(concat!($base, "/{id}"), by_id(shared_providers::$one, $entity))
    };
}

/// Routes under `/api/v1`.
pub fn api_router() -> Router<AppState> {
    let router = Router::new()
        .fallback(crate::routes::unknown_api_route)
        .route("/system/status", get(radarr::system::status))
        .route("/system/shutdown", post(shared_system::shutdown))
        .route("/system/restart", post(shared_system::restart))
        .route("/system/plugins", get(system::plugins))
        .route("/health", get(shared_system::health))
        .route("/diskspace", get(shared_catalog::disk_space))
        .route("/system/task", get(shared_system::tasks))
        .route("/system/task/{id}", get(system::task))
        .route("/system/backup", get(backup::list))
        .route("/system/backup/{id}", delete(backup::delete))
        .route("/command", get(system::commands))
        .route("/command/{id}", get(system::command))
        .route("/log", get(shared_system::log))
        .route("/log/file", get(backup::log_files))
        .route("/log/file/update", get(backup::update_log_files))
        .route("/log/file/{filename}", get(backup::log_file))
        .route("/update", get(shared_system::update))
        .route("/localization", get(localization))
        .route(
            "/config/host",
            get(shared_config::host).layer(map_response(through_mvc)),
        )
        .route("/config/host/{id}", get(shared_config::host))
        .route("/config/ui", get(config::ui))
        .route("/config/ui/{id}", get(config::ui))
        .route("/config/downloadclient", get(shared_config::download_client))
        .route("/config/downloadclient/{id}", get(shared_config::download_client))
        .route("/config/indexer", get(config::indexer))
        .route("/config/indexer/{id}", get(config::indexer))
        .route("/config/mediamanagement", get(config::media_management))
        .route("/config/mediamanagement/{id}", get(config::media_management))
        .route("/config/metadataprovider", get(config::metadata_provider))
        .route("/config/metadataprovider/{id}", get(config::metadata_provider))
        .route("/config/naming", get(config::naming))
        .route("/config/naming/{id}", get(config::naming))
        .route("/tag", get(shared_catalog::tags))
        .route("/tag/detail", get(catalog::tag_details))
        .route("/tag/detail/{id}", get(catalog::tag_detail))
        .route("/tag/{id}", by_id(shared_catalog::tag, "Tag"))
        .route("/rootfolder", get(catalog::root_folders))
        .route("/rootfolder/{id}", get(catalog::root_folder))
        .route("/language", get(catalog::languages))
        .route("/language/{id}", get(catalog::language))
        .route("/indexerflag", get(catalog::indexer_flags))
        .route("/qualitydefinition", get(catalog::quality_definitions))
        .route("/qualitydefinition/{id}", get(catalog::quality_definition))
        .route("/qualityprofile", get(catalog::quality_profiles))
        .route("/qualityprofile/schema", get(catalog::quality_profile_schema))
        .route("/qualityprofile/{id}", get(catalog::quality_profile))
        .route("/metadataprofile", get(catalog::metadata_profiles))
        .route("/metadataprofile/schema", get(catalog::metadata_profile_schema))
        .route("/metadataprofile/{id}", get(catalog::metadata_profile_one))
        .route("/delayprofile", get(catalog::delay_profiles))
        .route("/delayprofile/{id}", get(catalog::delay_profile))
        .route("/releaseprofile", get(shared_providers::release_profiles))
        .route(
            "/releaseprofile/{id}",
            by_id(shared_providers::release_profile, "ReleaseProfile"),
        )
        .route("/remotepathmapping", get(shared_providers::remote_path_mappings))
        .route(
            "/remotepathmapping/{id}",
            by_id(shared_providers::remote_path_mapping, "RemotePathMapping"),
        )
        .route("/customfilter", get(shared_providers::custom_filters))
        .route(
            "/customfilter/{id}",
            by_id(shared_providers::custom_filter, "CustomFilter"),
        )
        .route("/customformat", get(shared_catalog::custom_formats))
        .route(
            "/customformat/schema",
            get(shared_providers::custom_format_schema),
        )
        .route("/customformat/{id}", get(shared_catalog::custom_format))
        .route("/autotagging", get(shared_providers::auto_tagging))
        .route("/autotagging/schema", get(shared_providers::auto_tagging_schema))
        .route("/importlistexclusion", get(catalog::exclusions))
        .route("/importlistexclusion/{id}", get(catalog::exclusion_one))
        .route("/filesystem", get(crate::routes::series_writes::filesystem))
        .route(
            "/filesystem/type",
            get(crate::routes::series_writes::filesystem_type),
        )
        .route(
            "/filesystem/mediafiles",
            get(crate::routes::series_writes::filesystem_media_files),
        )
        .route("/artist", get(library::artists))
        .route("/artist/{id}", get(library::artist))
        .route("/album", get(library::albums))
        .route("/album/{id}", get(library::album))
        .route("/track", get(library::tracks))
        .route("/track/{id}", get(library::track))
        .route("/trackfile", get(library::track_files))
        .route("/trackfile/{id}", get(library::track_file))
        .route("/wanted/missing", get(library::missing))
        .route("/wanted/cutoff", get(library::cutoff))
        .route("/calendar", get(library::calendar))
        .route("/history", get(activity::history))
        .route("/history/since", get(activity::history_since))
        .route("/history/artist", get(activity::history_artist))
        .route("/blocklist", get(activity::blocklist))
        .route("/queue", get(activity::queue))
        .route("/queue/status", get(activity::queue_status))
        .route("/queue/details", get(activity::queue_details))
        .route("/mediacover/artist/{id}/{filename}", get(catalog::artist_cover))
        .route("/mediacover/album/{id}/{filename}", get(catalog::album_cover));
    let router = provider_reads!(
        router,
        "/indexer",
        indexers,
        indexer,
        indexer_schema,
        "IndexerDefinition"
    );
    let router = provider_reads!(
        router,
        "/downloadclient",
        download_clients,
        download_client,
        download_client_schema,
        "DownloadClientDefinition"
    );
    let router = provider_reads!(
        router,
        "/notification",
        notifications,
        notification,
        notification_schema,
        "NotificationDefinition"
    );
    let router = provider_reads!(
        router,
        "/importlist",
        import_lists,
        import_list,
        import_list_schema,
        "ImportListDefinition"
    );
    provider_reads!(
        router,
        "/metadata",
        metadata_list,
        metadata,
        metadata_schema,
        "MetadataDefinition"
    )
}
