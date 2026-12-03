"""The public family of milestone 5d: NZBIndex, TorrentsCSV and SubsPlease,
hand-made from each class's parser (the sites are not contacted)."""
import sys, datetime
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *


def ts(s):
    return int(datetime.datetime.fromisoformat(s).replace(tzinfo=datetime.timezone.utc).timestamp())


routes, sql = [], []

# NZBIndex: JSON, quoted file names, pages by `p`.
host = "nzbindex.com"
def nzb(id, name, posted, size, files):
    return {"id": id, "name": name, "poster": "poster@example.invalid", "posted": ts(posted), "size": size,
            "fileCount": files, "complete": True, "groups": ["alt.binaries.test"]}
def page(rows):
    return {"data": {"content": rows, "page": {"size": 100, "number": 0, "totalElements": len(rows), "totalPages": 1}},
            "error": False, "errorMessage": None}
latest = page([
    nzb("1a2b3c4d-0001-4000-8000-000000000001", '[01/42] - "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab.part01.rar" yEnc (1/200)', "2026-11-30T18:00:00", 2147483648, 42),
    nzb("1a2b3c4d-0002-4000-8000-000000000002", '[1/9] "Nightmare.Alley.2021.1080p.BluRay.x264-GRP.nfo" yEnc', "2026-11-30T12:00:00", 9663676416, 9),
    nzb("1a2b3c4d-0003-4000-8000-000000000003", "no quotes here, so no title", "2026-11-29T12:00:00", 1024, 1),
    nzb("1a2b3c4d-0004-4000-8000-000000000004", '"Daft.Punk-Random.Access.Memories-2013-FLAC.zip"', "2026-11-28T12:00:00", 524288000, 1),
])
routes += [
    {"host": host, "path": "/api/search", "query": {"q": "The Pitt S01E02"}, "file": write("nzbindex/tv.json", page([latest["data"]["content"][0]])), "contentType": "application/json"},
    {"host": host, "path": "/api/search", "query": {"q": "Nightmare Alley"}, "file": write("nzbindex/movie.json", page([latest["data"]["content"][1]])), "contentType": "application/json; charset=utf-8"},
    {"host": host, "path": "/api/search", "query": {"q": "broken"}, "file": write("nzbindex/error.json", {"data": None, "error": True, "errorMessage": "Query too short"}), "contentType": "application/json"},
    {"host": host, "path": "/api/search", "file": write("nzbindex/latest.json", latest), "contentType": "application/json"},
]
sql.append(indexer_sql(601, "NZBIndex", "NzbIndex", "NzbIndexSettings", {"baseUrl": "https://nzbindex.com/", "apiKey": ""}))

# TorrentsCSV: JSON, a term of three characters at least, no RSS.
host = "torrents-csv.com"
def csv(hash, name, size, created, seeders, leechers, completed):
    return {"rowid": 1, "infohash": hash, "name": name, "size_bytes": size, "created_unix": ts(created),
            "seeders": seeders, "leechers": leechers, "completed": completed, "scraped_date": ts(created)}
csv_rows = {"torrents": [
    csv("0123456789abcdef0123456789abcdef01234567", "Ubuntu 24.04 LTS Desktop amd64", 6114770944, "2026-11-20T10:00:00", 1200, 30, 9000),
    csv("89abcdef0123456789abcdef0123456789abcdef", "Ubuntu 24.10 Server", 2147483648, "2026-11-25T10:00:00", 300, None, None),
], "next": None}
routes += [
    {"host": host, "path": "/service/search", "query": {"q": "nomatch"}, "file": write("torrentscsv/empty.json", {"torrents": [], "next": None}), "contentType": "application/json"},
    {"host": host, "path": "/service/search", "file": write("torrentscsv/search.json", csv_rows), "contentType": "application/json"},
]
sql.append(indexer_sql(602, "TorrentsCSV", "TorrentsCSV", "NoAuthTorrentBaseSettings", {"baseUrl": "https://torrents-csv.com/"}))

# SubsPlease: an object of shows, magnets with or without `xl`.
host = "subsplease.org"
def show(name, ep, date, page, res_magnets, image="/wp-content/uploads/x.jpg"):
    return {"time": "New", "release_date": date, "show": name, "episode": ep,
            "downloads": [{"res": r, "magnet": m} for r, m in res_magnets], "xdcc": "", "image_url": image, "page": page}
def magnet(h, name, xl=None):
    return f"magnet:?xt=urn:btih:{h}&dn={name}" + (f"&xl={xl}" if xl else "") + "&tr=http%3A%2F%2Fnyaa.tracker.wf%3A7777%2Fannounce"
