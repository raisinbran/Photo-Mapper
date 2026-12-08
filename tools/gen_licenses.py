#!/usr/bin/env python3
"""Writes THIRD_PARTY_LICENSES.txt: the licence and notice files of every dependency in the lockfiles.

Rust sources come from `cargo metadata --locked` (run `cargo fetch --locked` first so every
platform's packages are present); npm sources from node_modules (run `npm ci` first). Identical
texts are written once, followed by the packages that carry them. Every package in the lockfiles
is included, because shipped status is not known until the built package is inspected. Packages with no, empty or unreadable licence files, and any text altered by redaction, are
listed at the end, so the file is explicitly a partial collection.

The result is a partial, redacted REVIEW copy, not a distribution notice. Any email-like string in
the text is replaced with "[email omitted]" because the repository's privacy gate rejects emails,
and the affected packages are listed in the file. Packages whose source ships no licence file get the upstream
repository's licence text from tools/notices (recorded in sources.json with repository and commit).

    python3 tools/gen_licenses.py          # rewrite the file
    python3 tools/gen_licenses.py --check  # exit 1 if the file is out of date
"""

import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTICES = ROOT / "tools" / "notices"
OUT = ROOT / "THIRD_PARTY_LICENSES.txt"
EMAIL = re.compile(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+")
WANTED = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-_.].*)?$", re.I)


def read_notice(path):
    """(text, lossy) for a licence file; raises OSError if it cannot be read."""
    data = Path(path).read_bytes()
    try:
        return data.decode("utf-8").strip(), False
    except UnicodeDecodeError:
        return data.decode("utf-8", errors="replace").strip(), True


def rust_sources(meta):
    """(label, directory, explicit licence paths from the manifest's `license-file`)."""
    return [
        (f"{p['name']} {p['version']}", Path(p["manifest_path"]).parent, [p["license_file"]] if p.get("license_file") else [])
        for p in meta["packages"]
        if p["source"] is not None
    ]


def npm_sources(lock, root):
    return [
        (f"{path.rsplit('node_modules/', 1)[-1]} {info.get('version', '?')}", root / path, [])
        for path, info in lock["packages"].items()
        if path
    ]


def npm_runtime_labels(lock):
    """Labels of the lockfile's npm packages that are not marked dev-only."""
    return {
        f"{path.rsplit('node_modules/', 1)[-1]} {info.get('version', '?')}"
        for path, info in lock["packages"].items()
        if path and not info.get("dev")
    }


def bundled_npm_names(outdir):
    """Package names found under node_modules in the source maps of a frontend build."""
    names = set()
    for f in Path(outdir).rglob("*.map"):
        for src in json.loads(f.read_text(encoding="utf-8")).get("sources", []):
            found = re.findall(r"node_modules/((?:@[^/]+/)?[^/]+)", src)
            if found:
                names.add(found[-1])
    return names


def frontend_build_names():
    """Runs the project's pinned Vite (node_modules/vite, via the Node executable, so no `npx` shim,
    shell or download is involved) with source maps and returns the packages the build bundled. This
    is evidence for dev-marked packages such as Svelte that end up in the bundle. Needs `npm ci`.
    Raises RuntimeError if the build fails or yields no usable mapping evidence."""
    node = shutil.which("node")
    vite = ROOT / "node_modules" / "vite" / "bin" / "vite.js"
    if not node or not vite.is_file():
        raise RuntimeError("frontend build evidence needs Node on PATH and `npm ci` (node_modules/vite) first")
    with tempfile.TemporaryDirectory() as out:
        run = subprocess.run(
            [node, str(vite), "build", "--sourcemap", "--outDir", out, "--emptyOutDir"],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
        )
        if run.returncode != 0:
            raise RuntimeError("frontend build failed:\n" + run.stderr[-2000:])
        names = bundled_npm_names(out)
    if not names:
        raise RuntimeError("frontend build produced no source maps naming node_modules packages")
    return names


def platform_npm(npm, lock, bundled):
    """npm sources for a platform set: everything not dev-only, plus dev-marked packages (by name) that
    the frontend build bundled, such as Svelte's runtime."""
    runtime = npm_runtime_labels(lock)
    return [n for n in npm if n[0] in runtime or n[0].rsplit(" ", 1)[0] in bundled]


