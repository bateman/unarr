"""SpeedCD (milestone 5d): its browse pages by path, hand-made from the
class's selectors; the two-step login through /checkpoint/ (the token the
API's escaped form hands out, then the password); a second indexer whose
password the site refuses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "speed.cd"
BASE = f"https://{HOST}/"


def row(id, cat, title, added, size, grabs, seeders, leechers, free=False):
    flag = ' <span class="free">[Freeleech]</span>' if free else ""
    return f"""<tr>
 <td><a href="/browse/{cat}"><img src="/i/c{cat}.png" alt="" /></a></td>
 <td><div><a href="/t/{id}">{title}</a></div><span class="elapsedDate elapsed" title="{added}">2 hours ago</span>{flag}</td>
 <td><a href="/bookmark/{id}">B</a></td>
 <td><a href="/download/{id}/{id}.torrent">DL</a></td>
 <td>3</td>
 <td>{size}</td>
 <td>{grabs}</td>
 <td>{seeders}</td>
 <td>{leechers}</td>
</tr>"""


def page(rows):
    return f"""<!DOCTYPE html><html><head><title>Speed.cd</title></head><body>
<div class="nav"><a href="/browse.php">Browse</a></div>
<div class="boxContent"><table>
<thead><tr><th>Cat</th><th>Name</th><th></th><th>DL</th><th>Files</th><th>Size</th><th>Snatched</th><th>S</th><th>L</th></tr></thead>
<tbody>{"".join(rows)}</tbody>
</table></div></body></html>
"""


PITT = row(101, 49, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab [REQ]", "Monday, November 30, 2026 at 6:00PM", "2.00 GB", 12, 25, 2, free=True)
ALLEY = row(102, 43, "Nightmare.Alley.2021.1080p.BluRay.x264-GRP.", "Sunday, November 29, 2026 at 9:05AM", "12.5 GB", 40, 30, 1)
CHECKPOINT = '{"html":"<form><input type=\\"hidden\\" name=\\"a\\" value=\\"mock-token-42\\"></form>"}\n'
LOGIN = f"""<!DOCTYPE html><html><body><form action="/checkpoint/"><input name="username" /></form></body></html>
"""
FAILED = """<!DOCTYPE html><html><body><h5> Incorrect password, 4 attempts left </h5></body></html>
"""
cookie = {"speedcd": "mock-speedcd"}
routes = [
    {"host": HOST, "method": "POST", "path": "/checkpoint/API", "form": {"username": "fixture"},
     "file": write("speedcd/checkpoint.json", CHECKPOINT), "contentType": "application/json", "setCookies": ["pre=mock-pre; path=/"]},
    {"host": HOST, "method": "POST", "path": "/checkpoint/", "form": {"pwd": "fixture", "a": "mock-token-42"}, "cookies": {"pre": "mock-pre"},
     "status": 302, "location": "/", "setCookies": ["speedcd=mock-speedcd; path=/"]},
    {"host": HOST, "method": "POST", "path": "/checkpoint/", "file": write("speedcd/login-failed.html", FAILED)},
    {"host": HOST, "path": "/", "cookies": cookie, "file": write("speedcd/home.html", page([]))},
    {"host": HOST, "path": "/browse/*q/The*Pitt*", "cookies": cookie, "file": write("speedcd/tv.html", page([PITT]))},
    {"host": HOST, "path": "/browse/*deep/q/tt7740496", "cookies": cookie, "file": write("speedcd/movie.html", page([ALLEY]))},
    {"host": HOST, "path": "/browse/q/nomatch", "cookies": cookie, "file": write("speedcd/empty.html", page([]))},
    {"host": HOST, "path": "/browse/*", "cookies": cookie, "file": write("speedcd/browse.html", page([PITT, ALLEY]))},
    {"host": HOST, "path": "/browse/*", "file": write("speedcd/login.html", LOGIN)},
    {"host": HOST, "path": "/download/*", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(771, "SpeedCD", "SpeedCD", "SpeedCDSettings", {"username": "fixture", "password": "fixture", "freeleechOnly": False, "excludeArchives": False}),
       indexer_sql(772, "SpeedCD Wrong Password", "SpeedCD", "SpeedCDSettings", {"username": "fixture", "password": "wrong", "freeleechOnly": True, "excludeArchives": True})]
lines = [
    f"native-speedcd-caps GET {api(771, t='caps')}",
    f"native-speedcd-rss GET {api(771, t='search')}",
    f"native-speedcd-tv GET {api(771, t='tvsearch', cat='5040', q='The Pitt', season=1, ep=2)}",
    f"native-speedcd-movie GET {api(771, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-speedcd-nomatch GET {api(771, t='search', q='nomatch')}",
    f"native-speedcd-page2 GET {api(771, t='search', offset=100, limit=100)}",
    f"native-speedcd-download GET {dl(771, BASE + 'download/101/101.torrent', 'The Pitt')}",
    f"native-speedcd-wrong-password GET {api(772, t='search')}",
]
finish("speedcd", routes, sql, lines)
