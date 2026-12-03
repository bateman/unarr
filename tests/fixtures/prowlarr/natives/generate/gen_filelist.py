"""The filelist family: FileList.io, its api.php with the user name and
passkey as basic credentials."""
import base64, sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

routes = []
sql = []
h = "filelist.io"
auth = {"Authorization": "Basic " + base64.b64encode(b"fixture:fixture-passkey").decode()}


def row(id, name, cat, date, size, seeders, leechers, imdb="", internal=0, free=0, double=0, desc="Drama"):
    return {"id": id, "name": name, "imdb": imdb, "freeleech": free, "doubleup": double, "upload_date": date,
            "download_link": f"https://filelist.io/download.php?id={id}&passkey=fixture-passkey", "size": size,
            "internal": internal, "moderated": 1, "category": cat, "seeders": seeders, "leechers": leechers,
            "times_completed": 21, "comments": 0, "files": 2, "small_description": desc, "tv": {"season": None, "episode": None}}


f1 = row(700001, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "TV-Series HD", "2026-11-30 20:20:19", 2147483648, 40, 3,
         imdb="tt31938062", desc="Drama, Medical")
f2 = row(700002, "Nightmare.Alley.2021.1080p.BluRay.x264-GUACAMOLE", "Movies HD", "2026-11-29 20:20:19", 8300512414, 12, 2,
         imdb="tt7740496", internal=1, free=1, desc="Crime, Drama, Thriller")
f3 = row(700003, "Late.Show.2026.11.30.720p.WEB.h264-GRP", "TV-Series SD", "2026-11-30 22:20:19", 734003200, 9, 0, double=1, desc="")
f4 = row(700004, "Some.Romanian.Movie.2024.1080p.WEB-DL-GRP", "RO Dubbed", "2026-11-28 20:20:19", 4294967296, 6, 0, desc="Comedy")

def search(query, rows, name):
    routes.append({"host": h, "path": "/api.php", "query": query, "headers": auth,
                   "file": write(f"filelist/{name}.json", rows), "contentType": "application/json"})

search({"action": "search-torrents", "type": "imdb", "query": "tt7740496"}, [f2], "imdb")
search({"action": "search-torrents", "type": "name", "query": "The Pitt", "season": "1", "episode": "2"}, [f1], "tv")
search({"action": "search-torrents", "type": "name", "query": "Late Show 2026.11.30"}, [f3], "daily")
search({"action": "search-torrents", "type": "name", "query": "Nightmare Alley"}, [f2, f4], "name")
search({"action": "latest-torrents"}, [f1, f2, f3, f4], "latest")
routes.append({"host": h, "path": "/api.php", "file": write("filelist/error.json", {"error": "Invalid username or passkey"}),
               "contentType": "application/json"})
routes.append({"host": h, "path": "/download.php", "query": {"passkey": "fixture-passkey"}, "torrent": True})

sql = [indexer_sql(321, "FileList.io", "FileList", "FileListSettings",
                   {"username": "fixture", "passkey": "fixture-passkey", "freeleechOnly": False})]
lines = [
    f"native-filelist-caps GET {api(321, t='caps')}",
    f"native-filelist-rss GET {api(321, t='search')}",
    f"native-filelist-movie GET {api(321, t='movie', imdbid='tt7740496')}",
    f"native-filelist-tv GET {api(321, t='tvsearch', q='The Pitt', season=1, ep=2)}",
    f"native-filelist-daily GET {api(321, t='tvsearch', q='Late Show', season=2026, ep='11/30')}",
    f"native-filelist-search GET {api(321, t='search', q='Nightmare Alley')}",
    f"native-filelist-download GET {dl(321, 'https://filelist.io/download.php?id=700002&passkey=fixture-passkey', 'Nightmare Alley')}",
]

finish("filelist", routes, sql, lines)
