"""The nebulance family: Nebulance, a TV tracker whose `api.php` takes
the key in the query, categories from the release names (milestone 5d)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

JSON = "application/json"
routes, sql = [], []
host = "nebulance.io"
key = "fixture-nbl-key"


def item(gid, name, cat, time, size, seed, leech, imdb="", tvmaze=None, tags=("tv",)):
    return {"rls_name": name, "cat": cat, "size": size, "seed": seed, "leech": leech, "snatch": 21,
            "download": f"https://nebulance.io/torrents.php?action=download&id={gid}&authkey=a&torrent_pass=fixture",
            "file_list": [f"{name}.mkv", f"{name}.nfo"], "group_name": name.split(".S0")[0].replace(".", " "),
            "group_id": gid, "imdb_id": imdb, "tvmaze_id": tvmaze, "rls_utc": time, "tags": list(tags)}


rss = {"total_results": 4, "items": [
    item(7001, "The.Pitt.S01E02.1080p.WEB-DL.DDP5.1.H.264-GRP", "Episode", "2026-11-30 18:00:00", 2147483648, 40, 3,
         imdb="tt31938062", tvmaze=79043, tags=("drama", "scene")),
    item(7002, "The.Pitt.S01.2160p.WEB-DL.DDP5.1.H.265-GRP", "Season", "2026-11-30T19:00:00Z", 64424509440, 12, 1, imdb="31938062"),
    item(7003, "Daily.Show.2026.11.30.HDTV.x264-GRP", "Episode", "2026-11-30 23:30:00", 367001600, 8, 0),
    item(7004, "Old.Show.S03E04.DSR.XviD-GRP", "Episode", "2026-11-29 10:00:00", 367001600, 2, 0, tags=()),
]}
tv = {"total_results": 2, "items": rss["items"][:2]}
daily = {"total_results": 1, "items": [rss["items"][2]]}
routes += [
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "torrent": True},
    {"host": host, "path": "/api.php", "query": {"api_key": key, "release": "2026.11.30"},
     "file": write("nebulance/daily.json", daily), "contentType": JSON},
    {"host": host, "path": "/api.php", "query": {"api_key": key, "tvmaze": "79043"},
     "file": write("nebulance/tvmaze.json", tv), "contentType": JSON},
    {"host": host, "path": "/api.php", "query": {"api_key": key, "release": "The Pitt", "season": "1", "episode": "2"},
     "file": write("nebulance/episode.json", {"total_results": 1, "items": rss["items"][:1]}), "contentType": JSON},
    {"host": host, "path": "/api.php", "query": {"api_key": key, "release": "nomatch"},
     "file": write("nebulance/error.json", {"error": {"message": "No results found"}}), "contentType": JSON},
    {"host": host, "path": "/api.php", "query": {"api_key": key},
     "file": write("nebulance/browse.json", rss), "contentType": JSON},
]
sql.append(indexer_sql(431, "Nebulance", "Nebulance", "NebulanceSettings", {"apiKey": key}))


def lines():
    return [
        f"native-nebulance-caps GET {api(431, t='caps')}",
        f"native-nebulance-rss GET {api(431, t='search')}",
        f"native-nebulance-tv GET {api(431, t='tvsearch', q='The Pitt', season=1, ep=2)}",
        f"native-nebulance-tvmaze GET {api(431, t='tvsearch', tvmazeid=79043, season=1)}",
        f"native-nebulance-daily GET {api(431, t='tvsearch', q='Daily Show', season=2026, ep='11/30')}",
        f"native-nebulance-season-alone GET {api(431, t='tvsearch', season=1)}",
        f"native-nebulance-movie GET {api(431, t='movie', q='Nightmare Alley')}",
        f"native-nebulance-download GET {dl(431, 'https://nebulance.io/torrents.php?action=download&id=7001&authkey=a&torrent_pass=fixture', 'The Pitt')}",
        f"native-nebulance-error GET {api(431, t='search', q='nomatch')}",
    ]


finish("nebulance", routes, sql, lines())
