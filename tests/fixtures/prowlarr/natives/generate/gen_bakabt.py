"""BakaBT (milestone 5d): `browse.php` behind the login form (its page's
`loginKey`), the release pages that name the files, hand-made from the
class's selectors (`.torrents tr.torrent`, `a.title`, `.peers`, `.size`,
`.added`, the category of the rows before)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "bakabt.me"
session = {"bakabt_session": "mock-bakabt"}


def row(tid, cls, cat, title, tags, size, added, grabs, seeders, leechers, free=False):
    category = f'<td class="category"><span class="icon" title="{cat}"></span></td>' if cat else '<td class="category"></td>'
    fl = '<span class="freeleech">Freeleech</span>' if free else ""
    slug = f"torrent/{tid}/x"
    return (f'<tr class="{cls}">{category}<td class="name"><a class="title" href="{slug}">{title}</a>{fl}'
            f'<span class="tags">{tags}</span></td><td class="size">{size}</td><td class="added">{added}</td>'
            f'<td class="peers">{grabs} / <a href="{slug}">{seeders}</a> / <a href="{slug}#peers">{leechers}</a></td></tr>\n')


listing = ('<!DOCTYPE html><html><head><title>BakaBT</title></head><body><a href="logout.php">Logout</a>'
           '<table class="torrents"><tr><th>Cat</th><th>Name</th><th>Size</th><th>Added</th><th>Peers</th></tr>\n'
           + row(1001, "torrent", "Anime Series", "Sousou no Frieren | Frieren: Beyond Journey's End (2023) [1080p BD]", "fantasy, adventure", "28.4 GB", "5 Dec '26", "3k", 120, 4)
           + row(1002, "torrent_alt", "", "Frieren OVA Special [720p]", "ova", "700 MB", "28 Nov '26", "45", 12, 0, free=True)
           + row(1003, "torrent", "Soundtrack", "Frieren Original Soundtrack (FLAC)", "music", "1.2 GB", "21 Nov '26", "9", 3, 1)
           + row(1004, "torrent_alt", "Some Unknown", "Kaiju No. 8 Season 1 (2024) [1080p WEB]", "action", "14 GB", "1 Nov '26", "1k", 50, 2)
           + "</table></body></html>\n")
login_page = ('<!DOCTYPE html><html><body><form id="loginForm" method="post" action="login.php">'
              '<input type="hidden" name="loginKey" value="fixture-login-key"><input name="username">'
              '<input name="password" type="password"></form></body></html>\n')
login_failed = ('<!DOCTYPE html><html><body><div id="loginError">Wrong username or password.</div>'
                '<form id="loginForm" method="post" action="login.php"></form></body></html>\n')
home = '<!DOCTYPE html><html><body><a href="logout.php">Logout</a> Welcome back.</body></html>\n'
release = ('<!DOCTYPE html><html><body><a href="logout.php">Logout</a>'
           '<a class="download_link" href="download/1001/fixture/Frieren.torrent">Download</a></body></html>\n')

routes = [
    {"host": host, "path": "/login.php", "method": "GET", "file": write("bakabt/login.html", login_page),
     "setCookies": ["bakabt_pre=mock-pre; path=/"]},
    {"host": host, "path": "/login.php", "method": "POST", "cookies": {"bakabt_pre": "mock-pre"},
     "form": {"loginKey": "fixture-login-key", "username": "fixture", "password": "fixture", "returnto": "/index.php"},
     "status": 302, "location": "/index.php", "setCookies": ["bakabt_session=mock-bakabt; path=/"]},
    {"host": host, "path": "/login.php", "method": "POST", "file": write("bakabt/login-failed.html", login_failed)},
    {"host": host, "path": "/index.php", "cookies": session, "file": write("bakabt/home.html", home)},
    {"host": host, "path": "/browse.php", "cookies": session, "file": write("bakabt/browse.html", listing)},
    {"host": host, "path": "/browse.php", "file": "natives/bakabt/login.html"},
    {"host": host, "path": "/torrent/*", "cookies": session, "file": write("bakabt/release.html", release)},
    {"host": host, "path": "/download/*", "cookies": session, "torrent": True},
]
sql = [
    indexer_sql(741, "BakaBT", "BakaBT", "BakaBTSettings",
                {"username": "fixture", "password": "fixture", "freeleechOnly": False, "addRomajiTitle": True,
                 "appendSeason": True, "adultContent": False}),
    indexer_sql(742, "BakaBT Refused", "BakaBT", "BakaBTSettings",
                {"username": "fixture", "password": "wrong", "freeleechOnly": True, "addRomajiTitle": False,
                 "appendSeason": False, "adultContent": True}),
]


def lines():
    return [
        f"native-bakabt-caps GET {api(741, t='caps')}",
        f"native-bakabt-rss GET {api(741, t='search')}",
        f"native-bakabt-tv GET {api(741, t='tvsearch', q='Frieren', season=1, ep=28)}",
        f"native-bakabt-search GET {api(741, t='search', q='Frieren 28')}",
        f"native-bakabt-music GET {api(741, t='music', q='Frieren Original Soundtrack')}",
        f"native-bakabt-download GET {dl(741, 'https://bakabt.me/torrent/1001/x', 'Frieren')}",
        f"native-bakabt-refused GET {api(742, t='search')}",
    ]


finish("bakabt", routes, sql, lines())
