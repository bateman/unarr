"""PiXELHD (milestone 5d): its `torrents.php` page of movie groups, read
with the cookie and user agent the settings hold, hand-made from the
class's selectors (PixelHD.cs)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "pixelhd.me"
cookie = {"session": "fixture-pxhd"}
agent = "Mozilla/5.0 (X11; Linux x86_64) Fixture/1.0"
HTML = "text/html; charset=utf-8"


def torrent(id, group, title, stamp, size, grabs, seeders, leechers):
    span = f'<span class="time" title="{stamp}">2 days ago</span>' if stamp else "3 days ago"
    return (f'<tr class="group_torrent"><td><a href="torrents.php?action=download&amp;id={id}&amp;authkey=a&amp;torrent_pass=b">DL</a></td>'
            f'<td><a href="torrents.php?id={group}&amp;torrentid={id}">{title}</a></td>'
            f'<td>{span}</td><td>{size}</td><td>1</td><td>{grabs}</td><td>{seeders}</td><td>{leechers}</td></tr>\n')


def group(id, name, year, imdb, torrents):
    return (f'<div class="browsePoster"><strong><a title="View Torrent" href="torrents.php?id={id}">{name}</a> [{year} ]</strong>'
            f'<a href="https://www.imdb.com/title/{imdb}/">IMDb</a>'
            f'<table>{"".join(torrents)}</table></div>\n')


alley = group(10, "Nightmare Alley", 2021, "tt7740496", [
    torrent(101, 10, "1080p / x264 / MP4", "Nov 30 2026, 18:00", "4.37 GB", 12, 25, 2),
    torrent(102, 10, "720p / x264 / MP4", None, "2.10 GB", 3, 4, 0),
])
dune = group(11, "Dune", 2021, "tt1160419", [torrent(111, 11, "1080p / x264 / MP4", "Nov 29 2026, 08:30", "5.00 GB", 30, 9, 1)])


def page(groups):
    return f'<html><body>\n{"".join(groups)}</body></html>\n'


routes = [
    {"host": host, "path": "/torrents.php", "query": {"imdbid": "tt7740496"}, "cookies": cookie, "headers": {"User-Agent": agent},
     "file": write("pixelhd/imdb.html", page([alley])), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "query": {"groupname": "nomatch"}, "cookies": cookie, "headers": {"User-Agent": agent},
     "status": 403, "file": write("pixelhd/forbidden.html", "<html><body>Forbidden</body></html>\n"), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
    {"host": host, "path": "/torrents.php", "cookies": cookie, "headers": {"User-Agent": agent},
     "file": write("pixelhd/browse.html", page([alley, dune])), "contentType": HTML},
]
sql = [indexer_sql(881, "PiXELHD", "PixelHD", "PixelHDSettings", {"cookie": "session=fixture-pxhd", "userAgent": agent})]
lines = [
    f"native-pixelhd-caps GET {api(881, t='caps')}",
    f"native-pixelhd-rss GET {api(881, t='search')}",
    f"native-pixelhd-movie GET {api(881, t='movie', imdbid='tt7740496', cat='2000')}",
    f"native-pixelhd-tv GET {api(881, t='tvsearch', q='The Pitt')}",
    f"native-pixelhd-download GET {dl(881, 'https://pixelhd.me/torrents.php?action=download&id=101&authkey=a&torrent_pass=b', 'Nightmare Alley')}",
    f"native-pixelhd-forbidden GET {api(881, t='search', q='nomatch')}",
]
finish("pixelhd", routes, sql, lines)
