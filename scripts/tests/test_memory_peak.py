"""Tests of scripts/memory-peak.py's scaled fixtures, as the mock answers
them: each indexer host its own releases, the RSS feed and the movie's
searches by id and by title. The mock listens on a free loopback port; no
network. Run with `make test-scripts` (part of `make check`)."""

from __future__ import annotations

import http.client
import importlib.util
import re
import shutil
import sys
import tempfile
import threading
import unittest
import urllib.parse
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent


def load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / file)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


peak = load("memory_peak", "memory-peak.py")
servarr = load("mock_servarr", "mock-servarr.py")
KEY = "0123456789abcdef0123456789abcdef"


class ScaledFixtures(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = Path(tempfile.mkdtemp())
        peak.scaled_fixtures(cls.root / "fixtures", 7, 5, (9788, "tt0384793", "Accepted", 2006),
                             (448176, "The Pitt", 1, 1))
        servarr.Handler.fixtures = cls.root / "fixtures"
        servarr.Handler.logfile = None
        servarr.Handler.record_metadata = False
        servarr.log = lambda msg: None
        cls.server = servarr.Server(("127.0.0.1", 0), servarr.Handler)
        cls.port = cls.server.server_address[1]
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()
        shutil.rmtree(cls.root)

    def items(self, host: str, **query) -> list[str]:
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=5)
        try:
            conn.request("GET", f"http://{host}/api?" + urllib.parse.urlencode({"apikey": KEY, **query}))
            response = conn.getresponse()
            self.assertEqual(response.status, 200)
            body = response.read().decode()
        finally:
            conn.close()
        return re.findall(r"<guid[^>]*>([^<]+)</guid>", body)

    def test_each_host_has_its_own_rss_feed(self):
        geek = self.items("api.nzbgeek.info", t="search", cat="5000")
        rarbg = self.items("therarbg.com", t="search", cat="5000")
        self.assertEqual(len(geek), 7)
        self.assertEqual(len(rarbg), 7)
        self.assertFalse(set(geek) & set(rarbg))

    def test_the_movie_answers_by_id_and_by_title_alike(self):
        by_id = self.items("nzbfinder.ws", t="movie", tmdbid="9788")
        by_title = self.items("nzbfinder.ws", t="search", q="Accepted 2006")
        self.assertEqual(len(by_id), 5)
        self.assertEqual(by_id, by_title)

    def test_the_episode_answers_by_id_and_by_title_alike(self):
        by_id = self.items("nzbfinder.ws", t="tvsearch", tvdbid="448176", season="1", ep="1")
        by_title = self.items("nzbfinder.ws", t="tvsearch", q="The Pitt", season="1", ep="1")
        self.assertEqual(len(by_id), 5)
        self.assertEqual(by_id, by_title)
        self.assertFalse(set(by_id) & set(self.items("nzbfinder.ws", t="movie", tmdbid="9788")))

    def test_other_queries_keep_the_fixtures_answers(self):
        self.assertEqual(self.items("api.nzbgeek.info", t="search", q="something else"), [])


if __name__ == "__main__":
    unittest.main()
