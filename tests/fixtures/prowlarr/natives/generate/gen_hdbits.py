"""The hdbits family: HDBits, one POST of a JSON query (user name and
passkey in it) to api/torrents."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

h = "hdbits.org"
routes = []


def row(id, name, filename, cat, medium, origin, added, size, seeders, leechers, free="no", exclusive=0, imdb=None, tvdb=None, codec=1):
    r = {"id": id, "hash": f"{id:040X}", "leechers": leechers, "seeders": seeders, "name": name, "descr": "", "times_completed": 30,
         "size": size, "utadded": 0, "added": added, "comments": 2, "numfiles": 4, "filename": filename, "freeleech": free,
         "type_category": cat, "type_codec": codec, "type_medium": medium, "type_origin": origin, "type_exclusive": exclusive,
         "torrent_status": "", "bookmarked": 0, "wishlisted": 0, "tags": []}
    if imdb:
        r["imdb"] = imdb
    if tvdb:
        r["tvdb"] = tvdb
    return r


b1 = row(400001, "The Pitt S01E02 1080p WEB-DL DD5.1 H.264-NTb", "The.Pitt.S01E02.1080p.WEB-DL.DD5.1.H.264-NTb.torrent", 2, 6, 0,
         "2026-11-30T20:30:46+0000", 2147483648, 46, 1, tvdb={"id": 448176, "season": 1, "episode": 2})
b2 = row(400002, "Nightmare Alley 2021 1080p BluRay DTS x264-CtrlHD", "Nightmare.Alley.2021.1080p.BluRay.DTS.x264-CtrlHD.torrent", 1, 3, 1,
         "2026-11-29T20:30:46+0000", 12884901888, 30, 2, exclusive=1,
         imdb={"id": 7740496, "englishtitle": "Nightmare Alley", "originaltitle": "Nightmare Alley", "year": 2021, "genres": ["Crime"], "rating": 7.0})
b3 = row(400003, "Nightmare Alley 2021 2160p UHD Blu-ray HEVC DTS-HD MA 7.1", "Nightmare.Alley.2021.UHD.BluRay.torrent", 1, 1, 0,
         "2026-11-28T20:30:46+0000", 66571993088, 8, 0, free="yes", imdb={"id": 7740496, "year": 2021})
b4 = row(400004, "Some XXX Release 1080p", "Some.XXX.Release.1080p.torrent", 7, 3, 0, "2026-11-27T20:30:46+0000", 4294967296, 5, 0)


def answer(name, rows):
    return write(f"hdbits/{name}.json", {"status": 0, "data": rows})


common = '"username": "fixture",\n  "passkey": "fixture-passkey"'
routes += [
    {"host": h, "method": "POST", "path": "/api/torrents", "bodyContains": '"passkey": "wrong"',
     "file": write("hdbits/auth-failed.json", {"status": 5, "message": "Invalid authentication credentials"}), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/api/torrents", "bodyContains": '"id": 7740496', "file": answer("imdb", [b2, b3]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/api/torrents", "bodyContains": '"id": 448176', "file": answer("tvdb", [b1]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/api/torrents", "bodyContains": '"search": "Nightmare Alley"', "file": answer("search", [b2, b3]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/api/torrents", "bodyContains": common, "file": answer("latest", [b1, b2, b3, b4]), "contentType": "application/json"},
    {"host": h, "method": "POST", "path": "/api/torrents", "file": write("hdbits/missing.json", {"status": 4, "message": "Authorization data missing"}), "contentType": "application/json"},
    {"host": h, "path": "/download.php", "query": {"passkey": "fixture-passkey"}, "torrent": True},
]
sql = [
    indexer_sql(331, "HDBits", "HDBits", "HDBitsSettings",
                {"username": "fixture", "apiKey": "fixture-passkey", "codecs": [], "mediums": [], "origins": [], "freeleechOnly": False, "useFilenames": True}),
    indexer_sql(332, "HDBits Wrong Key", "HDBits", "HDBitsSettings",
                {"username": "fixture", "apiKey": "wrong", "codecs": [1, 5], "mediums": [], "origins": [], "freeleechOnly": False, "useFilenames": False}),
]
lines = [
    f"native-hdbits-caps GET {api(331, t='caps')}",
    f"native-hdbits-rss GET {api(331, t='search')}",
    f"native-hdbits-movie GET {api(331, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-hdbits-tv GET {api(331, t='tvsearch', tvdbid=448176, season=1, ep=2)}",
    f"native-hdbits-search GET {api(331, t='search', q='Nightmare Alley')}",
    f"native-hdbits-download GET {dl(331, 'https://hdbits.org/download.php?id=400002&passkey=fixture-passkey', 'Nightmare Alley')}",
    f"native-hdbits-wrong-key GET {api(332, t='search')}",
]

finish("hdbits", routes, sql, lines)
