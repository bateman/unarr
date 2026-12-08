//! What happens to an album download that failed or was waved off:
//! Lidarr's `FailedDownloadService`, `IgnoredDownloadService`,
//! `RedownloadFailedDownloadService` and the rows their events leave in
//! the history, the blocklist and the download history.

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde_json::{json, Value};

use super::tracked::{download_event, history_by_download_id, DownloadHistoryRow, TrackedAlbumDownload};
use super::MusicDownloads;
use crate::downloadclients::DownloadItemStatus;
use crate::downloads::TrackedDownloadState;
use crate::music::decision::{history_event, parse_date};

/// `DownloadFailedEvent`.
#[derive(Debug, Clone, PartialEq)]
pub struct AlbumDownloadFailed {
    pub artist_id: i64,
    pub album_ids: Vec<i64>,
    pub skip_redownload: bool,
    pub interactive: bool,
}

/// The grabs of a download, newest first.
fn grabbed_history(conn: &Connection, download_id: &str) -> anyhow::Result<Vec<DownloadHistoryRow>> {
    Ok(history_by_download_id(conn, download_id)?
        .into_iter()
        .filter(|h| h.event_type == history_event::GRABBED)
        .collect())
}

/// `FailedDownloadService.Check`: an encrypted or failed item of a grab
/// becomes `DownloadFailedPending`.
pub fn check(conn: &Connection, t: &mut TrackedAlbumDownload) -> anyhow::Result<()> {
    if t.state != TrackedDownloadState::Downloading {
        return Ok(());
    }
    if t.item.is_encrypted || t.item.status == DownloadItemStatus::Failed {
        if grabbed_history(conn, t.download_id())?.is_empty() {
            t.warn(if t.item.is_encrypted {
                "Download is encrypted and wasn't grabbed by Lidarr, skipping automatic download handling"
            } else {
                "Download has failed wasn't grabbed by Lidarr, skipping automatic download handling"
            });
            return Ok(());
        }
        t.state = TrackedDownloadState::FailedPending;
    }
    Ok(())
}

/// `ProcessFailed`.
pub async fn process_failed(
    downloads: &MusicDownloads,
    t: &mut TrackedAlbumDownload,
    now: DateTime<Utc>,
) -> anyhow::Result<Option<AlbumDownloadFailed>> {
    if t.state != TrackedDownloadState::FailedPending {
        return Ok(None);
    }
    let mut failure = "Failed download detected".to_string();
    if t.item.is_encrypted {
        failure = "Encrypted download detected".into();
    } else if t.item.status == DownloadItemStatus::Failed {
        if let Some(m) = t.item.message.as_deref().filter(|m| !m.trim().is_empty()) {
            failure = m.to_string();
        }
    }
    let event = publish(downloads, Some(t), &failure, false, now).await?;
    t.state = TrackedDownloadState::Failed;
    Ok(event)
}

/// `MarkAsFailed(trackedDownload, skipRedownload)`: from the queue.
pub async fn mark_as_failed(
    downloads: &MusicDownloads,
    t: &TrackedAlbumDownload,
    skip_redownload: bool,
    now: DateTime<Utc>,
) -> anyhow::Result<Option<AlbumDownloadFailed>> {
    publish(
        downloads,
        Some(t),
        "Manually marked as failed",
        skip_redownload,
        now,
    )
    .await
}

