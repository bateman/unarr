"""Libble (milestone 5d): torrents.php's #torrent_table, groups and their
torrents, hand-made from the class's selectors; the login form with its
2FA code; a second indexer whose password the site refuses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

HOST = "libble.me"
BASE = f"https://{HOST}/"


def group(gid, cat, artists, album, year, tags, thumb, torrents):
    links = " &amp; ".join(f'<a href="artist.php?id={i}">{a}</a>' for i, a in artists)
    head = f"{links} - " if artists else ""
    rows = "".join(
        f"""<tr class="group_torrent groupid_{gid} edition_1">
 <td><a href="torrents.php?id={gid}&amp;torrentid={tid}">{label}{f' <strong>{flag}</strong>' if flag else ''}</a> <span>[<a href="torrents.php?action=download&amp;id={tid}&amp;authkey=fixture">DL</a>]</span></td>
 <td>{files}</td>
 <td>{date}</td>
 <td>{size}</td>
 <td>{grabs}</td>
 <td>{seeders}</td>
 <td>{leechers}</td>
</tr>"""
        for tid, label, flag, files, date, size, grabs, seeders, leechers in torrents)
    return f"""<tr class="group">
 <td class="center"></td>
 <td class="center cats_col"><div title="Music" class="tooltip cat_icon cats_{cat}"></div></td>
 <td><img class="thumbnail" title="{thumb}" src="static/t.png" /></td>
 <td class="big_info"><strong>{head}<a href="torrents.php?id={gid}" title="View torrent group">{album}</a> [{year}]</strong><div class="tags">{tags}</div></td>
</tr>{rows}"""


def page(groups):
    return f"""<!DOCTYPE html><html><head><title>Libble</title></head><body>
<div id="userinfo"><a href="logout.php?auth=fixture">Logout</a></div>
<table id="torrent_table">
<tr class="colhead"><td></td><td></td><td></td><td>Name</td></tr>
{"".join(groups)}
</table></body></html>
"""


MEZZANINE = group(77, "music", [(5, "Massive Attack")], "Mezzanine", 1998, "trip.hop, electronic", "https://img.libble.test/m.jpg", [
    (7701, "FLAC / Lossless / CD", "Freeleech!", 12, '<span title="Nov 30 2026, 18:00">2 hours ago</span>', "412.50 MB", 40, 25, 1),
    (7702, "MP3 / 320 / WEB", "Neutral!", 11, '<span title="Nov 29 2026, 09:05">1 day ago</span>', "130.00 MB", 9, 7, 0),
])
MIXTAPE = group(78, "musicvideos", [], "Live at the Royal Albert Hall", 2026, "", "", [
    (7801, "MKV / 1080p / WEB", None, 2, '<span title="Nov 28 2026, 07:30">2 days ago</span>', "4.20 GB", 3, 5, 2),
])
LOGIN = """<!DOCTYPE html><html><body><form id="loginform" method="post"><input name="username" /></form></body></html>
"""
FAILED = """<!DOCTYPE html><html><body><form id="loginform" method="post"><span class="warning"> Your username or password was incorrect. </span><input name="username" /></form></body></html>
"""
cookie = {"session": "mock-libble"}
routes = [
    {"host": HOST, "method": "POST", "path": "/login.php",
     "form": {"username": "fixture", "password": "fixture", "code": "123456", "keeplogged": "1", "login": "Login"},
     "status": 302, "location": "/index.php", "setCookies": ["session=mock-libble; path=/"]},
    {"host": HOST, "method": "POST", "path": "/login.php", "file": write("libble/login-failed.html", FAILED)},
    {"host": HOST, "path": "/index.php", "cookies": cookie, "file": write("libble/index.html", page([]))},
    {"host": HOST, "path": "/torrents.php", "query": {"artistname": "Massive Attack", "groupname": "Mezzanine"}, "cookies": cookie,
     "file": write("libble/music.html", page([MEZZANINE]))},
    {"host": HOST, "path": "/torrents.php", "query": {"action": "download"}, "cookies": cookie, "torrent": True},
    {"host": HOST, "path": "/torrents.php", "cookies": cookie, "file": write("libble/browse.html", page([MEZZANINE, MIXTAPE]))},
    {"host": HOST, "path": "/torrents.php", "file": write("libble/login.html", LOGIN)},
]
sql = [indexer_sql(791, "Libble", "Libble", "LibbleSettings", {"username": "fixture", "password": "fixture", "twoFactorAuthCode": "123456"}),
       indexer_sql(792, "Libble Wrong Password", "Libble", "LibbleSettings", {"username": "fixture", "password": "wrong", "twoFactorAuthCode": ""})]
lines = [
    f"native-libble-caps GET {api(791, t='caps')}",
    f"native-libble-rss GET {api(791, t='search')}",
    f"native-libble-music GET {api(791, t='music', artist='Massive Attack', album='Mezzanine 1998')}",
    f"native-libble-tv GET {api(791, t='tvsearch', q='The Pitt')}",
    f"native-libble-page2 GET {api(791, t='search', offset=50, limit=50)}",
    f"native-libble-download GET {dl(791, BASE + 'torrents.php?action=download&id=7701&authkey=fixture', 'Mezzanine')}",
    f"native-libble-wrong-password GET {api(792, t='search')}",
]
finish("libble", routes, sql, lines)
