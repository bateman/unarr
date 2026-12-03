"""SceneHD (milestone 5d): its JSON browse keyed by the passkey, hand-made
from the class's parser; a second indexer with a passkey the site refuses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

PASSKEY = "0123456789abcdef0123456789abcdef"
BAD = "ffffffffffffffffffffffffffffffff"


def item(id, name, cat, added, size, seeders, leechers, free=0, imdb="", files=2, done=7):
    return {"id": id, "name": name, "category": cat, "added": added, "size": size, "seeders": seeders,
            "leechers": leechers, "is_freeleech": free, "imdbid": imdb, "numfiles": files, "times_completed": done}


host = "scenehd.org"
browse = [
    item(51001, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "5", "2026-11-30 18:00:00", 2147483648, 40, 2, imdb="tt31938062"),
    item(51002, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", 2, "2026-11-30 12:00:00", 26843545600, 12, 0, free=1, imdb="tt7740496"),
    item(51003, "Some.Concert.2026.1080p.MBluRay.x264-GRP", "13", "2026-11-29 12:00:00", 8589934592, 3, 1),
]
routes = [
    {"host": host, "path": "/browse.php", "query": {"passkey": BAD}, "file": write("scenehd/no-user.html", "User not found or passkey not set\n"), "contentType": "text/html; charset=utf-8"},
    {"host": host, "path": "/browse.php", "query": {"passkey": PASSKEY, "search": "tt7740496 Nightmare Alley"}, "file": write("scenehd/movie.json", [browse[1]]), "contentType": "application/json"},
    {"host": host, "path": "/browse.php", "query": {"passkey": PASSKEY, "search": "The Pitt S01E02"}, "file": write("scenehd/tv.json", [browse[0]]), "contentType": "application/json"},
    {"host": host, "path": "/browse.php", "query": {"passkey": PASSKEY, "search": "nomatch"}, "file": write("scenehd/empty.json", []), "contentType": "application/json"},
    {"host": host, "path": "/browse.php", "query": {"passkey": PASSKEY}, "file": write("scenehd/browse.json", browse), "contentType": "application/json"},
    {"host": host, "path": "/download.php", "query": {"passkey": PASSKEY}, "torrent": True},
]
sql = [indexer_sql(621, "SceneHD", "SceneHD", "SceneHDSettings", {"baseUrl": "https://scenehd.org/", "passkey": PASSKEY}),
       indexer_sql(622, "SceneHD Wrong Passkey", "SceneHD", "SceneHDSettings", {"baseUrl": "https://scenehd.org/", "passkey": BAD})]
lines = [
    f"native-scenehd-caps GET {api(621, t='caps')}",
    f"native-scenehd-rss GET {api(621, t='search')}",
    f"native-scenehd-tv GET {api(621, t='tvsearch', cat='5040', q='The Pitt', season=1, ep=2)}",
    f"native-scenehd-movie GET {api(621, t='movie', q='Nightmare Alley', imdbid='tt7740496', cat='2000,2045')}",
    f"native-scenehd-music GET {api(621, t='music', q='nomatch')}",
    f"native-scenehd-download GET {dl(621, 'https://scenehd.org/download.php?id=51001&passkey=' + PASSKEY, 'The Pitt')}",
    f"native-scenehd-wrong-passkey GET {api(622, t='search')}",
]
finish("scenehd", routes, sql, lines)
