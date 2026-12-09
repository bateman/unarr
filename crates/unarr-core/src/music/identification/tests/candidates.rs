//! `CandidateServiceFixture` (`GetCandidatesFixture`).

use std::sync::Arc;

use chrono::Datelike;

use super::{
    given_artist, nbuilder_album, nbuilder_local_track, nbuilder_media, nbuilder_parsed_track_info,
    nbuilder_release, nbuilder_tracks,
};
use crate::music::countries;
use crate::music::identification::candidates::{
    db_candidates_from_fingerprint, db_candidates_from_tags, Library, LibraryArtist, Overrides,
};
use crate::music::identification::model::{
    AlbumInfo, ArtistRef, CandidateRelease, ExistingFile, LocalAlbumRelease, LocalTrack, ReleaseInfo,
    TrackInfo,
};
use crate::music::tags::ParsedTrackInfo;

/// The mocked services: Moq's loose mocks answer what a test set up, and
/// nothing (null, an empty list) to the rest.
#[derive(Default)]
struct MockLibrary {
    /// `GetReleaseByForeignReleaseId(id, true)`.
    release_by_foreign_id: Vec<(String, Arc<ReleaseInfo>)>,
    /// `GetReleasesByRecordingIds(It.IsAny)`.
    releases_by_recording_ids: Vec<Arc<ReleaseInfo>>,
}

impl Library for MockLibrary {
    fn release_by_foreign_id(&self, id: &str) -> Option<Arc<ReleaseInfo>> {
        self.release_by_foreign_id
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, r)| r.clone())
    }
    fn releases_by_album(&self, _: i64) -> Vec<Arc<ReleaseInfo>> {
        Vec::new()
    }
    fn albums_of_artist(&self, _: i64) -> Vec<Arc<AlbumInfo>> {
        Vec::new()
    }
    fn artists(&self) -> Vec<LibraryArtist> {
        Vec::new()
    }
    fn artist_by_foreign_id(&self, _: &str) -> Option<Arc<ArtistRef>> {
        None
    }
    fn releases_by_recording_ids(&self, _: &[String]) -> Vec<Arc<ReleaseInfo>> {
        self.releases_by_recording_ids.clone()
    }
    fn files_by_album(&self, _: i64) -> Vec<ExistingFile> {
        Vec::new()
    }
}

fn given_tracks(count: i32) -> Vec<TrackInfo> {
    nbuilder_tracks(count, &given_artist("artist"))
}

/// `GivenParsedTrackInfo`: a null `ForeignReleaseId` is a null tag.
fn given_parsed_track_info(track: &TrackInfo, release: &ReleaseInfo) -> ParsedTrackInfo {
    ParsedTrackInfo {
        title: Some(track.title.clone()),
        album_title: Some(release.title.clone()),
        disambiguation: Some(release.disambiguation.clone()),
        release_mbid: Some(release.foreign_release_id.clone()).filter(|id| !id.is_empty()),
        artist_title: Some(track.artist.name.clone()),
        track_numbers: vec![track.absolute_track_number],
        recording_mbid: Some(track.foreign_recording_id.clone()),
        country: countries::find("US"),
        label: release.label.first().cloned(),
        year: release.album.release_date.expect("NBuilder sets the date").year() as u32,
        ..nbuilder_parsed_track_info(1)
    }
}

fn given_local_tracks(tracks: &[TrackInfo], release: &ReleaseInfo) -> Vec<LocalTrack> {
    tracks
        .iter()
        .enumerate()
        .map(|(i, t)| nbuilder_local_track(i as i32 + 1, given_parsed_track_info(t, release)))
        .collect()
}

/// `GivenAlbumRelease`, its `ForeignReleaseId` null (empty here).
fn given_album_release(title: &str, tracks: &[TrackInfo]) -> ReleaseInfo {
    let artist = given_artist("artist");
    ReleaseInfo {
        foreign_release_id: String::new(),
        ..nbuilder_release(
            title,
            tracks.to_vec(),
            nbuilder_album(title, &artist),
            nbuilder_media(1),
            Vec::new(),
            vec!["label".into()],
        )
    }
}

fn given_local_album_release() -> LocalAlbumRelease {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    LocalAlbumRelease::new(given_local_tracks(&tracks, &release))
}

/// `BeEquivalentTo(new List<CandidateAlbumRelease> { new(release) })`: the
/// release, no existing files.
fn assert_single_candidate(candidates: &[CandidateRelease], release: &ReleaseInfo) {
    assert_eq!(candidates.len(), 1);
    assert_eq!(*candidates[0].release, *release);
    assert!(candidates[0].existing_tracks.is_empty());
}

#[test]
fn get_candidates_by_fingerprint_should_not_fail_if_fingerprint_lookup_returned_null() {
    // The fingerprint lookup the C# mocks to leave `AcoustIdResults` null
    // is not called by `GetDbCandidatesFromFingerprint`: the files simply
    // have none.
    let library = MockLibrary::default();
    let mut local = given_local_album_release();
    for t in &mut local.local_tracks {
        t.acoust_id_results = None;
    }

    assert!(db_candidates_from_fingerprint(&library, &local, &Overrides::default(), false).is_empty());
}

#[test]
fn get_candidates_should_only_return_specified_release_if_set() {
    let library = MockLibrary::default();
    let tracks = given_tracks(3);
    let release = Arc::new(given_album_release("album", &tracks));
    let local = LocalAlbumRelease::new(given_local_tracks(&tracks, &release));
    let overrides = Overrides {
        release: Some(release.clone()),
        ..Default::default()
    };

    assert_single_candidate(
        &db_candidates_from_tags(&library, &local, &overrides, false),
        &release,
    );
}

#[test]
fn get_candidates_should_use_consensus_release_id() {
    let tracks = given_tracks(3);
    let mut release = given_album_release("album", &tracks);
    release.foreign_release_id = "xxx".into();
    let release = Arc::new(release);
    let local = LocalAlbumRelease::new(given_local_tracks(&tracks, &release));

    let library = MockLibrary {
        release_by_foreign_id: vec![("xxx".into(), release.clone())],
        ..Default::default()
    };

    assert_single_candidate(
        &db_candidates_from_tags(&library, &local, &Overrides::default(), false),
        &release,
    );
}
