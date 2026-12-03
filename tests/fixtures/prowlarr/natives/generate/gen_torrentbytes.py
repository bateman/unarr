"""Torrent Bytes (milestone 5d): its `browse.php` page and form login,
hand-made from the class's selectors (TorrentBytes.cs)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "www.torrentbytes.net"
cookie = {"uid": "4242", "pass": "fixture-tb"}
HTML = "text/html; charset=iso-8859-1"


def row(id, cat, name, added, size, files, grabs, seeders, leechers, truncated=True, fl=False):
    a = f'<a href="details.php?id={id}&amp;hit=1"' + (f' title="{name}"><b>{name[:30]}...</b>' if truncated else f'><b>{name}</b>') + '</a>'
    cat_cell = f'<a href="browse.php?cat={cat}"><img src="pic/cat{cat}.gif" alt="cat" /></a>' if cat else ""
    flag = ' <font color="green">[FL]</font>' if fl else ""
    return (f'<tr><td class="rowhead">{cat_cell}</td>'
            f'<td align="left"><a href="download.php?id={id}&amp;name={name}.torrent"><img src="pic/dl.gif" /></a> {a}{flag}</td>'
            f'<td align="right">{files}</td><td align="right">0</td><td align="center">{added[:10]}<br />{added[11:]}</td>'
            f'<td align="center">--</td><td align="center">{size}</td><td align="center">{grabs}</td>'
            f'<td align="right">{seeders}</td><td align="right">{leechers}</td></tr>\n')


def page(rows):
    head = ('<tr><td class="colhead">Type</td><td class="colhead">Name</td><td class="colhead">Files</td>'
            '<td class="colhead">Comm.</td><td class="colhead">Added</td><td class="colhead">TTL</td>'
            '<td class="colhead">Size</td><td class="colhead">Snatched</td><td class="colhead">Seeders</td>'
            '<td class="colhead">Leechers</td></tr>\n')
    return ('<html><head><title>TorrentBytes</title></head><body>\n'
            '<div class="menu"><a href="my.php">Profile</a></div>\n'
            f'<table border="1" cellspacing="0" cellpadding="5"><tbody>\n{head}{"".join(rows)}</tbody></table>\n</body></html>\n')


pitt = row(1001, 38, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "2026-11-30 18:00:00", "2.00 GB", 3, 12, 25, 2)
alley = row(1002, 49, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", "2026-11-30 12:00:00", "25.00 GB", 1, "----", 9, 0, fl=True)
flac = row(1003, 48, "Daft.Punk-Random.Access.Memories-2013-FLAC", "2026-11-29 08:30:00", "512.00 MB", 14, 4, 3, 1, truncated=False)
nocat = row(1004, None, "Uncategorised.Release-GRP", "2026-11-28 08:30:00", "1.00 MB", 1, 0, 1, 0)
login_page = ('<html><body><form method="post" action="takelogin.php"><table><tbody><tr><td class="embedded">'
              'Not logged in! Log in to see this page.</td></tr></tbody></table></form></body></html>\n')
failed = ('<html><body><table><tbody><tr><td class="embedded"><h2>Login failed!</h2> Username or password incorrect</td>'
          '</tr></tbody></table></body></html>\n')
routes = [
    {"host": host, "method": "POST", "path": "/takelogin.php", "form": {"username": "fixture", "password": "fixture", "returnto": "/", "login": "Log in!"},
     "status": 302, "location": "/my.php", "setCookies": ["uid=4242; path=/", "pass=fixture-tb; path=/"]},
    {"host": host, "method": "POST", "path": "/takelogin.php", "file": write("torrentbytes/failed.html", failed), "contentType": HTML},
    {"host": host, "path": "/my.php", "cookies": cookie, "file": write("torrentbytes/my.html", page([])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "The Pitt S01E02"}, "cookies": cookie, "file": write("torrentbytes/tv.html", page([pitt])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "tt7740496", "sc": "2"}, "cookies": cookie, "file": write("torrentbytes/imdb.html", page([alley])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "Daft Punk"}, "cookies": cookie, "file": write("torrentbytes/music.html", page([flac])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "query": {"search": "nomatch"}, "cookies": cookie, "file": write("torrentbytes/empty.html", page([])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "cookies": cookie, "file": write("torrentbytes/browse.html", page([pitt, alley, flac, nocat])), "contentType": HTML},
    {"host": host, "path": "/browse.php", "file": write("torrentbytes/login.html", login_page), "contentType": HTML},
    {"host": host, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(861, "Torrent Bytes", "TorrentBytes", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "fixture"}),
       indexer_sql(862, "Torrent Bytes Wrong", "TorrentBytes", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "wrong"})]
lines = [
    f"native-torrentbytes-caps GET {api(861, t='caps')}",
    f"native-torrentbytes-rss GET {api(861, t='search')}",
    f"native-torrentbytes-tv GET {api(861, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
    f"native-torrentbytes-movie GET {api(861, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-torrentbytes-music GET {api(861, t='music', q='Daft Punk')}",
    f"native-torrentbytes-nomatch GET {api(861, t='search', q='nomatch')}",
    f"native-torrentbytes-download GET {dl(861, 'https://www.torrentbytes.net/download.php?id=1001&name=The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab.torrent', 'The Pitt')}",
    "native-search-torrentbytes GET /api/v1/search?query=&type=search&indexerIds=861&limit=100&offset=0",
    f"native-torrentbytes-wrong GET {api(862, t='search')}",
]
finish("torrentbytes", routes, sql, lines)
