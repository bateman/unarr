#!/usr/bin/env bash
# Milestone 6d, first half: the track files of golden-retag (tag writing,
# decision 5), for scripts/lidarr-fixture.sh, which runs it on the copy
# with the data directory and the database's file name. Eleven files of
# Franz Ferdinand, the clips of tests/fixtures/music put on disk by the
# requests, linked to tracks of Remixes (1344) and Franz Ferdinand (95);
# Remixes gets the stand-in cover (tests/fixtures/metadata/artwork), which
# the original embeds. The replay makes the same change
# (tests/contract_lidarr.rs, RETAG_FILES).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mkdir -p "$1/MediaCover/Albums/1344"
cp "$here/../../metadata/artwork/poster.jpg" "$1/MediaCover/Albums/1344/cover.jpg"
python3 -I - "$1/$2" <<'PY'
import sqlite3, sys
FILES = [
    # id, album, track, path
    (50001, 1344, 229235, "/music/Franz Ferdinand/Remixes (2006)/01.flac"),
    (50002, 1344, 229236, "/music/Franz Ferdinand/Remixes (2006)/02.flac"),
    (50003, 1344, 229237, "/music/Franz Ferdinand/Remixes (2006)/03.mp3"),
    (50004, 1344, 229238, "/music/Franz Ferdinand/Remixes (2006)/04.mp3"),
    (50005, 95, 16414, "/music/Franz Ferdinand/Franz Ferdinand (2004)/01.mp3"),
    (50006, 95, 16415, "/music/Franz Ferdinand/Franz Ferdinand (2004)/02.mp3"),
    (50007, 95, 16416, "/music/Franz Ferdinand/Franz Ferdinand (2004)/03.m4a"),
    (50008, 95, 16417, "/music/Franz Ferdinand/Franz Ferdinand (2004)/04.wv"),
    (50009, 95, 16418, "/music/Franz Ferdinand/Franz Ferdinand (2004)/05.wma"),
    (50010, 95, 16419, "/music/Franz Ferdinand/Franz Ferdinand (2004)/06.mp3"),
    (50011, 95, 16420, "/music/Franz Ferdinand/Franz Ferdinand (2004)/07.flac"),
]
QUALITY = '{"quality": 0, "revision": {"version": 1, "real": 0, "isRepack": false}}'
c = sqlite3.connect(sys.argv[1])
for id, album, track, path in FILES:
    c.execute(
        "INSERT INTO TrackFiles (Id, AlbumId, Quality, Size, DateAdded, MediaInfo, Modified, Path, IndexerFlags)"
        " VALUES (?, ?, ?, 0, '2026-03-07 15:43:58Z', '{}', '2026-03-07 15:03:37Z', ?, 0)",
        (id, album, QUALITY, path),
    )
    c.execute("UPDATE Tracks SET TrackFileId = ? WHERE Id = ?", (id, track))
c.commit()
c.close()
PY
