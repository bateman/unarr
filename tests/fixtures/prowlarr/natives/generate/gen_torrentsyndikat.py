"""The torrentsyndikat family: TorrentSyndikat, a browse API with the
key in the query, JSON rows (milestone 5d)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

routes, sql = [], []
host = "torrent-syndikat.org"
key = "fixture-ts-key"
PATH = "/api_9djWe8Tb2NE3p6opyqnh/v1/browse.php"


def row(id, name, cat, added, size, seeders, leechers, imdb=None, tvdb=None, tmdb=None, poster=None, title=None,
        origin=None, year=None, pid=None, genres=None, tags=None, rtype=None):
    r = {"id": id, "name": name, "category": cat, "added": added, "size": size, "numfiles": 4, "seeders": seeders,
         "leechers": leechers, "snatched": 17, "imdbId": imdb, "tvdbId": tvdb, "tmdbId": tmdb, "poster": poster,
         "title": title, "title_origin": origin, "year": year, "pid": pid, "release_type": rtype}
    if genres is not None:
        r["genres"] = genres
    if tags is not None:
        r["tags"] = tags
    return r


rows = [
    row(901, "Nightmare.Alley.2021.German.DL.1080p.BluRay.x264-GRP", 9, 1796061600, 12884901888, 30, 2, imdb=7740496,
        tmdb=597208, poster="/posters/901.jpg", title="Nightmare Alley", origin="Nightmare Alley", year=2021, pid=4711,
        genres=["Drama", "Thriller"], tags=["German", "DL"], rtype="P2P"),
    row(902, "The.Pitt.S01E02.German.DL.1080p.WEB.h264-GRP", 53, 1796058000, 2147483648, 12, 0, tvdb=448176,
        title="The Pitt", year=2025, genres=[], tags=[], rtype="Scene"),
    row(903, "Some.App.v1.0-GRP", 2, 1796050000, 104857600, 3, 1),
]
JSON = "application/json; charset=utf-8"
routes += [
    {"host": host, "path": "/download.php", "query": {"apikey": key}, "torrent": True},
    {"host": host, "path": PATH, "query": {"apikey": key, "imdbId": "7740496"},
     "file": write("torrentsyndikat/movie.json", {"rows": rows[:1]}), "contentType": JSON},
    {"host": host, "path": PATH, "query": {"apikey": key, "searchstring": "The Pitt S01*"},
     "file": write("torrentsyndikat/season.json", {"rows": rows[1:2]}), "contentType": JSON},
    {"host": host, "path": PATH, "query": {"apikey": key},
     "file": write("torrentsyndikat/browse.json", {"rows": rows}), "contentType": JSON},
]
sql.append(indexer_sql(441, "TorrentSyndikat", "TorrentSyndikat", "TorrentSyndikatSettings",
                       {"apiKey": key, "productsOnly": False, "releaseTypes": [1, 3]}))


def lines():
    return [
        f"native-torrentsyndikat-caps GET {api(441, t='caps')}",
        f"native-torrentsyndikat-rss GET {api(441, t='search')}",
        f"native-torrentsyndikat-movie GET {api(441, t='movie', imdbid='tt7740496', cat='2000')}",
        f"native-torrentsyndikat-tv GET {api(441, t='tvsearch', q='The Pitt', season=1)}",
        f"native-torrentsyndikat-music GET {api(441, t='music', q='Some App')}",
        f"native-torrentsyndikat-download GET {dl(441, 'https://torrent-syndikat.org/download.php?id=901&apikey=fixture-ts-key', 'Nightmare Alley')}",
        "native-search-torrentsyndikat GET /api/v1/search?query=&type=search&indexerIds=441&limit=100&offset=0",
    ]


finish("torrentsyndikat", routes, sql, lines())
