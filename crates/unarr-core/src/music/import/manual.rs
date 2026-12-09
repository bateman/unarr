//! Lidarr's `ManualImportService`: what the interactive import shows for
//! a download or a folder (`GetMediaFiles`), and the `ManualImport`
//! command that imports the files as the user assigned them.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::approve;
use super::decide::{self, DecisionConfig, DecisionEnv, DecisionOverrides, FilterFiles};
use super::events::MusicImportEvent;
use super::library::DbLibrary;
use super::local::{MusicLocalTrack, TrackDecision, TrackImportResult, TrackRejection};
use crate::downloads::TrackedDownloadState;
use crate::mediafiles::local::{ImportMode, ImportResultType};
use crate::model::QualityModel;
use crate::music::downloads::MusicDownloads;
use crate::music::identification::model::LocalTrack;
use crate::music::store;

/// `ManualImportFile`, one file of the command.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualImportFile {
    pub path: String,
    pub artist_id: i64,
    pub album_id: i64,
    pub album_release_id: i64,
    pub track_ids: Vec<i64>,
    pub quality: QualityModel,
    pub release_group: Option<String>,
    pub indexer_flags: i64,
    pub download_id: Option<String>,
    pub disable_release_switching: bool,
}

impl ManualImportFile {
    pub fn from_json(v: &Value) -> ManualImportFile {
        let q = &v["quality"];
        ManualImportFile {
            path: v["path"].as_str().unwrap_or("").to_string(),
            artist_id: v["artistId"].as_i64().unwrap_or(0),
            album_id: v["albumId"].as_i64().unwrap_or(0),
            album_release_id: v["albumReleaseId"].as_i64().unwrap_or(0),
            track_ids: v["trackIds"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default(),
            quality: QualityModel {
                quality_id: q["quality"]["id"]
                    .as_i64()
                    .or_else(|| q["quality"].as_i64())
                    .unwrap_or(0),
                version: q["revision"]["version"].as_i64().unwrap_or(1),
                real: q["revision"]["real"].as_i64().unwrap_or(0),
                is_repack: q["revision"]["isRepack"].as_bool().unwrap_or(false),
            },
            release_group: v["releaseGroup"].as_str().map(String::from),
            indexer_flags: v["indexerFlags"].as_i64().unwrap_or(0),
            download_id: v["downloadId"].as_str().map(String::from),
            disable_release_switching: v["disableReleaseSwitching"].as_bool().unwrap_or(false),
        }
    }

    /// As the command's body shows it, nulls left out.
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("path".into(), json!(self.path));
        m.insert("artistId".into(), json!(self.artist_id));
        m.insert("albumId".into(), json!(self.album_id));
        m.insert("albumReleaseId".into(), json!(self.album_release_id));
        m.insert("trackIds".into(), json!(self.track_ids));
        m.insert(
            "quality".into(),
            json!({
                "quality": crate::music::quality::resource(self.quality.quality_id),
                "revision": {
                    "version": self.quality.version,
                    "real": self.quality.real,
                    "isRepack": self.quality.is_repack,
                },
            }),
        );
        if let Some(g) = &self.release_group {
            m.insert("releaseGroup".into(), json!(g));
        }
        m.insert("indexerFlags".into(), json!(self.indexer_flags));
        if let Some(d) = &self.download_id {
            m.insert("downloadId".into(), json!(d));
        }
        m.insert(
            "disableReleaseSwitching".into(),
            json!(self.disable_release_switching),
        );
        Value::Object(m)
    }
}

/// `ManualImportItem`: a decision with what the UI needs besides.
#[derive(Debug, Clone)]
pub struct ManualItem {
    pub decision: TrackDecision,
    pub download_id: Option<String>,
    pub size: i64,
    pub replace_existing_files: bool,
    pub disable_release_switching: bool,
}

fn map_item(
    decision: TrackDecision,
    download_id: Option<String>,
    replace_existing_files: bool,
) -> ManualItem {
    let size = decision
        .item
        .as_ref()
        .and_then(|t| std::fs::metadata(t.path()).ok())
        .map_or(0, |m| m.len() as i64);
    ManualItem {
        decision,
        download_id,
        size,
        replace_existing_files,
        disable_release_switching: false,
    }
}

