#!/usr/bin/env python3
"""Builds dwg2dxf from the pinned GNU LibreDWG release into src-tauri/converter/.

macOS and Linux: needs a C compiler and make. Windows: run inside an MSYS2 MINGW64 shell
(pacman -S make python mingw-w64-x86_64-gcc), or cross-build elsewhere with
--host x86_64-w64-mingw32. The result is linked statically against LibreDWG, so it needs no
library from the build computer. The release source, its licence and this script are copied
beside it, because the GPL requires them to travel with the program.
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from pathlib import Path

VERSION = "0.15"
NAME = f"libredwg-{VERSION}"
URL = f"https://github.com/LibreDWG/libredwg/releases/download/{VERSION}/{NAME}.tar.xz"
SHA256 = "fa24ad4798fcb68ac3432bc6658f037a58d094bde764fa2ca32d86a25266b48d"
OUTPUT = Path(__file__).resolve().parent.parent / "src-tauri" / "converter"
CONFIGURE = [
    "--disable-shared",
    "--enable-static",
    "--disable-bindings",
    "--disable-python",
    "--disable-write",
    "--disable-docs",
    # Without this an installed libiconv is linked in, and its source would have to ship too.
    "am_cv_func_iconv=no",
    # configure insists on pkg-config, which a stock Mac and MSYS2 lack, but uses it only for a
    # library that dwg2dxf does not link.
    "PKG_CONFIG=true",
    "CFLAGS=-O2",
]
SYSTEM_DLLS = {"advapi32.dll", "kernel32.dll", "msvcrt.dll"}


def checked_source(path: Path) -> Path:
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != SHA256:
        sys.exit(f"{path.name} has SHA-256 {digest}, expected {SHA256}")
    return path


def check_imports(exe: Path, host: str | None) -> None:
    """Fails if the program needs a DLL that Windows does not come with."""
    objdump = f"{host}-objdump" if host else "objdump"
    listing = subprocess.run([objdump, "-p", str(exe)], check=True, capture_output=True, text=True)
    needed = {line.split()[-1].lower() for line in listing.stdout.splitlines() if "DLL Name:" in line}
    extra = sorted(d for d in needed if d not in SYSTEM_DLLS and not d.startswith("api-ms-win-"))
    if extra:
        exe.unlink()
        sys.exit(f"{exe.name} needs DLLs that would not ship with it: {', '.join(extra)}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="an already downloaded release .tar.xz")
    parser.add_argument("--host", help="cross-build target, such as x86_64-w64-mingw32")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    args = parser.parse_args()

    windows = os.name == "nt" or sys.platform in ("msys", "cygwin") or "mingw" in (args.host or "")
    exe = "dwg2dxf.exe" if windows else "dwg2dxf"

    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        source = work / f"{NAME}.tar.xz"
        if args.source:
            shutil.copyfile(args.source, source)
        else:
            urllib.request.urlretrieve(URL, source)
        checked_source(source)
        with tarfile.open(source) as archive:
            archive.extractall(work)  # the bytes are the pinned release, checked above
        build = work / "build"
        build.mkdir()

        command = ["sh", f"../{NAME}/configure", *CONFIGURE]
        if args.host:
            command.append(f"--host={args.host}")
        subprocess.run(command, cwd=build, check=True)
        subprocess.run(["make", f"-j{args.jobs}", "-C", "src"], cwd=build, check=True)
        # libtool's own flag, given at link time only (configure cannot use it): no runtime DLLs.
        static = ["LDFLAGS=-all-static"] if windows else []
        subprocess.run(["make", "-C", "programs", exe, *static], cwd=build, check=True)

        OUTPUT.mkdir(parents=True, exist_ok=True)
        for old in OUTPUT.iterdir():
            if old.name != "README.txt":
                old.unlink()
        shutil.copy2(build / "programs" / exe, OUTPUT / exe)
        strip = f"{args.host}-strip" if args.host else "strip"
        subprocess.run([strip, str(OUTPUT / exe)], check=True)
        if windows:
            check_imports(OUTPUT / exe, args.host)
        shutil.copyfile(source, OUTPUT / source.name)
        shutil.copyfile(work / NAME / "COPYING", OUTPUT / "COPYING")
        shutil.copyfile(__file__, OUTPUT / "build_dwg_converter.py")
    print(f"Wrote {OUTPUT / exe}")


if __name__ == "__main__":
    main()
