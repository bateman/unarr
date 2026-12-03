"""NorBits (milestone 5d): browse.php's #torrentTable hand-made from the
class's selectors; its login (the index, the login page, then the form
with a 2FA code), which fails unless the site leaves a `uid` cookie; a
second indexer whose password the site refuses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "norbits.net"
BASE = f"https://{HOST}/"


def row(id, cats, title, date, time, size, grabs, seeders, leechers, files, genres=None, imdb=None, flag=None):
    extra = ""
    if genres:
        extra += f' <span class="genres">({genres})</span>'
    if imdb:
        extra += f' <a href="https://www.imdb.com/title/{imdb}/">IMDb</a>'
    img = f'<img src="/pic/f.png" title="{flag}" />' if flag else ""
    return f"""<tr>
 <td><a href="browse.php?{cats}"><img src="/pic/c.png" alt="" /></a></td>
 <td><a href="details.php?id={id}&amp;hit=1" title="{title}">{title[:30]}</a> <a href="download.php?id={id}&amp;passkey=fixture">DL</a>{extra} {img}</td>
 <td><a href="filelist.php?id={id}"> {files} </a></td>
 <td>0</td>
 <td>{date}<br />{time}</td>
 <td>-</td>
 <td>{size}</td>
 <td>{grabs}<br />ganger</td>
 <td>{seeders}</td>
 <td>{leechers}</td>
</tr>"""


def page(rows):
    return f"""<!DOCTYPE html><html><head><title>NorBits</title></head><body>
<div id="menu"><a href="/logout.php">Logg ut</a></div>
<table id="torrentTable">
<tr><td>Type</td><td>Navn</td><td>Filer</td><td>Kom.</td><td>Lagt til</td><td>TTL</td><td>Størrelse</td><td>Fullført</td><td>Seeds</td><td>Leech</td></tr>
{"".join(rows)}
</table></body></html>
"""


PITT = row(301, "main_cat[]=2&amp;sub2_cat[]=19", "The.Pitt.S01E02.1080p.WEB.H264-NorTV", "2026-11-30", "18:00:00", "2.00 GB", 12, 25, 2, 3,
           genres="Drama | Medisinsk", imdb="tt31938062", flag="100% freeleech")
ALLEY = row(302, "main_cat[]=1&amp;sub2_cat[]=20", "Nightmare.Alley.2021.1080p.NORDiC.BluRay.x264-GRP", "2026-11-29", "09:15:30", "12.50 GB", 4, 12, 0, 1,
            genres="Thriller | Noir", imdb="tt7740496", flag="Halfleech")
PODCAST = row(303, "sub2_cat[]=7&amp;main_cat[]=40", "Some.Podcast.E101.NORWEGiAN-GRP", "2026-11-28", "07:00:00", "120 MB", 1, 3, 1, 1, flag="90% Freeleech")
LANDING = """<!DOCTYPE html><html><body><a href="/login.php">Logg inn</a></body></html>
"""
cookie = {"uid": "4242", "pass": "mock-norbits"}
routes = [
    {"host": HOST, "path": "/", "cookies": cookie, "file": write("norbits/index.html", page([]))},
    {"host": HOST, "path": "/", "file": write("norbits/landing.html", LANDING), "setCookies": ["PHPSESSID=mock-landing; path=/"]},
    {"host": HOST, "path": "/login.php", "cookies": {"PHPSESSID": "mock-landing"}, "file": write("norbits/login.html", LANDING)},
    {"host": HOST, "method": "POST", "path": "/takelogin.php", "form": {"username": "fixture", "password": "fixture", "code": "123456", "logout": "no", "returnto": "/"},
     "cookies": {"PHPSESSID": "mock-landing"}, "status": 302, "location": "/", "setCookies": ["uid=4242; path=/", "pass=mock-norbits; path=/"]},
    {"host": HOST, "method": "POST", "path": "/takelogin.php", "status": 403, "file": write("norbits/login-failed.html", "<html><body>Feil brukernavn eller passord</body></html>\n")},
    {"host": HOST, "path": "/browse.php", "query": {"search": "The Pitt S01E02"}, "cookies": cookie, "file": write("norbits/tv.html", page([PITT]))},
    {"host": HOST, "path": "/browse.php", "query": {"imdbsearch": "tt7740496"}, "cookies": cookie, "file": write("norbits/movie.html", page([ALLEY]))},
    {"host": HOST, "path": "/browse.php", "cookies": cookie, "file": write("norbits/browse.html", page([PITT, ALLEY, PODCAST]))},
    {"host": HOST, "path": "/browse.php", "file": write("norbits/login-page.html", LANDING)},
    {"host": HOST, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(801, "NorBits", "NorBits", "NorBitsSettings", {"username": "fixture", "password": "fixture", "twoFactorAuthCode": "123456", "useFullSearch": False, "freeLeechOnly": False}),
       indexer_sql(802, "NorBits Wrong Password", "NorBits", "NorBitsSettings", {"username": "fixture", "password": "wrong", "useFullSearch": True, "freeLeechOnly": True})]
lines = [
    f"native-norbits-caps GET {api(801, t='caps')}",
    f"native-norbits-rss GET {api(801, t='search')}",
    f"native-norbits-tv GET {api(801, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
    f"native-norbits-movie GET {api(801, t='movie', q='Nightmare Alley', imdbid='tt7740496')}",
    f"native-norbits-download GET {dl(801, BASE + 'download.php?id=301&passkey=fixture', 'The Pitt')}",
    f"native-norbits-wrong-password GET {api(802, t='search')}",
    "native-search-norbits GET /api/v1/search?query=Alley&type=search&indexerIds=801&limit=100&offset=0",
]
finish("norbits", routes, sql, lines)
