import sys, datetime
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

def ts(s):
    return str(int(datetime.datetime.fromisoformat(s).replace(tzinfo=datetime.timezone.utc).timestamp()))

def ok(results):
    return {"status": "success", "response": {"currentPage": 1, "pages": 1, "results": results}}

def flat(gid, name, tid, size, cat, time, seeders="25", leechers="2", free=False, token=True, cover=None, snatches=12):
    r = {"groupId": gid, "groupName": name, "torrentId": tid, "size": str(size), "fileCount": 3, "snatches": snatches,
         "seeders": seeders, "leechers": leechers, "category": cat, "groupTime": ts(time),
         "isFreeLeech": free, "isNeutralLeech": False, "isPersonalFreeLeech": False, "canUseToken": token,
         "tags": ["tv"], "cover": cover}
    return r

routes = []
sql = []

# AlphaRatio: flat results, a login by form, pages of 50.
host = "alpharatio.cc"
ar_rss = ok([
    flat("1001", "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", 5001, 2147483648, "TvHD", "2026-11-30T18:00:00", cover="/static/covers/1001.jpg"),
    flat("1002", "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", 5002, 26843545600, "MovieUHD", "2026-11-30T12:00:00", free=True, token=False, cover="https://img.alpharatio.test/1002.jpg"),
    flat("1003", "Some.Game.2026-RUNE", 5003, 53687091200, "GamesPC", "2026-11-29T08:30:00", seeders="0", leechers="1"),
    flat("1004", "No.Category.Release-GRP", 5004, 1048576, "Select Category", "2026-11-28T08:30:00"),
])
ar_tv = ok([flat("1001", "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", 5001, 2147483648, "TvHD", "2026-11-30T18:00:00")])
ar_movie = ok([flat("1002", "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", 5002, 26843545600, "MovieUHD", "2026-11-30T12:00:00", free=True, token=False)])
f_rss = write("alpharatio/browse.json", ar_rss)
f_tv = write("alpharatio/tv.json", ar_tv)
f_movie = write("alpharatio/movie.json", ar_movie)
cookie = {"session": "mock-alpharatio"}
routes += [
    {"host": host, "method": "POST", "path": "/login.php", "form": {"username": "fixture", "password": "fixture", "keeplogged": "1"}, "status": 200, "contentType": "application/json", "setCookies": ["session=mock-alpharatio; path=/; HttpOnly"]},
    {"host": host, "method": "POST", "path": "/login.php", "status": 200, "file": write("alpharatio/login-failed.json", {"status": "failure", "error": "Bad credentials"}), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "query": {"searchstr": "The Pitt S01E02"}, "cookies": cookie, "file": f_tv, "contentType": "application/json; charset=utf-8"},
    {"host": host, "path": "/ajax.php", "query": {"searchstr": "Nightmare Alley"}, "cookies": cookie, "file": f_movie, "contentType": "application/json; charset=utf-8"},
    {"host": host, "path": "/ajax.php", "query": {"searchstr": "nomatch"}, "cookies": cookie, "file": write("alpharatio/empty.json", ok([])), "contentType": "application/json; charset=utf-8"},
    {"host": host, "path": "/ajax.php", "cookies": cookie, "file": f_rss, "contentType": "application/json; charset=utf-8"},
    {"host": host, "path": "/ajax.php", "status": 302, "location": "login.php"},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
]
sql.append(indexer_sql(201, "AlphaRatio", "AlphaRatio", "AlphaRatioSettings",
    {"username": "fixture", "password": "fixture", "useFreeleechToken": 1, "freeleechOnly": False, "excludeScene": True}))

