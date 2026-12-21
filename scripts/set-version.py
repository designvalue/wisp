#!/usr/bin/env python3
"""Stamps a build's version, for the release workflow (not committed).

    python3 scripts/set-version.py auto        # MAJOR.MINOR from package.json, PATCH = commits on this branch
    python3 scripts/set-version.py 0.9.3       # an explicit version
    python3 scripts/set-version.py 0.9.3 --updater   # also build signed update files

Sets the version in package.json, src-tauri/tauri.conf.json and both
version fields of src-tauri/Cargo.toml (`pnpm test` checks they agree),
the versions of Wisp's own crates in src-tauri/Cargo.lock,
turns `## [Unreleased]` in CHANGELOG.md into `## [<version>] - <today>` so
the app's release notes show this build, and writes the release notes to
release-notes.md. Prints the version.
"""

import datetime
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SEMVER = re.compile(r"^\d+\.\d+\.\d+$")


def auto_version() -> str:
    base = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))["version"]
    major, minor, _ = base.split(".")
    commits = subprocess.check_output(["git", "rev-list", "--count", "HEAD"], cwd=ROOT, text=True).strip()
    return f"{major}.{minor}.{int(commits)}"


def unreleased_notes(changelog: str) -> str:
    m = re.search(r"^## \[Unreleased\][^\n]*\n(.*?)(?=^## \[|\Z)", changelog, re.S | re.M)
    notes = m.group(1).strip() if m else ""
    return notes or "Small fixes and improvements."


def main() -> None:
    args = [a for a in sys.argv[1:] if a != "--updater"]
    updater = "--updater" in sys.argv[1:]
    if len(args) != 1:
        sys.exit(__doc__)
    version = auto_version() if args[0] == "auto" else args[0].lstrip("v")
    if not SEMVER.match(version):
        sys.exit(f"not a version: {version}")

    pkg = ROOT / "package.json"
    data = json.loads(pkg.read_text(encoding="utf-8"))
    data["version"] = version
    pkg.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    conf = ROOT / "src-tauri" / "tauri.conf.json"
    data = json.loads(conf.read_text(encoding="utf-8"))
    data["version"] = version
    if updater:
        # Signed update files need TAURI_SIGNING_PRIVATE_KEY, so only CI makes them.
        data["bundle"]["createUpdaterArtifacts"] = True
    conf.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    cargo = ROOT / "src-tauri" / "Cargo.toml"
    text = cargo.read_text(encoding="utf-8")
    for section in ("[package]", "[workspace.package]"):
        start = text.index(section)
        end = text.find("\n[", start + 1)
        end = len(text) if end < 0 else end
        block = re.sub(r'^version = "[^"]*"', f'version = "{version}"', text[start:end], count=1, flags=re.M)
        text = text[:start] + block + text[end:]
    cargo.write_text(text, encoding="utf-8")

    # Cargo.lock records the version of each of our own crates too (the
    # entries without a `source`). Keep it in step, or every later
    # `cargo ... --locked` (the license check, builds) refuses to run.
    lock = ROOT / "src-tauri" / "Cargo.lock"
    blocks = lock.read_text(encoding="utf-8").split("[[package]]\n")
    for i, block in enumerate(blocks[1:], 1):
        if not re.search(r"^source = ", block, re.M):
            blocks[i] = re.sub(r'^version = "[^"]*"', f'version = "{version}"', block, count=1, flags=re.M)
    lock.write_text("[[package]]\n".join(blocks), encoding="utf-8")

    log = ROOT / "CHANGELOG.md"
    changelog = log.read_text(encoding="utf-8")
    notes = unreleased_notes(changelog)
    today = datetime.date.today().isoformat()
    if re.search(r"^## \[Unreleased\]", changelog, re.M):
        changelog = re.sub(r"^## \[Unreleased\][^\n]*", f"## [{version}] - {today}", changelog, count=1, flags=re.M)
        if notes == "Small fixes and improvements.":
            changelog = changelog.replace(f"## [{version}] - {today}\n", f"## [{version}] - {today}\n\n{notes}\n", 1)
        log.write_text(changelog, encoding="utf-8")
    (ROOT / "release-notes.md").write_text(notes + "\n", encoding="utf-8")
    print(version)


if __name__ == "__main__":
    main()
