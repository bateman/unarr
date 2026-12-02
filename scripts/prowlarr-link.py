#!/usr/bin/env python3
"""Protect a download link as Prowlarr does, for the request lists.

Prowlarr serves `/{id}/download?link=...`, where `link` is the indexer's own
URL encrypted with the `DownloadProtectionKey` of its `Config` table
(`ProtectionService.Protect`: AES-CBC, PKCS#7, the key's UTF-8 bytes, the IV
before the cipher text, Base64) and then Base64url-encoded without padding
(`DownloadMappingService.ConvertToProxyLink`). The original draws a random
IV; this script takes a fixed one, so a request list stays the same from one
recording to the next. Needs the `openssl` command.

    scripts/prowlarr-link.py [--key KEY] URL...
"""

from __future__ import annotations

import argparse
import base64
import subprocess

# The anonymised fixture's key (tests/fixtures/prowlarr/prowlarr.db, Config).
FIXTURE_KEY = "f94597e223cd40ab8f8ab5a9665eb541"
IV = bytes(range(16))


def protect(text: str, key: str = FIXTURE_KEY, iv: bytes = IV) -> str:
    cipher = {16: "-aes-128-cbc", 24: "-aes-192-cbc", 32: "-aes-256-cbc"}[len(key.encode())]
    sealed = subprocess.run(
        ["openssl", "enc", cipher, "-K", key.encode().hex(), "-iv", iv.hex()],
        input=text.encode(),
        capture_output=True,
        check=True,
    ).stdout
    inner = base64.b64encode(iv + sealed)
    return base64.urlsafe_b64encode(inner).decode().rstrip("=")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--key", default=FIXTURE_KEY)
    ap.add_argument("urls", nargs="+")
    args = ap.parse_args()
    for url in args.urls:
        print(protect(url, args.key))


if __name__ == "__main__":
    main()
