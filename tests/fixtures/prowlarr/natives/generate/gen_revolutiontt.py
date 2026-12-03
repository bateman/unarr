"""RevolutionTT (milestone 5d): its `browse.php` page and its login (the
login page's cookie, then the form), hand-made from the class's selectors
(RevolutionTT.cs)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "revott.me"
cookie = {"uid": "77", "pass": "fixture-rtt"}
HTML = "text/html; charset=utf-8"


def row(id, cat, name, added, size, files, grabs, seeders, leechers, imdb=None):
    imdb_link = f' <a href="https://www.imdb.com/title/{imdb}/">IMDb</a>' if imdb else ""
    return (f'<tr><td class="br_type"><a href="browse.php?cat={cat}"><img src="pic/c{cat}.png" /></a></td>'
            f'<td class="br_right"><a href="details.php?id={id}"><b>{name}</b></a>{imdb_link}</td>'
            f'<td><a href="details.php?id={id}&amp;tocomm=1">0</a></td>'
            f'<td><a href="download.php/{id}/{name}.torrent"><img src="pic/dl.png" /></a></td>'
            f'<td>--</td><td><nobr>{added[:10]}<br />{added[11:]}</nobr></td>'
            f'<td>{size}<br /><a href="filelist.php?id={id}">{files} files</a></td>'
            f'<td>{grabs}<br />times</td><td>{seeders}</td><td>{leechers}</td></tr>\n')


def page(rows):
    head = '<tr><td>Type</td><td>Name</td><td>Comm</td><td>DL</td><td>Wait</td><td>Added</td><td>Size</td><td>Snatched</td><td>S</td><td>L</td></tr>\n'
    banner = ('<tr><td class="br_type"></td><td class="br_right"><a href="donate.php"><b>Support the site</b></a></td>'
              '<td></td><td><b>donate</b></td></tr>\n')
    return ('<html><body><div id="menu"><a href="/logout.php">Logout</a></div>\n'
            f'<table id="torrents-table"><tbody>\n{head}{banner}{"".join(rows)}</tbody></table>\n</body></html>\n')


pitt = row(501, 42, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "2026-11-30 18:00:00", "2.00 GB", 3, 12, 25, 2, imdb="tt31938062")
alley = row(502, 12, "[REQ] Nightmare.Alley.2021.1080p.BluRay.x264-GRP", "2026-11-30 12:00:00", "12.00 GB", 1, 4, 9, 0, imdb="tt7740496")
book = row(503, 36, "Some.Book.2026.EPUB", "2026-11-29 08:30:00", "10.00 MB", 1, 0, 3, 1)
login_page = '<html><body><form method="post" action="takelogin.php"><input name="username" /></form></body></html>\n'
routes = [
    {"host": host, "path": "/login.php", "file": write("revolutiontt/login.html", login_page), "contentType": HTML,
     "setCookies": ["PHPSESSID=rtt-session; path=/"]},
    {"host": host, "method": "POST", "path": "/takelogin.php", "form": {"username": "fixture", "password": "fixture"}, "cookies": {"PHPSESSID": "rtt-session"},
     "status": 302, "location": "/index.php", "setCookies": ["uid=77; path=/", "pass=fixture-rtt; path=/"]},
    {"host": host, "method": "POST", "path": "/takelogin.php", "file": write("revolutiontt/failed.html", '<html><body>Login failed</body></html>\n'), "contentType": HTML},
    {"host": host, "path": "/index.php", "cookies": cookie, "file": write("revolutiontt/index.html", page([])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "tt7740496", "titleonly": "0"}, "cookies": cookie, "file": write("revolutiontt/imdb.html", page([alley])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "The Pitt S01E02"}, "cookies": cookie, "file": write("revolutiontt/tv.html", page([pitt])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "Some Book"}, "cookies": cookie, "file": write("revolutiontt/book.html", page([book])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "cookies": cookie, "file": write("revolutiontt/browse.html", page([pitt, alley, book])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "status": 302, "location": "/login.php"},
    {"host": host, "path": "/download.php/*", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(851, "RevolutionTT", "RevolutionTT", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "fixture"}),
       indexer_sql(852, "RevolutionTT Wrong", "RevolutionTT", "UserPassTorrentBaseSettings",
                   {"baseUrl": "https://revolutiontt.me/", "username": "fixture", "password": "wrong"})]
lines = [
    f"native-revolutiontt-caps GET {api(851, t='caps')}",
    f"native-revolutiontt-rss GET {api(851, t='search')}",
    f"native-revolutiontt-tv GET {api(851, t='tvsearch', q='The Pitt', season=1, ep=2)}",
    f"native-revolutiontt-movie GET {api(851, t='movie', imdbid='tt7740496')}",
    f"native-revolutiontt-book GET {api(851, t='book', q='Some Book')}",
    f"native-revolutiontt-download GET {dl(851, 'https://revott.me/download.php/501/The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab.torrent', 'The Pitt')}",
    f"native-revolutiontt-wrong GET {api(852, t='search')}",
]
finish("revolutiontt", routes, sql, lines)
