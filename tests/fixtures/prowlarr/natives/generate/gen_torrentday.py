"""TorrentDay (milestone 5d): its `t.json` listing, read with the cookie
the settings hold, hand-made from the class's parser."""
import sys, datetime
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *


def ts(s):
    return int(datetime.datetime.fromisoformat(s).replace(tzinfo=datetime.timezone.utc).timestamp())


def row(t, name, c, size, ctime, seeders, leechers, files=3, completed=10, imdb=None, mult=None):
    r = {"t": t, "name": name, "c": c, "size": size, "ctime": ts(ctime), "seeders": seeders, "leechers": leechers,
         "files": files, "completed": completed}
    if imdb is not None:
        r["imdb-id"] = imdb
    if mult is not None:
        r["download-multiplier"] = mult
    return r


host = "tday.love"
cookie = {"uid": "4242", "pass": "fixture-pass"}
listing = [
    row(900001, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", 7, 2147483648, "2026-11-30T18:00:00", 120, 4, imdb="tt31938062"),
    row(900002, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", 96, 26843545600, "2026-11-30T12:00:00", 33, 0, imdb="tt7740496", mult=0),
    row(900003, "Daft.Punk-Random.Access.Memories-2013-FLAC", 27, 524288000, "2026-11-29T12:00:00", 8, 1, mult=0.5),
    row(900004, "Some.Book.2026.EPUB", "20", 10485760, "2026-11-28T12:00:00", 2, 0),
]
routes = [
    {"host": host, "path": "/t.json", "cookies": cookie, "file": write("torrentday/t.json", listing), "contentType": "application/json"},
    {"host": host, "path": "/t.json", "status": 302, "location": "/login.php"},
    {"host": host, "path": "/download.php/*", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(611, "TorrentDay", "TorrentDay", "TorrentDaySettings",
                   {"baseUrl": "https://tday.love/", "cookie": "uid=4242; pass=fixture-pass", "freeLeechOnly": False}),
       indexer_sql(612, "TorrentDay Expired", "TorrentDay", "TorrentDaySettings",
                   {"baseUrl": "https://tday.love/", "cookie": "uid=4242; pass=expired", "freeLeechOnly": True})]
lines = [
    f"native-torrentday-caps GET {api(611, t='caps')}",
    f"native-torrentday-rss GET {api(611, t='search')}",
    f"native-torrentday-tv GET {api(611, t='tvsearch', cat='5000,5040', q='The Pitt', season=1, ep=2)}",
    f"native-torrentday-tv-imdb GET {api(611, t='tvsearch', imdbid='tt31938062', season=1, ep=2)}",
    f"native-torrentday-movie GET {api(611, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-torrentday-music GET {api(611, t='music', q='Daft Punk')}",
    f"native-torrentday-book GET {api(611, t='book', q='Some Book')}",
    f"native-torrentday-download GET {dl(611, 'https://tday.love/download.php/900001/900001.torrent', 'The Pitt')}",
    "native-search-torrentday GET /api/v1/search?query=Nightmare&type=search&indexerIds=611&limit=100&offset=0",
    f"native-torrentday-expired GET {api(612, t='search')}",
]
finish("torrentday", routes, sql, lines)
