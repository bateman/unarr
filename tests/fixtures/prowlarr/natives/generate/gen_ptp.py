"""The ptp family: PassThePopcorn, `torrents.php` as JSON with the
`ApiUser` and `ApiKey` headers (milestone 5d)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

JSON = "application/json"
routes, sql = [], []
host = "passthepopcorn.me"
auth = {"ApiUser": "fixture-user", "ApiKey": "fixture-ptp-key"}


def t(tid, name, time, size, seeders, leechers, free=None, golden=False, checked=True, scene=False, res="1080p"):
    return {"Id": tid, "Quality": "High Definition", "Source": "Blu-ray", "Container": "MKV", "Codec": "x264",
            "Resolution": res, "Scene": scene, "Size": str(size), "UploadTime": time, "RemasterTitle": "",
            "Snatched": "40", "Seeders": str(seeders), "Leechers": str(leechers), "ReleaseName": name,
            "Checked": checked, "GoldenPopcorn": golden, "FreeleechType": free}


def movie(gid, cat, title, year, imdb, torrents, cover="https://ptpimg.me/cover.jpg", tags=("drama", "thriller")):
    return {"GroupId": str(gid), "CategoryId": str(cat), "Title": title, "Year": str(year), "Cover": cover,
            "Tags": list(tags), "ImdbId": imdb, "Torrents": torrents}


rss = {"TotalResults": "3", "Page": "1", "Movies": [
    movie(148131, 1, "Nightmare Alley", 2021, "7740496", [
        t(452135, "Nightmare.Alley.2021.1080p.BluRay.DTS.x264-GRP", "2026-11-30 12:13:42", 12884901888, 26, 2, golden=True),
        t(452136, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-GRP", "2026-11-30 13:13:42", 53687091200, 10, 0, free="Freeleech", res="2160p"),
    ]),
    movie(148200, 2, "A Short", 2019, "", [
        t(452300, "A.Short.2019.720p.WEB-DL-GRP", "2026-11-29 09:00:00", 734003200, 4, 1, free="Half Leech", checked=False, scene=True, res="720p"),
        t(452301, "A.Short.2019.DVDRip.x264-GRP", "2026-11-29 08:00:00", 734003200, 2, 0, free="Neutral Leech", res="480p"),
    ], cover="not a link", tags=()),
]}
imdb = {"TotalResults": "1", "Page": "1", "Movies": [rss["Movies"][0]]}
routes += [
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "headers": auth, "torrent": True},
    {"host": host, "path": "/torrents.php", "query": {"action": "advanced", "searchstr": "tt7740496"}, "headers": auth,
     "file": write("passthepopcorn/imdb.json", imdb), "contentType": JSON},
    {"host": host, "path": "/torrents.php", "query": {"action": "advanced", "searchstr": "nomatch"}, "headers": auth,
     "file": write("passthepopcorn/empty.json", {"TotalResults": "0", "Page": "1", "Movies": []}), "contentType": JSON},
    {"host": host, "path": "/torrents.php", "query": {"action": "advanced", "page": "2"}, "headers": auth,
     "file": write("passthepopcorn/page2.json", {"TotalResults": "3", "Page": "2", "Movies": [rss["Movies"][1]]}), "contentType": JSON},
    {"host": host, "path": "/torrents.php", "query": {"action": "advanced"}, "headers": auth,
     "file": write("passthepopcorn/browse.json", rss), "contentType": JSON},
]
sql.append(indexer_sql(421, "PassThePopcorn", "PassThePopcorn", "PassThePopcornSettings",
                       {"aPIUser": "fixture-user", "aPIKey": "fixture-ptp-key", "freeleechOnly": False, "goldenPopcornOnly": False}))


def lines():
    return [
        f"native-ptp-caps GET {api(421, t='caps')}",
        f"native-ptp-rss GET {api(421, t='search', cat='2000')}",
        f"native-ptp-movie GET {api(421, t='movie', imdbid='tt7740496', cat='2000')}",
        f"native-ptp-search GET {api(421, t='search', q='Nightmare Alley')}",
        f"native-ptp-page2 GET {api(421, t='search', offset=50, limit=50)}",
        f"native-ptp-nomatch GET {api(421, t='movie', q='nomatch')}",
        f"native-ptp-download GET {dl(421, 'https://passthepopcorn.me/torrents.php?action=download&id=452135', 'Nightmare Alley')}",
        "native-search-ptp GET /api/v1/search?query=Nightmare&type=movie&indexerIds=421&limit=100&offset=0",
    ]


finish("ptp", routes, sql, lines())
