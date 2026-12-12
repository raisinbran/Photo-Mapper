#!/usr/bin/env python3
"""Writes src-tauri/src/cad/crs_catalog.tsv from the EPSG registry as shipped with PROJ.

    pip install -r tools/crs-catalog-requirements.txt
    python3 tools/gen_crs_catalog.py > src-tauri/src/cad/crs_catalog.tsv
    python3 tools/gen_crs_catalog.py --check src-tauri/src/cad/crs_catalog.tsv   # reproducible?

The output depends on the exact pyproj, PROJ and EPSG dataset versions, which are written into its
first lines; `--check` stops with a message if they differ, and otherwise regenerates and compares.
No network is used. Systems that need a datum-shift grid are left out, so no grid is read.

Only projected systems whose datum the app can treat as WGS 84 (modern datums that agree with it to
about a metre or two, depending on realization and epoch) are listed, plus a short curated list on
older datums (`HELMERT`) whose published Helmert shift the app applies. Those shifts are NOT from
the EPSG dataset: they are the app's own approximation and are labelled so.

A line is one grid: one projection and unit under one or more datum names. Variants are grouped
only when their projection parameters and ellipsoid are exactly equal; each variant keeps its own
area of use. Fields, tab separated:
`name, unit, west, south, east, north, kind, checks, proj, variants`
`checks` is three points `e,n,lon,lat` separated by `;` (middle and two off-centre points of the
first variant's area), made by PROJ from the first variant's own definition. `variants` is
`code:datum` or `code:datum@west/south/east/north` when the area differs from the line's.
A system with a projection parameter this script does not know is skipped and counted on stderr,
never silently changed. Codes the app defines by hand in cad/crs.rs are skipped.
"""
import sys
import warnings
from collections import Counter

import os

os.environ["PROJ_NETWORK"] = "OFF"  # no grid or registry download during generation

import pyproj
from pyproj import CRS, Transformer
from pyproj.database import get_database_metadata, query_crs_info

warnings.simplefilter("ignore")
pyproj.network.set_network_enabled(False)

# Datum names (the part before " / ") the app treats as WGS 84, with the stated caveat.
EQUAL = {
    "NAD83", "NAD83(HARN)", "NAD83(2011)", "NAD83(CSRS)",
    "ETRS89", "ETRS89-NOR [EUREF89]", "EUREF-FIN", "DGN95", "GDA94", "GDA2020", "NZGD2000",
    "CGCS2000", "JGD2000", "JGD2011", "MAGNA-SIRGAS", "SIRGAS 2000", "SIRGAS 1995", "GR96",
    "TUREF", "Hartebeesthoek94", "RGF93 v1", "RGF93 v2", "RGF93 v2b", "ETRS89-DKTM", "ETRS89-GRL",
    "REGVEN", "SIRGAS-Chile", "SIRGAS-ROU98", "POSGAR 2007", "POSGAR 98", "SWEREF99", "ISN2016",
    "ISN2004", "ISN93", "IRENET95", "Slovenia 1996", "HTRS96", "LKS94", "LKS92", "EST97",
    "CHTRF95", "KOSOVAREF01", "S-JTSK [JTSK03]", "ETRF2000", "Lietuvos", "SRGI2013",
    "DRUKREF 03", "CR05",
}
# Curated systems on older datums: (ellipsoid, towgs84 "x,y,z,rx,ry,rz,s" in the position-vector
# convention). Public definitions that the app applies as one approximate shift; the accurate
# transformation uses a grid the app does not have. Not EPSG data.
HELMERT = {
    27700: ("airy", "446.448,-125.157,542.06,0.15,0.247,0.842,-20.489"),  # British National Grid
    29903: ("mod_airy", "482.5,-130.6,564.6,-1.042,-0.214,-0.631,8.15"),  # Irish Grid (TM75)
    28992: ("bessel", "565.4171,50.3319,465.5524,-0.398957,0.343988,-1.8774,4.0725"),  # RD New
    21781: ("bessel", "674.374,15.056,405.346,0,0,0,0"),  # Swiss LV03
    2056: ("bessel", "674.374,15.056,405.346,0,0,0,0"),  # Swiss LV95
    31466: ("bessel", "598.1,73.7,418.2,0.202,0.045,-2.455,6.7"),  # German Gauss-Krueger zones
    31467: ("bessel", "598.1,73.7,418.2,0.202,0.045,-2.455,6.7"),
    31468: ("bessel", "598.1,73.7,418.2,0.202,0.045,-2.455,6.7"),
    31469: ("bessel", "598.1,73.7,418.2,0.202,0.045,-2.455,6.7"),
}
# Defined by hand in cad/crs.rs.
SKIP = (
    set(range(32601, 32661)) | set(range(32701, 32761)) | set(range(26901, 26924))
    | {2226, 2227, 2228, 2229, 2230, 26942, 26944, 26945, 26946}
    | {26958, 26959, 26960, 2236, 2237, 2238, 2777, 2778, 2779, 2881, 2882, 2883,
       6437, 6438, 6440, 6441, 6442, 6443}
)
UNITS = {"metre": "m", "US survey foot": "usft", "foot": "ft"}
# Projection parameters the app's projection library is known to handle. Any other token skips the
# system (counted on stderr) instead of being dropped.
KNOWN = {"proj", "lat_0", "lon_0", "lat_1", "lat_2", "lat_ts", "k", "k_0", "x_0", "y_0", "zone",
         "south", "ellps", "datum", "a", "b", "rf", "no_defs", "type", "units", "towgs84"}