def collect(sources):
    """Returns (texts, report). `texts` maps each distinct text to its packages. `report` lists,
    by label: `unavailable` (source directory not present here), `no_file` (directory present, no
    licence file), `empty` (only empty files), `unreadable` (a read failed), `redacted` (an email
    was replaced) and `lossy` (invalid UTF-8 was replaced)."""
    texts = {}
    report = {k: set() for k in ("unavailable", "no_file", "empty", "unreadable", "redacted", "lossy")}
    for label, directory, explicit in sources:
        directory = Path(directory)
        if not directory.is_dir():
            report["unavailable"].add(label)
            continue
        names = {f.name for f in directory.iterdir() if f.is_file() and WANTED.match(f.name)}
        names |= {e for e in explicit if (directory / e).is_file()}
        if not names:
            report["no_file"].add(label)
            continue
        usable = False
        for e in explicit:
            if not (directory / e).is_file():
                report["unreadable"].add(label)  # the manifest names a licence file that is not there
        for name in sorted(names):
            try:
                text, lossy = read_notice(directory / name)
            except OSError:
                report["unreadable"].add(label)
                continue
            if not text:
                continue
            usable = True
            if lossy:
                report["lossy"].add(label)
            redacted = EMAIL.sub("[email omitted]", text)
            if redacted != text:
                report["redacted"].add(label)
            texts.setdefault(redacted, set()).add(label)
        if not usable and label not in report["unreadable"]:
            report["empty"].add(label)
    return texts, {k: sorted(v) for k, v in report.items()}


def apply_supplements(texts, report, config, directory, ecosystems):
    """Fills in packages whose published source has no licence file from the committed texts in
    tools/notices (sources.json records where each came from). A package is matched on ecosystem,
    name AND exact locked version, so an upgrade stays unresolved until the text is re-checked;
    empty texts are ignored. A matched package leaves `no_file` and is listed under `supplemental`
    (the upstream repository's notice) or `generic` (a standard licence text that is not the
    package's own notice)."""
    entries = config["entries"]
    known = {(p["ecosystem"], p["name"], p["version"]): p["entry"] for p in config["packages"]}
    report["supplemental"], report["generic"] = [], []
    for label in list(report["no_file"]):
        name, version = label.rsplit(" ", 1)
        key = known.get((ecosystems.get(label), name, version))
        if key is None:
            continue
        text = (Path(directory) / entries[key]["file"]).read_text(encoding="utf-8").strip()
        if not text:
            continue
        texts.setdefault(text, set()).add(label)
        report["no_file"].remove(label)
        report["generic" if entries[key].get("kind") == "generic" else "supplemental"].append(label)
        if "[email omitted]" in text:
            report["redacted"].append(label)
    for k in ("supplemental", "generic", "redacted"):
        report[k] = sorted(set(report[k]))
    return texts, report


SECTIONS = (
    ("unavailable", "Source not available on the machine that generated this file"),
    ("no_file", "Source present but contains no licence or notice file (SPDX licence is in the inventory)"),
    ("empty", "Only empty licence or notice files"),
    ("unreadable", "A licence or notice file could not be read"),
    ("lossy", "Text contained invalid UTF-8 and characters were replaced"),
    ("supplemental", "Licence text copied from the upstream repository (tools/notices/sources.json), not from the package"),
    ("generic", "Standard licence text, not the package's own notice (tools/notices/sources.json)"),
    ("redacted", "Email addresses in the text were replaced with [email omitted]"),
)


PLATFORMS = {
    "macos": "aarch64-apple-darwin",
    "windows": "x86_64-pc-windows-msvc",
    "linux": "x86_64-unknown-linux-gnu",
}
TREE_LINE = re.compile(r"^(\S+) v(\S+)")


def platform_labels(platform):
    """Labels ("name version") of the Rust crates in the platform's normal dependency tree (no build
    or dev dependencies; proc-macro crates are listed because they are in that tree)."""
    out = subprocess.run(
        ["cargo", "tree", "--locked", "-e", "normal", "--target", PLATFORMS[platform], "--prefix", "none"],
        cwd=ROOT / "src-tauri", capture_output=True, text=True, encoding="utf-8", check=True,
    ).stdout
    return {f"{m[1]} {m[2]}" for m in map(TREE_LINE.match, out.splitlines()) if m}


def optional_npm_labels(lock):
    """Labels of lockfile packages marked optional (platform-specific binaries that npm installs only
    where they apply, so their source is legitimately absent on other platforms)."""
    return {
        f"{path.rsplit('node_modules/', 1)[-1]} {info.get('version', '?')}"
        for path, info in lock["packages"].items()
        if path and info.get("optional")
    }


