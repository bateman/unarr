//! Lidarr's `config/*` pages, from the `Config` table with the original's
//! defaults, and its naming settings from `naming_config`. The host page
//! is the shared one.

use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::routes::config::Values;
use crate::state::AppState;

pub async fn media_management(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let v = Values::load(&state).await?;
    Ok(Json(json!({
        "autoUnmonitorPreviouslyDownloadedTracks": v.bool("AutoUnmonitorPreviouslyDownloadedTracks", false),
        "recycleBin": v.str("RecycleBin", ""),
        "recycleBinCleanupDays": v.int("RecycleBinCleanupDays", 7),
        "downloadPropersAndRepacks": v.enum_name("DownloadPropersAndRepacks", "preferAndUpgrade"),
        "createEmptyArtistFolders": v.bool("CreateEmptyArtistFolders", false),
        "deleteEmptyFolders": v.bool("DeleteEmptyFolders", false),
        "fileDate": v.enum_name("FileDate", "none"),
        "watchLibraryForChanges": v.bool("WatchLibraryForChanges", true),
        "rescanAfterRefresh": v.enum_name("RescanAfterRefresh", "always"),
        "allowFingerprinting": v.enum_name("AllowFingerprinting", "newFiles"),
        "setPermissionsLinux": v.bool("SetPermissionsLinux", false),
        "chmodFolder": v.str("ChmodFolder", "755"),
        "chownGroup": v.str("ChownGroup", ""),
        "skipFreeSpaceCheckWhenImporting": v.bool("SkipFreeSpaceCheckWhenImporting", false),
        "minimumFreeSpaceWhenImporting": v.int("MinimumFreeSpaceWhenImporting", 100),
        "copyUsingHardlinks": v.bool("CopyUsingHardlinks", true),
        "enableMediaInfo": v.bool("EnableMediaInfo", true),
        "useScriptImport": v.bool("UseScriptImport", false),
        "scriptImportPath": v.str("ScriptImportPath", ""),
        "importExtraFiles": v.bool("ImportExtraFiles", false),
        "extraFileExtensions": v.str("ExtraFileExtensions", "srt"),
        "id": 1,
    })))
}

pub async fn naming(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let n = state.db().call(|c| unarr_core::music::store::naming(c)).await?;
    Ok(Json(json!({
        "renameTracks": n.rename_tracks,
        "replaceIllegalCharacters": n.replace_illegal_characters,
        "colonReplacementFormat": n.colon_replacement_format,
        "standardTrackFormat": n.standard_track_format,
        "multiDiscTrackFormat": n.multi_disc_track_format,
        "artistFolderFormat": n.artist_folder_format,
        "includeArtistName": false,
        "includeAlbumTitle": false,
        "includeQuality": false,
        "replaceSpaces": false,
        "id": 1,
    })))
}

pub async fn metadata_provider(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let v = Values::load(&state).await?;
    Ok(Json(json!({
        "metadataSource": v.str("MetadataSource", ""),
        "writeAudioTags": v.enum_name("WriteAudioTags", "no"),
        "scrubAudioTags": v.bool("ScrubAudioTags", false),
        "embedCoverArt": v.bool("EmbedCoverArt", true),
        "id": 1,
    })))
}

pub async fn ui(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let v = Values::load(&state).await?;
    Ok(Json(json!({
        "firstDayOfWeek": v.int("FirstDayOfWeek", 0),
        "calendarWeekColumnHeader": v.str("CalendarWeekColumnHeader", "ddd M/D"),
        "shortDateFormat": v.str("ShortDateFormat", "MMM D YYYY"),
        "longDateFormat": v.str("LongDateFormat", "dddd, MMMM D YYYY"),
        "timeFormat": v.str("TimeFormat", "h(:mm)a"),
        "showRelativeDates": v.bool("ShowRelativeDates", true),
        "enableColorImpairedMode": v.bool("EnableColorImpairedMode", false),
        "uiLanguage": v.int("UILanguage", 1),
        "expandAlbumByDefault": v.bool("ExpandAlbumByDefault", false),
        "expandSingleByDefault": v.bool("ExpandSingleByDefault", false),
        "expandEPByDefault": v.bool("ExpandEPByDefault", false),
        "expandBroadcastByDefault": v.bool("ExpandBroadcastByDefault", false),
        "expandOtherByDefault": v.bool("ExpandOtherByDefault", false),
        "theme": state.settings().host.theme,
        "id": 1,
    })))
}

pub async fn indexer(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let v = Values::load(&state).await?;
    Ok(Json(json!({
        "minimumAge": v.int("MinimumAge", 0),
        "maximumSize": v.int("MaximumSize", 0),
        "retention": v.int("Retention", 0),
        "rssSyncInterval": v.int("RssSyncInterval", 15),
        "id": 1,
    })))
}