# BrokenStones: flat results, a login by form.
host = "brokenstones.is"
bs = ok([
    flat("2001", "Final Cut Pro 11.1", 6001, 4294967296, "MacOS Apps", "2026-11-30T10:00:00"),
    flat("2002", "Some iOS Game 2.0", 6002, 734003200, "iOS Games", "2026-11-29T10:00:00", free=True),
])
cookie = {"PHPSESSID": "mock-brokenstones"}
routes += [
    {"host": host, "method": "POST", "path": "/login.php", "form": {"username": "fixture", "password": "fixture"}, "status": 303, "location": "/index.php", "setCookies": ["PHPSESSID=mock-brokenstones; path=/"]},
    {"host": host, "path": "/ajax.php", "query": {"searchstr": "Final Cut Pro"}, "cookies": cookie, "file": write("brokenstones/search.json", ok([bs["response"]["results"][0]])), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "cookies": cookie, "file": write("brokenstones/browse.json", bs), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "file": write("brokenstones/bad-credentials.json", {"status": "failure", "error": "bad credentials"}), "contentType": "application/json"},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
]
sql.append(indexer_sql(202, "BrokenStones", "BrokenStones", "GazelleSettings",
    {"username": "fixture", "password": "fixture", "useFreeleechToken": 0}))

# DesiGaane: music groups with torrents.
def music_group(gid, artist, album, year, torrents, cover="https://img.desigaane.test/c.jpg"):
    return {"groupId": gid, "groupName": album, "artist": artist, "groupYear": year, "cover": cover, "tags": ["bollywood"],
            "releaseType": "Album", "groupTime": "1796061600", "maxSize": 1, "totalSnatched": 1, "totalSeeders": 1, "totalLeechers": 0, "torrents": torrents}

def mtorrent(tid, fmt, enc, media, time, size, seeders, leechers, cat="Music", cue=False, free=False, token=True, scene=False, snatches=4):
    return {"torrentId": tid, "editionId": 1, "artists": [{"name": "X", "id": "1", "aliasid": "1"}], "remastered": False,
            "remasterYear": "0", "remasterTitle": "", "media": media, "encoding": enc, "format": fmt, "hasLog": False, "logScore": 0,
            "hasCue": cue, "scene": scene, "vanityHouse": False, "fileCount": 12, "time": time, "size": str(size), "snatches": snatches,
            "seeders": str(seeders), "leechers": str(leechers), "category": cat, "isFreeLeech": free, "isNeutralLeech": False,
            "isFreeload": False, "isPersonalFreeLeech": False, "canUseToken": token}

host = "desigaane.rocks"
dg = ok([
    music_group("3001", "A. R. Rahman", "Roja &amp; More", "1992", [
        mtorrent(7001, "FLAC", "Lossless", "CD", "2026-11-30 09:00:00", 412316860, 14, 1, cue=True),
        mtorrent(7002, "MP3", "320", "WEB", "2026-11-30 10:00:00", 104857600, 30, 0, free=True),
    ]),
])
cookie = {"session": "mock-desigaane"}
routes += [
    {"host": host, "method": "POST", "path": "/login.php", "form": {"username": "fixture", "password": "fixture"}, "status": 200, "setCookies": ["session=mock-desigaane; path=/"]},
    {"host": host, "path": "/ajax.php", "cookies": cookie, "file": write("desigaane/browse.json", dg), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "status": 302, "location": "login.php"},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
]
sql.append(indexer_sql(203, "DesiGaane", "DesiGaane", "GazelleSettings",
    {"username": "fixture", "password": "fixture", "useFreeleechToken": 2}))

# DICMusic: the cookie setting, no login.
host = "dicmusic.com"
dic = ok([
    music_group("4001", "Jay Chou", "Greatest Works of Art", "2022", [
        mtorrent(8001, "FLAC", "24bit Lossless", "WEB", "2026-11-29 22:00:00", 1073741824, 50, 3),
        mtorrent(8002, "FLAC", "Lossless", "CD", "2026-11-30 22:00:00", 524288000, 20, 1, cue=True, scene=True),
    ], cover="/static/jay.jpg"),
])
cookie = {"session": "dic-cookie", "keeplogged": "1"}
routes += [
    {"host": host, "path": "/ajax.php", "query": {"artistname": "Jay Chou"}, "cookies": cookie, "file": write("dicmusic/artist.json", dic), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "cookies": cookie, "file": write("dicmusic/browse.json", dic), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "status": 302, "location": "login.php"},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
]
sql.append(indexer_sql(204, "DICMusic", "DICMusic", "DICMusicSettings",
    {"username": "", "password": "", "cookie": "session=dic-cookie; keeplogged=1", "useFreeleechToken": 0}))

