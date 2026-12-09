//! Lidarr's identification fixtures, ported.
//!
//! The builders below write out what FizzWare.NBuilder gives the C# tests:
//! a string property is its name followed by the item's sequence number
//! (`Title1`, `Title2`, ...), a number is the sequence number, a date is
//! today's, and a class or collection property is left null or empty. A
//! test overrides what it sets with `.With(...)`.

mod album_distance;
mod candidates;
mod distance;
mod grouping;
mod mapping;
mod track_distance;

use std::sync::Arc;

use chrono::NaiveDate;

use super::model::{AlbumInfo, ArtistRef, LocalTrack, Medium, ReleaseInfo, TrackInfo};
use crate::music::tags::ParsedTrackInfo;

/// NBuilder's `DateTime` for the first item: today.
pub(crate) fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// `Builder<ArtistMetadata>.CreateNew().With(x => x.Name = name)`.
pub(crate) fn given_artist(name: &str) -> Arc<ArtistRef> {
    Arc::new(ArtistRef {
        id: 1,
        foreign_artist_id: "ForeignArtistId1".into(),
        name: name.into(),
    })
}

/// `Builder<Track>` item `i` (1-based), with its artist.
pub(crate) fn nbuilder_track(i: i32, artist: &Arc<ArtistRef>) -> TrackInfo {
    TrackInfo {
        id: i as i64,
        album_release_id: i as i64,
        foreign_track_id: format!("ForeignTrackId{i}"),
        old_foreign_track_ids: Vec::new(),
        foreign_recording_id: format!("ForeignRecordingId{i}"),
        old_foreign_recording_ids: Vec::new(),
        title: format!("Title{i}"),
        track_number: format!("TrackNumber{i}"),
        absolute_track_number: i,
        duration: i as i64,
        medium_number: i,
        artist: artist.clone(),
    }
}

/// `Builder<Track>.CreateListOfSize(count).All().With(ArtistMetadata)`.
pub(crate) fn nbuilder_tracks(count: i32, artist: &Arc<ArtistRef>) -> Vec<TrackInfo> {
    (1..=count).map(|i| nbuilder_track(i, artist)).collect()
}

/// `Builder<Medium>.CreateListOfSize(count)`.
pub(crate) fn nbuilder_media(count: i32) -> Vec<Medium> {
    (1..=count)
        .map(|i| Medium {
            number: i,
            name: format!("Name{i}"),
            format: format!("Format{i}"),
        })
        .collect()
}

/// `Builder<Album>.CreateNew()` with its title and artist.
pub(crate) fn nbuilder_album(title: &str, artist: &Arc<ArtistRef>) -> AlbumInfo {
    AlbumInfo {
        id: 1,
        foreign_album_id: "ForeignAlbumId1".into(),
        title: title.into(),
        release_date: Some(today()),
        album_type: "AlbumType1".into(),
        secondary_types: Vec::new(),
        artist: artist.clone(),
    }
}

/// `Builder<AlbumRelease>.CreateNew()` with its tracks, title, album and
/// media; country and label as the fixtures set them.
pub(crate) fn nbuilder_release(
    title: &str,
    tracks: Vec<TrackInfo>,
    album: AlbumInfo,
    media: Vec<Medium>,
    country: Vec<String>,
    label: Vec<String>,
) -> ReleaseInfo {
    ReleaseInfo {
        id: 1,
        album_id: 1,
        foreign_release_id: "ForeignReleaseId1".into(),
        old_foreign_release_ids: Vec::new(),
        title: title.into(),
        status: "Status1".into(),
        label,
        disambiguation: "Disambiguation1".into(),
        country,
        release_date: Some(today()),
        media,
        track_count: 1,
        monitored: false,
        tracks,
        album: Arc::new(album),
    }
}

/// `Builder<ParsedTrackInfo>` item `i` (1-based), nothing overridden.
/// `Duration` (a `TimeSpan`) is left at zero: no fixture reads it, every
/// track's own duration being under a second.
pub(crate) fn nbuilder_parsed_track_info(i: i32) -> ParsedTrackInfo {
    ParsedTrackInfo {
        title: Some(format!("Title{i}")),
        clean_title: Some(format!("CleanTitle{i}")),
        artist_title: Some(format!("ArtistTitle{i}")),
        album_title: Some(format!("AlbumTitle{i}")),
        artist_mbid: Some(format!("ArtistMBId{i}")),
        album_mbid: Some(format!("AlbumMBId{i}")),
        release_mbid: Some(format!("ReleaseMBId{i}")),
        recording_mbid: Some(format!("RecordingMBId{i}")),
        track_mbid: Some(format!("TrackMBId{i}")),
        disc_number: i,
        disc_count: i,
        year: i as u32,
        label: Some(format!("Label{i}")),
        catalog_number: Some(format!("CatalogNumber{i}")),
        disambiguation: Some(format!("Disambiguation{i}")),
        release_group: Some(format!("ReleaseGroup{i}")),
        release_hash: Some(format!("ReleaseHash{i}")),
        ..Default::default()
    }
}

/// `Builder<LocalTrack>` item `i` (1-based) with its tags.
pub(crate) fn nbuilder_local_track(i: i32, info: ParsedTrackInfo) -> LocalTrack {
    LocalTrack {
        path: format!("Path{i}"),
        size: i as i64,
        file_track_info: info,
        ..Default::default()
    }
}