/// `GetMediaFiles(path, downloadId, artist, filter, replaceExistingFiles)`.
pub fn media_files(
    env: &DecisionEnv,
    downloads: &MusicDownloads,
    path: Option<&str>,
    download_id: Option<&str>,
    artist_id: Option<i64>,
    filter: FilterFiles,
    replace_existing_files: bool,
) -> Vec<ManualItem> {
    let mut path = path.unwrap_or("").to_string();
    let mut tracked = None;
    if let Some(id) = download_id.filter(|d| !d.trim().is_empty()) {
        let Some(t) = downloads.tracked(id) else {
            return Vec::new();
        };
        path = t.item.output_path.clone().unwrap_or_default();
        tracked = Some(t);
    }
    let download_id = download_id.map(String::from);
    if !Path::new(&path).is_dir() {
        if !Path::new(&path).is_file() {
            return Vec::new();
        }
        let config = DecisionConfig {
            new_download: true,
            include_existing: !replace_existing_files,
            ..Default::default()
        };
        let decisions = decide::import_decisions(
            env,
            vec![path.clone()],
            &DecisionOverrides::default(),
            None,
            None,
            &config,
        );
        if let Some(d) = decisions.into_iter().next() {
            return vec![map_item(d, download_id, replace_existing_files)];
        }
        let item = MusicLocalTrack {
            local: LocalTrack {
                path: path.clone(),
                ..Default::default()
            },
            ..Default::default()
        };
        return vec![map_item(
            TrackDecision::new(item, vec![TrackRejection::permanent("Unable to process file")]),
            download_id,
            replace_existing_files,
        )];
    }
    // `ProcessFolder`.
    let folder_name = crate::mediafiles::file_name(&path).to_string();
    let mut artist = match artist_id {
        Some(id) => env
            .db
            .call_blocking(move |conn| store::get_artist(conn, id))
            .ok()
            .flatten(),
        None => {
            let name = folder_name.clone();
            env.db
                .call_blocking(move |conn| {
                    let lookup = crate::music::decision::StoreMusicLookup::new(conn);
                    crate::music::decision::mapping::get_artist_by_title(&lookup, &name)
                })
                .ok()
                .flatten()
        }
    };
    let item = tracked.as_ref().map(|t| t.item.clone());
    if artist.is_none() {
        artist = tracked
            .as_ref()
            .and_then(|t| t.remote.as_ref())
            .and_then(|r| r.artist.as_ref())
            .map(|a| (**a).clone());
    }
    let files = decide::audio_files(Path::new(&path), true);
    if artist.is_none() && files.len() > 100 {
        tracing::warn!(
            "Unable to determine artist from folder name and found more than 100 files. Skipping parsing"
        );
        return files
            .into_iter()
            .map(|f| {
                let size = std::fs::metadata(&f).map_or(0, |m| m.len() as i64);
                let t = MusicLocalTrack {
                    local: LocalTrack {
                        path: f,
                        size,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                map_item(TrackDecision::new(t, Vec::new()), None, false)
            })
            .collect();
    }
    let overrides = DecisionOverrides {
        artist_id: artist.as_ref().map(|a| a.id),
        ..Default::default()
    };
    let config = DecisionConfig {
        filter,
        new_download: true,
        include_existing: !replace_existing_files,
        ..Default::default()
    };
    let folder_info = crate::music::parser::parse_album_title(&folder_name);
    let decisions = decide::import_decisions(
        env,
        files.clone(),
        &overrides,
        item.as_ref(),
        folder_info.as_ref(),
        &config,
    );
    // The files of the folder first, in the order found, then the
    // library's own files the candidates brought along.
    let mut new_items = Vec::new();
    let mut existing = Vec::new();
    let mut taken = vec![false; decisions.len()];
    for f in &files {
        if let Some(i) = decisions
            .iter()
            .enumerate()
            .position(|(i, d)| !taken[i] && d.item.as_ref().is_some_and(|t| t.path() == f))
        {
            taken[i] = true;
            new_items.push(map_item(
                decisions[i].clone(),
                download_id.clone(),
                replace_existing_files,
            ));
        }
    }
    for (i, d) in decisions.into_iter().enumerate() {
        if !taken[i] {
            existing.push(map_item(d, None, replace_existing_files));
        }
    }
    new_items.extend(existing);
    new_items
}

/// `Execute(ManualImportCommand)`: the files as the user assigned them,
/// album by album; the downloads they came from marked imported when all
/// their files are in. Returns the results, the events and the message.
pub fn execute(
    env: &DecisionEnv,
    downloads: &Arc<MusicDownloads>,
    files: &[ManualImportFile],
    mode: ImportMode,
    replace_existing: bool,
) -> (Vec<TrackImportResult>, Vec<MusicImportEvent>, String) {
    let db = &env.db;
    let library = DbLibrary::new(db.clone());
    let mut imported: Vec<TrackImportResult> = Vec::new();
    let mut events = Vec::new();
    let mut by_download: Vec<(String, Vec<TrackImportResult>)> = Vec::new();
    let mut groups: Vec<(i64, Vec<&ManualImportFile>)> = Vec::new();
    for f in files {
        match groups.iter_mut().find(|(a, _)| *a == f.album_id) {
            Some((_, g)) => g.push(f),
            None => groups.push((f.album_id, vec![f])),
        }
    }
    for (album_id, group) in groups {
        if group[0].disable_release_switching {
            let _ = db.call_blocking(move |conn| {
                conn.execute("UPDATE albums SET any_release_ok = 0 WHERE id = ?1", [album_id])?;
                Ok(())
            });
        }
        let mut decisions = Vec::new();
        for file in &group {
            let artist_id = file.artist_id;
            let Some(artist) = db
                .call_blocking(move |conn| store::get_artist(conn, artist_id))
                .ok()
                .flatten()
            else {
                continue;
            };
            let release = library.release(file.album_release_id);
            let track = release
                .as_ref()
                .and_then(|r| r.tracks.iter().find(|t| file.track_ids.contains(&t.id)).cloned());
            let meta = std::fs::metadata(&file.path).ok();
            let local = MusicLocalTrack {
                local: LocalTrack {
                    path: file.path.clone(),
                    size: meta.as_ref().map_or(0, |m| m.len() as i64),
                    file_track_info: crate::music::tags::read_tags(Path::new(&file.path)),
                    existing_file: crate::mediafiles::is_parent_path(&artist.path, &file.path),
                    release,
                    track,
                    ..Default::default()
                },
                modified: meta
                    .and_then(|m| m.modified().ok())
                    .map(chrono::DateTime::<chrono::Utc>::from),
                quality: file.quality,
                release_group: file.release_group.clone(),
                indexer_flags: file.indexer_flags,
                ..Default::default()
            };
            let root = {
                let path = artist.path.clone();
                db.call_blocking(move |conn| approve::best_root_folder(conn, &path))
                    .ok()
                    .flatten()
            };
            let mut rejections = Vec::new();
            if root.is_none() {
                tracing::warn!(
                    "Destination artist folder {} not in a Root Folder, skipping import",
                    artist.path
                );
                rejections.push(TrackRejection::permanent(format!(
                    "Destination artist folder {} is not in a Root Folder",
                    artist.path
                )));
            }
            let mut local = local;
            local.artist = Some(Arc::new(artist));
            decisions.push(TrackDecision::new(local, rejections));
        }
        let download_id = group
            .iter()
            .filter_map(|f| f.download_id.clone())
            .find(|d| !d.trim().is_empty());
        let tracked = download_id.as_deref().and_then(|d| downloads.tracked(d));
        let (results, ev) = approve::import(
            env,
            decisions,
            replace_existing,
            tracked.as_ref().map(|t| &t.item),
            mode,
        );
        events.extend(ev);
        if let Some(t) = &tracked {
            match by_download.iter_mut().find(|(d, _)| *d == t.item.download_id) {
                Some((_, r)) => r.extend(results.iter().cloned()),
                None => by_download.push((t.item.download_id.clone(), results.clone())),
            }
        }
        imported.extend(results);
    }
    let message = format!("Manually imported {} files", imported.len());
    for (download_id, results) in by_download {
        let Some(mut t) = downloads.tracked(&download_id) else {
            continue;
        };
        let output = t.item.output_path.clone().unwrap_or_default();
        if Path::new(&output).is_dir()
            && decide::audio_files(Path::new(&output), true).is_empty()
            && t.item.can_move_files
        {
            let _ = std::fs::remove_dir_all(&output);
        }
        let album_ids = t.remote.as_ref().map(|r| r.album_ids()).unwrap_or_default();
        let expected: i64 = db
            .call_blocking(move |conn| {
                let mut n = 0;
                for id in album_ids {
                    n += conn.query_row(
                        "SELECT coalesce(sum(coalesce(track_count, 0)), 0) FROM album_releases WHERE album_id = ?1 AND monitored = 1",
                        [id],
                        |r| r.get::<_, i64>(0),
                    )?;
                }
                Ok(n)
            })
            .unwrap_or(1)
            .max(1);
        let imported_tracks = results
            .iter()
            .filter(|r| r.result() == ImportResultType::Imported)
            .filter_map(|r| r.decision.item.as_ref())
            .map(|i| i.tracks().len())
            .sum::<usize>() as i64;
        let all = (!results.is_empty() && results.iter().all(|r| r.result() == ImportResultType::Imported))
            || imported_tracks >= expected;
        if all {
            t.state = TrackedDownloadState::Imported;
            let artist_id = results
                .iter()
                .find_map(|r| {
                    r.decision
                        .item
                        .as_ref()
                        .and_then(|i| i.artist.as_ref())
                        .map(|a| a.id)
                })
                .unwrap_or(0);
            super::completed::record_completed(db, &t, env.now);
            events.push(MusicImportEvent::DownloadCompleted {
                artist_id,
                download_id: t.item.download_id.clone(),
            });
            downloads.update_tracked(t);
        }
    }
    (imported, events, message)
}
