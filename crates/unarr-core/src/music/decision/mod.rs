//! Lidarr's decision engine: a release parsed, mapped to an artist and
//! albums of the library, weighed by the original's specifications and
//! ranked. The twin of `crate::decision` and `crate::movies::decision`;
//! what carries no media notion (the profile comparisons, the indexers'
//! settings, the term matcher) is theirs. Lidarr's rejections are plain
//! messages, with no reason codes.

pub mod engine;
pub mod mapping;
pub mod specs;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde_json::Value;

use crate::decision::{RejectionKind, ReleaseSource, SeedConfiguration};
use crate::indexers::rss::ReleaseInfo;
use crate::model::{Protocol, QualityModel};
use crate::music::parser::ParsedAlbumInfo;
use crate::music::store::{self, Album, Artist};

pub use engine::{decide, prioritize, MusicCatalog};

/// `Rejection`: a message and whether it may pass later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicRejection {
    pub message: String,
    pub kind: RejectionKind,
}

impl MusicRejection {
    pub fn permanent(message: impl Into<String>) -> MusicRejection {
        MusicRejection {
            message: message.into(),
            kind: RejectionKind::Permanent,
        }
    }

    pub fn temporary(message: impl Into<String>) -> MusicRejection {
        MusicRejection {
            message: message.into(),
            kind: RejectionKind::Temporary,
        }
    }
}

/// An album with what the specifications read of it: its clean title,
/// its releases (durations, dates, which is monitored) and its files.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryAlbum {
    pub album: Album,
    pub clean_title: String,
    pub releases: Vec<ReleaseFacts>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseFacts {
    pub id: i64,
    pub duration: i64,
    pub monitored: bool,
    pub release_date: Option<String>,
    pub track_count: i64,
}

impl LibraryAlbum {
    /// The releases the size checks weigh: the monitored one, or every one
    /// when any is fine.
    fn weighed(&self) -> impl Iterator<Item = &ReleaseFacts> {
        self.releases
            .iter()
            .filter(move |r| r.monitored || self.album.any_release_ok)
    }

    /// The shortest of those releases' durations, in milliseconds.
    pub fn min_duration(&self) -> i64 {
        self.weighed().map(|r| r.duration).min().unwrap_or(0)
    }

    pub fn max_duration(&self) -> i64 {
        self.weighed().map(|r| r.duration).max().unwrap_or(0)
    }
}

/// A track file as the specifications read it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileFacts {
    pub id: i64,
    pub quality: QualityModel,
    pub release_group: Option<String>,
    pub date_added: Option<DateTime<Utc>>,
    pub path: String,
}

/// A history row as the specifications read it.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryFacts {
    pub event_type: i64,
    pub date: DateTime<Utc>,
    pub quality: QualityModel,
    pub download_id: Option<String>,
    pub source_title: String,
}

/// A blocklist row as the specifications read it.
#[derive(Debug, Clone, PartialEq)]
pub struct BlocklistFacts {
    pub source_title: String,
    pub protocol: Protocol,
    pub published_date: Option<DateTime<Utc>>,
    pub size: Option<i64>,
    pub indexer: Option<String>,
    pub torrent_info_hash: Option<String>,
}

/// What the mapping and the specifications ask of the library.
pub trait MusicLookup {
    fn artists(&self) -> anyhow::Result<Vec<Artist>>;
    fn aliases(&self, artist_metadata_id: i64) -> Vec<String>;
    fn albums_of(&self, artist: &Artist) -> anyhow::Result<Vec<LibraryAlbum>>;
    fn track_files(&self, album_id: i64) -> anyhow::Result<Vec<FileFacts>>;
    /// `TracksWithoutFiles(albumId).Any()`.
    fn tracks_missing(&self, album_id: i64) -> anyhow::Result<bool>;
    /// The album's history, newest first.
    fn history(&self, album_id: i64) -> anyhow::Result<Vec<HistoryFacts>>;
    fn blocklist(&self, artist_id: i64) -> anyhow::Result<Vec<BlocklistFacts>>;
    /// The publish date of the oldest pending release of these albums.
    fn oldest_pending(&self, artist_id: i64, album_ids: &[i64]) -> anyhow::Result<Option<DateTime<Utc>>>;
}

/// `EntityHistoryEventType`, as Lidarr numbers it.
pub mod history_event {
    pub const GRABBED: i64 = 1;
    pub const ARTIST_FOLDER_IMPORTED: i64 = 2;
    pub const TRACK_FILE_IMPORTED: i64 = 3;
    pub const DOWNLOAD_FAILED: i64 = 4;
    pub const TRACK_FILE_DELETED: i64 = 5;
    pub const TRACK_FILE_RENAMED: i64 = 6;
    pub const ALBUM_IMPORT_INCOMPLETE: i64 = 7;
    pub const DOWNLOAD_IMPORTED: i64 = 8;
    pub const TRACK_FILE_RETAGGED: i64 = 9;
    pub const DOWNLOAD_IGNORED: i64 = 10;
}

