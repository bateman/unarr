"""Anidex (milestone 5d): its public search page, hand-made from the
class's selectors (`div#content table > tbody > tr`, the cells by their
position, the language flag, the date in the eighth cell's title)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "anidex.info"


def row(tid, cat, lang, title, size, added, seeders, leechers, grabs):
    flag = f'<img class="flag" title="{lang}" src="/images/flags/{lang[:2]}.png">' if lang else ""
    return (f'<tr><td><a href="/?id={cat}">{flag}</a></td><td><a href="/?group_id=1">Group</a></td>'
            f'<td><a class="torrent" href="/torrent/{tid}"><span class="span-1440" title="{title}">{title[:20]}</span></a></td>'
            f'<td><a href="/dl/{tid}"><span class="fa fa-download"></span></a></td>'
            f'<td><a href="magnet:?xt=urn:btih:{tid:040d}&amp;dn=x"><span class="fa fa-magnet"></span></a></td>'
            f'<td>1</td><td>{size}</td><td title="{added} UTC">{added[:10]}</td>'
            f'<td class="text-success">{seeders}</td><td class="text-danger">{leechers}</td><td>{grabs}</td></tr>\n')


def page(rows):
    return ('<!DOCTYPE html><html><head><title>AniDex</title></head><body><div id="content">'
            '<table class="table"><thead><tr><th>Cat</th><th>Group</th><th>Name</th><th></th><th></th>'
            '<th>Files</th><th>Size</th><th>Age</th><th>S</th><th>L</th><th>D</th></tr></thead><tbody>\n'
            + "".join(rows) + "</tbody></table></div></body></html>\n")


listing = page([
    row(500001, 1, "English", "[SubsPlease] Frieren - 30 (1080p) [ABCDEF12].mkv", "1.4 GB", "2026-11-30 18:00:00", 812, 40, 5210),
    row(500002, 3, "", "[Grp] Some Dub Show - 05 [720p].mkv", "350.2 MB", "2026-11-30 12:30:00", 12, 1, 99),
    row(500003, 10, "Japanese", "Frieren OST - Vol 2 (FLAC)", "612 MB", "2026-11-29 09:00:00", 5, 0, 31),
    row(500004, 7, "English", "Some Manga v01-05 (Digital)", "1.1 GB", "2026-11-28 09:00:00", 3, 0, 15),
])
search = page([row(500001, 1, "English", "[SubsPlease] Frieren - 30 (1080p) [ABCDEF12].mkv", "1.4 GB", "2026-11-30 18:00:00", 812, 40, 5210)])
routes = [
    {"host": host, "path": "/", "query": {"q": "error"}, "status": 404, "file": write("anidex/404.html", "<html><body>Not found</body></html>\n")},
    {"host": host, "path": "/", "query": {"q": "Frieren"}, "file": write("anidex/search.html", search)},
    {"host": host, "path": "/", "query": {"page": "search"}, "file": write("anidex/latest.html", listing)},
    {"host": host, "path": "/dl/*", "torrent": True},
]
sql = [
    indexer_sql(751, "Anidex", "Anidex", "AnidexSettings", {"authorisedOnly": False, "languagesOnly": []}),
    indexer_sql(752, "Anidex Authorised", "Anidex", "AnidexSettings", {"authorisedOnly": True, "languagesOnly": [1, 2]}),
]


def lines():
    return [
        f"native-anidex-caps GET {api(751, t='caps')}",
        f"native-anidex-rss GET {api(751, t='search')}",
        f"native-anidex-search GET {api(751, t='search', q='Frieren')}",
        f"native-anidex-tv GET {api(751, t='tvsearch', cat='5070', q='Frieren', ep=30)}",
        f"native-anidex-music GET {api(751, t='music', q='Frieren OST')}",
        f"native-anidex-movie GET {api(751, t='movie', q='Frieren')}",
        f"native-anidex-authorised GET {api(752, t='search', cat='3000,7000')}",
        f"native-anidex-download GET {dl(751, 'https://anidex.info//dl/500001', 'Frieren')}",
        f"native-anidex-error GET {api(751, t='search', q='error')}",
    ]


finish("anidex", routes, sql, lines())
