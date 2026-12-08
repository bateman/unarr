//! `AlbumDistanceFixture`.

use std::sync::Arc;

use chrono::{Datelike, NaiveDate};

use super::{
    given_artist, nbuilder_album, nbuilder_local_track, nbuilder_media, nbuilder_parsed_track_info,
    nbuilder_release, nbuilder_tracks, today,
};
use crate::music::countries;
use crate::music::identification::calculator::{album_release_distance, total_track_number, track_distance};
use crate::music::identification::model::{
    AlbumInfo, ArtistRef, LocalTrack, ReleaseInfo, TrackInfo, TrackMapping,
};
use crate::music::parser::clean_track_title;
use crate::music::tags::ParsedTrackInfo;

/// `GivenTracks`: on the first medium.
fn given_tracks(count: i32) -> Vec<TrackInfo> {
    let artist = given_artist("artist");
    nbuilder_tracks(count, &artist)
        .into_iter()
        .map(|t| TrackInfo {
            medium_number: 1,
            ..t
        })
        .collect()
}

/// `GivenLocalTrack`: the tags the track and release would have.
/// `Builder<LocalTrack>.CreateNew()` gives every one the path `Path1`; the
/// C# mapping tells them apart by reference, so each gets its own here.
fn given_local_track(i: i32, track: &TrackInfo, release: &ReleaseInfo) -> LocalTrack {
    let info = ParsedTrackInfo {
        title: Some(track.title.clone()),
        clean_title: Some(clean_track_title(&track.title)),
        album_title: Some(release.title.clone()),
        disambiguation: Some(release.disambiguation.clone()),
        release_mbid: Some(release.foreign_release_id.clone()),
        artist_title: Some(track.artist.name.clone()),
        track_numbers: vec![track.absolute_track_number],
        disc_count: release.media.len() as i32,
        disc_number: track.medium_number,
        recording_mbid: Some(track.foreign_recording_id.clone()),
        country: countries::find("US"),
        label: release.label.first().cloned(),
        year: release.album.release_date.map(|d| d.year() as u32).unwrap_or(0),
        ..nbuilder_parsed_track_info(1)
    };
    nbuilder_local_track(i, info)
}

fn given_local_tracks(tracks: &[TrackInfo], release: &ReleaseInfo) -> Vec<LocalTrack> {
    tracks
        .iter()
        .enumerate()
        .map(|(i, t)| given_local_track(i as i32 + 1, t, release))
        .collect()
}

/// `GivenAlbumRelease`.
fn given_album_release(title: &str, tracks: &[TrackInfo]) -> ReleaseInfo {
    let artist = given_artist("artist");
    let album = nbuilder_album(title, &artist);
    let media = nbuilder_media(tracks.iter().map(|t| t.medium_number).max().unwrap_or(0));
    nbuilder_release(
        title,
        tracks.to_vec(),
        album,
        media,
        vec!["United States".into()],
        vec!["label".into()],
    )
}

/// `GivenMapping`: the local tracks zipped with the release's, in order.
fn given_mapping(local: &[LocalTrack], remote: &[TrackInfo]) -> TrackMapping {
    let mapping: Vec<(String, usize, _)> = local
        .iter()
        .zip(remote.iter())
        .enumerate()
        .map(|(i, (l, r))| {
            (
                l.path.clone(),
                i,
                track_distance(l, r, total_track_number(r, remote), false),
            )
        })
        .collect();
    TrackMapping {
        local_extra: local.iter().skip(mapping.len()).map(|l| l.path.clone()).collect(),
        mb_extra: (mapping.len()..remote.len()).collect(),
        mapping,
    }
}

/// `release.Album.Value.ArtistMetadata = ...`.
fn set_album_artist(release: &mut ReleaseInfo, artist: ArtistRef) {
    release.album = Arc::new(AlbumInfo {
        artist: Arc::new(artist),
        ..(*release.album).clone()
    });
}

fn set_album_release_date(release: &mut ReleaseInfo, date: Option<NaiveDate>) {
    release.album = Arc::new(AlbumInfo {
        release_date: date,
        ..(*release.album).clone()
    });
}

#[test]
fn test_identical_albums() {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let mapping = given_mapping(&local, &tracks);

    assert_eq!(
        album_release_distance(&local, &release, &mapping).normalized_distance(),
        0.0
    );
}

