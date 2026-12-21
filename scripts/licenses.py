#!/usr/bin/env python3
"""License audit for Wisp (PRD §19, §24.4).

    python3 scripts/licenses.py          # write THIRD_PARTY_NOTICES.md
    python3 scripts/licenses.py --check  # fail on a license outside the policy

Covers every Rust crate the app and its sidecar can link (normal
dependencies of the workspace, all platforms), the production JavaScript
packages, native libraries built from source, and the downloadable models.
License texts come from the packages themselves (cargo registry and
node_modules), so run it after `cargo fetch` and `pnpm install`.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "THIRD_PARTY_NOTICES.md")

# Licenses allowed in what Wisp ships. MPL-2.0 is weak (file-level)
# copyleft: allowed for unmodified dependencies whose source is public, and
# listed in the notices. Anything else fails --check.
PERMISSIVE = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib",
    "Unlicense", "CC0-1.0", "0BSD", "BSL-1.0", "Unicode-3.0", "Unicode-DFS-2016",
    "bzip2-1.0.6", "CDLA-Permissive-2.0", "blessing", "WTFPL",
    "Apache-2.0 WITH LLVM-exception", "MPL-2.0",
}

# Native code compiled into Wisp from source vendored in these crates.
NATIVE = [
    ("whisper.cpp / ggml", "MIT", "https://github.com/ggml-org/whisper.cpp", "speech recognition (Wisp Speech), via whisper-rs"),
    ("llama.cpp / ggml", "MIT", "https://github.com/ggml-org/llama.cpp", "the Wisp AI and Wisp Search engine, via llama-cpp-2"),
    ("sherpa-onnx", "Apache-2.0", "https://github.com/k2-fsa/sherpa-onnx", "voice detection and speaker labels"),
    ("ONNX Runtime", "MIT", "https://github.com/microsoft/onnxruntime", "runs the speaker models, via sherpa-onnx"),
    ("SQLCipher", "BSD-3-Clause", "https://github.com/sqlcipher/sqlcipher", "the encrypted database, via libsqlite3-sys"),
    ("SQLite", "blessing (public domain)", "https://sqlite.org/copyright.html", "the database engine inside SQLCipher"),
    ("sqlite-vec", "MIT OR Apache-2.0", "https://github.com/asg017/sqlite-vec", "search by meaning"),
    ("OpenSSL (Windows and Linux builds only)", "Apache-2.0", "https://github.com/openssl/openssl", "database encryption, via openssl-src"),
]

LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-_.].*)?$", re.I)


def licenses_ok(expr):
    """True if some choice in an SPDX-ish expression is fully allowed."""
    if not expr:
        return False
    e = expr.replace("/", " OR ")
    for alt in re.split(r"\s+OR\s+", e):
        parts = [p.strip(" ()") for p in re.split(r"\s+AND\s+", alt)]
        if all(p in PERMISSIVE or p.replace("(", "").replace(")", "") in PERMISSIVE for p in parts if p):
            return True
    # Expressions like "(MIT OR Apache-2.0) AND Unicode-3.0"
    names = re.findall(r"[A-Za-z0-9.\-]+(?: WITH [A-Za-z0-9.\-]+)?", expr)
    names = [n for n in names if n not in ("OR", "AND")]
    return bool(names) and all(n in PERMISSIVE for n in names)


def rust_packages():
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=os.path.join(ROOT, "src-tauri"), stderr=subprocess.DEVNULL))
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), list(meta["workspace_members"])
    while todo:
        pid = todo.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for d in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):  # normal deps only
                todo.append(d["pkg"])
    members = set(meta["workspace_members"])
    out = []
    for pid in seen - members:
        p = pkgs[pid]
        out.append((p["name"], p["version"], p.get("license") or "", os.path.dirname(p["manifest_path"]),
                    p.get("repository") or ""))
    return sorted(out)


def js_packages():
    # On Windows pnpm is `pnpm.cmd`, which subprocess finds only by its full path.
    pnpm = shutil.which("pnpm") or "pnpm"
    data = json.loads(subprocess.check_output([pnpm, "licenses", "list", "--prod", "--json"], cwd=ROOT))
    out = []
    for lic, pkgs in data.items():
        for p in pkgs:
            for v, path in zip(p.get("versions", []), p.get("paths", [])):
                out.append((p["name"], v, lic, path, p.get("homepage") or ""))
    return sorted(out)


def license_texts(path):
    texts = []
    try:
        names = sorted(os.listdir(path))
    except OSError:
        return texts
    for n in names:
        f = os.path.join(path, n)
        if LICENSE_FILE.match(n) and os.path.isfile(f):
            with open(f, encoding="utf-8", errors="replace") as fh:
                texts.append(fh.read().strip())
    return texts


def models():
    with open(os.path.join(ROOT, "models", "registry.json"), encoding="utf-8") as f:
        reg = json.load(f)
    return reg["models"] if isinstance(reg, dict) else reg


def main():
    check = "--check" in sys.argv
    rust, js = rust_packages(), js_packages()
    bad = [(n, v, l) for n, v, l, _, _ in rust + js if not licenses_ok(l)]
    bad += [(m["id"], "model", m.get("license", "")) for m in models() if not licenses_ok(m.get("license", ""))]
    if bad:
        for b in bad:
            print("license not allowed: %s %s (%s)" % b, file=sys.stderr)
        sys.exit(1)
    if check:
        print("ok: %d Rust crates, %d JavaScript packages, %d models" % (len(rust), len(js), len(models())))
        return

    groups = {}  # text hash -> (text, [packages])
    no_text = []
    for kind, items in (("Rust", rust), ("JavaScript", js)):
        for name, version, lic, path, repo in items:
            texts = license_texts(path)
            label = "%s %s (%s)" % (name, version, lic)
            if not texts:
                no_text.append((label, repo))
                continue
            for t in texts:
                h = hashlib.sha256(t.encode()).hexdigest()
                groups.setdefault(h, (t, []))[1].append(label)

    lines = [
        "# Third-party notices",
        "",
        "Wisp is Apache-2.0. It is built with the open-source software below; each",
        "keeps its own license. Generated by `scripts/licenses.py` — do not edit by hand.",
        "",
        "## Native libraries built into Wisp",
        "",
    ]
    for name, lic, url, what in NATIVE:
        lines.append("- **%s** — %s — %s (%s)" % (name, lic, what, url))
    lines += ["", "## Models (downloaded only when you choose them; not part of the installer)", ""]
    for m in models():
        lines.append("- %s — %s — %s" % (m.get("id"), m.get("license"), m.get("url", "")))
    lines += ["", "## Packages without a license file", "",
              "Their license is the one named; the standard text is at https://spdx.org/licenses/.", ""]
    for label, repo in sorted(set(no_text)):
        lines.append("- %s%s" % (label, " — " + repo if repo else ""))
    lines += ["", "## License texts", ""]
    for text, labels in sorted(groups.values(), key=lambda g: sorted(g[1])[0].lower()):
        lines.append("### " + ", ".join(sorted(set(labels))))
        lines += ["", "```", text.replace("```", "'''"), "```", ""]
    with open(OUT, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print("wrote %s: %d Rust crates, %d JavaScript packages, %d texts, %d without a file"
          % (os.path.relpath(OUT, ROOT), len(rust), len(js), len(groups), len(set(no_text))))


if __name__ == "__main__":
    main()