ELLPS_OF_DATUM = {"NAD83": "GRS80", "WGS84": "WGS84"}


def ellipsoid_key(toks):
    """The ellipsoid a token list names, so groups differ when ellipsoids do."""
    out = []
    for t in toks:
        k, _, v = t[1:].partition("=")
        if k == "datum":
            out.append(f"ellps={ELLPS_OF_DATUM.get(v, v)}")
        elif k in ("ellps", "a", "b", "rf"):
            out.append(f"{k}={v}")
    return tuple(sorted(out))


def points(w, s, e, n):
    return [((w + e) / 2, (s + n) / 2), (w + (e - w) * 0.25, s + (n - s) * 0.25),
            (w + (e - w) * 0.75, s + (n - s) * 0.75)]


def versions() -> list:
    return [f"# pyproj {pyproj.__version__}, PROJ {pyproj.proj_version_str}, "
            f"EPSG dataset {get_database_metadata('EPSG.VERSION')} "
            f"({get_database_metadata('EPSG.DATE')})"]


def generate():
    rows = query_crs_info(auth_name="EPSG", pj_types=["PROJECTED_CRS"], allow_deprecated=False)
    groups, seen, skipped = {}, set(), Counter()
    helmert_dev = {}
    for r in rows:
        code = int(r.code)
        if code in SKIP or code in seen or r.area_of_use is None:
            continue
        seen.add(code)
        datum = r.name.split(" / ")[0]
        helmert = code in HELMERT
        if (datum not in EQUAL and not helmert) or "urban grid" in r.name:
            continue  # urban grids use local ellipsoids that proj4rs does not reproduce
        w, s, e, n = r.area_of_use.bounds
        if not (w < e and s < n):
            skipped["crosses the antimeridian"] += 1
            continue
        crs = CRS.from_epsg(code)
        # Drawings are easting-then-northing whatever order the registry lists (NZTM lists north first).
        if len(crs.axis_info) != 2 or sorted(a.direction for a in crs.axis_info) != ["east", "north"]:
            skipped["axes are not easting and northing"] += 1
            continue
        unit = UNITS.get(crs.axis_info[0].unit_name)
        if unit is None:
            skipped["unit"] += 1
            continue
        p4 = crs.to_proj4()
        toks = [t for t in p4.split() if t.startswith("+")]
        bad = [t for t in toks if t[1:].split("=")[0] not in KNOWN]
        if bad or any(t.startswith("+towgs84") for t in toks) and not helmert:
            skipped["projection parameter " + (bad[0] if bad else "+towgs84")] += 1
            continue
        if "+proj=omerc" in p4:
            skipped["oblique Mercator (proj4rs differs)"] += 1
            continue
        toks = [t for t in toks if t.split("=")[0] not in ("+type", "+units", "+no_defs")]
        if helmert:
            ellps, tw = HELMERT[code]
            toks = [t for t in toks if not t.startswith(("+ellps", "+datum", "+a=", "+b=", "+rf=", "+towgs84"))]
            toks += [f"+ellps={ellps}", f"+towgs84={tw}"]
        proj = " ".join(toks)
        full = f"{proj} +units={ {'m': 'm', 'usft': 'us-ft', 'ft': 'ft'}[unit] } +no_defs"
        own = crs.geodetic_crs
        try:
            fwd = Transformer.from_crs(own, crs, always_xy=True)
            if helmert:
                # PROJ applies the Helmert in the proj string itself (not whichever operation or
                # grid its database prefers); the registry operation is compared below.
                back = Transformer.from_crs(CRS.from_proj4(full), "EPSG:4326", always_xy=True)
                reg = Transformer.from_crs(crs, "EPSG:4326", always_xy=True)
            else:
                back = Transformer.from_crs(crs, own, always_xy=True)
            checks = []
            for lon, lat in points(w, s, e, n):
                x, y = fwd.transform(lon, lat)
                b = back.transform(x, y)
                if not all(abs(v) < 1e12 for v in (x, y, *b)):
                    raise ValueError("out of range")
                checks.append(f"{x:.3f},{y:.3f},{b[0]:.7f},{b[1]:.7f}")
                if helmert:
                    rb = reg.transform(x, y)
                    helmert_dev[code] = max(helmert_dev.get(code, 0),
                                            ((rb[0] - b[0]) ** 2 + (rb[1] - b[1]) ** 2) ** 0.5 * 111_000)
        except Exception:
            skipped["no PROJ check point"] += 1
            continue
        base = r.name.split(" / ", 1)[1] if " / " in r.name else r.name
        key = (base, unit, helmert, tuple(sorted(t for t in toks if t.split("=")[0] not in
                                                ("+datum", "+ellps", "+a", "+b", "+rf"))),
               ellipsoid_key(toks))
        area = (w, s, e, n)
        g = groups.setdefault(key, {"area": area, "unit": unit, "helmert": helmert,
                                    "checks": ";".join(checks), "proj": proj, "variants": []})
        g["variants"].append((code, datum, area))
    out = []
    for (base, unit, _, _, _), g in groups.items():
        var = []
        for code, datum, a in sorted(g["variants"]):
            extra = "" if a == g["area"] else "@" + "/".join(f"{v:.2f}" for v in a)
            var.append(f"{code}:{datum}{extra}")
        w, s, e, n = g["area"]
        out.append((min(c for c, _, _ in g["variants"]), base, g["unit"], f"{w:.2f}", f"{s:.2f}",
                    f"{e:.2f}", f"{n:.2f}", "helmert" if g["helmert"] else "equal", g["checks"],
                    g["proj"], ",".join(var)))
    out.sort()
    lines = versions()
    lines.append("# Derived from the EPSG Geodetic Parameter Dataset as distributed with PROJ; see THIRD_PARTY_NOTICES.md.")
    lines.append("# Generated by tools/gen_crs_catalog.py. Do not edit. Helmert lines are the app's approximation, not EPSG data.")
    lines += ["\t".join(map(str, row[1:])) for row in out]
    for why, n in sorted(skipped.items()):
        print(f"skipped {n}: {why}", file=sys.stderr)
    for code, d in sorted(helmert_dev.items()):
        print(f"Helmert {code}: at most {d:.1f} m from the registry operation in this PROJ install "
              "(diagnostic only; depends on the installed data, not part of the checks)", file=sys.stderr)
    return "\n".join(lines) + "\n"


def main() -> int:
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        have = open(sys.argv[2], encoding="utf-8").readline().strip()
        want = versions()[0]
        if have != want:
            print(f"version mismatch:\n  file:      {have}\n  installed: {want}\n"
                  "Install the pinned versions in tools/crs-catalog-requirements.txt.", file=sys.stderr)
            return 2
        if open(sys.argv[2], encoding="utf-8").read() != generate():
            print("the committed catalog differs from a fresh run", file=sys.stderr)
            return 1
        print("catalog is reproducible")
        return 0
    sys.stdout.write(generate())
    return 0


if __name__ == "__main__":
    sys.exit(main())
