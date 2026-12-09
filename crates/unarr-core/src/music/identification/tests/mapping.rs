//! `TrackMappingFixture`.

use chrono::Datelike;

use super::{
    given_artist, nbuilder_album, nbuilder_local_track, nbuilder_media, nbuilder_parsed_track_info,
    nbuilder_release, nbuilder_tracks,
};
use crate::music::countries;
use crate::music::identification::model::{LocalTrack, ReleaseInfo, TrackInfo, TrackMapping};
use crate::music::identification::service::map_release_tracks;
use crate::music::parser::clean_track_title;
use crate::music::tags::ParsedTrackInfo;

/// `GivenTracks`: NBuilder's medium numbers (1, 2, 3...) kept.
fn given_tracks(count: i32) -> Vec<TrackInfo> {
    nbuilder_tracks(count, &given_artist("artist"))
}

/// `GivenParsedTrackInfo`.
fn given_parsed_track_info(track: &TrackInfo, release: &ReleaseInfo) -> ParsedTrackInfo {
    ParsedTrackInfo {
        title: Some(track.title.clone()),
        clean_title: Some(clean_track_title(&track.title)),
        album_title: Some(release.title.clone()),
        disambiguation: Some(release.disambiguation.clone()),
        release_mbid: Some(release.foreign_release_id.clone()),
        artist_title: Some(track.artist.name.clone()),
        track_numbers: vec![track.absolute_track_number],
        recording_mbid: Some(track.foreign_recording_id.clone()),
        country: countries::find("US"),
        label: release.label.first().cloned(),
        year: release.album.release_date.expect("NBuilder sets the date").year() as u32,
        ..nbuilder_parsed_track_info(1)
    }
}

/// `GivenLocalTracks`: `Builder<LocalTrack>.CreateListOfSize(count)`, so
/// `Path1`, `Path2`...
fn given_local_tracks(tracks: &[TrackInfo], release: &ReleaseInfo) -> Vec<LocalTrack> {
    tracks
        .iter()
        .enumerate()
        .map(|(i, t)| nbuilder_local_track(i as i32 + 1, given_parsed_track_info(t, release)))
        .collect()
}

/// `GivenAlbumRelease`.
fn given_album_release(title: &str, tracks: &[TrackInfo]) -> ReleaseInfo {
    let artist = given_artist("artist");
    nbuilder_release(
        title,
        tracks.to_vec(),
        nbuilder_album(title, &artist),
        nbuilder_media(1),
        Vec::new(),
        vec!["label".into()],
    )
}

/// `Mapping.ToDictionary(x => x.Key, y => y.Value.Item1)`, by path and
/// track index, in an order that compares as a dictionary.
fn mapped(result: &TrackMapping) -> Vec<(String, usize)> {
    let mut m: Vec<(String, usize)> = result.mapping.iter().map(|(p, t, _)| (p.clone(), *t)).collect();
    m.sort();
    m
}

fn expected(pairs: &[(&LocalTrack, usize)]) -> Vec<(String, usize)> {
    let mut m: Vec<(String, usize)> = pairs.iter().map(|(l, t)| (l.path.clone(), *t)).collect();
    m.sort();
    m
}

#[test]
fn test_reorder_when_track_numbers_incorrect() {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let mut local = given_local_tracks(&tracks, &release);

    local[2].file_track_info.track_numbers = vec![2];
    local[1].file_track_info.track_numbers = vec![3];
    let local: Vec<LocalTrack> = [0, 2, 1].iter().map(|&x| local[x].clone()).collect();

    let result = map_release_tracks(&local, &tracks);

    assert_eq!(
        mapped(&result),
        expected(&[(&local[0], 0), (&local[1], 2), (&local[2], 1)])
    );
    assert!(result.local_extra.is_empty());
    assert!(result.mb_extra.is_empty());
}

#[test]
fn test_order_works_with_invalid_track_numbers() {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let mut local = given_local_tracks(&tracks, &release);

    for track in &mut local {
        track.file_track_info.track_numbers = vec![1];
    }

    let result = map_release_tracks(&local, &tracks);

    assert_eq!(
        mapped(&result),
        expected(&[(&local[0], 0), (&local[1], 1), (&local[2], 2)])
    );
    assert!(result.local_extra.is_empty());
    assert!(result.mb_extra.is_empty());
}

#[test]
fn test_order_works_with_missing_tracks() {
    let tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let mut local = given_local_tracks(&tracks, &release);
    local.remove(1);

    let result = map_release_tracks(&local, &tracks);

    assert_eq!(mapped(&result), expected(&[(&local[0], 0), (&local[1], 2)]));
    assert!(result.local_extra.is_empty());
    assert_eq!(result.mb_extra, vec![1]);
}

#[test]
fn test_order_works_with_extra_tracks() {
    let mut tracks = given_tracks(3);
    let release = given_album_release("album", &tracks);
    let local = given_local_tracks(&tracks, &release);
    tracks.remove(1);

    let result = map_release_tracks(&local, &tracks);

    assert_eq!(mapped(&result), expected(&[(&local[0], 0), (&local[2], 1)]));
    assert_eq!(result.local_extra, vec![local[1].path.clone()]);
    assert!(result.mb_extra.is_empty());
}
