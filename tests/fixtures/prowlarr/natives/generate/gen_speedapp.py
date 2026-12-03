"""The speedapp family: SpeedApp.io and RetroFlix (SpeedAppBase): a key
from api/login (e-mail and password as JSON), then the JSON list of
api/torrent with it as a bearer."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

routes = []
sql = []
lines = []


def row(host, id, name, cat, cat_name, created, size, seeders, leechers, imdb=None, down=1.0, up=1.0, desc="", season=0, episode=0):
    return {"download_volume_factor": down, "upload_volume_factor": up, "url": f"https://{host}/browse/{id}", "id": id, "name": name,
            "description": f"<p>{name}</p>", "category": {"id": cat, "name": cat_name}, "size": size, "created_at": created,
            "times_completed": 11, "leechers": leechers, "seeders": seeders, "short_description": desc,
            "poster": f"https://{host}/posters/{id}.jpg", "season": season, "episode": episode, "tags": [], "imdb_id": imdb}


def site(id, name, impl, host, rss_rows, searches):
    key = f"mock-{impl.lower()}-key"
    auth = {"Authorization": f"Bearer {key}"}
    routes.append({"host": host, "method": "POST", "path": "/api/login", "bodyContains": '"username":"fixture@example.invalid","password":"fixture"',
                   "file": write(f"{impl.lower()}/login.json", {"token": key}), "contentType": "application/json"})
    routes.append({"host": host, "method": "POST", "path": "/api/login", "status": 401,
                   "file": write(f"{impl.lower()}/login-failed.json", {"code": 401, "message": "Invalid credentials."}), "contentType": "application/json"})
    for query, rows in searches:
        tag = "-".join(f"{k}-{v}" for k, v in query.items()).replace(" ", "-").lower()
        routes.append({"host": host, "path": "/api/torrent", "query": query, "headers": auth,
                       "file": write(f"{impl.lower()}/{tag}.json", rows), "contentType": "application/json"})
    routes.append({"host": host, "path": "/api/torrent", "headers": auth,
                   "file": write(f"{impl.lower()}/latest.json", rss_rows), "contentType": "application/json"})
    routes.append({"host": host, "path": "/api/torrent", "status": 401,
                   "file": write(f"{impl.lower()}/unauthorized.json", {"code": 401, "message": "JWT Token not found"}), "contentType": "application/json"})
    routes.append({"host": host, "path": "/api/torrent/*/download", "headers": auth, "torrent": True})
    sql.append(indexer_sql(id, name, impl, "SpeedAppSettings",
                           {"email": "fixture@example.invalid", "password": "fixture", "apiKey": ""}))


h = "speedapp.io"
s1 = row(h, 1001, "The.Pitt.S01E02.1080p.WEB.h264-ETHEL", 43, "TV Episodes HD", "2026-11-30T18:00:00+02:00", 2147483648, 30, 2,
         imdb="tt31938062", season=1, episode=2)
s2 = row(h, 1002, "[REQUEST] Nightmare.Alley.2021.1080p.BluRay.x264-GRP..", 8, "Movies: HD", "2026-11-29T18:00:00+02:00", 12884901888, 12, 0,
         imdb="tt7740496", down=0.0, desc="Drama, Thriller")
s3 = row(h, 1003, "Nightcrawler.2014.720p.BluRay.x264-GRP", 8, "Movies: HD", "2026-11-28T18:00:00+02:00", 5368709120, 4, 1, down=0.5, up=2.0)
s4 = row(h, 1004, "Phoenix - Alpha Zulu (2023) [FLAC]", 5, "Music", "2026-11-27T18:00:00+02:00", 419430400, 8, 0)
site(311, "SpeedApp.io", "SpeedApp", h, [s1, s2, s3, s4],
     [({"imdbId": "tt31938062"}, [s1]), ({"search": "Nightmare Alley"}, [s2, s3]), ({"search": "Alpha Zulu"}, [s4])])
lines += [
    f"native-speedapp-caps GET {api(311, t='caps')}",
    f"native-speedapp-rss GET {api(311, t='search')}",
    f"native-speedapp-tv GET {api(311, t='tvsearch', imdbid='tt31938062', season=1, ep=2, cat='5000')}",
    f"native-speedapp-movie GET {api(311, t='movie', q='Nightmare Alley')}",
    f"native-speedapp-music GET {api(311, t='music', q='Alpha Zulu')}",
    f"native-speedapp-download GET {dl(311, 'https://speedapp.io/api/torrent/1001/download', 'The Pitt')}",
]

h = "retroflix.club"
r1 = row(h, 2001, "Casablanca.1942.1080p.BluRay.FLAC.x264-GRP", 401, "Movies", "2026-11-30T12:00:00+01:00", 9663676416, 15, 1, imdb="tt0034583")
r2 = row(h, 2002, "The.Twilight.Zone.S01.DVDRip.x264-GRP", 402, "TV Series", "2026-11-29T12:00:00+01:00", 21474836480, 6, 0)
site(312, "RetroFlix", "RetroFlix", h, [r1, r2], [({"imdbId": "tt0034583"}, [r1])])
lines += [
    f"native-retroflix-rss GET {api(312, t='search')}",
    f"native-retroflix-movie GET {api(312, t='movie', imdbid='tt0034583')}",
    f"native-retroflix-download GET {dl(312, 'https://retroflix.club/api/torrent/2001/download', 'Casablanca')}",
    "native-search-speedapp GET /api/v1/search?query=Nightmare&type=search&indexerIds=311&indexerIds=312&limit=100&offset=0",
]

finish("speedapp", routes, sql, lines)
