"""The avistaz family: AvistaZ, AnimeZ, CinemaZ, ExoticaZ, PrivateHD
(AvistazBase): a token from api/v1/jackett/auth, then the JSON of
api/v1/jackett/torrents with it as a bearer."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

routes = []
sql = []
lines = []


def row(host, id, name, kind, quality, created, size, seed, leech, imdb="", tmdb="", tvdb="", **extra):
    slug = name.lower().replace(" ", "-").replace(".", "-")
    r = {"id": id, "url": f"https://{host}/torrent/{id}-{slug}", "download": f"https://{host}/rss/download/fixture-key/{id}.torrent",
         "type": kind, "info_hash": f"{id:040x}", "file_name": name, "file_size": size, "file_count": 3,
         "seed": seed, "leech": leech, "completed": 7, "upload_multiply": 1, "download_multiply": 1,
         "video_quality": quality, "created_at": created.replace("T", " ")[:19], "created_at_iso": created,
         "movie_tv": {"imdb": imdb, "tmdb": tmdb, "tvdb": tvdb},
         "audio": [{"id": 1, "language": "Korean"}], "subtitle": [{"id": 2, "language": "English"}, {"id": 3, "language": "Italian"}]}
    r.update(extra)
    return r


def site(id, name, impl, host, rss_rows, searches, download_headers=None):
    token = f"mock-{impl.lower()}-token"
    auth = {"Authorization": f"Bearer {token}"}
    routes.append({"host": host, "method": "POST", "path": "/api/v1/jackett/auth",
                   "form": {"username": "fixture", "password": "fixture", "pid": "fixture"},
                   "file": write(f"{impl.lower()}/auth.json", {"token": token}), "contentType": "application/json"})
    routes.append({"host": host, "method": "POST", "path": "/api/v1/jackett/auth", "status": 401,
                   "file": write(f"{impl.lower()}/auth-failed.json", {"message": "Invalid credentials"}), "contentType": "application/json"})
    for key, value, rows in searches:
        routes.append({"host": host, "path": "/api/v1/jackett/torrents", "query": {key: value}, "headers": auth,
                       "file": write(f"{impl.lower()}/{key}-{value.replace(' ', '-').lower()}.json", {"current_page": 1, "data": rows}),
                       "contentType": "application/json"})
    routes.append({"host": host, "path": "/api/v1/jackett/torrents", "headers": auth,
                   "file": write(f"{impl.lower()}/latest.json", {"current_page": 1, "data": rss_rows}), "contentType": "application/json"})
    routes.append({"host": host, "path": "/api/v1/jackett/torrents", "status": 401,
                   "file": write(f"{impl.lower()}/unauthenticated.json", {"message": "Unauthenticated."}), "contentType": "application/json"})
    dl = {"host": host, "path": "/rss/download/*", "torrent": True}
    if download_headers:
        dl["headers"] = download_headers
    routes.append(dl)
    sql.append(indexer_sql(id, name, impl, "AvistazSettings",
                           {"username": "fixture", "password": "fixture", "pid": "fixture", "freeleechOnly": False}))


# AvistaZ: Asian TV and movies, episodes without a season.
h = "avistaz.to"
rm = row(h, 5001, "Running Man E323 720p WEB-DL AAC H.264-GRP", "TV-Show", "720p", "2026-11-30T20:00:00+09:00", 1395864371, 40, 2, tvdb="113561")
pd = row(h, 5002, "Parasite 2019 2160p UHD BluRay REMUX HDR HEVC Atmos-GRP", "Movie", "2160p", "2026-11-29T10:00:00+00:00", 69914591044, 25, 5,
         imdb="tt6751668", tmdb="496243", download_multiply=0.5)
mu = row(h, 5003, "IU - Love Poem 2019 FLAC", "Music", "", "2026-11-28T10:00:00+00:00", 314572800, 9, 0, download_multiply=0)
site(301, "AvistaZ", "AvistaZ", h, [rm, pd, mu], [("search", "Running Man E323", [rm]), ("imdb", "tt6751668", [pd])])
lines += [
    f"native-avistaz-caps GET {api(301, t='caps')}",
    f"native-avistaz-rss GET {api(301, t='search')}",
    f"native-avistaz-tv GET {api(301, t='tvsearch', q='Running Man', ep=323)}",
    f"native-avistaz-movie GET {api(301, t='movie', imdbid='tt6751668', cat='2000')}",
    f"native-avistaz-page2 GET {api(301, t='search', offset=50, limit=50)}",
    f"native-avistaz-download GET {dl(301, 'https://avistaz.to/rss/download/fixture-key/5001.torrent', 'Running Man')}",
]

# AnimeZ: formats as categories, release titles, the download with the token.
h = "animez.to"
fr = row(h, 6001, "[SubsPlease] Frieren - 28 (1080p) [A1B2C3D4].mkv", "TV-Show", "1080p", "2026-11-30T15:00:00+00:00", 1450000000, 120, 6,
         format="TV", release_title="Frieren S01E28 1080p WEB H264-SubsPlease")
mv = row(h, 6002, "Suzume.2022.1080p.BluRay.x264-GRP.mkv", "Movie", "1080p", "2026-11-29T15:00:00+00:00", 9000000000, 30, 1,
         format="MOVIE", release_title="")
mg = row(h, 6003, "Chainsaw Man v01-v15 (Digital)", "Manga", "", "2026-11-28T15:00:00+00:00", 2000000000, 12, 0, format="MANGA")
site(302, "AnimeZ", "AnimeZ", h, [fr, mv, mg], [("search", "Frieren S01E28", [fr])],
     download_headers={"Authorization": "Bearer mock-animez-token", "Accept": "application/json"})
lines += [
    f"native-animez-caps GET {api(302, t='caps')}",
    f"native-animez-rss GET {api(302, t='search')}",
    f"native-animez-tv GET {api(302, t='tvsearch', cat='5070', q='Frieren', season=1, ep=28)}",
    f"native-animez-book GET {api(302, t='book', q='Chainsaw Man')}",
    f"native-animez-download GET {dl(302, 'https://animez.to/rss/download/fixture-key/6001.torrent', 'Frieren')}",
]

# CinemaZ: European movies and TV, the resolution filter.
h = "cinemaz.to"
ct = row(h, 7001, "Babylon Berlin S04E01 1080p WEB-DL DD5.1 H.264-GRP", "TV-Show", "1080p", "2026-11-30T09:00:00+01:00", 3500000000, 18, 2,
         imdb="tt4378376", tvdb="301316")
cm = row(h, 7002, "Anatomy of a Fall 2023 720p BluRay x264-GRP", "Movie", "720p", "2026-11-29T09:00:00+01:00", 5500000000, 22, 0, imdb="tt17009710")
site(303, "CinemaZ", "CinemaZ", h, [ct, cm], [("imdb", "tt4378376", [ct])])
lines += [
    f"native-cinemaz-rss GET {api(303, t='search')}",
    f"native-cinemaz-tv GET {api(303, t='tvsearch', cat='5040', imdbid='tt4378376', season=4, ep=1)}",
    f"native-cinemaz-movie GET {api(303, t='movie', cat='2040', q='Anatomy of a Fall')}",
    f"native-cinemaz-download GET {dl(303, 'https://cinemaz.to/rss/download/fixture-key/7002.torrent', 'Anatomy')}",
]

# ExoticaZ: the site's categories by their keys.
h = "exoticaz.to"
x1 = row(h, 8001, "[FIXTURE-001] A Clip Title 1080p", "Movie", "1080p", "2026-11-30T11:04:50+02:00", 7085405541, 33, 0, category={"1": "Video Clip"})
x2 = row(h, 8002, "Fixture Studio Siterip Pack", "Movie", "", "2026-11-29T11:04:50+02:00", 70854055410, 5, 1, category={"3": "Siterip Pack", "7": "Photo Pack"})
site(304, "ExoticaZ", "ExoticaZ", h, [x1, x2], [])
lines += [
    f"native-exoticaz-caps GET {api(304, t='caps')}",
    f"native-exoticaz-rss GET {api(304, t='search')}",
    f"native-exoticaz-download GET {dl(304, 'https://exoticaz.to/rss/download/fixture-key/8001.torrent', 'Clip')}",
]

# PrivateHD: HD movies and TV, a TMDB search.
h = "privatehd.to"
p1 = row(h, 9001, "Godzilla 2014 2160p UHD BluRay REMUX HDR HEVC Atmos-TRiToN", "Movie", "2160p", "2026-11-30T00:24:49-04:00", 69914591044, 27, 5,
         imdb="tt0831387", tmdb="124905")
p2 = row(h, 9002, "The Pitt S01E02 1080p MAX WEB-DL DDP5.1 H.264-GRP", "TV-Show", "1080p", "2026-11-29T00:24:49-04:00", 2900000000, 50, 3,
         imdb="tt31938062", tvdb="448176", tmdb="250307")
site(305, "PrivateHD", "PrivateHD", h, [p1, p2], [("tmdb", "124905", [p1]), ("tvdb", "448176", [p2])])
lines += [
    f"native-privatehd-rss GET {api(305, t='search')}",
    f"native-privatehd-movie GET {api(305, t='movie', tmdbid=124905)}",
    f"native-privatehd-tv GET {api(305, t='tvsearch', tvdbid=448176, season=1, ep=2)}",
    f"native-privatehd-download GET {dl(305, 'https://privatehd.to/rss/download/fixture-key/9001.torrent', 'Godzilla')}",
    "native-search-avistaz GET /api/v1/search?query=Godzilla&type=search&indexerIds=301&indexerIds=305&limit=100&offset=0",
]

finish("avistaz", routes, sql, lines)
