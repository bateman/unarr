"""The redacted family: Redacted and Orpheus, the Gazelle music API with
the key in `Authorization` (milestone 5d)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

JSON = "application/json; charset=utf-8"
routes, sql = [], []


def ok(results):
    return {"status": "success", "response": {"currentPage": 1, "pages": 1, "results": results}}


def torrent(tid, fmt, enc, media, time, size, seeders, leechers, cat="Music", log=False, score=0, cue=False,
            free=False, neutral=False, freeload=False, token=True, remaster="", ryear="", scene=False):
    return {"torrentId": tid, "editionId": 1, "artists": [{"id": 1, "name": "A", "aliasid": 1}], "remastered": bool(remaster),
            "remasterYear": ryear, "remasterTitle": remaster, "media": media, "encoding": enc, "format": fmt,
            "hasLog": log, "logScore": score, "hasCue": cue, "scene": scene, "vanityHouse": False, "fileCount": 14,
            "time": time, "size": size, "snatches": 9, "seeders": seeders, "leechers": leechers, "category": cat,
            "isFreeleech": free, "isNeutralLeech": neutral, "isFreeload": freeload, "isPersonalFreeleech": False,
            "canUseToken": token}


def group(gid, artist, name, year, kind, torrents):
    return {"groupId": gid, "groupName": name, "artist": artist, "cover": "https://ptpimg.test/c.jpg", "tags": ["rock"],
            "bookmarked": False, "vanityHouse": False, "groupYear": year, "releaseType": kind, "groupTime": "1796061600",
            "maxSize": 1, "totalSnatched": 1, "totalSeeders": 1, "totalLeechers": 0, "torrents": torrents}


def flat(gid, name, tid, size, cat, time, seeders, leechers, free=False, token=True, freeload=False):
    return {"groupId": gid, "groupName": name, "torrentId": tid, "size": size, "fileCount": 2, "snatches": 3,
            "seeders": seeders, "leechers": leechers, "category": cat, "groupTime": time, "isFreeleech": free,
            "isNeutralLeech": False, "isFreeload": freeload, "isPersonalFreeleech": False, "canUseToken": token,
            "tags": ["books"], "cover": ""}


# Redacted: the key alone in `Authorization`, tokens preferred.
host = "redacted.sh"
auth = {"Authorization": "fixture-red-key"}
red_rss = ok([
    group(16720, "Red Hot Chili Peppers", "Californication", 1999, "Album", [
        torrent(3892313, "FLAC", "24bit Lossless", "Vinyl", "2026-11-30 08:02:35", 1247137236, 4, 0,
                remaster="US / Reissue", ryear="2020"),
        torrent(3892314, "FLAC", "Lossless", "CD", "2026-11-30 09:02:35", 512000000, 30, 2, log=True, score=100, cue=True),
        torrent(3892315, "MP3", "V0 (VBR)", "WEB", "2026-11-29 09:02:35", 104857600, 12, 1, free=True, token=False),
    ]),
    group(16721, "Pink Floyd &amp; Friends", "The Wall", 1979, "Unknown", [
        torrent(3892400, "FLAC", "Lossless", "SACD", "2026-11-28 10:00:00", 2147483648, 7, 0, neutral=True),
    ]),
    flat(16800, "Dune &amp; Sons", 3900001, 5242880, "E-Books", "1796050000", 22, 1),
    flat(16801, "Some Course", 3900002, 1073741824, "Select Category", "1796040000", 2, 0, token=False),
])
red_artist = ok([red_rss["response"]["results"][1]])
red_book = ok([red_rss["response"]["results"][2]])
routes += [
    {"host": host, "path": "/ajax.php", "query": {"action": "download"}, "headers": auth, "torrent": True},
    {"host": host, "path": "/ajax.php", "query": {"action": "browse", "artistname": "Pink Floyd"}, "headers": auth,
     "file": write("redacted/artist.json", red_artist), "contentType": JSON},
    {"host": host, "path": "/ajax.php", "query": {"action": "browse", "searchstr": "Dune"}, "headers": auth,
     "file": write("redacted/book.json", red_book), "contentType": JSON},
    {"host": host, "path": "/ajax.php", "query": {"action": "browse", "searchstr": "nomatch"}, "headers": auth,
     "file": write("redacted/empty.json", {"status": "failure", "error": "no results"}), "contentType": JSON},
    {"host": host, "path": "/ajax.php", "query": {"action": "browse"}, "headers": auth,
     "file": write("redacted/browse.json", red_rss), "contentType": JSON},
    {"host": host, "path": "/ajax.php", "status": 401,
     "file": write("redacted/bad-key.json", {"status": "failure", "error": "bad credentials"}), "contentType": JSON},
]
sql.append(indexer_sql(401, "Redacted", "Redacted", "RedactedSettings",
                       {"apikey": "fixture-red-key", "useFreeleechToken": 1, "freeloadOnly": False}))

# Orpheus: `token <key>`, no redirect, a group time that is a date.
host = "orpheus.network"
auth = {"Authorization": "token fixture-ops-key"}
ops = ok([
    group(466, "The Beatles", "Abbey Road", 1969, "Album", [
        torrent(1902448, "MP3", "V2 (VBR)", "BD", "2026-11-30 02:07:39", 68296866, 0, 0, remaster="2.0 Mix", ryear="2019"),
        torrent(1902449, "FLAC", "Lossless", "CD", "2026-11-30 03:07:39", 368296866, 15, 1, log=True, score=95),
    ]),
    flat(500, "Learn Guitar", 1903000, 3221225472, "E-Learning Videos", "2026-11-29 12:00:00", 4, 1, free=True),
])
routes += [
    {"host": host, "path": "/ajax.php", "query": {"action": "download"}, "headers": auth, "torrent": True},
    {"host": host, "path": "/ajax.php", "query": {"action": "browse", "artistname": "The Beatles", "groupname": "Abbey Road"},
     "headers": auth, "file": write("orpheus/album.json", ok([ops["response"]["results"][0]])), "contentType": JSON},
    {"host": host, "path": "/ajax.php", "query": {"action": "browse"}, "headers": auth,
     "file": write("orpheus/browse.json", ops), "contentType": JSON},
]
sql.append(indexer_sql(402, "Orpheus", "Orpheus", "OrpheusSettings",
                       {"apikey": "fixture-ops-key", "useFreeleechToken": 0}))


def lines():
    return [
        f"native-redacted-caps GET {api(401, t='caps')}",
        f"native-redacted-rss GET {api(401, t='search')}",
        f"native-redacted-music GET {api(401, t='music', artist='Pink Floyd', cat='3000')}",
        f"native-redacted-book GET {api(401, t='book', q='Dune')}",
        f"native-redacted-nomatch GET {api(401, t='search', q='nomatch')}",
        f"native-redacted-movie GET {api(401, t='movie', q='Nightmare Alley')}",
        f"native-redacted-download GET {dl(401, 'https://redacted.sh/ajax.php?action=download&id=3892314&usetoken=1', 'Californication')}",
        f"native-orpheus-caps GET {api(402, t='caps')}",
        f"native-orpheus-rss GET {api(402, t='search')}",
        f"native-orpheus-music GET {api(402, t='music', artist='The Beatles', album='Abbey Road')}",
        f"native-orpheus-download GET {dl(402, 'https://orpheus.network/ajax.php?action=download&id=1902448', 'Abbey Road')}",
        "native-search-redacted GET /api/v1/search?query=&type=search&indexerIds=401&indexerIds=402&limit=100&offset=0",
    ]


finish("redacted", routes, sql, lines())
