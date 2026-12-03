"""RuTracker.org (RuTracker.cs): pages written from RuTrackerParser's
selectors, in windows-1251 as the site serves them; the login form of
DoLogin; a topic page with its magnet for UseMagnetLinks."""
import sys

sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "rutracker.org"
COOKIE = {"bb_session": "0-4242-mock-rutracker"}
CT = "text/html; charset=windows-1251"


def page(body, logged_in=True):
    user = '<a id="logged-in-username" href="profile.php?mode=viewprofile&amp;u=4242">fixture</a>' if logged_in else '<a href="login.php">Вход</a>'
    html = f"""<!DOCTYPE html>
<html><head><meta charset="windows-1251"><title>rutracker.org</title></head>
<body><div id="page_header">{user}</div>
{body}
</body></html>
"""
    return html.encode("cp1251")


def row(forum, forum_name, topic, title, size, seeds, leech, grabs, added, dl=True, seed_cell=None):
    size_text = f"{size / 1073741824:.2f}&nbsp;GB"
    dl_link = f'<a class="small tr-dl dl-stub" href="dl.php?t={topic}">{size_text} &#8595;</a>' if dl else size_text
    seeds_cell = seed_cell or f'<b class="seedmed">{seeds}</b>'
    return f"""<tr class="tCenter hl-tr" data-topic_id="{topic}">
<td class="row1 t-ico"><img src="https://static.rutracker.cc/templates/v1/images/icon_minipost.gif" alt=""></td>
<td class="row1 t-ico" title="проверено"><span class="tor-icon tor-approved">&radic;</span></td>
<td class="row1 f-name-col"><div class="f-name"><a class="gen f ts-text" href="tracker.php?f={forum}">{forum_name}</a></div></td>
<td class="row4 med tLeft t-title-col tt"><div class="wbr t-title"><a data-topic_id="{topic}" class="med tLink tt-text ts-text hl-tags bold" href="viewtopic.php?t={topic}">{title}</a></div><div class="wbr t-tags"></div></td>
<td class="row1 u-name-col"><div class="wbr u-name"><a class="med ts-text" href="tracker.php?pid=1">uploader</a></div></td>
<td class="row4 small nowrap tor-size" data-ts_text="{size}">{dl_link}</td>
<td class="row4 nowrap" data-ts_text="{seeds}">{seeds_cell}</td>
<td class="row4 leechmed bold" title="Личи">{leech}</td>
<td class="row4 small number-format">{grabs}</td>
<td class="row4 small nowrap" style="padding: 1px 3px 2px;" data-ts_text="{added}"><p>1-Дек-26</p></td>
</tr>"""


def results(rows):
    return page(f"""<table class="forumline tablesorter" id="tor-tbl"><thead><tr><th>x</th></tr></thead>
<tbody>
{chr(10).join(rows)}
</tbody></table>""")


ROWS = {
    "tv": row(2366, "Зарубежные сериалы (HD Video)", 6501001,
              "Питт / The Pitt / Сезон: 1 / Серии: 1-2 из 15 (Джон Уэллс) [2025, США, драма, WEB-DLRip 1080p] MVO (HDrezka Studio) + Original + Sub (Rus, Eng)",
              4294967296, 120, 15, 1500, 1796061600),
    "anime": row(921, "Мультсериалы", 6501002,
                 "[2024, Япония] Фрирен / Sousou no Frieren [ТВ-1] [28 из 28] [JAP+Sub] [HDTVRip]",
                 9663676416, 40, 3, 420, 1795975200),
    "movie": row(313, "|- Зарубежное кино (HD Video)", 6501003,
                 "Аллея кошмаров / Nightmare Alley (Гильермо дель Торо / Guillermo del Toro) [2021, США, триллер, Blu-ray Disc 2160p, 4K] Dub + Original",
                 64424509440, 25, 1, 300, 1795888800),
    "music": row(409, "Классическая и современная академическая музыка", 6501004,
                 "(Classical) Bach - Goldberg Variations (Glenn Gould) - 1981, FLAC (tracks+.cue), lossless",
                 524288000, 0, 0, 77, 1795802400, seed_cell="<span>5 дн</span>"),
    "pending": row(22, "Наше кино", 6501005, "Без ссылки на скачивание", 1048576, 1, 0, 0, 1795716000, dl=False),
}

rss = results([ROWS["tv"], ROWS["anime"], ROWS["movie"], ROWS["music"], ROWS["pending"]])
search = results([ROWS["movie"]])
tv = results([ROWS["tv"]])

