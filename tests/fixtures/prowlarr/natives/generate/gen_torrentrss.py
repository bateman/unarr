"""Torrent RSS Feed (milestone 5d): four feeds of made-up hosts, one for
each shape the settings detector finds (EZTV's namespace, the enclosure's
length, the size in the description, no size at all), hand-made from
`TorrentRssSettingsDetector` and the parsers it chooses."""
import sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *


def rss(items, ns=""):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"{ns}>
 <channel>
  <title>Feed</title>
  <link>https://rss.unarr.test/</link>
{''.join(items)} </channel>
</rss>
"""


# EZTV's namespace: sizes, seeds, peers, hash and magnet in torrent:*.
ez_item = lambda n, title, size, seeds, peers, h: f"""  <item>
   <title>{title}</title>
   <category>TV</category>
   <link>https://eztv.unarr.test/ep/{n}/</link>
   <guid>https://eztv.unarr.test/ep/{n}/</guid>
   <pubDate>Mon, 30 Nov 2026 1{n}:00:00 +0000</pubDate>
   <torrent:contentLength>{size}</torrent:contentLength>
   <torrent:infoHash>{h}</torrent:infoHash>
   <torrent:magnetURI><![CDATA[magnet:?xt=urn:btih:{h}&dn={title}]]></torrent:magnetURI>
   <torrent:seeds>{seeds}</torrent:seeds>
   <torrent:peers>{peers}</torrent:peers>
   <torrent:verified>0</torrent:verified>
   <torrent:fileName>{title}.torrent</torrent:fileName>
   <enclosure url="https://eztv.unarr.test/torrents/{n}.torrent" length="{size}" type="application/x-bittorrent" />
  </item>
"""
eztv = rss([
    ez_item(1, "The.Pitt.S01E02.1080p.WEB.H264-SuccessfulCrab", 2147483648, 120, 130, "0123456789ABCDEF0123456789ABCDEF00000001"),
    ez_item(2, "The.Pitt.S01E01.720p.WEB.H264-SuccessfulCrab", 1073741824, 80, 90, "0123456789ABCDEF0123456789ABCDEF00000002"),
], ' xmlns:torrent="http://xmlns.ezrss.it/0.1/"')

# The enclosure's length, seeders and peers in the description.
gen_item = lambda n, title, size, desc: f"""  <item>
   <title>{title}</title>
   <guid isPermaLink="false">gen-{n}</guid>
   <link>https://rss.unarr.test/details/{n}</link>
   <comments>https://rss.unarr.test/details/{n}#comments</comments>
   <pubDate>Sun, 29 Nov 2026 0{n}:00:00 GMT</pubDate>
   <description>{desc}</description>
   <enclosure url="https://rss.unarr.test/download/{n}.torrent" length="{size}" type="application/x-bittorrent" />
  </item>
"""
generic = rss([
    gen_item(1, "Nightmare.Alley.2021.2160p.UHD.BluRay.x265-B0MBARDiERS", 26843545600, "Seeders: 12 Leechers: 3"),
    gen_item(2, "Some.Movie.2026.1080p.WEB-DL", 4294967296, "40 seeders, 2 leechers"),
])

# No enclosure: the link is a magnet, the size and the peers in the description.
desc_item = lambda n, title, size, h: f"""  <item>
   <title>{title}</title>
   <guid>desc-{n}</guid>
   <link>magnet:?xt=urn:btih:{h}&amp;dn={title}</link>
   <pubDate>2026-11-28T0{n}:00:00Z</pubDate>
   <description>Category: Music Size: {size} Peers: 9 Leechers: 2</description>
  </item>
"""
described = rss([
    desc_item(1, "Daft.Punk-Random.Access.Memories-2013-FLAC", "1.37 GB", "abcdef0123456789abcdef0123456789abcdef01"),
    desc_item(2, "Radiohead-OK.Computer-1997-FLAC", "512.5 MiB", "abcdef0123456789abcdef0123456789abcdef02"),
    desc_item(3, "Small.Thing-2026", "2.1 GB", "abcdef0123456789abcdef0123456789abcdef03"),
])

# No size at all: the settings allow it and give a default; a cookie needed.
nosize_item = lambda n, title: f"""  <item>
   <title>{title}</title>
   <guid>nosize-{n}</guid>
   <pubDate>Fri, 27 Nov 2026 10:00:00 +0000</pubDate>
   <enclosure url="https://private.unarr.test/rss/download/{n}.torrent" type="application/x-bittorrent" />
  </item>