# GreatPosterWall: the cookie setting, movies with resolutions, free types.
host = "greatposterwall.com"
def gpw_t(tid, fname, res, time, size, seeders, leechers, free_type="0", free=False, token=True):
    return {"torrentId": tid, "editionId": 1, "remasterYear": 2021, "remasterTitle": "", "remasterCustomTitle": "", "scene": False,
            "jinzhuan": False, "fileCount": 2, "time": time, "size": size, "snatches": 33, "seeders": seeders, "leechers": leechers,
            "isFreeleech": free, "isNeutralLeech": False, "freeType": free_type, "isPersonalFreeleech": False, "canUseToken": token,
            "hasSnatched": False, "resolution": res, "source": "Blu-ray", "codec": "x264", "container": "MKV", "processing": "Encode",
            "chineseDubbed": "", "specialSub": "", "subtitles": "", "fileName": fname, "releaseGroup": "GRP"}
gpw = ok([
    {"groupId": 9001, "groupName": "Nightmare Alley", "groupSubName": "玉面情魔", "cover": "https://img.gpw.test/na.jpg", "tags": ["drama"],
     "bookmarked": False, "groupYear": 2021, "releaseType": "1", "groupTime": "1796061600", "maxSize": 1, "totalSnatched": 3,
     "totalSeeders": 3, "totalLeechers": 0, "imdbId": "tt7740496", "imdbRating": "7.0", "imdbVote": "1", "doubanId": "1",
     "doubanRating": "7", "doubanVote": "1", "rtRating": "80%", "region": "US",
     "torrents": [
        gpw_t(91, "Nightmare.Alley.2021.1080p.BluRay.x264-GRP", "1080p", "2026-11-30 20:00:00", 12884901888, 40, 2, free_type="12"),
        gpw_t(92, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-GRP", "2160p", "2026-11-30 21:00:00", 53687091200, 12, 0, free_type="2"),
        gpw_t(93, "Nightmare.Alley.2021.DVDRip.x264-GRP ", "480p", "2026-11-29 21:00:00", 1572864000, 3, 1, free=True, token=False),
     ]},
])
cookie = {"gpw": "gpw-cookie"}
routes += [
    {"host": host, "path": "/ajax.php", "query": {"searchstr": "tt7740496"}, "cookies": cookie, "file": write("greatposterwall/imdb.json", gpw), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "cookies": cookie, "file": write("greatposterwall/browse.json", gpw), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "status": 302, "location": "/login.php"},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
]
sql.append(indexer_sql(205, "GreatPosterWall", "GreatPosterWall", "GreatPosterWallSettings",
    {"username": "", "password": "", "cookie": "gpw=gpw-cookie", "useFreeleechToken": 1, "freeleechOnly": False}))

# Secret Cinema: movies and music, titles from release names.
host = "secret-cinema.pw"
def sc_t(tid, media, time, size, seeders, leechers, cat, release="", remaster="", fmt="", enc="", cue=False, free=False):
    t = mtorrent(tid, fmt, enc, media, time, size, seeders, leechers, cat=cat, cue=cue, free=free)
    t["releaseName"] = release
    t["remasterTitle"] = remaster
    return t
sc = ok([
    {"groupId": "2497", "groupName": "Singin&#39; in the Rain", "artist": "Gene Kelly &amp; Stanley Donen", "groupYear": "1952", "cover": "", "tags": ["musical"],
     "groupTime": "1671129449", "torrents": [
        sc_t(3599, "1080p", "2026-11-30 11:47:27", 24724893991, 1, 0, "Movies", free=True),
        sc_t(45068, "BDMV", "2026-11-30 12:47:27", 57473058680, 8, 0, "Movies", remaster="Criterion &amp; Co"),
        sc_t(45069, "SD", "2026-11-30 10:47:27", 4473058680, 2, 0, "Movies", release="Singin.in.the.Rain.1952.DVDRip.x264-GRP"),
     ]},
    {"groupId": "3001", "groupName": "Spellbound OST", "artist": "Miklós Rózsa", "groupYear": "1945", "cover": "", "tags": ["score"],
     "groupTime": "1671129449", "torrents": [
        sc_t(5001, "Vinyl", "2026-11-28 10:00:00", 314572800, 4, 1, "Music", fmt="FLAC", enc="24bit Lossless", cue=True),
     ]},
])
cookie = {"session": "mock-secretcinema"}
routes += [
    {"host": host, "method": "POST", "path": "/login.php", "form": {"username": "fixture", "password": "fixture"}, "status": 302, "location": "/index.php", "setCookies": ["session=mock-secretcinema; path=/"]},
    {"host": host, "path": "/ajax.php", "cookies": cookie, "file": write("secretcinema/browse.json", sc), "contentType": "application/json"},
    {"host": host, "path": "/ajax.php", "status": 302, "location": "/login.php"},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
]
sql.append(indexer_sql(206, "Secret Cinema", "SecretCinema", "GazelleSettings",
    {"username": "fixture", "password": "fixture", "useFreeleechToken": 0}))


def lines():
    return [
        f"native-alpharatio-caps GET {api(201, t='caps')}",
        f"native-alpharatio-rss GET {api(201, t='search')}",
        f"native-alpharatio-tv GET {api(201, t='tvsearch', cat='5000,5030,5040', q='The Pitt', season=1, ep=2)}",
        f"native-alpharatio-movie GET {api(201, t='movie', q='Nightmare Alley')}",
        f"native-alpharatio-nomatch GET {api(201, t='search', q='nomatch')}",
        f"native-alpharatio-page2 GET {api(201, t='search', offset=50, limit=50)}",
        f"native-alpharatio-download GET {dl(201, 'https://alpharatio.cc/torrents.php?action=download&id=5001&usetoken=1', 'The Pitt')}",
        f"native-brokenstones-rss GET {api(202, t='search')}",
        f"native-brokenstones-search GET {api(202, t='search', q='Final Cut Pro')}",
        f"native-brokenstones-download GET {dl(202, 'https://brokenstones.is/torrents.php?action=download&id=6001', 'Final Cut Pro')}",
        f"native-desigaane-rss GET {api(203, t='search')}",
        f"native-desigaane-download GET {dl(203, 'https://desigaane.rocks/torrents.php?action=download&id=7001&usetoken=1', 'Roja')}",
        f"native-dicmusic-caps GET {api(204, t='caps')}",
        f"native-dicmusic-rss GET {api(204, t='search')}",
        f"native-dicmusic-music GET {api(204, t='music', artist='Jay Chou', album='Greatest Works of Art')}",
        f"native-dicmusic-download GET {dl(204, 'https://dicmusic.com/torrents.php?action=download&id=8001', 'Jay Chou')}",
        f"native-greatposterwall-rss GET {api(205, t='search')}",
        f"native-greatposterwall-movie GET {api(205, t='movie', imdbid='tt7740496', cat='2000')}",
        f"native-greatposterwall-download GET {dl(205, 'https://greatposterwall.com/torrents.php?action=download&id=91&usetoken=1', 'Nightmare Alley')}",
        f"native-secretcinema-rss GET {api(206, t='search')}",
        f"native-secretcinema-movie GET {api(206, t='movie', q='Singin in the Rain')}",
        f"native-secretcinema-music GET {api(206, t='music', artist='Miklos Rozsa')}",
        f"native-secretcinema-download GET {dl(206, 'https://secret-cinema.pw/torrents.php?action=download&id=3599', 'Singin')}",
        "native-search-gazelle GET /api/v1/search?query=Nightmare&type=search&indexerIds=201&indexerIds=205&limit=100&offset=0",
    ]

finish("gazelle", routes, sql, lines())
