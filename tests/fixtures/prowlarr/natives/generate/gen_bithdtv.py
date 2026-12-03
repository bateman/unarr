"""BitHDTV (milestone 5d): its `torrents.php` page, read with the cookie
the settings hold, hand-made from the class's selectors (BitHDTV.cs)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "www.bit-hdtv.com"
cookie = {"h_sl": "fixture", "h_sp": "fixture-bit"}
HTML = "text/html; charset=iso-8859-1"


def row(id, cat, name, added, size, files, grabs, seeders, leechers, bg=None):
    bgcolor = f' bgcolor="{bg}"' if bg else ""
    return (f'<tr{bgcolor}><td><a href="download.php?id={id}"><img src="pic/dl.gif" /></a></td>'
            f'<td><a href="torrents.php?cat={cat}"><img src="pic/cat{cat}.png" /></a></td>'
            f'<td><a href="https://www.bit-hdtv.com/details.php?id={id}" title="{name}">{name[:20]}</a></td>'
            f'<td>{files}</td><td>0</td><td>{added[:10]}<br />{added[11:]}</td><td>{size}</td><td>{grabs}</td>'
            f'<td>{seeders}</td><td>{leechers}</td></tr>\n')


def page(rows):
    return ('<html><body>\n<table align="center"><tr><td>Search</td></tr></table>\n<br />\n'
            '<table><tbody><tr><td>Type</td><td>Cat</td><td>Name</td></tr>\n'
            '<tr id="needseed"><td>Torrents that need seeders</td></tr>\n'
            f'{"".join(rows)}</tbody></table>\n</body></html>\n')


pitt = row(201, 10, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "2026-11-30 18:00:00", "2.00 GB", 3, 12, 25, 2, bg="#DDDDDD")
alley = row(202, 7, "Nightmare.Alley.2021.1080p.BluRay.x264-GRP", "2026-11-30 12:00:00", "12.00 GB", 1, 4, 9, 0, bg="#FFFF99")
doc = row(203, 4, "Some.Documentary.2026.1080p.WEB-GRP", "2026-11-29 08:30:00", "3.00 GB", 2, 1, 3, 1, bg="#CCFF99")
routes = [
    {"host": host, "path": "/torrents.php", "query": {"search": "tt7740496", "options": "4"}, "cookies": cookie,
     "file": write("bithdtv/imdb.html", page([alley])), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "query": {"search": "The Pitt S01E02"}, "cookies": cookie,
     "file": write("bithdtv/tv.html", page([pitt])), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "query": {"search": "nomatch"}, "cookies": cookie,
     "file": write("bithdtv/empty.html", "<html><body><table align=\"center\"></table><p>Nothing found!</p></body></html>\n"), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "cookies": cookie, "file": write("bithdtv/browse.html", page([pitt, pitt, alley, doc])), "contentType": HTML},
    {"host": host, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(871, "BitHDTV", "BitHDTV", "CookieTorrentBaseSettings", {"cookie": "h_sl=fixture; h_sp=fixture-bit"})]
lines = [
    f"native-bithdtv-caps GET {api(871, t='caps')}",
    f"native-bithdtv-rss GET {api(871, t='search')}",
    f"native-bithdtv-tv GET {api(871, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
    f"native-bithdtv-movie GET {api(871, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-bithdtv-nomatch GET {api(871, t='search', q='nomatch')}",
    f"native-bithdtv-download GET {dl(871, 'https://www.bit-hdtv.com/download.php?id=201', 'The Pitt')}",
]
finish("bithdtv", routes, sql, lines)
