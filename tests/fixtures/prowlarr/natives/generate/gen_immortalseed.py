"""ImmortalSeed (milestone 5d): browse.php's #sortabletable hand-made from
the class's selectors, a login by takelogin.php, and a second indexer
whose password the site refuses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "immortalseed.me"
BASE = f"https://{HOST}/"


def row(id, cat, title, short, desc, added, size, grabs, seeders, leechers, flags=""):
    return f"""<tr>
 <td><a href="browse.php?category={cat}"><img src="pic/cat.png" alt="cat" /></a></td>
 <td><div><a href="{BASE}details.php?id={id}">{short}</a></div><div class="tooltip-content"><div>{title}</div><div>{desc}</div></div><div>Added: {added}</div></td>
 <td><a href="{BASE}download.php?id={id}&amp;type=torrent">DL</a></td>
 <td>3</td>
 <td>{size}</td>
 <td>{grabs}</td>
 <td>{seeders}</td>
 <td> {leechers} </td>
 <td>{flags}</td>
</tr>"""


def page(rows):
    return f"""<!DOCTYPE html><html><head><title>ImmortalSeed :: Browse</title></head><body>
<div id="menu"><a href="{BASE}logout.php">Logout</a></div>
<table id="sortabletable">
<tr><th>Type</th><th>Name</th><th>DL</th><th>Files</th><th>Size</th><th>Snatched</th><th>Seeders</th><th>Leechers</th><th></th></tr>
{"".join(rows)}
</table></body></html>
"""


PITT = row(6001, 8, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "The.Pitt.S01E02.1080p.WEB...", "Drama | Medical", "2026-11-30 06:00 PM",
           "2.00 GB", 12, 25, 2, '<img src="pic/free.png" title="Free Torrent" />')
ALLEY = row(6002, 59, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", "Nightmare.Alley.2021.2160p...", "Thriller | Noir", "2026-11-30 12:00 PM",
            "25.00 GB", 4, 12, 0, '<img src="pic/silver.png" title="Silver Torrent" /><img src="pic/x2.png" title="x2 Torrent" />')
OLD = row(6003, 3, "Some.Nuked.Release-GRP", "Some.Nuked.Release-GRP", "Other", "no date here", "700 MB", 0, 0, 1)
LOGIN = f"""<!DOCTYPE html><html><body><form method="post" action="{BASE}takelogin.php"><input name="username" /><input name="password" type="password" /></form></body></html>
"""
cookie = {"PHPSESSID": "mock-immortalseed"}
routes = [
    {"host": HOST, "method": "POST", "path": "/takelogin.php", "form": {"username": "fixture", "password": "fixture"},
     "status": 302, "location": "/index.php", "setCookies": ["PHPSESSID=mock-immortalseed; path=/"]},
    {"host": HOST, "method": "POST", "path": "/takelogin.php", "file": write("immortalseed/login-failed.html", LOGIN.replace("<form", "<p>Login failed!</p><form"))},
    {"host": HOST, "path": "/index.php", "cookies": cookie, "file": write("immortalseed/index.html", page([]))},
    {"host": HOST, "path": "/browse.php", "query": {"keywords": "The Pitt S01E02"}, "cookies": cookie, "file": write("immortalseed/tv.html", page([PITT]))},
    {"host": HOST, "path": "/browse.php", "query": {"keywords": "Nightmare Alley"}, "cookies": cookie, "file": write("immortalseed/movie.html", page([ALLEY]))},
    {"host": HOST, "path": "/browse.php", "query": {"keywords": "nomatch"}, "cookies": cookie, "file": write("immortalseed/empty.html", page([]))},
    {"host": HOST, "path": "/browse.php", "cookies": cookie, "file": write("immortalseed/browse.html", page([PITT, ALLEY, OLD]))},
    {"host": HOST, "path": "/browse.php", "file": write("immortalseed/login.html", LOGIN)},
    {"host": HOST, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(811, "ImmortalSeed", "ImmortalSeed", "ImmortalSeedSettings", {"username": "fixture", "password": "fixture", "freeleechOnly": False}),
       indexer_sql(812, "ImmortalSeed Wrong Password", "ImmortalSeed", "ImmortalSeedSettings", {"username": "fixture", "password": "wrong", "freeleechOnly": False})]
lines = [
    f"native-immortalseed-caps GET {api(811, t='caps')}",
    f"native-immortalseed-rss GET {api(811, t='search')}",
    f"native-immortalseed-tv GET {api(811, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
    f"native-immortalseed-movie GET {api(811, t='movie', q='Nightmare Alley', cat='2045')}",
    f"native-immortalseed-nomatch GET {api(811, t='search', q='nomatch')}",
    f"native-immortalseed-download GET {dl(811, BASE + 'download.php?id=6001&type=torrent', 'The Pitt')}",
    f"native-immortalseed-wrong-password GET {api(812, t='search')}",
    "native-search-immortalseed GET /api/v1/search?query=Nightmare&type=search&indexerIds=811&limit=100&offset=0",
]
finish("immortalseed", routes, sql, lines)
