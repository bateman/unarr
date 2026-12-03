"""XSpeeds (milestone 5d): browse.php's #sortabletable hand-made from the
class's selectors, its login (the login page, then takelogin.php with that
page's cookie), and a second indexer whose password the site refuses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "www.xspeeds.eu"
BASE = f"https://{HOST}/"


def row(id, cat, title, desc, added, size, grabs, seeders, leechers, flags=""):
    return f"""<tr>
 <td><a href="browse.php?category={cat}"><img src="pic/cat.png" alt="cat" /></a></td>
 <td><div><a href="{BASE}details.php?id={id}">{title}</a></div><div class="tooltip-content"><div>{title}</div><div>{desc}</div></div><div>{added}</div></td>
 <td><a href="{BASE}download.php?torrent={id}">DL</a></td>
 <td>1</td>
 <td>{size}</td>
 <td>{grabs}</td>
 <td>{seeders}</td>
 <td>{leechers}</td>
 <td>{flags}</td>
</tr>"""


def page(rows):
    return f"""<!DOCTYPE html><html><head><title>XSpeeds</title></head><body>
<div class="left_side"><a href="{BASE}logout.php">Logout</a></div>
<table id="sortabletable">
<tr><th>Type</th><th>Name</th><th>DL</th><th>Files</th><th>Size</th><th>Snatched</th><th>Seeders</th><th>Leechers</th><th></th></tr>
{"".join(rows)}
</table></body></html>
"""


FRIEREN = row(9001, 70, "Sousou.no.Frieren.S02E01.1080p.WEB.H264-XS", "Anime | Fantasy", "30-11-2026 18:00", "1.40 GB", 40, 55, 3,
              '<img src="pic/free.png" title="Sitewide Free Torrent" />')
ALLEY = row(9002, 118, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", "Thriller", "30-11-2026 12:30", "25.10 GB", 4, 12, 0,
            '<img src="pic/x2.png" title="x2 Torrent" />')
LANDING = """<!DOCTYPE html><html><body><form method="post" action="takelogin.php"><input name="username" /><input name="password" type="password" /></form></body></html>
"""
FAILED = """<!DOCTYPE html><html><body><div class="notification-body">
	Username or password
	incorrect.</div></body></html>
"""
cookie = {"PHPSESSID": "mock-xspeeds"}
routes = [
    {"host": HOST, "path": "/login.php", "file": write("xspeeds/landing.html", LANDING), "setCookies": ["PHPSESSID=mock-landing; path=/"]},
    {"host": HOST, "method": "POST", "path": "/takelogin.php", "form": {"username": "fixture", "password": "fixture"}, "cookies": {"PHPSESSID": "mock-landing"},
     "status": 302, "location": "/index.php", "setCookies": ["PHPSESSID=mock-xspeeds; path=/"]},
    {"host": HOST, "method": "POST", "path": "/takelogin.php", "file": write("xspeeds/login-failed.html", FAILED)},
    {"host": HOST, "path": "/index.php", "cookies": cookie, "file": write("xspeeds/index.html", page([]))},
    {"host": HOST, "path": "/browse.php", "query": {"keywords": "Sousou no Frieren S02E01"}, "cookies": cookie, "file": write("xspeeds/tv.html", page([FRIEREN]))},
    {"host": HOST, "path": "/browse.php", "query": {"keywords": "Nightmare Alley"}, "cookies": cookie, "file": write("xspeeds/movie.html", page([ALLEY]))},
    {"host": HOST, "path": "/browse.php", "cookies": cookie, "file": write("xspeeds/browse.html", page([FRIEREN, ALLEY]))},
    {"host": HOST, "path": "/browse.php", "file": write("xspeeds/login.html", LANDING)},
    {"host": HOST, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(781, "XSpeeds", "XSpeeds", "XSpeedsSettings", {"username": "fixture", "password": "fixture", "freeleechOnly": False}),
       indexer_sql(782, "XSpeeds Freeleech Wrong Password", "XSpeeds", "XSpeedsSettings", {"username": "fixture", "password": "wrong", "freeleechOnly": True}),
       indexer_sql(783, "XSpeeds Freeleech", "XSpeeds", "XSpeedsSettings", {"username": "fixture", "password": "fixture", "freeleechOnly": True})]
lines = [
    f"native-xspeeds-caps GET {api(781, t='caps')}",
    f"native-xspeeds-rss GET {api(781, t='search')}",
    f"native-xspeeds-tv GET {api(781, t='tvsearch', cat='5070', q='Sousou no Frieren', season=2, ep=1)}",
    f"native-xspeeds-movie GET {api(781, t='movie', q='Nightmare Alley')}",
    f"native-xspeeds-download GET {dl(781, BASE + 'download.php?torrent=9002', 'Nightmare Alley')}",
    f"native-xspeeds-freeleech GET {api(783, t='search')}",
    f"native-xspeeds-wrong-password GET {api(782, t='search')}",
]
finish("xspeeds", routes, sql, lines)
