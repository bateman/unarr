import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

# BeyondHD: one POST to api/torrents/<api key> with the RSS key in the body.
host = "beyond-hd.me"
API = "fixtureapikeyfixtureapikeyfixtur"
RSS = "fixturersskeyfixturersskeyfixtur"

def row(tid, name, cat, created, size, seeders, leechers, imdb="", tmdb="", audios="English", subs="English, French",
        free=False, limited=False, p25=False, p50=False, p75=False, internal=False, exclusive=False, ttype="1080p"):
    return {"id": tid, "name": name, "info_hash": f"{tid:040X}", "category": cat, "type": ttype, "size": size,
            "times_completed": 7, "seeders": seeders, "leechers": leechers, "audios": audios, "subtitles": subs,
            "created_at": created, "download_url": f"https://beyond-hd.me/torrent/download/auto.{tid}.{RSS}",
            "url": f"https://beyond-hd.me/details/{tid}", "imdb_id": imdb, "tmdb_id": tmdb, "freeleech": free,
            "promo25": p25, "promo50": p50, "promo75": p75, "limited": limited, "exclusive": exclusive, "internal": internal}

def ok(rows):
    return {"status_code": 1, "page": 1, "results": rows, "total_pages": 1, "total_results": len(rows), "success": True}

na = row(301, "Nightmare Alley 2021 1080p BluRay DTS-HD MA 5.1 x264-FraMeSToR", "Movies", "2026-11-30 12:00:00", 18253611008, 40, 1,
         imdb="tt7740496", tmdb="movie/597208", internal=True, p50=True)
pitt = row(302, "The Pitt S01E02 1080p WEB-DL DDP5.1 H.264-NTb", "TV", "2026-11-30T18:00:00.000000Z", 2147483648, 90, 3,
           imdb="tt31938062", tmdb="tv/250307", exclusive=True, free=True)
daily = row(303, "The Daily Show 2026 11 30 1080p WEB h264-EDITH", "TV", "2026-11-30 23:00:00", 1073741824, 12, 0, tmdb="tv/2224", p75=True)
other = row(304, "Some Concert 2160p UHD BluRay Remux", "Movies", "2026-11-29 10:00:00", 64424509440, 4, 0, tmdb="garbage", limited=True, ttype="UHD Remux", audios="", subs="")

def route(contains, name, data):
    r = {"host": host, "method": "POST", "path": f"/api/torrents/{API}", "file": write(f"beyondhd/{name}.json", data), "contentType": "application/json"}
    if contains:
        r["bodyContains"] = contains
    return r

routes = [
    route('"imdb_id": "tt7740496"', "imdb", ok([na])),
    route('"search": "The Daily Show 2026-11-30"', "daily", ok([daily])),
    route('"search": "The Pitt S01E02"', "tv", ok([pitt])),
    route('"search": "nomatch"', "empty", ok([])),
    route('"search": "Nightmare Alley"', "search", ok([na, other])),
    route('"rsskey": "badrsskey', "error", {"status_code": 0, "status_message": "Invalid RSS key", "success": False}),
    route(None, "latest", ok([na, pitt, daily, other])),
    {"host": host, "method": "POST", "path": "/api/torrents/*", "status": 200, "file": write("beyondhd/invalid-key.json", {"status_code": 0, "status_message": "Invalid API Key", "success": False}), "contentType": "application/json"},
    {"host": host, "path": "/torrent/download/*", "torrent": True},
]

sql = [
    indexer_sql(521, "BeyondHD", "BeyondHD", "BeyondHDSettings",
                {"apiKey": API, "rssKey": RSS, "freeleechOnly": False, "limitedOnly": False, "refundOnly": False,
                 "rewindOnly": False, "searchTypes": [3, 8, 3]}),
    indexer_sql(522, "BeyondHD Bad RSS Key", "BeyondHD", "BeyondHDSettings",
                {"apiKey": API, "rssKey": "badrsskeybadrsskeybadrsskeybadrs"}),
    indexer_sql(523, "BeyondHD Bad API Key", "BeyondHD", "BeyondHDSettings",
                {"apiKey": "badapikeybadapikeybadapikeybadap", "rssKey": RSS}),
]

lines = [
    f"native-beyondhd-caps GET {api(521, t='caps')}",
    f"native-beyondhd-rss GET {api(521, t='search')}",
    f"native-beyondhd-search GET {api(521, t='search', q='Nightmare Alley')}",
    f"native-beyondhd-movie GET {api(521, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-beyondhd-tv GET {api(521, t='tvsearch', q='The Pitt', season=1, ep=2)}",
    f"native-beyondhd-daily GET {api(521, t='tvsearch', q='The Daily Show', season=2026, ep='11/30')}",
    f"native-beyondhd-page2 GET {api(521, t='search', offset=100, limit=100)}",
    f"native-beyondhd-download GET {dl(521, f'https://beyond-hd.me/torrent/download/auto.301.{RSS}', 'Nightmare Alley')}",
    f"native-beyondhd-error GET {api(522, t='search')}",
    f"native-beyondhd-badkey GET {api(523, t='search')}",
    "native-search-beyondhd GET /api/v1/search?query=Alley&type=search&indexerIds=521&limit=100&offset=0",
]

finish("beyondhd", routes, sql, lines)