latest = {
    "Jujutsu Kaisen - 29": show("Jujutsu Kaisen", "29", "2026-11-30T16:00:00+00:00", "jujutsu-kaisen", [
        ("1080", magnet("ABCDEF0123456789ABCDEF0123456789ABCDEF01", "%5BSubsPlease%5D%20Jujutsu%20Kaisen%20-%2029%20%281080p%29.mkv", 1456789012)),
        ("720", magnet("ABCDEF0123456789ABCDEF0123456789ABCDEF02", "%5BSubsPlease%5D%20Jujutsu%20Kaisen%20-%2029%20%28720p%29.mkv")),
    ]),
    "Some Movie": show("Some Anime Film", "Movie", "2026-11-29T12:30:00+09:00", "some-anime-film", [
        ("480", magnet("ABCDEF0123456789ABCDEF0123456789ABCDEF03", "film480")),
        ("540", magnet("ABCDEF0123456789ABCDEF0123456789ABCDEF04", "film540")),
    ], image=""),
}
search = {"Jujutsu Kaisen S2 05": show("Jujutsu Kaisen S2", "05", "2026-11-28T16:00:00+00:00", "jujutsu-kaisen-s2", [
    ("1080", magnet("ABCDEF0123456789ABCDEF0123456789ABCDEF05", "jjk-s2-05-1080", 1395864371)),
])}
routes += [
    {"host": host, "path": "/api/", "query": {"f": "latest", "tz": "UTC"}, "file": write("subsplease/latest.json", latest), "contentType": "application/json"},
    {"host": host, "path": "/api/", "query": {"f": "search", "s": "Jujutsu Kaisen  S2 05"}, "file": write("subsplease/search.json", search), "contentType": "application/json"},
    {"host": host, "path": "/api/", "query": {"f": "search", "s": "Some Anime Film"}, "file": "natives/subsplease/latest.json", "contentType": "application/json"},
    {"host": host, "path": "/api/", "query": {"f": "search"}, "file": write("subsplease/empty.json", "[]"), "contentType": "application/json"},
]
sql.append(indexer_sql(603, "SubsPlease", "SubsPlease", "NoAuthTorrentBaseSettings", {"baseUrl": "https://subsplease.org/"}))

lines = [
    f"native-nzbindex-caps GET {api(601, t='caps')}",
    f"native-nzbindex-rss GET {api(601, t='search')}",
    f"native-nzbindex-tv GET {api(601, t='tvsearch', q='The Pitt', season=1, ep=2)}",
    f"native-nzbindex-movie GET {api(601, t='movie', q='Nightmare Alley')}",
    f"native-nzbindex-music GET {api(601, t='music', q='Daft Punk')}",
    f"native-nzbindex-book GET {api(601, t='book', q='Dune')}",
    f"native-nzbindex-page2 GET {api(601, t='search', offset=100, limit=100)}",
    f"native-nzbindex-download GET {dl(601, 'https://nzbindex.com/api/download/1a2b3c4d-0001-4000-8000-000000000001.nzb', 'The Pitt')}",
    f"native-torrentscsv-caps GET {api(602, t='caps')}",
    f"native-torrentscsv-rss GET {api(602, t='search')}",
    f"native-torrentscsv-search GET {api(602, t='search', q='Ubuntu')}",
    f"native-torrentscsv-short GET {api(602, t='search', q='ub')}",
    f"native-torrentscsv-tv GET {api(602, t='tvsearch', q='Ubuntu', season=1)}",
    f"native-torrentscsv-music GET {api(602, t='music', q='Ubuntu')}",
    f"native-subsplease-caps GET {api(603, t='caps')}",
    f"native-subsplease-rss GET {api(603, t='search')}",
    f"native-subsplease-tv GET {api(603, t='tvsearch', q='[SubsPlease] Jujutsu Kaisen 1080p', season=2, ep=5)}",
    f"native-subsplease-movie GET {api(603, t='movie', q='Some Anime Film')}",
    f"native-subsplease-download GET {dl(603, 'magnet:?xt=urn:btih:ABCDEF0123456789ABCDEF0123456789ABCDEF05&dn=jjk-s2-05-1080&xl=1395864371&tr=http%3A%2F%2Fnyaa.tracker.wf%3A7777%2Fannounce', 'Jujutsu')}",
    "native-search-public GET /api/v1/search?query=Ubuntu&type=search&indexerIds=601&indexerIds=602&limit=100&offset=0",
    f"native-nzbindex-error GET {api(601, t='search', q='broken')}",
]
finish("public", routes, sql, lines)
