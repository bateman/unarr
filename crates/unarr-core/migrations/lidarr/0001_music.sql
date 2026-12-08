-- The music side of Lidarr's schema, version 1; the tables every
-- personality has are in ../shared, applied with it. Same conventions,
-- with two of Lidarr's own: timestamps keep the original's fraction of a
-- second when it wrote one (`YYYY-MM-DDTHH:MM:SS[.fffffff]Z`), so that rows
-- of one second sort as the original sorts them; and the embedded
-- documents (images, links, ratings, media, quality, media info, history
-- data) are the original's JSON as it stored it, read by the resources.
-- The library is three levels deep and the track table the largest any
-- personality has (a quarter of a million rows on the maintainer's NAS):
-- every query the API makes of it goes through an index.

-- Lidarr's root folders name their defaults for the artists added there
-- (migrations 039 and 056 of the original).
ALTER TABLE root_folders ADD COLUMN name TEXT;
ALTER TABLE root_folders ADD COLUMN default_metadata_profile_id INTEGER NOT NULL DEFAULT 0;
ALTER TABLE root_folders ADD COLUMN default_quality_profile_id INTEGER NOT NULL DEFAULT 0;
ALTER TABLE root_folders ADD COLUMN default_monitor_option INTEGER NOT NULL DEFAULT 0;
ALTER TABLE root_folders ADD COLUMN default_new_item_monitor_option INTEGER NOT NULL DEFAULT 0;
ALTER TABLE root_folders ADD COLUMN default_tags TEXT NOT NULL DEFAULT '[]';

-- Lidarr's delay profiles have a name and their protocols as a list
-- (`items`: name, protocol, allowed, delay), in the order of preference.
ALTER TABLE delay_profiles ADD COLUMN name TEXT;
ALTER TABLE delay_profiles ADD COLUMN items TEXT NOT NULL DEFAULT '[]';

-- What the metadata server knows about an artist: one row per MusicBrainz
-- id, for the artists of the library and for those an album or a track
-- credits (a featured artist).
CREATE TABLE artist_metadata (
    id                     INTEGER PRIMARY KEY,
    foreign_artist_id      TEXT NOT NULL UNIQUE,
    name                   TEXT NOT NULL,
    overview               TEXT,
    disambiguation         TEXT,
    type                   TEXT,
    -- `ArtistStatusType`: 0 continuing, 1 ended.
    status                 INTEGER NOT NULL DEFAULT 0,
    images                 TEXT NOT NULL DEFAULT '[]',
    links                  TEXT,
    genres                 TEXT,
    ratings                TEXT,
    members                TEXT,
    aliases                TEXT NOT NULL DEFAULT '[]',
    old_foreign_artist_ids TEXT NOT NULL DEFAULT '[]'
);

-- An artist of the library: the user's side of it.
CREATE TABLE artists (
    id                  INTEGER PRIMARY KEY,
    artist_metadata_id  INTEGER NOT NULL UNIQUE,
    clean_name          TEXT NOT NULL,
    sort_name           TEXT,
    path                TEXT NOT NULL,
    monitored           INTEGER NOT NULL DEFAULT 1,
    -- `NewItemMonitorTypes`: 0 all, 1 none, 2 new.
    monitor_new_items   INTEGER NOT NULL DEFAULT 0,
    quality_profile_id  INTEGER NOT NULL DEFAULT 0,
    metadata_profile_id INTEGER NOT NULL DEFAULT 0,
    tags                TEXT NOT NULL DEFAULT '[]',
    added               TEXT,
    add_options         TEXT,
    last_info_sync      TEXT
);

-- An album (a release group in MusicBrainz' words), credited to an
-- artist's metadata.
CREATE TABLE albums (
    id                    INTEGER PRIMARY KEY,
    foreign_album_id      TEXT NOT NULL UNIQUE,
    artist_metadata_id    INTEGER NOT NULL,
    title                 TEXT NOT NULL,
    clean_title           TEXT NOT NULL,
    overview              TEXT,
    disambiguation        TEXT,
    images                TEXT NOT NULL DEFAULT '[]',
    links                 TEXT,
    genres                TEXT,
    ratings               TEXT,
    monitored             INTEGER NOT NULL DEFAULT 1,
    any_release_ok        INTEGER NOT NULL DEFAULT 1,
    profile_id            INTEGER,
    album_type            TEXT NOT NULL,
    secondary_types       TEXT,
    release_date          TEXT,
    added                 TEXT,
    add_options           TEXT,
    last_info_sync        TEXT,
    last_search_time      TEXT,
    old_foreign_album_ids TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX albums_artist_metadata ON albums (artist_metadata_id, release_date);
CREATE INDEX albums_release_date ON albums (release_date);

-- The releases of an album, one of them monitored: the one its tracks and
-- files belong to. `media` is the original's list of media (number, name,
-- format); `label` and `country` its lists of names.
CREATE TABLE album_releases (
    id                       INTEGER PRIMARY KEY,
    foreign_release_id       TEXT NOT NULL UNIQUE,
    album_id                 INTEGER NOT NULL,
    title                    TEXT NOT NULL,
    status                   TEXT NOT NULL,
    duration                 INTEGER NOT NULL DEFAULT 0,
    label                    TEXT,
    disambiguation           TEXT,
    country                  TEXT,
    release_date             TEXT,
    media                    TEXT,
    track_count              INTEGER,
    monitored                INTEGER NOT NULL DEFAULT 0,
    old_foreign_release_ids  TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX album_releases_album ON album_releases (album_id, monitored);

-- The tracks of a release. `track_file_id` 0 when it has no file.
CREATE TABLE tracks (
    id                        INTEGER PRIMARY KEY,
    foreign_track_id          TEXT NOT NULL UNIQUE,
    foreign_recording_id      TEXT NOT NULL,
    album_release_id          INTEGER NOT NULL,
    artist_metadata_id        INTEGER NOT NULL,
    title                     TEXT,
    explicit                  INTEGER NOT NULL DEFAULT 0,
    track_file_id             INTEGER NOT NULL DEFAULT 0,
    ratings                   TEXT,
    duration                  INTEGER NOT NULL DEFAULT 0,
    medium_number             INTEGER NOT NULL DEFAULT 0,
    absolute_track_number     INTEGER NOT NULL DEFAULT 0,
    track_number              TEXT,
    old_foreign_recording_ids TEXT NOT NULL DEFAULT '[]',
    old_foreign_track_ids     TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX tracks_album_release ON tracks (album_release_id);
CREATE INDEX tracks_track_file ON tracks (track_file_id);

-- The files on disk, each belonging to an album and mapped to its tracks
-- through `tracks.track_file_id`. `quality` is the original's
-- QualityModel, `media_info` what the tags' audio properties said.
CREATE TABLE track_files (
    id                 INTEGER PRIMARY KEY,
    album_id           INTEGER NOT NULL,
    path               TEXT NOT NULL UNIQUE,
    size               INTEGER NOT NULL DEFAULT 0,
    quality            TEXT NOT NULL,
    scene_name         TEXT,
    release_group      TEXT,
    media_info         TEXT,
    date_added         TEXT NOT NULL,
    modified           TEXT NOT NULL,
    original_file_path TEXT,
    indexer_flags      INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX track_files_album ON track_files (album_id);

-- Which album types and release statuses an artist's refresh keeps.
CREATE TABLE metadata_profiles (
    id                    INTEGER PRIMARY KEY,
    name                  TEXT NOT NULL UNIQUE,
    primary_album_types   TEXT NOT NULL DEFAULT '[]',
    secondary_album_types TEXT NOT NULL DEFAULT '[]',
    release_statuses      TEXT NOT NULL DEFAULT '[]'
);

-- History keyed by artist, album and track; `data` the original's string
-- map, as JSON.
CREATE TABLE history (
    id           INTEGER PRIMARY KEY,
    artist_id    INTEGER NOT NULL,
    album_id     INTEGER NOT NULL,
    track_id     INTEGER NOT NULL DEFAULT 0,
    source_title TEXT NOT NULL,
    date         TEXT NOT NULL,
    quality      TEXT NOT NULL,
    data         TEXT NOT NULL DEFAULT '{}',
    event_type   INTEGER,
    download_id  TEXT
);
CREATE INDEX history_date ON history (date);
CREATE INDEX history_artist ON history (artist_id, date);
CREATE INDEX history_album ON history (album_id, date);
CREATE INDEX history_download_id ON history (download_id);

CREATE TABLE blocklist (
    id                INTEGER PRIMARY KEY,
    artist_id         INTEGER NOT NULL,
    album_ids         TEXT NOT NULL DEFAULT '[]',
    source_title      TEXT NOT NULL,
    quality           TEXT NOT NULL,
    date              TEXT NOT NULL,
    published_date    TEXT,
    size              INTEGER,
    -- `DownloadProtocol` by its class name (`UsenetDownloadProtocol`).
    protocol          TEXT,
    indexer           TEXT,
    message           TEXT,
    torrent_info_hash TEXT,
    indexer_flags     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE download_history (
    id                 INTEGER PRIMARY KEY,
    event_type         INTEGER NOT NULL,
    artist_id          INTEGER NOT NULL,
    download_id        TEXT NOT NULL,
    source_title       TEXT NOT NULL,
    date               TEXT NOT NULL,
    protocol           TEXT,
    indexer_id         INTEGER,
    download_client_id INTEGER,
    release            TEXT,
    data               TEXT
);
CREATE INDEX download_history_download_id ON download_history (download_id);

-- Releases held back by a delay profile, kept as the original stored them
-- until the acquisition milestone (6b) reads them.
CREATE TABLE pending_releases (
    id                 INTEGER PRIMARY KEY,
    artist_id          INTEGER NOT NULL,
    title              TEXT NOT NULL,
    added              TEXT NOT NULL,
    release            TEXT NOT NULL,
    parsed_album_info  TEXT NOT NULL,
    reason             INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE import_list_exclusions (
    id         INTEGER PRIMARY KEY,
    foreign_id TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL
);

CREATE TABLE naming_config (
    id                       INTEGER PRIMARY KEY CHECK (id = 1),
    rename_tracks            INTEGER NOT NULL DEFAULT 0,
    replace_illegal_characters INTEGER NOT NULL DEFAULT 1,
    colon_replacement_format INTEGER NOT NULL DEFAULT 4,
    standard_track_format    TEXT,
    multi_disc_track_format  TEXT,
    artist_folder_format     TEXT
);

-- Lyrics and other files beside the tracks, and the metadata writers'
-- files: kept for the import milestone (6c).
CREATE TABLE lyric_files (
    id            INTEGER PRIMARY KEY,
    artist_id     INTEGER NOT NULL,
    album_id      INTEGER NOT NULL,
    track_file_id INTEGER NOT NULL,
    relative_path TEXT NOT NULL,
    extension     TEXT NOT NULL,
    added         TEXT,
    last_updated  TEXT NOT NULL
);

CREATE TABLE extra_files (
    id            INTEGER PRIMARY KEY,
    artist_id     INTEGER NOT NULL,
    album_id      INTEGER NOT NULL,
    track_file_id INTEGER NOT NULL,
    relative_path TEXT NOT NULL,
    extension     TEXT NOT NULL,
    added         TEXT NOT NULL,
    last_updated  TEXT NOT NULL
);

CREATE TABLE metadata_files (
    id            INTEGER PRIMARY KEY,
    artist_id     INTEGER NOT NULL,
    album_id      INTEGER,
    track_file_id INTEGER,
    consumer      TEXT NOT NULL,
    type          INTEGER NOT NULL,
    relative_path TEXT NOT NULL,
    extension     TEXT NOT NULL,
    hash          TEXT,
    added         TEXT,
    last_updated  TEXT NOT NULL
);
