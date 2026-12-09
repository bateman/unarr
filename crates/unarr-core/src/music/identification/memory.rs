//! A library held in memory: artists with the albums and releases the
//! metadata server gave for them, as an artist added and refreshed in the
//! original holds them. Identification's vectors run on it.

use std::sync::Arc;

use super::candidates::{Library, LibraryArtist};
use super::model::{AlbumInfo, ArtistRef, ExistingFile, ReleaseInfo};
use crate::music::metadata::{map_album, AlbumResource, ArtistResource};
use crate::music::parser::clean_artist_name;

#[derive(Debug, Default)]
pub struct MemoryLibrary {
    pub artists: Vec<LibraryArtist>,
    pub albums: Vec<Arc<AlbumInfo>>,
    pub releases: Vec<Arc<ReleaseInfo>>,
    pub files: Vec<(i64, ExistingFile)>,
}

impl MemoryLibrary {
    /// An artist and its albums, ids given in order as the database would.
    pub fn add_artist(&mut self, artist: &ArtistResource, albums: &[AlbumResource]) {
        let metadata_id = self.artists.len() as i64 + 1;
        let known: Vec<(String, i64)> = self
            .artists
            .iter()
            .map(|a| (a.artist.foreign_artist_id.clone(), a.artist.id))
            .chain(std::iter::once((artist.id.clone(), metadata_id)))
            .collect();
        self.artists.push(LibraryArtist {
            artist: Arc::new(ArtistRef {
                id: metadata_id,
                foreign_artist_id: artist.id.clone(),
                name: artist.artistname.clone(),
            }),
            clean_name: clean_artist_name(&artist.artistname),
            aliases: artist.artistaliases.clone(),
        });
        let lookup = |id: &str| known.iter().find(|(f, _)| f == id).map(|(_, i)| *i).unwrap_or(0);
        for album in albums {
            let album_id = self.albums.len() as i64 + 1;
            let releases = map_album(album, album_id, &lookup);
            if let Some(first) = releases.first() {
                self.albums.push(first.album.clone());
            } else {
                continue;
            }
            for r in releases {
                let mut r = (*r).clone();
                r.id = self.releases.len() as i64 + 1;
                for t in &mut r.tracks {
                    t.album_release_id = r.id;
                }
                self.releases.push(Arc::new(r));
            }
        }
    }
}

impl Library for MemoryLibrary {
    fn release_by_foreign_id(&self, id: &str) -> Option<Arc<ReleaseInfo>> {
        self.releases
            .iter()
            .find(|r| r.foreign_release_id == id)
            .or_else(|| {
                self.releases
                    .iter()
                    .find(|r| r.old_foreign_release_ids.iter().any(|o| o == id))
            })
            .cloned()
    }

    fn releases_by_album(&self, album_id: i64) -> Vec<Arc<ReleaseInfo>> {
        self.releases
            .iter()
            .filter(|r| r.album_id == album_id)
            .cloned()
            .collect()
    }

    fn albums_of_artist(&self, artist_metadata_id: i64) -> Vec<Arc<AlbumInfo>> {
        self.albums
            .iter()
            .filter(|a| a.artist.id == artist_metadata_id)
            .cloned()
            .collect()
    }

    fn artists(&self) -> Vec<LibraryArtist> {
        self.artists.clone()
    }

    fn artist_by_foreign_id(&self, id: &str) -> Option<Arc<ArtistRef>> {
        self.artists
            .iter()
            .find(|a| a.artist.foreign_artist_id == id)
            .map(|a| a.artist.clone())
    }

    fn releases_by_recording_ids(&self, ids: &[String]) -> Vec<Arc<ReleaseInfo>> {
        self.releases
            .iter()
            .filter(|r| r.tracks.iter().any(|t| ids.contains(&t.foreign_recording_id)))
            .cloned()
            .collect()
    }

    fn files_by_album(&self, album_id: i64) -> Vec<ExistingFile> {
        self.files
            .iter()
            .filter(|(a, _)| *a == album_id)
            .map(|(_, f)| f.clone())
            .collect()
    }
}
