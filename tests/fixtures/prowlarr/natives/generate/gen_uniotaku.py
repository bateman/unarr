"""UniOtaku (milestone 5d): torrents_.php's DataTables JSON, whose cells
are HTML fragments, hand-made from the class's parser; the login form
whose `uid` and `pass` cookies mark the session; the download read from
the details page; a second indexer whose password the site refuses.
The class dates each release a minute before the one above it, from the
clock: the replay compares those dates blanked."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "tracker.uniotaku.com"
BASE = f"https://{HOST}/"


def item(id, title, category, seeders, leechers, grabs, size, team=None, flag=None):
    img = {"free": '<img src="images/free.gif" />', "silver": '<img src="images/silverdownload.gif" />'}.get(flag, "")
    details = f'<a href="torrents-details.php?id={id}">{title}</a> {img}'
    cat = f'<img src="images/categorias/{category}.png" alt="{category}" />' if category else '<span>?</span>'
    group = f'<a href="teams-view.php?id=9">{team}</a>' if team else ""
    return [details, cat, "", seeders, leechers, grabs, size, group]


def answer(items):
    return {"draw": 0, "recordsTotal": len(items), "recordsFiltered": len(items), "data": items}


FRIEREN = item(501, "Sousou no Frieren - 28", "Anime", 30, 2, 100, "1.40 GB", team="SubsTeam", flag="free")
MOVIE = item(502, "Kimi no Na wa", "Filme", "12", "1", "40", "4.2 GB", flag="silver")
OVA = item(503, "Some OVA - 01", "", 3, 0, 5, "350 MB")
DETAILS = f"""<!DOCTYPE html><html><body><h1>Sousou no Frieren - 28</h1>
<a href="download.php?id=501&amp;f=Sousou.torrent">Baixar</a></body></html>
"""
FAILED = """<!DOCTYPE html><html><body><div class="login-content"><span class="text-red"> Usuário ou senha incorretos </span></div></body></html>
"""
cookie = {"uid": "4242", "pass": "mock-uniotaku"}
routes = [
    {"host": HOST, "method": "POST", "path": "/account-login.php", "form": {"username": "fixture", "password": "fixture", "manter": "1"},
     "status": 302, "location": "/index.php", "setCookies": ["uid=4242; path=/", "pass=mock-uniotaku; path=/"]},
    {"host": HOST, "method": "POST", "path": "/account-login.php", "file": write("uniotaku/login-failed.html", FAILED)},
    {"host": HOST, "path": "/torrents_.php", "query": {"search[value]": "%Sousou%no%Frieren%"}, "cookies": cookie,
     "file": write("uniotaku/tv.json", answer([FRIEREN])), "contentType": "text/html; charset=UTF-8"},
    {"host": HOST, "path": "/torrents_.php", "cookies": cookie, "file": write("uniotaku/browse.json", answer([FRIEREN, MOVIE, OVA])),
     "contentType": "text/html; charset=UTF-8"},
    {"host": HOST, "path": "/torrents_.php", "file": write("uniotaku/anonymous.json", answer([])), "contentType": "text/html; charset=UTF-8"},
    {"host": HOST, "path": "/torrents-details.php", "cookies": cookie, "file": write("uniotaku/details.html", DETAILS)},
    {"host": HOST, "path": "/download.php", "cookies": cookie, "torrent": True},
]
sql = [indexer_sql(821, "UniOtaku", "Uniotaku", "UniotakuSettings", {"username": "fixture", "password": "fixture", "freeleechOnly": False}),
       indexer_sql(822, "UniOtaku Wrong Password", "Uniotaku", "UniotakuSettings", {"username": "fixture", "password": "wrong", "freeleechOnly": True})]
lines = [
    f"native-uniotaku-caps GET {api(821, t='caps')}",
    f"native-uniotaku-rss GET {api(821, t='search')}",
    f"native-uniotaku-tv GET {api(821, t='tvsearch', cat='5070', q='Sousou no Frieren', season=1, ep=28)}",
    f"native-uniotaku-movie GET {api(821, t='movie', q='Kimi no Na wa', cat='2020')}",
    f"native-uniotaku-download GET {dl(821, BASE + 'torrents-details.php?id=501', 'Sousou no Frieren')}",
    f"native-uniotaku-wrong-password GET {api(822, t='search')}",
]
finish("uniotaku", routes, sql, lines)
