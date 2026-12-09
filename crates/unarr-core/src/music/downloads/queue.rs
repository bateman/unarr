//! `Queue` items, after Lidarr's `QueueService`: one per album of a
//! tracked download, with the id the UI addresses it by.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};

use super::tracked::TrackedAlbumDownload;
use crate::downloads::queue::{compare_time_left, hash_int31};
use crate::downloads::{QueueStatus, StatusMessage, TrackedDownloadState, TrackedDownloadStatus};
use crate::model::{Protocol, QualityModel};
use crate::music::decision::{QueuedAlbum, RemoteAlbum};
use crate::music::parser::remove_file_extension;

#[derive(Debug, Clone, PartialEq)]
pub struct AlbumQueueItem {
    pub id: i64,
    pub artist_id: Option<i64>,
    pub album_id: Option<i64>,
    pub quality: QualityModel,
    pub size: i64,
    pub title: String,
    pub size_left: i64,
    pub time_left: Option<Duration>,
    pub estimated_completion_time: Option<DateTime<Utc>>,
    pub added: Option<DateTime<Utc>>,
    pub status: QueueStatus,
    pub tracked_download_status: Option<TrackedDownloadStatus>,
    pub tracked_download_state: Option<TrackedDownloadState>,
    pub status_messages: Vec<StatusMessage>,
    pub error_message: Option<String>,
    pub download_id: Option<String>,
    /// Shared with the tracked download and its other albums' items.
    pub remote: Option<Arc<RemoteAlbum>>,
    pub protocol: Protocol,
    pub download_client: Option<String>,
    pub download_client_has_post_import_category: bool,
    pub indexer: Option<String>,
    pub output_path: Option<String>,
    /// The grab's `downloadForced`, as its history row recorded it.
    pub download_forced: bool,
}

/// `Handle(TrackedDownloadRefreshedEvent)`: the trackable downloads by
/// remaining time, one item per album.
pub fn build(tracked: &[&TrackedAlbumDownload], now: DateTime<Utc>) -> Vec<AlbumQueueItem> {
    let mut list: Vec<&TrackedAlbumDownload> = tracked.iter().copied().filter(|t| t.is_trackable).collect();
    list.sort_by(|a, b| compare_time_left(a.item.remaining_time, b.item.remaining_time));
    let mut out = Vec::new();
    for t in list {
        match t.remote.as_ref().filter(|r| !r.albums.is_empty()) {
            Some(remote) => {
                for album in remote.albums.iter() {
                    out.push(map_item(t, Some(album.album.id), now));
                }
            }
            None => out.push(map_item(t, None, now)),
        }
    }
    out
}

/// `MapQueueItem`.
fn map_item(t: &TrackedAlbumDownload, album_id: Option<i64>, now: DateTime<Utc>) -> AlbumQueueItem {
    let remote = t.remote.as_ref();
    let time_left = t.item.remaining_time;
    AlbumQueueItem {
        id: hash_int31(&format!(
            "trackedDownload-{}-{}-album{}",
            t.download_client,
            t.item.download_id,
            album_id.unwrap_or(0)
        )),
        artist_id: remote.and_then(|r| r.artist.as_ref()).map(|a| a.id),
        album_id,
        quality: remote.map(|r| r.quality()).unwrap_or(QualityModel {
            quality_id: 0,
            version: 1,
            real: 0,
            is_repack: false,
        }),
        size: t.item.total_size,
        title: remove_file_extension(&t.item.title),
        size_left: t.item.remaining_size,
        time_left,
        estimated_completion_time: time_left.and_then(|d| now.checked_add_signed(d)),
        added: t.added,
        status: QueueStatus::from_item(t.item.status),
        tracked_download_status: Some(t.status),
        tracked_download_state: Some(t.state),
        status_messages: t.status_messages.clone(),
        error_message: t.item.message.clone(),
        download_id: Some(t.item.download_id.clone()),
        remote: t.remote.clone(),
        protocol: t.protocol,
        download_client: Some(t.item.client.name.clone()),
        download_client_has_post_import_category: t.item.client.has_post_import_category,
        download_forced: t.download_forced,
        indexer: t.indexer.clone(),
        output_path: t.item.output_path.clone(),
    }
}

/// What the decision engine's `QueueSpecification` sees of the queue.
pub fn queued_albums(items: &[AlbumQueueItem]) -> Vec<QueuedAlbum> {
    let mut out: Vec<QueuedAlbum> = Vec::new();
    for item in items {
        let Some(remote) = &item.remote else {
            continue;
        };
        let Some(artist) = &remote.artist else {
            continue;
        };
        // One entry per download, its albums together.
        if out
            .iter()
            .any(|q| q.album_ids == remote.album_ids() && q.artist_id == artist.id && q.size == item.size)
        {
            continue;
        }
        out.push(QueuedAlbum {
            artist_id: artist.id,
            album_ids: remote.album_ids(),
            quality: remote.quality(),
            size: item.size,
            failed_pending: item.tracked_download_state == Some(TrackedDownloadState::FailedPending),
        });
    }
    out
}
