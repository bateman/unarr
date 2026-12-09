#!/usr/bin/env python3
"""Build the libraries of Lidarr's identification cases (docs/phase-6-lidarr.md, 6c point 4).

    python3 -I scripts/identification-vectors.py --cases <Lidarr>/src/NzbDrone.Core.Test/Files/Identification \
        --recordings .cache/rec-fixtures/metadata

The original's seven cases (`IdentificationServiceFixture`) add their
library artists from the metadata server, live. Their answers are recorded
once with `scripts/mock-servarr.py --record-metadata` (never by a test):
`artist/<id>` for each library artist, then `album/<id>` for each album its
metadata profile keeps, some 40 MB for the seven cases. This script keeps
in the tree, per case, only what identification can reach and reads:

- the albums the case's metadata profile keeps (`SkyHookProxy.FilterAlbums`)
  that a tag of the case could make a candidate: an album holding a release
  the tags name or the case expects, one holding a recording the case's
  fingerprints name, one whose title is near an album tag (a looser test
  than `AlbumService.GetCandidates`, so that nothing it picks is left out);
- of those, the fields `SkyHookProxy.MapAlbum`, `MapRelease` and `MapTrack`
  read, in the server's shape.

Writes tests/vectors/lidarr/identification/<case>.json (the case as the
original ships it, under `data`, its `source` beside) and
<case>.library.json.gz.
"""

import argparse
import gzip
import difflib
import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "tests" / "vectors" / "lidarr" / "identification"
# The server writes some keys capitalised and some not (Json.NET reads
# either); they are kept in lower case.
ALBUM_KEYS = ("id", "oldids", "title", "type", "secondarytypes", "releasestatuses", "releasedate", "artistid")
RELEASE_KEYS = ("id", "oldids", "title", "status", "disambiguation", "country", "label", "media", "releasedate", "trackcount")
TRACK_KEYS = ("id", "oldids", "artistid", "recordingid", "oldrecordingids", "trackname", "tracknumber", "trackposition", "durationms", "mediumnumber")
ARTIST_KEYS = ("id", "artistname", "artistaliases", "sortname")


def lower(v):
    if isinstance(v, dict):
        return {k.lower(): lower(x) for k, x in v.items()}
    if isinstance(v, list):
        return [lower(x) for x in v]
    return v


def clean(s: str) -> str:
    return re.sub(r"[\W_]+", "", (s or "").lower())


def near(a: str, b: str) -> bool:
    a, b = clean(a), clean(b)
    if not a or not b:
        return False
    return a in b or b in a or difflib.SequenceMatcher(None, a, b).ratio() >= 0.6


def kept_by_profile(album: dict, profile: dict) -> bool:
    primary = {p["primaryAlbumType"]["name"] for p in profile["primaryAlbumTypes"] if p["allowed"]}
    secondary = {s["secondaryAlbumType"]["name"] for s in profile["secondaryAlbumTypes"] if s["allowed"]}
    statuses = {s["releaseStatus"]["name"] for s in profile["releaseStatuses"] if s["allowed"]}
    types = album.get("secondarytypes") or []
    return (
        album["type"] in primary
        and ((not types and "Studio" in secondary) or any(t in secondary for t in types))
        and any(s in statuses for s in album.get("releasestatuses") or [])
    )


def trim_album(a: dict) -> dict:
    out = {k: a.get(k) for k in ALBUM_KEYS}
    out["artists"] = [{k: x.get(k) for k in ARTIST_KEYS} for x in a.get("artists") or []]
    out["releases"] = []
    for r in a.get("releases") or []:
        rel = {k: r.get(k) for k in RELEASE_KEYS}
        rel["tracks"] = [{k: t.get(k) for k in TRACK_KEYS} for t in r.get("tracks") or []]
        out["releases"].append(rel)
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--cases", type=Path, required=True)
    ap.add_argument("--recordings", type=Path, required=True, help="the metadata/ folder the mock recorded into")
    args = ap.parse_args()
    root = args.recordings / "api.lidarr.audio" / "api" / "v0.4"
    OUT.mkdir(parents=True, exist_ok=True)
    for case_file in sorted(args.cases.glob("*.json")):
        case = json.loads(case_file.read_text(encoding="utf-8"))
        tags = [t["fileTrackInfo"] for t in case["tracks"]]
        release_ids = {t.get("releaseMBId") for t in tags} | set(case["expectedMusicBrainzReleaseIds"])
        album_tags = {t.get("albumTitle") or "" for t in tags}
        recordings = {r for f in case.get("fingerprints") or [] for r in f.get("acoustIdResults") or []}
        library = []
        for la in case["libraryArtists"]:
            artist = lower(json.loads((root / "artist" / f"{la['artist']}.json").read_text(encoding="utf-8")))
            albums = []
            for summary in artist.get("albums") or []:
                if not kept_by_profile(summary, la["metadataProfile"]):
                    continue
                path = root / "album" / f"{summary['id']}.json"
                if not path.exists():
                    sys.exit(f"identification-vectors: {path} is not recorded")
                album = lower(json.loads(path.read_text(encoding="utf-8")))
                releases = album.get("releases") or []
                reachable = (
                    any(r["id"] in release_ids or release_ids & set(r.get("oldids") or []) for r in releases)
                    or any(t.get("recordingid") in recordings for r in releases for t in r.get("tracks") or [])
                    or any(near(album["title"], tag) for tag in album_tags)
                )
                if reachable:
                    albums.append(trim_album(album))
            library.append(
                {
                    "artist": {k: artist.get(k) for k in ARTIST_KEYS},
                    "metadataProfile": la["metadataProfile"],
                    "albums": albums,
                }
            )
        # As the other vectors: where it comes from, then the original's data.
        wrapped = {"source": f"src/NzbDrone.Core.Test/Files/Identification/{case_file.name}", "data": case}
        (OUT / case_file.name).write_text(json.dumps(wrapped, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        # Compressed: one release group can hold two hundred releases.
        out = OUT / case_file.name.replace(".json", ".library.json.gz")
        body = (json.dumps(library, ensure_ascii=False, separators=(",", ":")) + "\n").encode()
        out.write_bytes(gzip.compress(body, mtime=0))
        print(f"{case_file.name}: {sum(len(a['albums']) for a in library)} albums, {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
