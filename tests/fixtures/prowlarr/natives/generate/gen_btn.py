"""The btn family: BroadcasTheNet, its JSON-RPC API (getTorrents with the
API key, a query, a page size and an offset)."""
import calendar, datetime, sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

h = "api.broadcasthe.net"


def ts(s):
    return calendar.timegm(datetime.datetime.fromisoformat(s).timetuple())


def torrent(tid, gid, release, category, resolution, origin, container, time, size, seeders, leechers, tvdb=448176, imdb="31938062"):
    return {"GroupName": "S01E02", "GroupID": str(gid), "TorrentID": str(tid), "SeriesID": "77777", "Series": "The Pitt",
            "SeriesBanner": "", "SeriesPoster": "", "YoutubeTrailer": "", "Category": category, "Snatched": "15",
            "Seeders": str(seeders), "Leechers": str(leechers), "Source": "WEB-DL", "Container": container, "Codec": "H.264",
            "Resolution": resolution, "Origin": origin, "ReleaseName": release, "Size": str(size), "Time": str(ts(time)),
            "TvdbID": str(tvdb), "TvrageID": "0", "ImdbID": imdb, "InfoHash": f"{tid:040X}",
            "DownloadURL": f"https://broadcasthe.net/torrents.php?action=download&id={tid}&authkey=fixture&torrent_pass=fixture-pass"}


def answer(name, torrents):
    # The torrents keep the API's order, which is not by key.
    return write(f"btn/{name}.json", {"id": "fixture1", "result": {"torrents": {t["TorrentID"]: t for t in torrents}, "results": str(len(torrents))}})


t1 = torrent(900002, 50001, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "Episode", "1080p", "Scene", "MKV", "2026-11-30T20:00:00", 2147483648, 60, 4)
t2 = torrent(100002, 50001, "The.Pitt.S01E02.720p.WEB.H264-GRP", "Episode", "720p", "P2P", "MKV", "2026-11-30T21:00:00", 1073741824, 20, 1)
t3 = torrent(500001, 50000, "The.Pitt.S01.1080p.BluRay.H.264-INTERNAL", "Season", "1080p", "Internal", "M2TS", "2026-11-29T21:00:00", 64424509440, 10, 0)
t4 = torrent(600001, 60000, "Some.Show.S02E01.WEB.x264-GRP", "Episode", "Portable Device", "None", "MP4", "2026-11-28T21:00:00", 314572800, 3, 0,
             tvdb=0, imdb="")
t5 = torrent(600002, 60001, "Odd.Show.S01E01.4320p.WEB-GRP", "Episode", "4320p", "P2P", "MKV", "2026-11-27T21:00:00", 9000000000, 1, 0, tvdb=0, imdb="")

rpc = '"method": "getTorrents"'
key = '"fixture-api-key"'
routes = [
    {"host": h, "method": "POST", "path": "/", "bodyContains": '"wrong-key"', "status": 401, "file": write("btn/unauthorized.json", {"error": "unauthorized"}),
     "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/", "bodyContains": '"name": "S01E%02%"', "file": answer("episode", [t1, t2]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/", "bodyContains": '"name": "Season 1%"', "file": answer("season", [t3]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/", "bodyContains": '"name": "S01E%"', "file": answer("season-episodes", [t2, t1]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/", "bodyContains": '"search": "nomatch"', "file": write("btn/empty.json", {"id": "fixture1", "result": {"torrents": {}, "results": "0"}}),
     "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/", "bodyContains": '"search": "The%Pitt"', "file": answer("search", [t1, t2, t3]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/", "bodyContains": rpc, "file": answer("latest", [t1, t2, t3, t4, t5]), "contentType": "application/json"},
    {"host": "broadcasthe.net", "path": "/torrents.php", "query": {"action": "download", "torrent_pass": "fixture-pass"}, "torrent": True},
]
sql = [
    indexer_sql(341, "BroadcasTheNet", "BroadcastheNet", "BroadcastheNetSettings", {"apiKey": "fixture-api-key"}),
    indexer_sql(342, "BroadcasTheNet Wrong Key", "BroadcastheNet", "BroadcastheNetSettings", {"apiKey": "wrong-key"}),
]
lines = [
    f"native-btn-caps GET {api(341, t='caps')}",
    f"native-btn-rss GET {api(341, t='search')}",
    f"native-btn-tv GET {api(341, t='tvsearch', tvdbid=448176, season=1, ep=2, cat='5000,5040')}",
    f"native-btn-season GET {api(341, t='tvsearch', tvdbid=448176, season=1)}",
    f"native-btn-search GET {api(341, t='search', q='The Pitt')}",
    f"native-btn-nomatch GET {api(341, t='search', q='nomatch')}",
    f"native-btn-movie GET {api(341, t='movie', q='The Pitt')}",
    f"native-btn-download GET {dl(341, 'https://broadcasthe.net/torrents.php?action=download&id=900002&authkey=fixture&torrent_pass=fixture-pass', 'The Pitt')}",
    f"native-btn-wrong-key GET {api(342, t='search')}",
]

finish("btn", routes, sql, lines)