#[test]
fn test_incomplete_album() {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let mut local = given_local_tracks(&tracks, &release);
    local.remove(1);
    let mapping = given_mapping(&local, &tracks);

    let dist = album_release_distance(&local, &release, &mapping);
    assert_ne!(dist.normalized_distance(), 0.0);
    assert!(dist.normalized_distance() < 0.2);
}

#[test]
fn test_global_artists_differ() {
    let tracks = given_tracks(3);
    let mut release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let mapping = given_mapping(&local, &tracks);

    set_album_artist(
        &mut release,
        ArtistRef {
            id: 1,
            foreign_artist_id: "ForeignArtistId1".into(),
            name: "different artist".into(),
        },
    );

    assert_ne!(
        album_release_distance(&local, &release, &mapping).normalized_distance(),
        0.0
    );
}

#[test]
fn test_comp_track_artists_match() {
    let tracks = given_tracks(3);
    let mut release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let mapping = given_mapping(&local, &tracks);

    set_album_artist(
        &mut release,
        ArtistRef {
            id: 1,
            foreign_artist_id: "89ad4ac3-39f7-470e-963a-56509c546377".into(),
            name: "Various Artists".into(),
        },
    );

    assert_eq!(
        album_release_distance(&local, &release, &mapping).normalized_distance(),
        0.0
    );
}

#[test]
fn test_tracks_out_of_order() {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let local: Vec<LocalTrack> = [1, 3, 2].iter().map(|x| local[x - 1].clone()).collect();
    let mapping = given_mapping(&local, &tracks);

    let dist = album_release_distance(&local, &release, &mapping);
    assert_ne!(dist.normalized_distance(), 0.0);
    assert!(dist.normalized_distance() < 0.2);
}

#[test]
fn test_two_medium_release() {
    let mut tracks = given_tracks(3);
    tracks[2].absolute_track_number = 1;
    tracks[2].medium_number = 2;
    let release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let mapping = given_mapping(&local, &tracks);

    assert_eq!(
        album_release_distance(&local, &release, &mapping).normalized_distance(),
        0.0
    );
}

#[test]
fn test_absolute_track_numbering() {
    let mut tracks = given_tracks(3);
    tracks[2].absolute_track_number = 1;
    tracks[2].medium_number = 2;
    let release = given_album_release("album", &tracks);
    let mut local = given_local_tracks(&tracks, &release);
    local[2].file_track_info.disc_number = 2;
    local[2].file_track_info.track_numbers = vec![3];

    let mapping = given_mapping(&local, &tracks);

    assert_eq!(
        album_release_distance(&local, &release, &mapping).normalized_distance(),
        0.0
    );
}

/// `dates`: none, 2007-01-01 and now.
fn dates() -> [Option<NaiveDate>; 3] {
    [None, NaiveDate::from_ymd_opt(2007, 1, 1), Some(today())]
}

/// The check both `test_null_*_year` share: no year, or the tags' year,
/// costs nothing.
fn assert_year_result(local: &[LocalTrack], date: Option<NaiveDate>, result: f64) {
    let date_year = date.map(|d| d.year()).unwrap_or(0);
    if date.is_none() || local[0].file_track_info.year as i32 == date_year {
        assert_eq!(result, 0.0, "{date:?}");
    } else {
        assert_ne!(result, 0.0, "{date:?}");
    }
}

fn null_album_year(release_date: Option<NaiveDate>) {
    let tracks = given_tracks(3);
    let mut release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let mapping = given_mapping(&local, &tracks);

    set_album_release_date(&mut release, None);
    release.release_date = release_date;

    let result = album_release_distance(&local, &release, &mapping).normalized_distance();
    assert_year_result(&local, release_date, result);
}

#[test]
fn test_null_album_year_none() {
    null_album_year(dates()[0]);
}

#[test]
fn test_null_album_year_2007() {
    null_album_year(dates()[1]);
}

#[test]
fn test_null_album_year_now() {
    null_album_year(dates()[2]);
}

fn null_release_year(album_date: Option<NaiveDate>) {
    let tracks = given_tracks(3);
    let mut release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    let mapping = given_mapping(&local, &tracks);

    set_album_release_date(&mut release, album_date);
    release.release_date = None;

    let result = album_release_distance(&local, &release, &mapping).normalized_distance();
    assert_year_result(&local, album_date, result);
}

#[test]
fn test_null_release_year_none() {
    null_release_year(dates()[0]);
}

#[test]
fn test_null_release_year_2007() {
    null_release_year(dates()[1]);
}

#[test]
fn test_null_release_year_now() {
    null_release_year(dates()[2]);
}
