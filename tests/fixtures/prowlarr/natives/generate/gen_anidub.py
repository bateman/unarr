"""Anidub (milestone 5d): the front page and the search, which list the
release pages, and those pages with a block per quality, behind the
login form, hand-made from the class's selectors (`#dle-content > .story`,
`.searchitem > h3 > a`, `#news-title`, `#tabs .torrent_c > div`,
`.list.down`, `.story_inf > li:nth-child(2)`)."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "tr.anidub.com"
base = f"https://{host}"
user = {"dle_user_id": "4242", "dle_password": "mock-anidub"}

LOGGED = '<div id="login-panel"><a href="https://tr.anidub.com/index.php?action=logout">Выход</a></div>'
GUEST = '<div id="login-panel"><form method="post"><input name="login_name"><input name="login_password"></form></div>'


def front(stories, logged=True):
    items = "".join(
        f'<div class="story"><div class="story_h"><div class="lcol"><h2><a href="{base}{path}">{title}</a></h2></div></div></div>\n'
        for path, title in stories)
    return (f'<!DOCTYPE html><html><head><title>AniDub</title></head><body>{LOGGED if logged else GUEST}'
            f'<div id="dle-content">\n{items}</div></body></html>\n')


def search(results):
    items = "".join(f'<div class="searchitem"><h3><a href="{base}{path}">{title}</a></h3></div>\n' for path, title in results)
    return f'<!DOCTYPE html><html><body>{LOGGED}<div id="dle-content">{items}</div></body></html>\n'


def block(quality, tid, size, seeders, leechers, grabs):
    return (f'<div class="torrent_c" id="{quality}"><div id="torrent_{tid}_info">'
            f'<ul class="list down"><li class="red">{size}</li><li class="li_distribute_m">{seeders}</li>'
            f'<li class="li_swing_m">{leechers}</li><li class="li_download_m">{grabs}</li></ul></div></div>')


def release(title, date, blocks):
    return (f'<!DOCTYPE html><html><body><h1 id="news-title"> {title} </h1>'
            f'<ul class="story_inf"><li>Автор: fixture</li><li><span>Дата:</span> {date}</li></ul>'
            f'<div id="tabs">{"".join(blocks)}</div></body></html>\n')


pages = {
    "/anime_tv/full/11111-frieren.html": release(
        "Провожающая в последний путь Фрирен / Sousou no Frieren [28 из 28]", "30-11-2026, 21:15",
        [block("tv720", 11111, "8.2 GB", 120, 4, 3500), block("bd1080", 11112, "38.4 GB", 33, 1, "n/a")]),
    "/anime_movie/22222-suzume.html": release(
        "Судзумэ, закрывающая двери / Suzume no Tojimari", "28-11-2026, 10:00",
        [block("hwp", 22222, "1.4 GB", 12, 0, 210)]),
    "/dorama/korea_dorama/33333-some.html": release(
        "Какая-то дорама / Some Drama [16 из 16]", "1-11-2026, 08:05",
        [block("web", 33333, "20 GB", 3, 1, 15)]),
}
f_front = write("anidub/front.html", front([
    ("/anime_tv/full/11111-frieren.html", "Фрирен"),
    ("/anime_movie/22222-suzume.html", "Судзумэ"),
    ("/dorama/korea_dorama/33333-some.html", "Дорама"),
]))
routes = [
    {"host": host, "method": "POST", "path": "/index.php", "query": {"do": "search"}, "cookies": user,
     "form": {"story": "Frieren"}, "file": write("anidub/search.html", search([("/anime_tv/full/11111-frieren.html", "Фрирен")]))},
    {"host": host, "method": "POST", "path": "/index.php", "query": {"do": "search"}, "cookies": user,
     "file": write("anidub/search-empty.html", search([]))},
    {"host": host, "method": "POST", "path": "/index.php", "cookies": {"PHPSESSID": "mock-guest"},
     "form": {"login_name": "fixture", "login_password": "fixture", "login": "submit"},
     "status": 302, "location": "/", "setCookies": ["dle_user_id=4242; path=/", "dle_password=mock-anidub; path=/"]},
    {"host": host, "method": "POST", "path": "/index.php",
     "file": write("anidub/login-failed.html", '<!DOCTYPE html><html><body><div id="content"><div class="berror"><div class="berror_c"> Ошибка авторизации </div></div></div></body></html>\n')},
    {"host": host, "path": "/", "cookies": user, "file": f_front},
    {"host": host, "path": "/", "file": write("anidub/guest.html", front([], logged=False)), "setCookies": ["PHPSESSID=mock-guest; path=/"]},
    {"host": host, "path": "/engine/download.php", "cookies": user, "torrent": True},
]
for path, html in pages.items():
    routes.append({"host": host, "path": path, "file": write("anidub" + path.replace("/", "_"), html)})
sql = [
    indexer_sql(731, "Anidub", "Anidub", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "fixture"}),
    indexer_sql(732, "Anidub Refused", "Anidub", "UserPassTorrentBaseSettings", {"username": "fixture", "password": "wrong"}),
]


def lines():
    return [
        f"native-anidub-caps GET {api(731, t='caps')}",
        f"native-anidub-rss GET {api(731, t='search')}",
        f"native-anidub-tv GET {api(731, t='tvsearch', q='Frieren', season=1, ep=28)}",
        f"native-anidub-movie GET {api(731, t='movie', q='Nothing Here')}",
        f"native-anidub-download GET {dl(731, 'https://tr.anidub.com/engine/download.php?id=11111', 'Frieren')}",
        f"native-anidub-refused GET {api(732, t='search')}",
    ]


finish("anidub", routes, sql, lines())