routes = [
    # DoLogin: the form, then index.php after the redirect.
    {"host": HOST, "method": "POST", "path": "/forum/login.php", "form": {"login_username": "fixture", "login_password": "fixture", "login": "Login", "redirect": "index.php"},
     "status": 302, "location": "/forum/index.php", "setCookies": ["bb_session=0-4242-mock-rutracker; path=/forum/; HttpOnly"]},
    {"host": HOST, "method": "POST", "path": "/forum/login.php", "file": write("rutracker/login-failed.html",
        page('<h4 class="warnColor1 tCenter mrg_16">\n  неверный пароль\n</h4>', logged_in=False)), "contentType": CT},
    {"host": HOST, "path": "/forum/index.php", "cookies": COOKIE, "file": write("rutracker/index.html", page("<p>Форум</p>")), "contentType": CT},
    {"host": HOST, "path": "/forum/tracker.php", "query": {"nm": "Nightmare%Alley"}, "cookies": COOKIE, "file": write("rutracker/search.html", search), "contentType": CT},
    {"host": HOST, "path": "/forum/tracker.php", "query": {"nm": "The%Pitt ТВ | Сезон: 1"}, "cookies": COOKIE, "file": write("rutracker/tv.html", tv), "contentType": CT},
    {"host": HOST, "path": "/forum/tracker.php", "query": {"nm": "nomatch"}, "cookies": COOKIE, "file": write("rutracker/empty.html", results([])), "contentType": CT},
    {"host": HOST, "path": "/forum/tracker.php", "cookies": COOKIE, "file": write("rutracker/tracker.html", rss), "contentType": CT},
    {"host": HOST, "path": "/forum/tracker.php", "file": write("rutracker/guest.html", page("<p>Гость</p>", logged_in=False)), "contentType": CT},
    {"host": HOST, "path": "/forum/dl.php", "cookies": COOKIE, "torrent": True},
    {"host": HOST, "path": "/forum/viewtopic.php", "query": {"t": "6501003"}, "cookies": COOKIE, "file": write("rutracker/topic.html", page(
        '<table class="attach bordered med"><tr><td><a href="magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567&amp;tr=http%3A%2F%2Fbt.t-ru.org%2Fann" class="med magnet-link" data-topic_id="6501003">magnet</a></td></tr></table>')), "contentType": CT},
]

sql = [
    indexer_sql(701, "RuTracker", "RuTracker", "RuTrackerSettings",
                {"username": "fixture", "password": "fixture", "russianLetters": False, "useMagnetLinks": False,
                 "addRussianToTitle": False, "moveFirstTagsToEndOfReleaseTitle": False, "moveAllTagsToEndOfReleaseTitle": False}),
    indexer_sql(702, "RuTracker Magnets", "RuTracker", "RuTrackerSettings",
                {"username": "fixture", "password": "fixture", "russianLetters": True, "useMagnetLinks": True,
                 "addRussianToTitle": True, "moveFirstTagsToEndOfReleaseTitle": True, "moveAllTagsToEndOfReleaseTitle": False}),
    indexer_sql(703, "RuTracker Tags", "RuTracker", "RuTrackerSettings",
                {"baseUrl": "https://rutracker.org/", "username": "fixture", "password": "fixture", "russianLetters": True,
                 "useMagnetLinks": False, "addRussianToTitle": False, "moveFirstTagsToEndOfReleaseTitle": False,
                 "moveAllTagsToEndOfReleaseTitle": True}),
    indexer_sql(704, "RuTracker Wrong", "RuTracker", "RuTrackerSettings",
                {"username": "fixture", "password": "wrong"}),
]

lines = [
    f"native-rutracker-caps GET {api(701, t='caps')}",
    f"native-rutracker-rss GET {api(701, t='search')}",
    f"native-rutracker-search GET {api(701, t='search', q='Nightmare Alley')}",
    f"native-rutracker-tv GET {api(701, t='tvsearch', cat='5000,5040', q='The Pitt', season=1, ep=2)}",
    f"native-rutracker-movie GET {api(701, t='movie', cat='2000', q='Nightmare Alley')}",
    f"native-rutracker-nomatch GET {api(701, t='search', q='nomatch')}",
    f"native-rutracker-download GET {dl(701, 'https://rutracker.org/forum/dl.php?t=6501001', 'The Pitt')}",
    f"native-rutracker-magnets-rss GET {api(702, t='search')}",
    f"native-rutracker-magnets-download GET {dl(702, 'https://rutracker.org/forum/viewtopic.php?t=6501003', 'Nightmare Alley')}",
    f"native-rutracker-tags-rss GET {api(703, t='search')}",
    f"native-rutracker-wrong-rss GET {api(704, t='search')}",
    "native-search-rutracker GET /api/v1/search?query=Nightmare&type=search&indexerIds=701&indexerIds=702&limit=100&offset=0",
]

finish("rutracker", routes, sql, lines)
