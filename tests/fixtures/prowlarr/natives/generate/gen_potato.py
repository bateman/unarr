"""TorrentPotato (milestone 5d): a CouchPotato provider API at a made-up
host, hand-made from the class's parser."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "potato.unarr.test"


def result(name, tid, details, download, imdb, size, seeders, leechers, date, free=False):
    return {"release_name": name, "torrent_id": tid, "details_url": details, "download_url": download,
            "imdb_id": imdb, "freeleech": free, "type": "movie", "size": size, "leechers": leechers,
            "seeders": seeders, "publish_date": date}


movies = {"total_results": 2, "results": [
    result("Nightmare Alley (2021) 2160p &amp; HDR", "77001", "https://potato.unarr.test/details/77001",
           "https://potato.unarr.test/download/77001.torrent", "tt7740496", 25600, 20, 1, "2026-11-30 12:00:00"),
    result("Nightmare.Alley.2021.1080p.WEB-DL", "77002", "https://potato.unarr.test/details/77002",
           "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef77&dn=nightmare", "tt7740496", 8192, 5, 0, "2026-11-30T18:30:00+01:00"),
]}
routes = [
    {"host": host, "path": "/api/torrents", "query": {"passkey": "fixture-passkey", "user": "fixture", "imdbid": "tt7740496"}, "file": write("potato/imdb.json", movies), "contentType": "application/json"},
    {"host": host, "path": "/api/torrents", "query": {"passkey": "fixture-passkey", "search": "broken"}, "file": write("potato/error.json", {"error": "Invalid search"}), "contentType": "application/json"},
    {"host": host, "path": "/api/torrents", "query": {"passkey": "fixture-passkey", "user": "fixture"}, "file": write("potato/latest.json", movies), "contentType": "application/json"},
    {"host": host, "path": "/download/*", "torrent": True},
]
sql = [indexer_sql(631, "TorrentPotato", "TorrentPotato", "TorrentPotatoSettings",
                   {"baseUrl": "https://potato.unarr.test/api/torrents", "user": "fixture", "passkey": "fixture-passkey"})]
lines = [
    f"native-potato-caps GET {api(631, t='caps')}",
    f"native-potato-rss GET {api(631, t='search')}",
    f"native-potato-movie GET {api(631, t='movie', imdbid='tt7740496')}",
    f"native-potato-tv GET {api(631, t='tvsearch', q='The Pitt')}",
    f"native-potato-download GET {dl(631, 'https://potato.unarr.test/download/77001.torrent', 'Nightmare Alley')}",
    f"native-potato-magnet GET {dl(631, 'magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef77&dn=nightmare', 'Nightmare Alley')}",
    "native-search-potato GET /api/v1/search?query=Nightmare&type=search&indexerIds=631&limit=100&offset=0",
    f"native-potato-error GET {api(631, t='search', q='broken')}",
]
finish("potato", routes, sql, lines)
