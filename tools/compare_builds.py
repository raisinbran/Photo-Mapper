"""Compares two builds of the app byte for byte, to show whether a rebuild is reproducible.

    python3 tools/compare_builds.py <first> <second>         compare two files or two folders
    python3 tools/compare_builds.py --hash <path> [<path>...] print size and SHA-256 of each file

A folder is compared file by file by relative path (links are not followed and are reported). For a
file that differs, the report gives both SHA-256 values and sizes and, when the sizes match, how many
bytes differ and the first few differing ranges, so an embedded build stamp shows up as a few small
ranges. Exit status: 0 when everything matches, 1 when anything differs or is missing on one side,
2 for a usage error or a file or folder that cannot be read (never a partial report). Only standard-library modules are used, and
nothing is written.
"""

import hashlib
import os
import sys

CHUNK = 1 << 20
MAX_RANGES = 10


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(CHUNK), b""):
            h.update(block)
    return h.hexdigest()


def diff_ranges(a, b):
    """Differing byte count and up to MAX_RANGES (offset, length) runs, for two same-size files."""
    count = 0
    ranges = []
    start = None
    offset = 0
    with open(a, "rb") as fa, open(b, "rb") as fb:
        while True:
            ba = fa.read(CHUNK)
            bb = fb.read(CHUNK)
            if not ba:
                break
            for i, (x, y) in enumerate(zip(ba, bb)):
                if x != y:
                    count += 1
                    if start is None:
                        start = offset + i
                elif start is not None:
                    if len(ranges) < MAX_RANGES:
                        ranges.append((start, offset + i - start))
                    start = None
            offset += len(ba)
    if start is not None and len(ranges) < MAX_RANGES:
        ranges.append((start, offset - start))
    return count, ranges


def _stop(error):
    """`os.walk` skips a folder it cannot open unless told otherwise; a skipped folder would make
    a partial list look complete, so the walk stops with the error instead (exit 2)."""
    raise error


def files_under(root):
    """Relative paths of the regular files and links under `root`, sorted, with links marked."""
    found = {}
    for dirpath, dirnames, filenames in os.walk(root, onerror=_stop, followlinks=False):
        dirnames.sort()
        for name in dirnames + filenames:
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, root).replace(os.sep, "/")
            if os.path.islink(full):
                found[rel] = "link"
            elif name in filenames and os.path.isfile(full):
                found[rel] = "file"
    return dict(sorted(found.items()))


def compare_files(a, b, label, out):
    """Writes one report line (and its ranges) for two files; True when they are identical."""
    size_a, size_b = os.path.getsize(a), os.path.getsize(b)
    hash_a, hash_b = sha256(a), sha256(b)
    if size_a == size_b and hash_a == hash_b:
        out.append(f"same      {label}  {size_a} bytes  {hash_a}")
        return True
    out.append(f"DIFFERENT {label}")
    out.append(f"    first:  {size_a} bytes  {hash_a}")
    out.append(f"    second: {size_b} bytes  {hash_b}")
    if size_a == size_b:
        count, ranges = diff_ranges(a, b)
        out.append(f"    {count} byte(s) differ in {len(ranges)}{'+' if len(ranges) == MAX_RANGES else ''} range(s)")
        for start, length in ranges:
            out.append(f"    at offset {start} (0x{start:x}), {length} byte(s)")
    else:
        out.append("    sizes differ, so no byte ranges are listed")
    return False


def compare(first, second):
    """Returns (report lines, all identical)."""
    out = []
    if os.path.isfile(first) and os.path.isfile(second):
        same = compare_files(first, second, os.path.basename(first), out)
        return out, same
    if not (os.path.isdir(first) and os.path.isdir(second)):
        raise ValueError("give two files or two folders")
    left, right = files_under(first), files_under(second)
    same = True
    for rel in sorted(set(left) | set(right)):
        if rel not in right:
            out.append(f"ONLY FIRST  {rel}")
            same = False
        elif rel not in left:
            out.append(f"ONLY SECOND {rel}")
            same = False
        elif left[rel] == "link" or right[rel] == "link":
            a, b = os.path.join(first, rel), os.path.join(second, rel)
            if left[rel] == right[rel] == "link" and os.readlink(a) == os.readlink(b):
                out.append(f"same      {rel}  (link)")
            else:
                out.append(f"DIFFERENT {rel}  (link or kind differs)")
                same = False
        elif not compare_files(os.path.join(first, rel), os.path.join(second, rel), rel, out):
            same = False
    return out, same


def hash_paths(paths):
    out = []
    for path in paths:
        if os.path.isfile(path):
            out.append(f"{sha256(path)}  {os.path.getsize(path)}  {path}")
        elif os.path.isdir(path):
            for rel, kind in files_under(path).items():
                full = os.path.join(path, rel)
                if kind == "file":
                    out.append(f"{sha256(full)}  {os.path.getsize(full)}  {path}/{rel}")
                else:
                    out.append(f"(link)  {path}/{rel}")
        else:
            raise ValueError(f"not a file or folder: {path}")
    return out


def main(argv):
    try:
        if len(argv) >= 2 and argv[0] == "--hash":
            print("\n".join(hash_paths(argv[1:])))
            return 0
        if len(argv) != 2:
            print(__doc__.strip(), file=sys.stderr)
            return 2
        lines, same = compare(argv[0], argv[1])
    except (OSError, ValueError) as e:
        print(f"compare_builds: {e}", file=sys.stderr)
        return 2
    print("\n".join(lines))
    print("RESULT: identical" if same else "RESULT: different")
    return 0 if same else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
