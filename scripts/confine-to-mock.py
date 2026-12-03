#!/usr/bin/env python3
"""Confine a copy of an original's database to the mock before Unarr imports it.

Settings > General written into the copy's `Config` table: the mock
(`scripts/mock-servarr.py`) as the HTTP proxy, local addresses bypassed, its
certificate accepted. Unarr builds every client with the proxy of its own
settings, which wins over `HTTPS_PROXY` and the like, and the machine may
reach the Internet: without this, an indexer's request from a copy of the
fixture goes to the real host with the fixture's keys.

    scripts/confine-to-mock.py <copy>/prowlarr.db [--port 18989]

`scripts/http-audit.py --app prowlarr` and `scripts/compare-prowlarr.py`
refuse to run against an Unarr whose `config/host` does not show such a
proxy (`check`, below).
"""

from __future__ import annotations

import argparse
import ipaddress
import sqlite3
from pathlib import Path

MOCK_PORT = 18989


def confine(db: Path, port: int = MOCK_PORT) -> None:
    c = sqlite3.connect(db)
    try:
        for key, value in [
            ("proxyenabled", "True"),
            ("proxytype", "Http"),
            ("proxyhostname", "127.0.0.1"),
            ("proxyport", str(port)),
            ("proxybypassfilter", ""),
            ("proxybypasslocaladdresses", "True"),
            ("certificatevalidation", "Disabled"),
        ]:
            c.execute("DELETE FROM Config WHERE Key = ?", (key,))
            c.execute("INSERT INTO Config (Key, Value) VALUES (?, ?)", (key, value))
        c.commit()
    finally:
        c.close()


def loopback(host: str) -> bool:
    if host.lower() == "localhost":
        return True
    try:
        return ipaddress.ip_address(host.strip("[]")).is_loopback
    except ValueError:
        return False


def check(host_config: dict) -> str | None:
    """Why a `config/host` answer is not confined to a mock on this
    machine, or None when it is."""
    if not host_config.get("proxyEnabled"):
        return "its proxy is off (Settings > General)"
    name = str(host_config.get("proxyHostname") or "")
    if not loopback(name):
        return f"its proxy {name!r} is not on this machine"
    return None


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("database", type=Path)
    ap.add_argument("--port", type=int, default=MOCK_PORT)
    a = ap.parse_args()
    confine(a.database, a.port)
    print(f"{a.database}: proxy 127.0.0.1:{a.port}, local addresses bypassed, certificates not validated")


if __name__ == "__main__":
    main()
