"""The gazellegames family: GazelleGames, its `api.php` with the key in
`X-API-Key`, groups and torrents keyed by id (milestone 5d)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

JSON = "application/json"
routes, sql = [], []
host = "gazellegames.net"
auth = {"X-API-Key": "fixture-ggn-key"}


def t(tid, title, time, size, seeders, leechers, cat="1", kind="Torrent", free="0", lowseed=False, fmt="", enc="",
      lang="English", region="", misc="", remaster="", ryear="", dupable=0, scene=0, dox=None):
    return str(tid), {"ID": str(tid), "CategoryID": cat, "Format": fmt, "Encoding": enc, "Language": lang, "Region": region,
                      "RemasterYear": ryear, "RemasterTitle": remaster, "ReleaseTitle": title, "Miscellaneous": misc,
                      "Scene": scene, "Dupable": dupable, "Time": time, "TorrentType": kind, "FileCount": 3, "Size": str(size),
                      "Snatched": 11, "Seeders": seeders, "Leechers": leechers, "FreeTorrent": free, "PersonalFL": False,
                      "LowSeedFL": lowseed, "GameDOXType": dox}


def g(gid, name, year, artists, torrents):
    return str(gid), {"ID": str(gid), "Name": name, "Year": year, "Artists": [{"id": str(i), "name": a} for i, a in enumerate(artists)],
                      "Torrents": dict(torrents)}


rss = {"status": "success", "response": dict([
    g(84781, "Microsoft Flight Simulator", 2020, ["Windows"], [
        t(303216, "Microsoft_Flight_Simulator-HOODLUM", "2026-11-30 06:39:11", 80077617780, 383, 0, misc="Full ISO", lang="Multi-Language"),
        t(303217, "Microsoft Flight Simulator Update", "2026-11-30 07:39:11", 1073741824, 20, 2, remaster="Deluxe &amp; Co", ryear="2021", dupable=1, dox="Update"),
        t(303218, "Flight Sim Link", "2026-11-30 08:00:00", 1, 0, 0, kind="Link"),
    ]),
    g(90001, "Zelda Tears of the Kingdom", 2023, ["Switch", "Wii U"], [
        t(310000, "The Legend of Zelda - Tears of the Kingdom", "2026-11-29 10:00:00", 17179869184, 50, 5, free="1", region="USA", scene=1),
        t(310001, "TotK OST", "2026-11-28 10:00:00", 524288000, 8, 0, cat="4", free="Neutral", fmt="FLAC", enc="Lossless"),
    ]),
    g(90002, "Some Retro Book", 0, [], [
        t(320000, "Retro Gaming Manual 1999", "2026-11-27 10:00:00", 10485760, 3, 0, cat="3", lowseed=True),
    ]),
    ("90003", {"ID": "90003", "Name": "Empty", "Year": 2020, "Artists": [], "Torrents": []}),
])}
search = {"status": "success", "response": dict([list(rss["response"].items())[0]])}
routes += [
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "torrent": True},
    {"host": host, "path": "/api.php", "query": {"request": "search", "searchstr": "Flight Simulator"}, "headers": auth,
     "file": write("gazellegames/search.json", search), "contentType": JSON},
    {"host": host, "path": "/api.php", "query": {"request": "search", "searchstr": "nomatch"}, "headers": auth,
     "file": write("gazellegames/empty.json", {"status": "success", "response": []}), "contentType": JSON},
    {"host": host, "path": "/api.php", "query": {"request": "search"}, "headers": auth,
     "file": write("gazellegames/browse.json", rss), "contentType": JSON},
]
sql.append(indexer_sql(411, "GazelleGames", "GazelleGames", "GazelleGamesSettings",
                       {"apikey": "fixture-ggn-key", "passkey": "fixture-passkey", "searchGroupNames": False, "freeleechOnly": False}))


def lines():
    return [
        f"native-gazellegames-caps GET {api(411, t='caps')}",
        f"native-gazellegames-rss GET {api(411, t='search')}",
        f"native-gazellegames-search GET {api(411, t='search', q='Flight Simulator')}",
        f"native-gazellegames-category GET {api(411, t='search', cat='4050,1000', minsize=1048576)}",
        f"native-gazellegames-nomatch GET {api(411, t='search', q='nomatch')}",
        f"native-gazellegames-download GET {dl(411, 'https://gazellegames.net/torrents.php?action=download&id=303216&authkey=prowlarr&torrent_pass=fixture-passkey', 'Flight')}",
        "native-search-gazellegames GET /api/v1/search?query=Zelda&type=search&indexerIds=411&limit=100&offset=0",
    ]


finish("gazellegames", routes, sql, lines())
