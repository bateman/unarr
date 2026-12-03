"""HD-Torrents (milestone 5d): its `torrents.php` page (the date in the
attribute names of a cell's first element, the user's rank, the uploader
column that may be missing) and its form login, hand-made from the class's
selectors (HDTorrents.cs)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "hdts.ru"
cookie = {"uid": "99", "pass": "fixture-hdt"}
HTML = "text/html; charset=utf-8"


def row(hash_, cat, name, desc, date, size, seeders, leechers, grabs, icons="", imdb=None, edit=False, uploader=True):
    imdb_link = f'<a href="https://www.imdb.com/title/{imdb}/"><img src="images/imdb.png" /></a>' if imdb else ""
    cells = [
        f'<td class="mainblockcontent"><a href="torrents.php?category={cat}"><img src="images/categories/{cat}.jpg" /></a></td>',
        '<td class="mainblockcontent">&nbsp;</td>',
        (f'<td class="mainblockcontent"><a href="details.php?id={hash_}" onmouseover="return overlib(\'&lt;img src=\\\'./torrents/images/{hash_}.jpg\\\'&gt;\')">{name}</a>'
         f'{icons}{imdb_link}<br /><span>{desc}</span></td>'),
        '<td class="mainblockcontent">0</td>',
        f'<td class="mainblockcontent"><a href="download.php?id={hash_}&amp;f={name}.torrent"><img src="images/download.gif" /></a></td>',
        '<td class="mainblockcontent">1</td>',
        f'<td class="mainblockcontent"><span {date}></span>{date}</td>',
        f'<td class="mainblockcontent">{size}</td>',
    ]
    if uploader:
        cells.append('<td class="mainblockcontent">someone</td>')
    cells += [f'<td class="mainblockcontent">{seeders}</td>', f'<td class="mainblockcontent">{leechers}</td>',
              f'<td class="mainblockcontent">{grabs}</td>']
    if edit:
        cells.append('<td class="mainblockcontent">Edit</td>')
    return "<tr>" + "".join(cells) + "</tr>\n"


def page(rows, rank="Power User"):
    return ('<html><body>\n'
            f'<table class="navus"><tr><td>Welcome</td><td>Rank: {rank}</td></tr></table>\n'
            '<table class="mainblockcontenttt"><tbody>\n'
            '<tr><td class="mainblockcontent">Category</td><td class="mainblockcontent">Name</td></tr>\n'
            f'{"".join(rows)}</tbody></table>\n</body></html>\n')


pitt = row("aaa111", 30, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", "The Pitt, episode 2", "30 Nov 2026 18:00:00", "2.00 GB",
           25, 2, 12, icons='<img src="images/internal.png" /><img src="images/free.png" />', imdb="tt31938062")
alley = row("bbb222", 64, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-GRP", "Nightmare Alley", "30 Nov 2026 12:00:00", "25.00 GB",
            9, 0, 4, icons='<img src="images/50.png" />', imdb="tt7740496", edit=True)
album = row("ccc333", 44, "Daft.Punk-Random.Access.Memories-2013-FLAC", "", "29 Nov 2026 08:30:00", "512.00 MB",
            "n/a", 1, "--", icons='<img src="images/no_ratio.png" />', uploader=False)
login_failed = '<html><body><div><font color="#FF0000">Invalid username or password</font></div></body></html>\n'
login_ok = "<html><body>If your browser doesn't have javascript enabled, click <a href=\"index.php\">here</a></body></html>\n"
routes = [
    {"host": host, "method": "POST", "path": "/login.php", "form": {"uid": "fixture", "pwd": "fixture"},
     "file": write("hdtorrents/login-ok.html", login_ok), "contentType": HTML, "setCookies": ["uid=99; path=/", "pass=fixture-hdt; path=/"]},
    {"host": host, "method": "POST", "path": "/login.php", "file": write("hdtorrents/login-failed.html", login_failed), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "query": {"search": "tt7740496 Nightmare Alley"}, "cookies": cookie,
     "file": write("hdtorrents/movie.html", page([alley])), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "query": {"search": "The Pitt S01E02"}, "cookies": cookie,
     "file": write("hdtorrents/tv.html", page([pitt], rank="VIP")), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "cookies": cookie, "file": write("hdtorrents/browse.html", page([pitt, alley, album])), "contentType": HTML},
    {"host": host, "path": "/torrents.php", "file": write("hdtorrents/unauthorized.html", "<html><body>Error:You're not authorized to view this page</body></html>\n"), "contentType": HTML},
    {"host": host, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(831, "HD-Torrents", "HDTorrents", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "fixture"}),
       indexer_sql(832, "HD-Torrents Wrong", "HDTorrents", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "wrong"})]
lines = [
    f"native-hdtorrents-caps GET {api(831, t='caps')}",
    f"native-hdtorrents-rss GET {api(831, t='search')}",
    f"native-hdtorrents-tv GET {api(831, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
    f"native-hdtorrents-movie GET {api(831, t='movie', imdbid='tt7740496', q='Nightmare Alley')}",
    f"native-hdtorrents-download GET {dl(831, 'https://hdts.ru/download.php?id=aaa111&f=The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab.torrent', 'The Pitt')}",
    "native-search-hdtorrents GET /api/v1/search?query=&type=search&indexerIds=831&limit=100&offset=0",
    f"native-hdtorrents-wrong GET {api(832, t='search')}",
]
finish("hdtorrents", routes, sql, lines)
