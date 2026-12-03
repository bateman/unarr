import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

# M-Team - TP: the API on api.m-team.cc, the key in x-api-key; a download
# asks genDlToken for the file's link first.
host = "api.m-team.cc"
KEY = "fixture-mteam-api-key"
HEADERS = {"x-api-key": KEY}

def torrent(tid, name, cat, created, size, seeders, leechers, discount="NORMAL", descr="", imdb=""):
    return {"id": str(tid), "createdDate": created, "lastModifiedDate": created, "name": name, "smallDescr": descr,
            "imdb": imdb, "imdbRating": None, "douban": "", "category": str(cat), "source": "1", "medium": "1",
            "standard": "1", "videoCodec": "1", "audioCodec": "1", "team": "1", "numfiles": "3", "size": str(size),
            "status": {"id": str(tid), "createdDate": created, "lastModifiedDate": created, "pickType": "normal",
                       "toppingLevel": "0", "toppingEndTime": None, "discount": discount, "discountEndTime": None,
                       "timesCompleted": "21", "comments": "0", "lastAction": created, "views": "100", "hits": "10",
                       "support": 0, "oppose": 0, "status": "NORMAL", "seeders": str(seeders), "leechers": str(leechers), "banned": False}}

def ok(items):
    return {"code": "0", "message": "SUCCESS", "data": {"pageNumber": "1", "pageSize": "100", "total": str(len(items)), "totalPages": "1", "data": items}}

na = torrent(820001, "Nightmare  Alley 2021 1080p BluRay x264-WiKi ", 419, "2026-11-30 20:00:00", 15032385536, 66, 2, "PERCENT_50", "玉面情魔", "tt7740496")
pitt = torrent(820002, "The.Pitt.S01E02.2160p.WEB-DL.DDP5.1.H.265-MWeb", 402, "2026-11-30 21:30:00", 4294967296, 120, 9, "_2X_FREE", "匹兹堡医护前线 第一季")
docu = torrent(820003, "Planet Earth III 2023 S01 1080p BluRay x264-WiKi", 404, "2026-11-29 08:00:00", 53687091200, 30, 0, "FREE")
adult = torrent(820004, "Adult Title 2026 1080p", 410, "2026-11-28 08:00:00", 3221225472, 5, 1, "PERCENT_70")

def route(contains, name, data):
    r = {"host": host, "method": "POST", "path": "/api/torrent/search", "headers": HEADERS,
         "file": write(f"mteamtp/{name}.json", data), "contentType": "application/json"}
    if contains:
        r["bodyContains"] = contains
    return r

routes = [
    route('"mode": "adult"', "adult", ok([adult])),
    route('"imdb": "tt7740496"', "imdb", ok([na])),
    route('"keyword": "The Pitt S01E02"', "tv", ok([pitt])),
    route('"keyword": "nomatch"', "empty", {"code": "0", "message": "SUCCESS", "data": {"pageNumber": "1", "pageSize": "100", "total": "0", "totalPages": "0", "data": []}}),
    route(None, "latest", ok([na, pitt, docu])),
    {"host": host, "method": "POST", "path": "/api/torrent/search", "file": write("mteamtp/key-invalid.json", {"code": "1", "message": "key無效", "data": None}), "contentType": "application/json"},
    {"host": host, "method": "POST", "path": "/api/torrent/genDlToken", "headers": HEADERS, "query": {"id": "820001"},
     "file": write("mteamtp/token.json", {"code": "0", "message": "SUCCESS", "data": "https://api.m-team.cc/api/rss/dlv2?useHttps=true&type=&sign=fixture&t=1764525600&tid=820001&uid=1"}), "contentType": "application/json"},
    {"host": host, "method": "POST", "path": "/api/torrent/genDlToken", "headers": HEADERS,
     "file": write("mteamtp/token-none.json", {"code": "1", "message": "not found", "data": None}), "contentType": "application/json"},
    {"host": host, "path": "/api/rss/dlv2", "query": {"sign": "fixture"}, "torrent": True},
]

sql = [
    indexer_sql(531, "M-Team - TP", "MTeamTp", "MTeamTpSettings", {"apiKey": KEY, "freeleechOnly": False}),
    indexer_sql(532, "M-Team - TP Wrong Key", "MTeamTp", "MTeamTpSettings", {"baseUrl": "https://tp.m-team.cc/", "apiKey": "wrong", "freeleechOnly": True}),
]

lines = [
    f"native-mteamtp-caps GET {api(531, t='caps')}",
    f"native-mteamtp-rss GET {api(531, t='search')}",
    f"native-mteamtp-adult GET {api(531, t='search', cat='6000')}",
    f"native-mteamtp-movie GET {api(531, t='movie', imdbid='tt7740496')}",
    f"native-mteamtp-tv GET {api(531, t='tvsearch', q='The Pitt', season=1, ep=2, cat='5000')}",
    f"native-mteamtp-nomatch GET {api(531, t='search', q='nomatch')}",
    "native-search-mteamtp GET /api/v1/search?query=Planet&type=search&indexerIds=531&limit=100&offset=0",
    f"native-mteamtp-download GET {dl(531, 'https://api.m-team.cc/api/torrent/genDlToken?id=820001', 'Nightmare Alley')}",
    f"native-mteamtp-download-missing GET {dl(531, 'https://api.m-team.cc/api/torrent/genDlToken?id=999', 'Missing')}",
    f"native-mteamtp-wrongkey GET {api(532, t='search')}",
]

finish("mteamtp", routes, sql, lines)
