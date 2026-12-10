"""Tests of scripts/compare-originals.py's choice of applications: the
copy of Lidarr's library, the report's columns and versions, the refusal
of an unknown application. Nothing is started; no network. Run with
`make test-scripts` (part of `make check`)."""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

SCRIPTS = Path(__file__).resolve().parent.parent

spec = importlib.util.spec_from_file_location("compare_originals", SCRIPTS / "compare-originals.py")
co = importlib.util.module_from_spec(spec)
spec.loader.exec_module(co)


def run(port: int) -> dict:
    """One side's results, as run_side returns them, flat enough for report()."""
    rows = [{"t": t, "rss": 100 * co.MIB, "anon": 50 * co.MIB, "cpu": t / 100} for t in range(0, 901, 5)]
    tail = [{"t": 1000 + t, "rss": 100 * co.MIB, "anon": 60 * co.MIB, "cpu": 10 + t / 100} for t in range(0, 301, 5)]
    peak = {"rss": 120 * co.MIB, "anon": 70 * co.MIB}
    return {
        "versions": {str(port): "3.1.6.5079"},
        "warmup_cpu": [1.0, 1.0],
        "first": {str(port): 1.0},
        "idle": rows,
        "reads": {"seconds": 1.0, "cpu": 1.0, "peak": peak, "after": tail[0]},
        "latency": {"Lidarr /api/v1/artist": [2.0, 3.0]},
        "tail": tail,
    }


class Apps(unittest.TestCase):
    def test_lidarr_is_staged_alone_at_log_level_info(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = co.stage("real", Path(tmp) / "lib", ("lidarr",))
            self.assertEqual(sorted(p.name for p in root.iterdir()), ["lidarr"])
            self.assertTrue((root / "lidarr/lidarr.db").is_file())
            self.assertIn("<LogLevel>info</LogLevel>", (root / "lidarr/config.xml").read_text())

    def test_a_lidarr_report_names_lidarr_alone(self):
        meta = {"library": "real", "unarr": "abc1234, sha256 0", "lidarr": "3.1.6.5079", "apps": ["lidarr"],
                "first": 300, "idle": 900, "tail": 300, "cap": True, "warmup": 5, "date": "2026-12-10"}
        text = co.report({"originals": [run(co.LIDARR_PORT)], "unarr": [run(co.LIDARR_PORT)]}, meta)
        self.assertIn("; Lidarr 3.1.6.5079; ", text)
        self.assertIn("| | Lidarr | Unarr | Less |", text)
        self.assertIn("| First answer on its port |", text)
        self.assertNotIn("Sonarr", text)

    def test_the_default_report_keeps_sonarr_and_radarr(self):
        meta = {"library": "real", "unarr": "abc1234, sha256 0", "sonarr": "4", "radarr": "7",
                "first": 300, "idle": 900, "tail": 300, "cap": True, "warmup": 5, "date": "2026-12-10"}
        both = run(co.SONARR_PORT)
        both["versions"] = {str(co.SONARR_PORT): "4", str(co.RADARR_PORT): "7"}
        text = co.report({"originals": [both], "unarr": [both]}, meta)
        self.assertIn("; Sonarr 4, Radarr 7; ", text)
        self.assertIn("| | Sonarr + Radarr | Unarr | Less |", text)
        self.assertIn("| First answer on both ports |", text)

    def test_an_unknown_application_is_refused_before_anything_runs(self):
        for apps in ("prowlarr", "", "lidarr,readarr"):
            with self.subTest(apps=apps), \
                    mock.patch.object(sys, "argv", ["compare-originals.py", "--apps", apps]), \
                    mock.patch.object(co, "build") as build, self.assertRaises(SystemExit) as stop:
                co.main()
            self.assertIn("--apps", str(stop.exception))
            build.assert_not_called()

    def test_reads_ask_only_the_applications_measured(self):
        asked = []

        def get(port, path, timeout=600):
            asked.append(port)
            return b"[]"

        with mock.patch.object(co, "get", get):
            lat = co.reads(("lidarr",))
        self.assertEqual(set(asked), {co.LIDARR_PORT})
        self.assertIn("Lidarr /api/v1/history", lat)
        with mock.patch.object(co, "get", get):
            asked.clear()
            co.reads()
        self.assertEqual(set(asked), {co.SONARR_PORT, co.RADARR_PORT})


if __name__ == "__main__":
    unittest.main()