/// The library as the database holds it.
pub struct StoreMusicLookup<'c> {
    pub conn: &'c Connection,
}

/// A stored `QualityModel` (`{"quality": id, "revision": {...}}`).
pub fn quality_of(stored: &Value) -> QualityModel {
    let quality_id = stored["quality"]
        .as_i64()
        .or_else(|| stored["quality"]["id"].as_i64())
        .unwrap_or(0);
    QualityModel {
        quality_id,
        version: stored["revision"]["version"].as_i64().unwrap_or(1),
        real: stored["revision"]["real"].as_i64().unwrap_or(0),
        is_repack: stored["revision"]["isRepack"].as_bool().unwrap_or(false),
    }
}

/// A stored date, with or without its fraction and its `T`.
pub fn parse_date(stored: &str) -> Option<DateTime<Utc>> {
    let s = stored.trim().replace(' ', "T");
    DateTime::parse_from_rfc3339(&s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(s.trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S%.f")
                .ok()
                .map(|n| n.and_utc())
        })
}

/// A protocol as Lidarr stores and shows it: by its class name.
pub fn protocol_name(p: Protocol) -> &'static str {
    match p {
        Protocol::Usenet => "UsenetDownloadProtocol",
        Protocol::Torrent => "TorrentDownloadProtocol",
        Protocol::Unknown => "UnknownDownloadProtocol",
    }
}

pub fn parse_protocol(name: &str) -> Protocol {
    match name {
        "UsenetDownloadProtocol" | "usenet" | "1" => Protocol::Usenet,
        "TorrentDownloadProtocol" | "torrent" | "2" => Protocol::Torrent,
        _ => Protocol::Unknown,
    }
}

/// The albums of the library, with their releases, by id.
pub fn library_albums(conn: &Connection, albums: Vec<Album>) -> anyhow::Result<Vec<LibraryAlbum>> {
    let ids: Vec<i64> = albums.iter().map(|a| a.id).collect();
    let releases = store::releases_of_albums(conn, &ids)?;
    let mut clean_titles = std::collections::HashMap::new();
    {
        let mut stmt = conn.prepare_cached("SELECT clean_title FROM albums WHERE id = ?1")?;
        for id in &ids {
            let clean: String = stmt.query_row([id], |r| r.get(0))?;
            clean_titles.insert(*id, clean);
        }
    }
    Ok(albums
        .into_iter()
        .map(|album| LibraryAlbum {
            clean_title: clean_titles.remove(&album.id).unwrap_or_default(),
            releases: releases
                .iter()
                .filter(|r| r.album_id == album.id)
                .map(|r| ReleaseFacts {
                    id: r.id,
                    duration: r.duration,
                    monitored: r.monitored,
                    release_date: r.release_date.clone(),
                    track_count: r.track_count,
                })
                .collect(),
            album,
        })
        .collect())
}

