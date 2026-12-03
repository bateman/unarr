"""Toloka.to (Toloka.cs): pages written from TolokaParser's selectors, the
login form of DoLogin and its error message."""
import sys

sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "toloka.to"
COOKIE = {"toloka_sid": "mock-toloka"}


def page(body, logged_in=True):
    user = '<a href="login.php?logout=true&amp;sid=x">Вихід [ fixture ]</a>' if logged_in else '<a href="login.php">Вхід</a>'
    return f"""<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>Toloka</title></head>
<body><div class="mainmenu">{user}</div>
{body}
</body></html>
"""


def row(forum, forum_name, topic, title, size, grabs, seeds, leech, added, download=True, medal=None):
    dl = f'<a href="download.php?id={topic + 100000}" class="genmed">Завантажити</a>' if download else '<span>На перевірці</span>'
    img = f'<img src="images/{medal}.gif" alt="">' if medal else ""
    return f"""<tr class="prow1">
<td class="row1"><img src="images/folder.gif" alt=""></td>
<td class="row1"><a class="gen" href="tracker.php?f={forum}">{forum_name}</a></td>
<td class="row1"><a class="topictitle genmed" href="t{topic}"><b>{title}</b></a>{img}</td>
<td class="row1"><a class="genmed" href="u1">uploader</a></td>
<td class="row1">100%</td>
<td class="row1">{dl}</td>
<td class="row1">{size}</td>
<td class="row1">5</td>
<td class="row1">{grabs}</td>
<td class="row1"><b>{seeds}</b></td>
<td class="row1"><b> {leech} </b></td>
<td class="row1">10</td>
<td class="row1"> {added} </td>
</tr>"""


def results(rows):
    return page(f"""<table class="forumline" width="100%">
<tr><th>Ф</th><th>Тема</th></tr>
{chr(10).join(rows)}
</table>""")


ROWS = {
    "tv": row(124, "|-Телесеріали", 701001,
              "Пітт (Сезон 1, серії 1-2 з 15) / The Pitt (Season 1, episodes 1-2) (2025) WEB-DLRip 1080p Ukr/Eng",
              "4.2 GB", 300, 41, 3, "2026-11-30", medal="gold"),
    "movie": row(42, "|-Художні фільми", 701002,
                 "Алея жахіть / Nightmare Alley (2021) BDRip 1080p H.265 [Ukr/Eng] [Sub Eng]",
                 "12.5 GB", 120, 17, 2, "2026-11-29", medal="silver"),
    "book": row(177, "|-Українська художня література (після 1991 р.)", 701003,
                "Сергій Жадан - Інтернат (2017) [PDF]", "3.1 MB", 9, 4, 0, "2026-11-28", medal="bronze"),
    "pending": row(124, "|-Телесеріали", 701004, "На перевірці (2026)", "1.0 GB", 0, 0, 0, "2026-11-27", download=False),
}

routes = [
    {"host": HOST, "method": "POST", "path": "/login.php", "form": {"username": "fixture", "password": "fixture", "autologin": "on", "ssl": "on", "redirect": "", "login": "Вхід"},
     "status": 302, "location": "/index.php", "setCookies": ["toloka_sid=mock-toloka; path=/"]},
    {"host": HOST, "method": "POST", "path": "/login.php", "file": write("toloka/login-failed.html", page(
        '<table class="forumline"><tr><td><table><tr><td><span class="gen">Ви ввели невірне/неактивне ім’я користувача або невірний пароль<br><br>Натисніть тут</span></td></tr></table></td></tr></table>',
        logged_in=False))},
    {"host": HOST, "path": "/index.php", "cookies": COOKIE, "file": write("toloka/index.html", page("<p>Форум</p>"))},
    {"host": HOST, "path": "/tracker.php", "query": {"nm": "Nightmare Alley"}, "cookies": COOKIE, "file": write("toloka/search.html", results([ROWS["movie"]]))},
    {"host": HOST, "path": "/tracker.php", "query": {"nm": "The Pitt Сезон 1"}, "cookies": COOKIE, "file": write("toloka/tv.html", results([ROWS["tv"], ROWS["pending"]]))},
    {"host": HOST, "path": "/tracker.php", "query": {"nm": "nomatch"}, "cookies": COOKIE, "file": write("toloka/empty.html", results([]))},
    {"host": HOST, "path": "/tracker.php", "cookies": COOKIE, "file": write("toloka/tracker.html", results([ROWS["tv"], ROWS["movie"], ROWS["book"], ROWS["pending"]]))},
    {"host": HOST, "path": "/tracker.php", "file": write("toloka/guest.html", page("<p>Гість</p>", logged_in=False))},
    {"host": HOST, "path": "/download.php", "cookies": COOKIE, "torrent": True},
]

sql = [
    indexer_sql(711, "Toloka", "Toloka", "TolokaSettings",
                {"username": "fixture", "password": "fixture", "freeleechOnly": False, "stripCyrillicLetters": True}),
    indexer_sql(712, "Toloka Cyrillic", "Toloka", "TolokaSettings",
                {"username": "fixture", "password": "fixture", "freeleechOnly": True, "stripCyrillicLetters": False}),
    indexer_sql(713, "Toloka Wrong", "Toloka", "TolokaSettings",
                {"username": "fixture", "password": "wrong"}),
]

lines = [
    f"native-toloka-caps GET {api(711, t='caps')}",
    f"native-toloka-rss GET {api(711, t='search')}",
    f"native-toloka-search GET {api(711, t='search', q='Nightmare Alley')}",
    f"native-toloka-tv GET {api(711, t='tvsearch', cat='5000', q='The Pitt', season=1, ep=2)}",
    f"native-toloka-book GET {api(711, t='book', q='nomatch')}",
    f"native-toloka-download GET {dl(711, 'https://toloka.to/download.php?id=801001', 'The Pitt')}",
    f"native-toloka-cyrillic-rss GET {api(712, t='search')}",
    f"native-toloka-wrong-rss GET {api(713, t='search')}",
    "native-search-toloka GET /api/v1/search?query=Nightmare&type=search&indexerIds=711&indexerIds=712&limit=100&offset=0",
]

finish("toloka", routes, sql, lines)
