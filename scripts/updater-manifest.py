#!/usr/bin/env python3
"""Writes latest.json for the Wisp updater from a release's assets.

    python3 scripts/updater-manifest.py v0.8.12 0.8.12 release-notes.md > latest.json

Needs the GitHub CLI (`gh`) with GH_TOKEN and GITHUB_REPOSITORY set. Each
platform's update file must have its `.sig` beside it (made by `tauri build`
with TAURI_SIGNING_PRIVATE_KEY); a platform without one is left out, and no
platform at all is an error.
"""

import datetime
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import urllib.parse

# Updater platform key → suffix of its update file.
PLATFORMS = [
    ("darwin-aarch64", ".app.tar.gz"),
    ("windows-x86_64", "-setup.exe"),
    ("linux-x86_64", ".AppImage"),
]


def gh(*args: str) -> str:
    return subprocess.check_output(["gh", *args], text=True)


def main() -> None:
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    tag, version, notes_file = sys.argv[1:]
    repo = os.environ["GITHUB_REPOSITORY"]
    assets = {a["name"] for a in json.loads(gh("release", "view", tag, "--repo", repo, "--json", "assets"))["assets"]}
    platforms = {}
    with tempfile.TemporaryDirectory() as tmp:
        for key, suffix in PLATFORMS:
            name = next((n for n in sorted(assets) if n.endswith(suffix) and f"{n}.sig" in assets), None)
            if not name:
                print(f"warning: no signed update file for {key}", file=sys.stderr)
                continue
            gh("release", "download", tag, "--repo", repo, "--pattern", f"{name}.sig", "--dir", tmp, "--clobber")
            signature = (pathlib.Path(tmp) / f"{name}.sig").read_text(encoding="utf-8").strip()
            url = f"https://github.com/{repo}/releases/download/{tag}/{urllib.parse.quote(name)}"
            platforms[key] = {"signature": signature, "url": url}
    if not platforms:
        sys.exit("no signed update files in the release")
    manifest = {
        "version": version,
        "notes": pathlib.Path(notes_file).read_text(encoding="utf-8").strip(),
        "pub_date": datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "platforms": platforms,
    }
    print(json.dumps(manifest, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
