"""PreToMe (milestone 5d): its `browse.php` page, whose dates are "... ago",
and its login (the login page's cookie, then the form with the PIN),
hand-made from the class's selectors (PreToMe.cs)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "pretome.info"
cookie = {"uid": "88", "pass": "fixture-ptm"}
HTML = "text/html; charset=iso-8859-1"


def row(id, cat, name, ago, size, files, grabs, seeders, leechers):
    return (f'<tr class="browse"><td><a href="browse.php?{cat}"><img src="pic/c.png" /></a></td>'
            f'<td><a href="details.php?id={id}" title="{name}">{name[:25]}</a></td>'
            f'<td><a href="download.php/{id}/{name}.torrent">DL</a></td>'
            f'<td>{files}</td><td>0</td><td>{ago[0]}<br>{ago[1]}</td><td>--</td>'
            f'<td>{size}</td><td>{grabs}</td><td>{seeders}</td><td>{leechers}</td></tr>\n')


def page(rows):
    return ('<html><body><a href="logout.php">Logout</a>\n'
            f'<table><tbody><tr><td>Type</td><td>Name</td></tr>\n{"".join(rows)}</tbody></table>\n</body></html>\n')


pitt = row(301, "cat[]=7&amp;tags=x264", "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", ("3 hours", "ago"), "2.00 GB", 3, 12, 25, 2)
alley = row(302, "cat[]=19&amp;tags=2160p", "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-GRP", ("2 days", "ago"), "25.00 GB", 1, 4, 9, 0)
app = row(303, "cat[]=22&amp;tags=Windows", "Some.App.v1.0-RUNE", ("1 week", "ago"), "100.00 MB", 2, 0, 3, 1)
login_page = '<html><body><form method="post" action="takelogin.php"></form></body></html>\n'
failed = ('<html><body><table class="body_table"><tbody><tr><td><font color="red">Incorrect PIN or password</font>'
          '</td></tr></tbody></table></body></html>\n')
routes = [
    {"host": host, "path": "/login.php", "file": write("pretome/login.html", login_page), "contentType": HTML,
     "setCookies": ["PHPSESSID=ptm-session; path=/"]},
    {"host": host, "method": "POST", "path": "/takelogin.php",
     "form": {"username": "fixture", "password": "fixture", "login_pin": "1234", "returnto": "%2F", "login": "Login"},
     "cookies": {"PHPSESSID": "ptm-session"}, "status": 302, "location": "/index.php",
     "setCookies": ["uid=88; path=/", "pass=fixture-ptm; path=/"]},
    {"host": host, "method": "POST", "path": "/takelogin.php", "file": write("pretome/failed.html", failed), "contentType": HTML},
    {"host": host, "path": "/index.php", "cookies": cookie, "file": write("pretome/index.html", page([])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "tt7740496", "sd": "1"}, "cookies": cookie, "file": write("pretome/imdb.html", page([alley])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "The Pitt S01E02"}, "cookies": cookie, "file": write("pretome/tv.html", page([pitt])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "cookies": cookie, "file": write("pretome/browse.html", page([pitt, alley, app])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "status": 302, "location": "/login.php"},
    {"host": host, "path": "/download.php/*", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(841, "PreToMe", "PreToMe", "PreToMeSettings", {"username": "fixture", "password": "fixture", "pin": "1234"}),
       indexer_sql(842, "PreToMe Wrong", "PreToMe", "PreToMeSettings", {"username": "fixture", "password": "fixture", "pin": "0000"})]
lines = [
    f"native-pretome-caps GET {api(841, t='caps')}",
    f"native-pretome-rss GET {api(841, t='search')}",
    f"native-pretome-tv GET {api(841, t='tvsearch', cat='5040', q='The Pitt', season=1, ep=2)}",
    f"native-pretome-movie GET {api(841, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-pretome-download GET {dl(841, 'https://pretome.info/download.php/301/The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab.torrent', 'The Pitt')}",
    "native-search-pretome GET /api/v1/search?query=&type=search&indexerIds=841&limit=100&offset=0",
    f"native-pretome-wrong GET {api(842, t='search')}",
]
finish("pretome", routes, sql, lines)
