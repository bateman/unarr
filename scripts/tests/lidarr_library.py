"""A small made-up Lidarr library, written into a database with the schema
the pinned Lidarr creates (tests/fixtures/lidarr/schema-81.sql, or a copy
of a blank start's lidarr.db, which also has its default rows).

Two artists with their metadata, three albums, one release each with its
media, tracks, track files with their tags' media info, a lyric file,
history and a blocklist entry; providers, a root folder, users and Config
rows carrying made-up secrets. The values are invented (the MusicBrainz ids
are random UUIDs): the tests of scripts/arr-anonymize.py and of the
importer use it, and `python3 -I scripts/tests/lidarr_library.py <db>`
fills a copy of a blank start for a look at the original before the
maintainer's backup is at hand.
"""

from __future__ import annotations

import json
import sqlite3
import sys
import uuid
from pathlib import Path

SCHEMA = Path(__file__).resolve().parent.parent.parent / "tests" / "fixtures" / "lidarr" / "schema-81.sql"

# The made-up secrets, which no output of the anonymiser may keep.
SECRETS = {
    "indexer api key": "4f6e2d1c0b9a88776655443322110fed",
    "prowlarr host": "prowlarr.my-home.lan",
    "nzbget password": "nzbget-password-of-someone",
    "nzbget user": "someone-at-home",
    "discord webhook": "https://discord.com/api/webhooks/123456789012345678/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789",
    "plex token": "plex-token-0123456789abcdef",
    "plex host": "plex.my-home.lan",
    "root folder": "/volume1/data/media/music",
    "download path": "/volume1/data/torrents/music/Some.Release-GRP",
    "proxy password": "proxy-password-of-someone",
    "user name": "someone-real",
}


def mbid(n: int) -> str:
    return str(uuid.UUID(int=0x1D0000000000400080000000000000 + n))


def images(kind: str) -> str:
    return json.dumps([{"url": f"https://imagecache.lidarr.audio/v1/caa/{kind}.jpg", "coverType": "poster", "extension": ".jpg"}])


