//! What identification works on: the files with their tags (`LocalTrack`),
//! grouped as one release each (`LocalAlbumRelease`), and the candidate
//! releases, from the library or the metadata server, with their album,
//! artist, media and tracks.

use std::sync::Arc;

use chrono::NaiveDate;

use super::distance::Distance;
use crate::music::tags::ParsedTrackInfo;

/// `ArtistMetadata`, the fields identification reads.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArtistRef {
    /// `ArtistMetadata.Id` in the library, 0 for a remote one.
    pub id: i64,
    pub foreign_artist_id: String,
    pub name: String,
}

/// `Track`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackInfo {
    pub id: i64,
    pub album_release_id: i64,
    pub foreign_track_id: String,
    pub old_foreign_track_ids: Vec<String>,
    pub foreign_recording_id: String,
    pub old_foreign_recording_ids: Vec<String>,
    pub title: String,
    pub track_number: String,
    pub absolute_track_number: i32,
    /// Milliseconds.
    pub duration: i64,
    pub medium_number: i32,
    pub artist: Arc<ArtistRef>,
}

/// `Medium`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Medium {
    pub number: i32,
    pub name: String,
    pub format: String,
}

/// `Album`, the fields identification reads.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AlbumInfo {
    pub id: i64,
    pub foreign_album_id: String,
    pub title: String,
    pub release_date: Option<NaiveDate>,
    pub album_type: String,
    pub secondary_types: Vec<String>,
    pub artist: Arc<ArtistRef>,
}

/// `AlbumRelease` with its album and its tracks loaded.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReleaseInfo {
    pub id: i64,
    pub album_id: i64,
    pub foreign_release_id: String,
    pub old_foreign_release_ids: Vec<String>,
    pub title: String,
    pub status: String,
    pub label: Vec<String>,
    pub disambiguation: String,
    pub country: Vec<String>,
    pub release_date: Option<NaiveDate>,
    pub media: Vec<Medium>,
    pub track_count: i32,
    pub monitored: bool,
    pub tracks: Vec<TrackInfo>,
    pub album: Arc<AlbumInfo>,
}

/// A track file already in the library, as a candidate brings it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExistingFile {
    pub id: i64,
    pub path: String,
    pub size: i64,
}

/// `CandidateAlbumRelease`.
#[derive(Debug, Clone)]
pub struct CandidateRelease {
    pub release: Arc<ReleaseInfo>,
    pub existing_tracks: Vec<ExistingFile>,
}

/// `LocalTrack`, the parts identification reads and writes.
#[derive(Debug, Clone, Default)]
pub struct LocalTrack {
    pub path: String,
    pub size: i64,
    pub file_track_info: ParsedTrackInfo,
    pub acoust_id_results: Option<Vec<String>>,
    /// A file of the library a candidate brought along.
    pub existing_file: bool,
    pub additional_file: bool,
    /// What identification decided: the release and the track.
    pub release: Option<Arc<ReleaseInfo>>,
    pub track: Option<TrackInfo>,
    pub distance: Option<Distance>,
}

/// `TrackMapping`: local tracks (by path) assigned to tracks of the
/// release (by index into its tracks), with what is left on either side.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackMapping {
    pub mapping: Vec<(String, usize, Distance)>,
    pub local_extra: Vec<String>,
    pub mb_extra: Vec<usize>,
}

impl TrackMapping {
    pub fn of(&self, path: &str) -> Option<(usize, &Distance)> {
        self.mapping
            .iter()
            .find(|(p, _, _)| p == path)
            .map(|(_, t, d)| (*t, d))
    }
}

/// `LocalAlbumRelease`.
#[derive(Debug, Clone, Default)]
pub struct LocalAlbumRelease {
    pub local_tracks: Vec<LocalTrack>,
    pub distance: Distance,
    pub album_release: Option<Arc<ReleaseInfo>>,
    pub existing_tracks: Vec<LocalTrack>,
    pub track_mapping: TrackMapping,
}

impl LocalAlbumRelease {
    pub fn new(local_tracks: Vec<LocalTrack>) -> LocalAlbumRelease {
        LocalAlbumRelease {
            local_tracks,
            ..Default::default()
        }
    }

    /// `TrackCount`.
    pub fn track_count(&self) -> usize {
        self.local_tracks.len()
    }

    /// `PopulateMatch`: the library's files of the release join the
    /// local tracks, and each gets the release and its track.
    pub fn populate_match(&mut self) {
        let Some(release) = self.album_release.clone() else {
            return;
        };
        for e in std::mem::take(&mut self.existing_tracks) {
            if !self.local_tracks.iter().any(|t| t.path == e.path) {
                self.local_tracks.push(e);
            }
        }
        for t in &mut self.local_tracks {
            t.release = Some(release.clone());
            if let Some((track, distance)) = self.track_mapping.of(&t.path) {
                t.track = release.tracks.get(track).cloned();
                t.distance = Some(distance.clone());
            }
        }
    }
}

/// `MostCommon`: the value most of the items have, the first seen of the
/// most frequent ones.
pub fn most_common<T: PartialEq + Clone>(items: impl IntoIterator<Item = T>) -> Option<T> {
    let mut groups: Vec<(T, usize)> = Vec::new();
    for item in items {
        match groups.iter_mut().find(|(v, _)| *v == item) {
            Some((_, n)) => *n += 1,
            None => groups.push((item, 1)),
        }
    }
    let max = groups.iter().map(|(_, n)| *n).max()?;
    groups.into_iter().find(|(_, n)| *n == max).map(|(v, _)| v)
}