/// `PublishDownloadFailedEvent` and its handlers: a `downloadFailed` row
/// per album, the blocklist row, the download history row, and the search
/// again.
async fn publish(
    downloads: &MusicDownloads,
    t: Option<&TrackedAlbumDownload>,
    message: &str,
    skip_redownload: bool,
    now: DateTime<Utc>,
) -> anyhow::Result<Option<AlbumDownloadFailed>> {
    let Some(t) = t.cloned() else {
        return Ok(None);
    };
    let message = message.to_string();
    let event = downloads
        .db()
        .call(move |conn| {
            let grabbed = grabbed_history(conn, t.download_id())?;
            let Some(first) = grabbed.first().cloned() else {
                return Ok(None);
            };
            let mut album_ids: Vec<i64> = Vec::new();
            for h in &grabbed {
                if !album_ids.contains(&h.album_id) {
                    album_ids.push(h.album_id);
                }
            }
            let (quality, source_title, download_id): (String, String, Option<String>) = conn.query_row(
                "SELECT quality, source_title, download_id FROM history WHERE download_id = ?1 AND event_type = ?2
                  ORDER BY date DESC, id DESC LIMIT 1",
                rusqlite::params![t.download_id(), history_event::GRABBED],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let data = &first.data;
            let text = |key: &str| data[key].as_str().map(String::from);
            let date = crate::time::format_utc_precise(now);
            let tx = conn.transaction()?;
            let remote = t.remote.as_ref();
            let release_group = remote
                .and_then(|r| r.parsed.as_ref())
                .map(|p| p.release_group.clone())
                .unwrap_or_else(|| text("releaseGroup"));
            let indexer = remote
                .map(|r| Some(r.release.indexer.clone()))
                .unwrap_or_else(|| text("indexer"));
            for album_id in &album_ids {
                let id = crate::store::sequence::next_id(&tx, "history")?;
                let row: Value = json!({
                    "downloadClient": text("downloadClient"),
                    "message": message,
                    "releaseGroup": release_group,
                    "size": t.item.total_size.to_string(),
                    "indexer": indexer,
                });
                tx.execute(
                    "INSERT INTO history (id, artist_id, album_id, track_id, source_title, date, quality, data, event_type, download_id)
                     VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?7, ?8, ?9)",
                    rusqlite::params![
                        id,
                        first.artist_id,
                        album_id,
                        source_title,
                        date,
                        quality,
                        row.to_string(),
                        history_event::DOWNLOAD_FAILED,
                        download_id,
                    ],
                )?;
            }
            // `BlocklistService.Handle(DownloadFailedEvent)`: by the
            // protocol the grab's data names.
            let protocol = text("protocol").unwrap_or_default();
            if protocol == "UsenetDownloadProtocol" || protocol == "TorrentDownloadProtocol" {
                let torrent_hash = if t.protocol == crate::model::Protocol::Torrent {
                    Some(t.item.download_id.clone())
                } else {
                    text("torrentInfoHash")
                };
                let torrent_hash = if protocol == "TorrentDownloadProtocol" { torrent_hash } else { None };
                let id = crate::store::sequence::next_id(&tx, "blocklist")?;
                tx.execute(
                    "INSERT INTO blocklist (id, artist_id, album_ids, source_title, quality, date, published_date, size,
                        protocol, indexer, message, torrent_info_hash, indexer_flags)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    rusqlite::params![
                        id,
                        first.artist_id,
                        serde_json::to_string(&album_ids)?,
                        source_title,
                        quality,
                        date,
                        text("publishedDate")
                            .as_deref()
                            .and_then(parse_date)
                            .map(crate::time::format_utc_precise),
                        text("size").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
                        protocol,
                        text("indexer"),
                        message,
                        torrent_hash,
                        text("indexerFlags").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
                    ],
                )?;
            }
            let id = crate::store::sequence::next_id(&tx, "download_history")?;
            tx.execute(
                "INSERT INTO download_history (id, event_type, artist_id, download_id, source_title, date, protocol,
                    indexer_id, download_client_id, release, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, NULL, ?9)",
                rusqlite::params![
                    id,
                    download_event::FAILED,
                    first.artist_id,
                    t.download_id(),
                    source_title,
                    date,
                    crate::music::decision::protocol_name(t.protocol),
                    t.download_client,
                    json!({
                        "downloadClient": t.item.client.kind.display_name(),
                        "downloadClientName": t.item.client.name,
                    })
                    .to_string(),
                ],
            )?;
            tx.commit()?;
            Ok(Some(AlbumDownloadFailed {
                artist_id: first.artist_id,
                album_ids,
                skip_redownload,
                interactive: text("releaseSource").as_deref() == Some("InteractiveSearch"),
            }))
        })
        .await?;
    if let Some(event) = &event {
        redownload(downloads, event, now).await;
    }
    Ok(event)
}

