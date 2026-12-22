#!/usr/bin/env python3
"""Stamps a build's version, for the release workflow (not committed).

    python3 scripts/set-version.py auto        # MAJOR.MINOR from package.json, PATCH = commits on this branch
    python3 scripts/set-version.py 0.9.3       # an explicit version
    python3 scripts/set-version.py 0.9.3 --updater   # also build signed update files

Sets the version in package.json, src-tauri/tauri.conf.json and both
version fields of src-tauri/Cargo.toml (`pnpm test` checks they agree),
the versions of Wisp's own crates in src-tauri/Cargo.lock,
turns `## [Unreleased]` in CHANGELOG.md into `## [<version>] - <today>` so
the app's release notes show this build, and writes the release notes:
release-notes.md for GitHub (only what changed since the previous v* tag,
one line per change, with download links) and update-notes.md for the
app's "Update available" (the same lines, no links). Prints the version.
"""

import datetime
import json
import os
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


SECTIONS = {"Added": "New", "Changed": "Improved", "Fixed": "Fixed", "Security": "Security", "Removed": "Removed"}


def sections(notes: str) -> dict:
    """`### Heading` → its top-level bullets, each joined onto one line."""
    out, head = {}, None
    for line in notes.splitlines():
        if line.startswith("### "):
            head = line[4:].strip()
            out.setdefault(head, [])
        elif line.startswith("- ") and head:
            out[head].append(line[2:].strip())
        elif line.startswith("  ") and head and out[head]:
            out[head][-1] += " " + line.strip()
    return out


def key(bullet: str) -> str:
    m = re.match(r"\*\*(.+?)\*\*", bullet)
    return (m.group(1) if m else bullet[:80]).strip(" .").lower()


def short(bullet: str) -> str:
    """The bold title (if any) and the first sentence after it."""
    m = re.match(r"(\*\*.+?\*\*)\s*(.*)", bullet)
    title, rest = (m.group(1), m.group(2)) if m else ("", bullet)
    first = re.split(r"(?<!e\.g\.)(?<!i\.e\.)(?<=[.!?])\s+(?=[\w*“\"(])", rest, maxsplit=1)[0]
    gap = "" if not title or first[:1] in ",.;:)" else " "
    return f"{title}{gap}{first}".strip()


def previous_release() -> str | None:
    """The newest v* tag behind HEAD (CI checks out with all tags)."""
    tags = subprocess.run(["git", "tag", "--merged", "HEAD", "--sort=-v:refname", "v*"],
                          cwd=ROOT, text=True, capture_output=True).stdout.split()
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    for tag in tags:
        sha = subprocess.check_output(["git", "rev-list", "-n1", tag], cwd=ROOT, text=True).strip()
        if sha != head:
            return tag
    return None


def release_notes(version: str, notes: str) -> tuple[str, str]:
    """(GitHub release body, short notes for the app's update dialog):
    only what is new since the previous release, one line per change."""
    since = previous_release()
    seen = set()
    if since:
        old = subprocess.run(["git", "show", f"{since}:CHANGELOG.md"], cwd=ROOT, text=True,
                             capture_output=True, encoding="utf-8").stdout
        for bullets in sections(unreleased_notes(old)).values():
            seen.update(key(b) for b in bullets)
    parts = []
    for head, bullets in sections(notes).items():
        new = [short(b) for b in bullets if key(b) not in seen]
        if new:
            parts.append(f"**{SECTIONS.get(head, head)}**\n" + "\n".join(f"- {b}" for b in new))
    changes = "\n\n".join(parts) or "Small fixes and improvements."

    repo = os.environ.get("GITHUB_REPOSITORY", "designvalue/wisp")
    dl = f"https://github.com/{repo}/releases/download/v{version}"
    body = f"""{changes}

### Download

| | |
|---|---|
| **macOS** · Apple silicon | [Wisp_{version}_aarch64.dmg]({dl}/Wisp_{version}_aarch64.dmg) |
| **Windows** | [Installer (.exe)]({dl}/Wisp_{version}_x64-setup.exe) · [.msi]({dl}/Wisp_{version}_x64_en-US.msi) |
| **Linux** | [AppImage]({dl}/Wisp_{version}_amd64.AppImage) · [.deb]({dl}/Wisp_{version}_amd64.deb) · [.rpm]({dl}/Wisp-{version}-1.x86_64.rpm) |

Already using Wisp? It updates itself within a day. On a Mac, open it the first time with right-click → **Open**.

[Full changelog](https://github.com/{repo}/blob/v{version}/CHANGELOG.md){f" · [Changes since {since}](https://github.com/{repo}/compare/{since}...v{version})" if since else ""}
"""
    return body, changes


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
    body, update = release_notes(version, notes)
    (ROOT / "release-notes.md").write_text(body, encoding="utf-8")
    (ROOT / "update-notes.md").write_text(update + "\n", encoding="utf-8")
    print(version)


if __name__ == "__main__":
    main()
