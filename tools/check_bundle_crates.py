#!/usr/bin/env python3
"""Compares the Rust crates visible inside a built binary with the platform's candidate notice set.

Release builds embed the source path of every crate that can panic or log, for example
`registry/src/index.crates.io-<hash>/serde-1.0.228/src/lib.rs`. This tool scans a built executable for
such paths and reports the crates (name and version) that appear in the binary but not in the
candidate set from `tools/gen_licenses.py --platform`, which means the candidate set is missing a
notice. Crates without any embedded path (no panic or log site, or inlined away) cannot be seen this
way, so a clean result is EVIDENCE, not proof, that the set is complete.

    python3 tools/check_bundle_crates.py BINARY --platform macos
    python3 tools/check_bundle_crates.py BINARY --candidate FILE   # a file written by gen_licenses.py

Exit status: 0 nothing missing, 1 crates missing from the candidate set, 2 usage or read error.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gen_licenses as g

# `registry/src/<index dir>/<name>-<version>/` with either path separator.
CRATE_PATH = re.compile(rb"registry[/\\]src[/\\][^/\\\x00]+[/\\]([A-Za-z0-9_][A-Za-z0-9_-]*)-(\d+\.\d+\.\d+[0-9A-Za-z.+-]*)[/\\]")


def crates_in_binary(data):
    """Set of "name version" labels whose registry source paths appear in the bytes."""
    return {f"{m[1].decode()} {m[2].decode()}" for m in CRATE_PATH.finditer(data)}


def labels_in_candidate(text):
    """Labels listed after "Packages:" in a candidate notice file, plus the unresolved sections."""
    labels = set()
    for line in text.splitlines():
        if line.startswith("Packages: "):
            labels.update(x.strip() for x in line[len("Packages: "):].split(", "))
    return labels


def missing(binary_labels, candidate_labels):
    return sorted(binary_labels - candidate_labels)


def main(argv):
    if len(argv) < 2 or ("--platform" not in argv and "--candidate" not in argv):
        print(__doc__)
        return 2
    try:
        data = Path(argv[1]).read_bytes()
        if "--candidate" in argv:
            candidate = Path(argv[argv.index("--candidate") + 1]).read_text(encoding="utf-8")
        else:
            platform = argv[argv.index("--platform") + 1]
            if platform not in g.PLATFORMS:
                print(f"unknown platform {platform}")
                return 2
            candidate = g.build(platform)
    except (OSError, IndexError) as e:
        print(f"cannot read input: {e}")
        return 2
    found = crates_in_binary(data)
    if not found:
        print("no crate source paths found in the binary (stripped or path-trimmed build); no evidence either way")
        return 2
    gap = missing(found, labels_in_candidate(candidate))
    print(f"{len(found)} crates seen in the binary; {len(gap)} missing from the candidate set")
    for label in gap:
        print("  missing:", label)
    return 1 if gap else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