"""
nosize = rss([nosize_item(1, "Show.S02E03.1080p.WEB"), nosize_item(2, "Show.S02E04.1080p.WEB")])

routes = [
    {"host": "eztv.unarr.test", "path": "/ezrss.xml", "file": write("torrentrss/ezrss.xml", eztv), "contentType": "application/rss+xml; charset=utf-8"},
    {"host": "eztv.unarr.test", "path": "/torrents/*", "torrent": True},
    {"host": "rss.unarr.test", "path": "/feed.rss", "file": write("torrentrss/generic.xml", generic), "contentType": "application/xml"},
    {"host": "rss.unarr.test", "path": "/described.rss", "file": write("torrentrss/described.xml", described), "contentType": "text/xml"},
    {"host": "rss.unarr.test", "path": "/download/*", "torrent": True},
    {"host": "private.unarr.test", "path": "/rss", "cookies": {"session": "fixture-session"}, "file": write("torrentrss/nosize.xml", nosize), "contentType": "application/rss+xml"},
    {"host": "private.unarr.test", "path": "/rss", "status": 200, "file": write("torrentrss/login.html", "<html><body>Please log in</body></html>\n"), "contentType": "text/html; charset=utf-8"},
    {"host": "private.unarr.test", "path": "/rss/download/*", "cookies": {"session": "fixture-session"}, "torrent": True},
]
sql = [
    indexer_sql(651, "EZTV RSS", "TorrentRssIndexer", "TorrentRssIndexerSettings", {"baseUrl": "https://eztv.unarr.test/ezrss.xml", "allowZeroSize": False}),
    indexer_sql(652, "Generic RSS", "TorrentRssIndexer", "TorrentRssIndexerSettings", {"baseUrl": "https://rss.unarr.test/feed.rss/", "allowZeroSize": False}),
    indexer_sql(653, "Described RSS", "TorrentRssIndexer", "TorrentRssIndexerSettings", {"baseUrl": "https://rss.unarr.test/described.rss", "allowZeroSize": False}),
    indexer_sql(654, "Private RSS", "TorrentRssIndexer", "TorrentRssIndexerSettings", {"baseUrl": "https://private.unarr.test/rss", "cookie": "session=fixture-session", "allowZeroSize": True, "defaultReleaseSize": 512}),
    indexer_sql(655, "Private RSS No Cookie", "TorrentRssIndexer", "TorrentRssIndexerSettings", {"baseUrl": "https://private.unarr.test/rss", "allowZeroSize": True}),
]
lines = [
    f"native-torrentrss-caps GET {api(651, t='caps')}",
    f"native-torrentrss-eztv GET {api(651, t='search')}",
    f"native-torrentrss-eztv-tv GET {api(651, t='tvsearch', cat='5000')}",
    f"native-torrentrss-eztv-search GET {api(651, t='search', q='The Pitt')}",
    f"native-torrentrss-generic GET {api(652, t='search')}",
    f"native-torrentrss-described GET {api(653, t='search')}",
    f"native-torrentrss-private GET {api(654, t='search')}",
    f"native-torrentrss-eztv-download GET {dl(651, 'https://eztv.unarr.test/torrents/1.torrent', 'The Pitt')}",
    f"native-torrentrss-magnet GET {dl(653, 'magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01&dn=Daft.Punk-Random.Access.Memories-2013-FLAC', 'Daft Punk')}",
    f"native-torrentrss-private-download GET {dl(654, 'https://private.unarr.test/rss/download/1.torrent', 'Show')}",
    "native-search-torrentrss GET /api/v1/search?type=search&indexerIds=651&indexerIds=652&indexerIds=653&limit=100&offset=0",
    f"native-torrentrss-html GET {api(655, t='search')}",
]
finish("torrentrss", routes, sql, lines)