impl MusicLookup for StoreMusicLookup<'_> {
    fn artists(&self) -> anyhow::Result<Vec<Artist>> {
        store::list_artists(self.conn)
    }

    fn aliases(&self, artist_metadata_id: i64) -> Vec<String> {
        self.conn
            .query_row(
                "SELECT aliases FROM artist_metadata WHERE id = ?1",
                [artist_metadata_id],
                |r| r.get::<_, String>(0),
            )
            .ok()
            .and_then(|a| serde_json::from_str(&a).ok())
            .unwrap_or_default()
    }

    fn albums_of(&self, artist: &Artist) -> anyhow::Result<Vec<LibraryAlbum>> {
        let albums = store::albums_of_metadata(self.conn, artist.metadata.id)?;
        library_albums(self.conn, albums)
    }

    fn track_files(&self, album_id: i64) -> anyhow::Result<Vec<FileFacts>> {
        Ok(
            store::track_files_where(self.conn, "WHERE f.album_id = ?1 ORDER BY f.id", [album_id])?
                .into_iter()
                .map(|f| FileFacts {
                    id: f.id,
                    quality: quality_of(&f.quality),
                    release_group: f.release_group,
                    date_added: parse_date(&f.date_added),
                    path: f.path,
                })
                .collect(),
        )
    }

    fn tracks_missing(&self, album_id: i64) -> anyhow::Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM tracks t JOIN album_releases r ON r.id = t.album_release_id
              WHERE r.album_id = ?1 AND r.monitored = 1 AND t.track_file_id = 0)",
            [album_id],
            |r| r.get(0),
        )?)
    }

    fn history(&self, album_id: i64) -> anyhow::Result<Vec<HistoryFacts>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT event_type, date, quality, download_id, source_title FROM history
              WHERE album_id = ?1 ORDER BY date DESC, id DESC",
        )?;
        let rows = stmt.query_map([album_id], |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (event, date, quality, download_id, source_title) = row?;
            out.push(HistoryFacts {
                event_type: event.unwrap_or(0),
                date: parse_date(&date).unwrap_or_default(),
                quality: quality_of(&serde_json::from_str(&quality).unwrap_or_default()),
                download_id,
                source_title,
            });
        }
        Ok(out)
    }

    fn blocklist(&self, artist_id: i64) -> anyhow::Result<Vec<BlocklistFacts>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT source_title, protocol, published_date, size, indexer, torrent_info_hash
               FROM blocklist WHERE artist_id = ?1",
        )?;
        let rows = stmt.query_map([artist_id], |r| {
            Ok(BlocklistFacts {
                source_title: r.get(0)?,
                protocol: parse_protocol(&r.get::<_, Option<String>>(1)?.unwrap_or_default()),
                published_date: r.get::<_, Option<String>>(2)?.as_deref().and_then(parse_date),
                size: r.get(3)?,
                indexer: r.get(4)?,
                torrent_info_hash: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn oldest_pending(&self, artist_id: i64, album_ids: &[i64]) -> anyhow::Result<Option<DateTime<Utc>>> {
        let pending = crate::music::downloads::pending::pending_of_artist(self.conn, artist_id)?;
        Ok(pending
            .into_iter()
            .filter(|p| p.album_ids.iter().any(|id| album_ids.contains(id)))
            .map(|p| p.release.publish_date)
            .min())
    }
}

/// `RemoteAlbum`: a release once the engine has looked at it.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteAlbum {
    pub release: ReleaseInfo,
    pub parsed: Option<ParsedAlbumInfo>,
    /// Shared: every decision about one artist holds the same copy.
    pub artist: Option<Arc<Artist>>,
    pub albums: Vec<LibraryAlbum>,
    pub download_allowed: bool,
    pub seed_configuration: Option<SeedConfiguration>,
    pub custom_format_score: i64,
    pub release_source: ReleaseSource,
}

impl RemoteAlbum {
    pub fn new(release: ReleaseInfo) -> RemoteAlbum {
        RemoteAlbum {
            release,
            parsed: None,
            artist: None,
            albums: Vec::new(),
            download_allowed: false,
            seed_configuration: None,
            custom_format_score: 0,
            release_source: ReleaseSource::Unknown,
        }
    }

    /// The parsed quality, Unknown when nothing was parsed.
    pub fn quality(&self) -> QualityModel {
        self.parsed
            .as_ref()
            .map(|p| p.quality.quality)
            .unwrap_or(QualityModel {
                quality_id: 0,
                version: 1,
                real: 0,
                is_repack: false,
            })
    }

    /// `IsRecentAlbum`: an album released in the last fourteen days.
    pub fn is_recent_album(&self, now: DateTime<Utc>) -> bool {
        let since = (now - chrono::Duration::days(14)).date_naive();
        self.albums.iter().any(|a| {
            a.album
                .release_date
                .as_deref()
                .and_then(parse_date)
                .is_some_and(|d| d.date_naive() >= since)
        })
    }

    pub fn album_ids(&self) -> Vec<i64> {
        self.albums.iter().map(|a| a.album.id).collect()
    }
}

/// `DownloadDecision`.
#[derive(Debug, Clone, PartialEq)]
pub struct MusicDecision {
    pub remote: RemoteAlbum,
    pub rejections: Vec<MusicRejection>,
}

impl MusicDecision {
    pub fn approved(&self) -> bool {
        self.rejections.is_empty()
    }

    pub fn temporarily_rejected(&self) -> bool {
        !self.rejections.is_empty() && self.rejections.iter().all(|r| r.kind == RejectionKind::Temporary)
    }

    pub fn rejected(&self) -> bool {
        self.rejections.iter().any(|r| r.kind == RejectionKind::Permanent)
    }
}

/// What a search was for, as the engine reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct MusicSearch {
    pub artist: Artist,
    pub albums: Vec<LibraryAlbum>,
    /// The album's title, for an album search; `None` for an artist's.
    pub album_title: Option<String>,
    pub user_invoked: bool,
    pub interactive: bool,
}

/// A release in the download queue, as `QueueSpecification` sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct QueuedAlbum {
    pub artist_id: i64,
    pub album_ids: Vec<i64>,
    pub quality: QualityModel,
    pub size: i64,
    pub failed_pending: bool,
}
