"""Shazbat (milestone 5d): the torrents page, the search and the show
pages it leads to, behind the login form, hand-made from the class's
selectors (`tr.eprow`, the cells by position, `(size) :seeders /
:leechers`, `.datetime[data-timestamp]`, the global freeleech banner,
`div.show[data-id]`)."""
import sys, datetime
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "www.shazbat.tube"
session = {"shazbat_session": "mock-shazbat"}


def ts(s):
    return int(datetime.datetime.fromisoformat(s).replace(tzinfo=datetime.timezone.utc).timestamp())


def row(tid, title, tags, size, seeders, leechers, when):
    stamp = f'<span class="datetime" data-timestamp="{ts(when)}">{when}</span>' if when else '<span class="datetime">?</span>'
    labels = "".join(f'<label class="label label-tag">{t}</label>' for t in tags)
    return (f'<tr class="eprow"><td>{stamp}</td><td><img src="/img/tv.png"></td>'
            f'<td>\n  {title}\n  <br>{labels}</td><td>({size}) :{seeders} / :{leechers}</td>'
            f'<td><a href="torrent_info?id={tid}">Info</a> <a href="load_torrent?id={tid}&amp;hash=fixture">Get</a></td></tr>\n')


def page(rows, banner=False):
    b = ('<span class="notice">Freeleech until: <span class="datetime" data-timestamp="1798761600">Jan 1</span></span>'
         if banner else "")
    return ('<!DOCTYPE html><html><head><title>Shazbat</title></head><body>' + b +
            '<table id="torrent-table"><tbody>\n' + "".join(rows) + '</tbody></table></body></html>\n')


torrents = page([
    row(9001, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", ["Drama", "Medical"], 2147483648, 88, 3, "2026-11-30T18:00:00"),
    row(9002, "Some.Show.S03E10.2160p.WEB.H265-GRP", ["Comedy"], 5368709120, 12, 0, "2026-11-30T10:00:00"),
    row(9003, "Old.Show.S01E01.DVDRip.x264-GRP", [], 367001600, 2, 1, None),
], banner=True)
search = ('<!DOCTYPE html><html><body><div class="shows">'
          '<div class="show" data-id="101"><a href="show?id=101">The Pitt</a></div>'
          '<div class="show" data-id="102"><a href="show?id=102">The Pitt (Specials)</a></div>'
          '<div class="show" data-id="103"><a href="show?id=103">Pitt Stop</a></div>'
          '</div></body></html>\n')
nothing = '<!DOCTYPE html><html><body><div class="shows">No shows found.</div></body></html>\n'
show101 = ('<table><tbody>\n'
           + row(9001, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", ["Drama"], 2147483648, 88, 3, "2026-11-30T18:00:00")
           + row(9004, "The.Pitt.S01E01.720p.WEB.H264-SuccessfulCrab", ["Drama"], 1073741824, 140, 1, "2026-11-23T18:00:00")
           + '</tbody></table>\n')
show102 = ('<table><tbody>\n'
           + row(9005, "The.Pitt.S00E01.Behind.The.Scenes.1080p.WEB.H264-GRP", [], 734003200, 5, 0, "2026-11-20T18:00:00")
           + '</tbody></table>\n')
failed = ('<!DOCTYPE html><html><body><div id="fail"><div class="modal-body"> Invalid username or password </div></div>'
          '<p>Sign in now to continue</p></body></html>\n')

routes = [
    {"host": host, "method": "POST", "path": "/login",
     "form": {"username": "fixture", "password": "fixture", "tv_timezone": "0"},
     "status": 302, "location": "/torrents", "setCookies": ["shazbat_session=mock-shazbat; path=/"]},
    {"host": host, "method": "POST", "path": "/login", "file": write("shazbat/login-failed.html", failed)},
    {"host": host, "path": "/torrents", "cookies": session, "file": write("shazbat/torrents.html", torrents)},
    {"host": host, "path": "/search", "query": {"search": "nomatch"}, "cookies": session, "file": write("shazbat/nothing.html", nothing)},
    {"host": host, "path": "/search", "cookies": session, "file": write("shazbat/search.html", search)},
    {"host": host, "path": "/show", "query": {"id": "101", "show_mode": "torrents"}, "cookies": session, "file": write("shazbat/show-101.html", show101)},
    {"host": host, "path": "/show", "query": {"id": "102", "show_mode": "torrents"}, "cookies": session, "file": write("shazbat/show-102.html", show102)},
    {"host": host, "path": "/load_torrent", "cookies": session, "torrent": True},
    {"host": host, "path": "/torrents", "status": 302, "location": "/login"},
    {"host": host, "path": "/search", "status": 302, "location": "/login"},
]
sql = [
    indexer_sql(761, "Shazbat", "Shazbat", "ShazbatSettings", {"username": "fixture", "password": "fixture"}),
    indexer_sql(762, "Shazbat Refused", "Shazbat", "ShazbatSettings", {"username": "fixture", "password": "wrong"}),
    indexer_sql(763, "Shazbat Too Many Pages", "Shazbat", "ShazbatSettings",
                {"username": "fixture", "password": "fixture", "showPagesFetchLimit": 7}),
]


def lines():
    return [
        f"native-shazbat-caps GET {api(761, t='caps')}",
        f"native-shazbat-rss GET {api(761, t='search')}",
        f"native-shazbat-tv GET {api(761, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
        f"native-shazbat-nomatch GET {api(761, t='search', q='nomatch')}",
        f"native-shazbat-movie GET {api(761, t='movie', q='The Pitt')}",
        f"native-shazbat-download GET {dl(761, 'https://www.shazbat.tube/load_torrent?id=9001&hash=fixture', 'The Pitt')}",
        f"native-shazbat-refused GET {api(762, t='search')}",
        f"native-shazbat-pages GET {api(763, t='search', q='The Pitt')}",
    ]


finish("shazbat", routes, sql, lines())