def require_sources(report, lock):
    """Fails closed when a required package's source is missing: every Rust crate, and every npm
    package that is not an optional platform binary. Run `cargo fetch --locked` and `npm ci` first."""
    missing = sorted(set(report.get("unavailable", ())) - optional_npm_labels(lock))
    if missing:
        raise RuntimeError(
            f"{len(missing)} required package source(s) missing; run `cargo fetch --locked` and `npm ci`: "
            + ", ".join(missing[:10]) + (" ..." if len(missing) > 10 else "")
        )


def render(texts, report, platform=None):
    if platform:
        head = [
            f"Third-party licences and notices: CANDIDATE SET FOR {platform.upper()} ({PLATFORMS[platform]})",
            "",
            "Generated by `tools/gen_licenses.py --platform` from the lockfiles; do not edit by hand.",
            "Contains the Rust crates in the target's normal dependency tree (no build or dev dependencies)",
            "and the npm packages that the lockfile does not mark dev-only or that a frontend build with",
            "source maps bundled (every version of such a name). It has NOT been checked against the built",
            "binary or bundle, so it may omit or over-include packages. The texts are redacted and partly",
            "supplemented (see the sections at the end), so it is NOT a complete, unmodified notice set.",
        ]
    else:
        head = [
            "Third-party licences and notices: PARTIAL, REDACTED REVIEW COPY",
            "",
            "Generated by tools/gen_licenses.py from the Rust and npm lockfiles; do not edit by hand.",
            "This is NOT a distribution notice. It is a conservative collection of the licence and notice",
            "files found in the dependencies' sources, for review. It is incomplete: the sections at the end",
            "list packages whose obligations are unresolved. Email addresses were replaced, and any other",
            "change is listed at the end, so these are not unmodified upstream texts. A",
            "complete, unmodified notice set is still an outstanding packaging requirement;",
            "`--platform` writes an unverified candidate subset for one platform.",
        ]
    out = head + ["Each text below is followed by the packages that carry it.", ""]
    for text, pkgs in sorted(texts.items(), key=lambda kv: (-len(kv[1]), min(kv[1]))):
        out += ["=" * 78, text, "", "Packages: " + ", ".join(sorted(pkgs)), ""]
    for key, title in SECTIONS:
        out += ["=" * 78, f"{title} ({len(report.get(key, []))}):", ", ".join(report.get(key, [])) or "none", ""]
    out += ["=" * 78, (NOTICES / "additional-notices.txt").read_text(encoding="utf-8")]
    return "\n".join(out)


def build(platform=None):
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1"],
            cwd=ROOT / "src-tauri", capture_output=True, text=True, encoding="utf-8", check=True,
        ).stdout
    )
    lock = json.loads((ROOT / "package-lock.json").read_text(encoding="utf-8"))
    rust, npm = rust_sources(meta), npm_sources(lock, ROOT)
    if platform:
        wanted = platform_labels(platform)
        rust = [r for r in rust if r[0] in wanted]
        npm = platform_npm(npm, lock, frontend_build_names())
    texts, report = collect(rust + npm)
    require_sources(report, lock)
    ecosystems = {s[0]: "npm" for s in npm}
    ecosystems.update({s[0]: "cargo" for s in rust})
    config = json.loads((NOTICES / "sources.json").read_text(encoding="utf-8"))
    texts, report = apply_supplements(texts, report, config, NOTICES, ecosystems)
    return render(texts, report, platform)


def main():
    platform = sys.argv[sys.argv.index("--platform") + 1] if "--platform" in sys.argv else None
    if platform:
        if platform not in PLATFORMS or "--out" not in sys.argv:
            print("usage: gen_licenses.py --platform {macos,windows,linux} --out FILE")
            return 2
        dest = Path(sys.argv[sys.argv.index("--out") + 1])
        dest.write_bytes(build(platform).encode("utf-8"))
        print(f"wrote {dest}")
        return 0
    if sys.platform != "linux":
        # npm installs different optional platform packages elsewhere, so the full file differs per OS;
        # the committed file is the Linux one and CI checks it there.
        print("the full notice file is generated and checked on Linux x64 only (npm installs other optional packages elsewhere)")
        return 2
    text = build()
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_bytes() != text.encode("utf-8"):
            print(f"{OUT.name} is out of date; run python3 tools/gen_licenses.py")
            return 1
        return 0
    OUT.write_bytes(text.encode("utf-8"))  # bytes: some upstream texts contain CR, which text mode would alter
    print(f"wrote {OUT.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