def populate(con: sqlite3.Connection, root: str = SECRETS["root folder"]) -> None:
    """Write the library into `con`, whose schema is Lidarr's at migration 81."""
    x = con.execute
    if not x("SELECT 1 FROM VersionInfo WHERE Version = 81").fetchone():
        x("INSERT INTO VersionInfo (Version, AppliedOn, Description) VALUES (81, '2026-12-06T10:00:00', 'test')")
    for key, value in (("metadatasource", ""), ("allowfingerprinting", "newFiles"), ("proxypassword", SECRETS["proxy password"]),
                       ("rijndaelsalt", "0b5dbe5c-1f53-4e35-9d36-7b52eb4b9a71"), ("downloadclientworkingfolders", "_UNPACK_|_FAILED_")):
        x("DELETE FROM Config WHERE Key = ?", (key,))
        x("INSERT INTO Config (Key, Value) VALUES (?, ?)", (key, value))
    x("INSERT INTO Users (Identifier, Username, Password, Salt, Iterations) VALUES (?, ?, 'hash', 'salt', 10000)",
      (str(uuid.uuid4()), SECRETS["user name"]))
    x("INSERT INTO RootFolders (Id, Path, Name, DefaultMetadataProfileId, DefaultQualityProfileId, DefaultMonitorOption, "
      "DefaultTags, DefaultNewItemMonitorOption) VALUES (1, ?, 'Music', 1, 1, 0, '[]', 0)", (root,))
    x("INSERT INTO Tags (Id, Label) VALUES (1, 'lossless')")
    newznab = {"baseUrl": f"http://{SECRETS['prowlarr host']}:9696/1/", "apiPath": "/api", "apiKey": SECRETS["indexer api key"],
               "categories": [3000, 3010, 3040], "earlyReleaseLimit": None, "additionalParameters": None}
    x("INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, EnableRss, EnableAutomaticSearch, "
      "EnableInteractiveSearch, Priority, DownloadClientId, Tags) VALUES (1, 'NZBgeek (Prowlarr)', 'Newznab', ?, "
      "'NewznabSettings', 1, 1, 1, 25, 0, '[]')", (json.dumps(newznab),))
    nzbget = {"host": "192.168.1.20", "port": 6789, "useSsl": False, "urlBase": None, "username": SECRETS["nzbget user"],
              "password": SECRETS["nzbget password"], "musicCategory": "lidarr", "recentTvPriority": 0, "olderTvPriority": 0,
              "addPaused": False}
    x("INSERT INTO DownloadClients (Id, Enable, Name, Implementation, Settings, ConfigContract, Priority, "
      "RemoveCompletedDownloads, RemoveFailedDownloads, Tags) VALUES (1, 1, 'NZBGet', 'Nzbget', ?, 'NzbgetSettings', 1, 1, 1, '[]')",
      (json.dumps(nzbget),))
    discord = {"webHookUrl": SECRETS["discord webhook"], "username": "Lidarr", "grabFields": [0, 1, 2], "importFields": [0, 1]}
    plex = {"host": SECRETS["plex host"], "port": 32400, "useSsl": False, "authToken": SECRETS["plex token"],
            "updateLibrary": True, "mapFrom": root, "mapTo": "/data/music"}
    flags = ("OnGrab, OnUpgrade, OnRename, OnReleaseImport, OnHealthIssue, IncludeHealthWarnings, OnDownloadFailure, "
             "OnImportFailure, OnTrackRetag, OnApplicationUpdate, OnArtistDelete, OnAlbumDelete, OnHealthRestored, OnArtistAdd")
    for id_, name, impl, settings in ((1, "Discord", "Discord", discord), (2, "Plex", "PlexServer", plex)):
        x(f"INSERT INTO Notifications (Id, Name, Implementation, Settings, ConfigContract, Tags, {flags}) "
          f"VALUES (?, ?, ?, ?, ?, '[]', 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)",
          (id_, name, impl, json.dumps(settings), impl + "Settings"))

    artists = [(1, "Ane Brun", 1), (2, "The Unknown Band", 0)]
    album_id = track_id = file_id = release_id = 0
    for artist_id, name, monitored in artists:
        x("INSERT INTO ArtistMetadata (Id, ForeignArtistId, Name, Overview, Disambiguation, Type, Status, Images, Links, "
          "Genres, Ratings, Members, Aliases, OldForeignArtistIds) VALUES (?, ?, ?, 'An artist.', '', 'Person', 0, ?, ?, "
          "'[\"Folk\"]', '{\"votes\": 3, \"value\": 8.5}', '[]', '[]', '[]')",
          (artist_id, mbid(artist_id), name, images(f"artist{artist_id}"),
           json.dumps([{"url": f"https://musicbrainz.org/artist/{mbid(artist_id)}", "name": "musicbrainz"}])))
        x("INSERT INTO Artists (Id, CleanName, Path, Monitored, LastInfoSync, SortName, QualityProfileId, Tags, Added, "
          "AddOptions, MetadataProfileId, ArtistMetadataId, MonitorNewItems) VALUES (?, ?, ?, ?, '2026-12-05 10:00:00Z', ?, 1, "
          "?, '2026-03-28 09:00:00Z', NULL, 1, ?, 0)",
          (artist_id, name.lower().replace(" ", ""), f"{root}/{name}", monitored, name.lower(),
           "[1]" if artist_id == 1 else "[]", artist_id))
        for n in range(1 if artist_id == 2 else 2):
            album_id += 1
            title = f"{name} Album {n + 1}"
            x("INSERT INTO Albums (Id, ForeignAlbumId, Title, CleanTitle, Overview, Images, Monitored, LastInfoSync, "
              "ReleaseDate, Ratings, Genres, ProfileId, Added, AlbumType, AddOptions, SecondaryTypes, Disambiguation, "
              "ArtistMetadataId, AnyReleaseOk, Links, OldForeignAlbumIds, LastSearchTime) VALUES (?, ?, ?, ?, '', ?, ?, "
              "'2026-12-05 10:00:00Z', ?, '{\"votes\": 0, \"value\": 0}', '[]', 1, '2026-03-28 09:00:00Z', 'Album', NULL, "
              "'[]', '', ?, 1, '[]', '[]', NULL)",
              (album_id, mbid(100 + album_id), title, title.lower().replace(" ", ""), images(f"album{album_id}"),
               monitored, f"20{10 + album_id}-05-0{album_id} 00:00:00Z", artist_id))
            release_id += 1
            media = [{"number": 1, "name": "", "format": "CD"}]
            x("INSERT INTO AlbumReleases (Id, ForeignReleaseId, AlbumId, Title, Status, Duration, Label, Disambiguation, "
              "Country, ReleaseDate, Media, TrackCount, Monitored, OldForeignReleaseIds) VALUES (?, ?, ?, ?, 'Official', "
              "720000, '[\"A Label\"]', '', '[\"Norway\"]', ?, ?, 3, 1, '[]')",
              (release_id, mbid(200 + release_id), album_id, title, f"20{10 + album_id}-05-0{album_id} 00:00:00Z", json.dumps(media)))
            for t in range(1, 4):
                track_id += 1
                has_file = artist_id == 1 and n == 0
                if has_file:
                    file_id += 1
                    path = f"{root}/{name}/{title}/{name} - {title} - 0{t} - Track {t}.flac"
                    info = {"audioFormat": "FLAC", "audioBitrate": 900, "audioChannels": 2, "audioBits": 16, "audioSampleRate": 44100}
                    x("INSERT INTO TrackFiles (Id, AlbumId, Quality, Size, SceneName, DateAdded, ReleaseGroup, MediaInfo, "
                      "Modified, Path, OriginalFilePath, IndexerFlags) VALUES (?, ?, ?, 25000000, NULL, '2026-03-28 10:00:00Z', "
                      "'GRP', ?, '2026-03-28 10:00:00Z', ?, ?, 0)",
                      (file_id, album_id, json.dumps({"quality": 6, "revision": {"version": 1, "real": 0, "isRepack": False}}),
                       json.dumps(info), path, f"{SECRETS['download path']}/0{t}.flac"))
                x("INSERT INTO Tracks (Id, ForeignTrackId, Title, Explicit, TrackFileId, Ratings, Duration, MediumNumber, "
                  "AbsoluteTrackNumber, TrackNumber, ForeignRecordingId, AlbumReleaseId, ArtistMetadataId, "
                  "OldForeignRecordingIds, OldForeignTrackIds) VALUES (?, ?, ?, 0, ?, '{\"votes\": 0, \"value\": 0}', 240000, "
                  "1, ?, ?, ?, ?, ?, '[]', '[]')",
                  (track_id, mbid(300 + track_id), f"Track {t}", file_id if has_file else 0, t, str(t), mbid(400 + track_id),
                   release_id, artist_id))
    x("INSERT INTO LyricFiles (ArtistId, AlbumId, TrackFileId, RelativePath, Extension, Added, LastUpdated) "
      "VALUES (1, 1, 1, 'Ane Brun Album 1/01.lrc', '.lrc', '2026-03-28 10:00:00Z', '2026-03-28 10:00:00Z')")
    grabbed = {"indexer": "NZBgeek (Prowlarr)", "nzbInfoUrl": "https://api.nzbgeek.info/details/0123456789abcdef",
               "releaseGroup": "GRP", "age": "3", "ageHours": "80.5", "publishedDate": "2026-03-25T00:00:00Z",
               "downloadClient": "NZBGet", "downloadClientName": "NZBGet", "size": "75000000",
               "downloadUrl": f"http://{SECRETS['prowlarr host']}:9696/1/download?apikey={SECRETS['indexer api key']}&link=abc",
               "guid": "https://api.nzbgeek.info/details/0123456789abcdef", "protocol": "1", "downloadForced": "False"}
    imported = {"droppedPath": f"{SECRETS['download path']}/01.flac", "importedPath": f"{root}/Ane Brun/x/01.flac",
                "downloadClient": "NZBGet", "downloadClientName": "NZBGet", "size": "25000000"}
    quality = json.dumps({"quality": 6, "revision": {"version": 1, "real": 0, "isRepack": False}})
    x("INSERT INTO History (SourceTitle, Date, Quality, Data, EventType, DownloadId, ArtistId, AlbumId, TrackId) "
      "VALUES ('Ane Brun - Album 1 (2011) [FLAC]', '2026-03-28 09:30:00Z', ?, ?, 1, 'SABnzbd_nzo_abcdef0123456789', 1, 1, 0)",
      (quality, json.dumps(grabbed)))
    x("INSERT INTO History (SourceTitle, Date, Quality, Data, EventType, DownloadId, ArtistId, AlbumId, TrackId) "
      "VALUES ('Ane Brun - Album 1 (2011) [FLAC]', '2026-03-28 10:00:00Z', ?, ?, 3, 'SABnzbd_nzo_abcdef0123456789', 1, 1, 1)",
      (quality, json.dumps(imported)))
    x("INSERT INTO History (SourceTitle, Date, Quality, Data, EventType, DownloadId, ArtistId, AlbumId, TrackId) "
      "VALUES ('The Unknown Band - Album 1', '2026-04-01 10:00:00Z', ?, '{}', 1, NULL, 2, 3, 0)", (quality,))
    x("INSERT INTO Blocklist (SourceTitle, Quality, Date, PublishedDate, Size, Protocol, Indexer, Message, TorrentInfoHash, "
      "ArtistId, AlbumIds, IndexerFlags) VALUES ('The Unknown Band - Album 1', ?, '2026-04-02 10:00:00Z', NULL, 1000, 2, "
      "'NZBgeek (Prowlarr)', 'Manually marked as failed by someone-real', 'abcdef0123456789abcdef0123456789abcdef01', 2, '[3]', 0)",
      (quality,))
    con.commit()


def blank(path: Path | None = None) -> sqlite3.Connection:
    """A database with the schema alone (no default rows), in memory unless
    a path is given."""
    con = sqlite3.connect(str(path) if path else ":memory:")
    con.executescript(SCHEMA.read_text())
    return con


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: lidarr_library.py <copy of a blank start's lidarr.db>")
    target = sqlite3.connect(sys.argv[1])
    populate(target, "/music")
    print(f"{sys.argv[1]}: the made-up library written")