/// `RedownloadFailedDownloadService.Handle(DownloadFailedEvent)`.
pub async fn redownload(downloads: &MusicDownloads, event: &AlbumDownloadFailed, now: DateTime<Utc>) {
    if event.skip_redownload {
        return;
    }
    let config = downloads
        .db()
        .call(|conn| {
            let flag = |key: &str| -> anyhow::Result<bool> {
                Ok(crate::store::config::config(conn, key)?
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(true))
            };
            Ok((
                flag("AutoRedownloadFailed")?,
                flag("AutoRedownloadFailedFromInteractiveSearch")?,
            ))
        })
        .await;
    let Ok((auto, interactive)) = config else {
        return;
    };
    if !auto || (event.interactive && !interactive) {
        return;
    }
    let Some(queue) = downloads.commands() else {
        return;
    };
    let artist_id = event.artist_id;
    let album_count = downloads
        .db()
        .call(move |conn| {
            Ok(conn.query_row(
                "SELECT count(*) FROM albums b JOIN artists a ON a.artist_metadata_id = b.artist_metadata_id
                  WHERE a.id = ?1",
                [artist_id],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .await
        .unwrap_or(0);
    let body = if event.album_ids.len() > 1 && event.album_ids.len() as i64 == album_count {
        crate::commands::CommandBody::ArtistSearch { artist_id }
    } else {
        crate::commands::CommandBody::AlbumSearch {
            album_ids: event.album_ids.clone(),
        }
    };
    if let Err(e) = queue
        .push(
            body,
            crate::commands::CommandPriority::Normal,
            crate::commands::CommandTrigger::Unspecified,
            now,
        )
        .await
    {
        tracing::warn!(error = %e, "failed to queue the search after a failed download");
    }
}

/// `IgnoredDownloadService.IgnoreDownload`: `false` when the artist is
/// unknown.
pub async fn ignore_download(
    downloads: &MusicDownloads,
    t: &TrackedAlbumDownload,
    now: DateTime<Utc>,
) -> anyhow::Result<bool> {
    let Some(remote) = t.remote.clone() else {
        return Ok(false);
    };
    let Some(artist) = remote.artist.clone() else {
        return Ok(false);
    };
    let t = t.clone();
    downloads
        .db()
        .call(move |conn| {
            let date = crate::time::format_utc_precise(now);
            let tx = conn.transaction()?;
            let quality = remote.quality();
            let quality = json!({
                "quality": quality.quality_id,
                "revision": {"version": quality.version, "real": quality.real, "isRepack": quality.is_repack},
            });
            for album in remote.albums.iter() {
                let id = crate::store::sequence::next_id(&tx, "history")?;
                tx.execute(
                    "INSERT INTO history (id, artist_id, album_id, track_id, source_title, date, quality, data, event_type, download_id)
                     VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?7, ?8, ?9)",
                    rusqlite::params![
                        id,
                        artist.id,
                        album.album.id,
                        t.item.title,
                        date,
                        quality.to_string(),
                        json!({
                            "downloadClient": t.item.client.kind.display_name(),
                            "message": "Manually ignored",
                        })
                        .to_string(),
                        history_event::DOWNLOAD_IGNORED,
                        t.item.download_id,
                    ],
                )?;
            }
            let id = crate::store::sequence::next_id(&tx, "download_history")?;
            tx.execute(
                "INSERT INTO download_history (id, event_type, artist_id, download_id, source_title, date, protocol,
                    indexer_id, download_client_id, release, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, NULL, ?9)",
                rusqlite::params![
                    id,
                    download_event::IGNORED,
                    artist.id,
                    t.item.download_id,
                    t.item.title,
                    date,
                    crate::music::decision::protocol_name(t.protocol),
                    t.download_client,
                    json!({
                        "downloadClient": t.item.client.kind.display_name(),
                        "downloadClientName": t.item.client.name,
                    })
                    .to_string(),
                ],
            )?;
            tx.commit()?;
            Ok(true)
        })
        .await
}
