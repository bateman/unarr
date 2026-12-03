import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

# AnimeBytes: the scrape.php API, keyed by the user name and passkey.
host = "animebytes.tv"
PASS = "fixturepasskeyfixturepasskeyfixt"
SCRAPE = {"username": "fixture", "torrent_pass": PASS}

def torrent(tid, prop, upload, size, seeders, leechers, files, edition="", down=1, up=1, snatched=10):
    return {"ID": tid, "EditionData": {"EditionTitle": edition}, "RawDownMultiplier": down, "RawUpMultiplier": up,
            "Link": f"https://animebytes.tv/torrent/{tid}/download/{PASS}", "Property": prop, "Snatched": snatched,
            "Seeders": seeders, "Leechers": leechers, "Status": 0, "Size": size, "FileCount": len(files),
            "FileList": [{"filename": f, "size": size // max(1, len(files))} for f in files], "UploadTime": upload}

def group(gid, category, full, group_name, series, year, synonyms, torrents, description="A description."):
    return {"ID": gid, "CategoryName": category, "FullName": full, "GroupName": group_name, "SeriesID": "1",
            "SeriesName": series, "Year": year, "Image": "https://mei.animebytes.test/x.jpg", "SynonymnsV2": synonyms,
            "Description": description, "Tags": ["fantasy"], "Torrents": torrents}

frieren = group(7001, "Anime", "Sousou no Frieren", "TV Series", "Sousou no Frieren", "2023",
    {"Japanese": "葬送のフリーレン", "Romaji": "Sousou no Frieren", "Alternative": "Frieren: Beyond Journey's End, Frieren 2nd Season"},
    [
        torrent(90001, "Web | MKV | h264 | 1080p | AAC 2.0 | Softsubs (SubsPlease)", "2026-11-30 17:00:00", 1453453312, 220, 4,
                ["[SubsPlease] Sousou no Frieren - 05 (1080p).mkv"], edition="Episode 5"),
        torrent(90002, "Blu-ray | M2TS | H.264 | 1080p | LPCM 2.0 | RAW (JP) | Freeleech", "2026-11-29 12:00:00", 47244640256, 15, 1,
                ["BDMV/STREAM/00000.m2ts", "BDMV/STREAM/00001.m2ts", "Sousou no Frieren Remux.nfo"], down=0),
    ])
bebop = group(7002, "Anime", "Cowboy Bebop: Tengoku no Tobira - Movie&nbsp;&nbsp;[2001]", "Movie", "Cowboy Bebop: Tengoku no Tobira", "2001",
    {"Japanese": "カウボーイビバップ天国の扉", "Romaji": "", "Alternative": "Cowboy Bebop: Knockin' on Heaven's Door"},
    [torrent(90003, "Blu-ray | MKV | h265 10-bit | 1080p | Opus 5.1 | Softsubs (Polarwindz) | Freeleech", "2026-11-28 05:00:43", 13090646841, 5, 1,
             ["[Polarwindz] Cowboy Bebop The Movie 2001 [BD 1080p].mkv", "Fonts/a.ttf"], down=0)])
special = group(7003, "Anime", "Sousou no Frieren: Specials", "TV Special", "", "2024", {},
    [torrent(90004, "Web | MKV | h264 | 720p | AAC 2.0 | Softsubs (Erai-raws)", "2026-11-27 05:00:00", 314572800, 3, 0, ["x.mkv"])])
game = group(7004, "Game", "Some Visual Game", "Game", "", "2022", {},
    [torrent(90005, "PC | Translated (TLWiki) | Japanese", "2026-11-26 05:00:00", 3221225472, 9, 0, ["game.iso"])])
album = group(7005, "Soundtrack", "Cowboy Bebop Original Soundtrack", "Soundtrack", "", "1998", {"Romaji": "Bebop OST"},
    [torrent(90006, "FLAC | Lossless | Log (100%) | Cue | CD", "2026-11-25 05:00:00", 524288000, 40, 2, ["01.flac", "02.flac"])])

def answer(groups):
    return {"Matches": len(groups), "Limit": 50, "Results": str(len(groups)), "Groups": groups}

routes = [
    {"host": host, "path": "/scrape.php", "query": dict(SCRAPE, type="anime", searchstr="Frieren"), "file": write("animebytes/frieren.json", answer([frieren, special])), "contentType": "application/json"},
    {"host": host, "path": "/scrape.php", "query": dict(SCRAPE, type="anime", searchstr="Cowboy Bebop"), "file": write("animebytes/bebop.json", answer([bebop])), "contentType": "application/json"},
    {"host": host, "path": "/scrape.php", "query": dict(SCRAPE, type="anime", searchstr="nomatch"), "file": write("animebytes/empty.json", {"Matches": 0, "Limit": 50, "Results": "0", "Groups": []}), "contentType": "application/json"},
    {"host": host, "path": "/scrape.php", "query": dict(SCRAPE, type="music"), "file": write("animebytes/music.json", answer([album])), "contentType": "application/json"},
    {"host": host, "path": "/scrape.php", "query": dict(SCRAPE, type="anime"), "file": write("animebytes/latest.json", answer([frieren, bebop, special, game, album])), "contentType": "application/json"},
    {"host": host, "path": "/scrape.php", "file": write("animebytes/error.json", {"error": "Invalid passkey or username"}), "contentType": "application/json"},
    {"host": host, "path": "/torrent/*/download/" + PASS, "torrent": True},
]

sql = [
    indexer_sql(501, "AnimeBytes", "AnimeBytes", "AnimeBytesSettings",
                {"username": "fixture", "passkey": PASS, "freeleechOnly": False, "excludeRaw": False, "excludeHentai": True,
                 "searchByYear": False, "enableSonarrCompatibility": True, "useFilenameForSingleEpisodes": True,
                 "addJapaneseTitle": True, "addRomajiTitle": True, "addAlternativeTitle": True}),
    indexer_sql(502, "AnimeBytes Wrong Key", "AnimeBytes", "AnimeBytesSettings",
                {"username": "fixture", "passkey": "wrongpasskeywrongpasskeywrongpas", "excludeRaw": True,
                 "enableSonarrCompatibility": False, "useFilenameForSingleEpisodes": False}),
]

lines = [
    f"native-animebytes-caps GET {api(501, t='caps')}",
    f"native-animebytes-rss GET {api(501, t='search')}",
    f"native-animebytes-tv GET {api(501, t='tvsearch', cat='5000,5070', q='Frieren', season=1, ep=5)}",
    f"native-animebytes-movie GET {api(501, t='movie', q='Cowboy Bebop The Movie')}",
    f"native-animebytes-music GET {api(501, t='music', artist='Yoko Kanno', album='Cowboy Bebop')}",
    f"native-animebytes-nomatch GET {api(501, t='search', q='nomatch')}",
    f"native-animebytes-download GET {dl(501, f'https://animebytes.tv/torrent/90001/download/{PASS}', 'Frieren')}",
    f"native-animebytes-wrongkey GET {api(502, t='search')}",
    "native-search-animebytes GET /api/v1/search?query=Frieren&type=search&indexerIds=501&limit=100&offset=0",
]

finish("animebytes", routes, sql, lines)
