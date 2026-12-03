"""IPTorrents (milestone 5d): its `t` listing, scraped with the cookie and
user agent the settings hold, hand-made from the class's selectors
(`table#torrents`, `a.hv`, `div.sub`, the category icon, the columns found
by their headers)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "iptorrents.com"
cookie = {"uid": "4242", "pass": "fixture-pass"}
UA = "Mozilla/5.0 (X11; Linux x86_64) Fixture/1.0"

HEAD = """<!DOCTYPE html><html><head><title>IPTorrents</title></head><body>
<div id="menu"><a href="/lout.php">Logout</a></div>
<table id="torrents"><thead><tr>
<th>Type</th><th>Name</th><th></th><th>Sort by comments</th><th>Sort by files</th><th>Sort by size</th>
<th>Sort by snatches</th><th>Sort by seeders</th><th>Sort by leechers</th></tr></thead><tbody>
"""
TAIL = "</tbody></table></body></html>\n"


def row(tid, cat, title, sub, size, files, snatches, seeders, leechers, free=False):
    name = title.replace(" ", ".")
    tag = '<span class="free">FreeLeech</span>' if free else ""
    return (f'<tr><td><a href="?{cat}"><img alt="{cat}" src="/pic/{cat}.png"></a></td>'
            f'<td><a class="hv" href="/t/{tid}">{title}</a>{tag}<div class="sub">{sub}</div></td>'
            f'<td><a href="/download.php/{tid}/{name}.torrent"><img src="/pic/dl.png"></a></td>'
            f'<td>0</td><td>{files}<span>Go to files</span></td><td>{size}</td>'
            f'<td>{snatches}</td><td>{seeders}</td><td>{leechers}</td></tr>\n')


listing = HEAD + "".join([
    row(800001, 5, "The Pitt S01E02 1080p WEB H264-SuccessfulCrab", "1080p x264 | 2.5 hours ago by uploader", "2.00 GB", 3, 120, 88, 4),
    row(800002, 101, "[REQ] Nightmare Alley 2021 2160p UHD BluRay x265-B0MBARDiERS", "4K | 1 day ago by uploader", "25.0 GB", 1, 33, 21, 0, free=True),
    row(800003, 80, "Daft Punk - Random Access Memories (2013) FLAC", "3 days ago by someone", "500.5 MB", 14, "1,204", 8, 1),
    row(800004, 35, "Some Book 2026 EPUB", "1.2 weeks ago", "10 MB", 1, 0, 2, 0),
    '<tr><td colspan="9">No more</td></tr>\n',
]) + TAIL
empty = HEAD + '<tr><td colspan="9">Nothing found!</td></tr>\n' + TAIL
login = """<!DOCTYPE html><html><head><title>IPTorrents - Login</title></head><body>
<form method="post" action="/take_login.php"><input name="username"><input name="password" type="password"></form>
</body></html>
"""
f_list = write("iptorrents/t.html", listing)
f_empty = write("iptorrents/empty.html", empty)
f_login = write("iptorrents/login.html", login)
routes = [
    {"host": host, "path": "/t", "query": {"q": "+(nomatch)"}, "cookies": cookie, "headers": {"User-Agent": UA}, "file": f_empty},
    {"host": host, "path": "/t", "cookies": cookie, "headers": {"User-Agent": UA}, "file": f_list},
    {"host": host, "path": "/t", "file": f_login},
    {"host": host, "path": "/download.php/*", "cookies": cookie, "torrent": True},
]
sql = [
    indexer_sql(721, "IPTorrents", "IPTorrents", "IPTorrentsSettings",
                {"cookie": "uid=4242; pass=fixture-pass", "userAgent": UA, "freeLeechOnly": False, "searchSortBy": 1}),
    indexer_sql(722, "IPTorrents Expired", "IPTorrents", "IPTorrentsSettings",
                {"cookie": "uid=4242; pass=expired", "userAgent": UA, "freeLeechOnly": True, "searchSortBy": 0}),
]


def lines():
    return [
        f"native-iptorrents-caps GET {api(721, t='caps')}",
        f"native-iptorrents-rss GET {api(721, t='search')}",
        f"native-iptorrents-search GET {api(721, t='search', q='Nightmare Alley')}",
        f"native-iptorrents-tv GET {api(721, t='tvsearch', cat='5000,5040', q='The Pitt', season=1)}",
        f"native-iptorrents-movie GET {api(721, t='movie', imdbid='tt7740496', cat='2000')}",
        f"native-iptorrents-music GET {api(721, t='music', q='Daft Punk')}",
        f"native-iptorrents-page2 GET {api(721, t='search', q='Some Book', offset=100, limit=100)}",
        f"native-iptorrents-nomatch GET {api(721, t='search', q='nomatch')}",
        f"native-iptorrents-download GET {dl(721, 'https://iptorrents.com/download.php/800001/The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab.torrent', 'The Pitt')}",
        f"native-iptorrents-expired GET {api(722, t='search')}",
    ]


finish("iptorrents", routes, sql, lines())
