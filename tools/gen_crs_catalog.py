#!/usr/bin/env python3
"""Writes src-tauri/src/cad/crs_catalog.tsv from the EPSG registry as shipped with PROJ.

Run by hand when the catalog should change (`pip install pyproj`; no network needed beyond that):

    python3 tools/gen_crs_catalog.py > src-tauri/src/cad/crs_catalog.tsv

Only projected systems whose datum the app can honestly treat as WGS 84 (modern geocentric datums
that agree with it to about a metre or two) are listed, plus a short curated list whose published
Helmert shift is applied. Systems that need a datum-shift grid (NAD27, OSGB36 with OSTN15, ED50,
Pulkovo and similar) are left out: the app has no grids and will not fake them.

One line per grid (the same projection and unit under one or more datum names):
`name, unit, west, south, east, north, kind, check, proj, variants`, tab separated. `name` is the
EPSG name without its datum, `variants` is `code:datum,...`, and `check` is `e,n,lon,lat` for the
middle of the area, made by PROJ, which the Rust tests compare with proj4rs. Codes the app defines
by hand in cad/crs.rs are skipped here.
"""
import re
import sys
import warnings

from pyproj import CRS, Proj, Transformer
from pyproj.database import query_crs_info

warnings.simplefilter("ignore")

# Datum names (the part before " / ") treated as WGS 84. NAD83 and ETRS89 realizations differ from
# WGS 84 by up to about a metre or two; the app says so and applies no shift.
EQUAL = {
    "NAD83", "NAD83(HARN)", "NAD83(2011)", "NAD83(CSRS)",
    "ETRS89", "ETRS89-NOR [EUREF89]", "EUREF-FIN", "DGN95", "GDA94", "GDA2020", "NZGD2000",
    "CGCS2000", "JGD2000", "JGD2011", "MAGNA-SIRGAS", "SIRGAS 2000", "SIRGAS 1995", "GR96",
    "TUREF", "Hartebeesthoek94", "RGF93 v1", "RGF93 v2", "RGF93 v2b", "ETRS89-DKTM", "ETRS89-GRL",
    "REGVEN", "SIRGAS-Chile", "SIRGAS-ROU98", "POSGAR 2007", "POSGAR 98", "SWEREF99", "ISN2016",
    "ISN2004", "ISN93", "IRENET95", "Slovenia 1996", "HTRS96", "LKS94", "LKS92", "EST97", "ETRS89-LAEA",
    "CHTRF95", "CH1903+", "NZGD2000", "KOSOVAREF01", "S-JTSK [JTSK03]", "ETRF2000",
    "Lietuvos", "SRGI2013", "DRUKREF 03", "CR05",
}
# Curated systems on older datums where PROJ publishes one Helmert shift; the app applies it and
# says it is approximate (the real transformation uses a grid the app does not have).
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
KEEP = {"proj", "lat_0", "lon_0", "lat_1", "lat_2", "lat_ts", "k", "k_0", "x_0", "y_0", "alpha",
        "gamma", "lonc", "zone", "south", "ellps", "datum", "towgs84", "a", "b", "rf", "approx"}


def norm(proj: str) -> str:
    # Datum and ellipsoid words are dropped (all are treated as WGS 84), and false origins are
    # rounded to a centimetre so feet and metres of one zone that differ by a hair still match.
    out = []
    for t in proj.split():
        k = t[1:].split("=")[0]
        if k in ("datum", "ellps", "towgs84", "a", "b", "rf"):
            continue
        if k in ("x_0", "y_0"):
            t = f"+{k}={float(t.split('=')[1]):.2f}"
        out.append(t)
    return " ".join(out)


def back_check(x, y, back) -> str:
    return f"{x:.3f},{y:.3f},{back[0]:.7f},{back[1]:.7f}"


def main() -> None:
    rows = query_crs_info(auth_name="EPSG", pj_types=["PROJECTED_CRS"], allow_deprecated=False)
    groups = {}
    seen = set()
    for r in rows:
        code = int(r.code)
        if code in seen:
            continue
        seen.add(code)
        if code in SKIP or r.area_of_use is None:
            continue
        datum = r.name.split(" / ")[0]
        if "urban grid" in r.name:
            continue  # local ellipsoids that proj4rs does not reproduce within a metre
        helmert = code in HELMERT
        if datum not in EQUAL and not helmert:
            continue
        w, s, e, n = r.area_of_use.bounds
        if not (w < e and s < n):
            continue  # crosses the antimeridian
        crs = CRS.from_epsg(code)
        # Drawings are easting-then-northing whatever order the registry lists (NZTM lists north first).
        if len(crs.axis_info) != 2 or sorted(a.direction for a in crs.axis_info) != ["east", "north"]:
            continue
        unit = UNITS.get(crs.axis_info[0].unit_name)
        if unit is None:
            continue
        p4 = crs.to_proj4()
        if "+pm=" in p4 or "+axis=" in p4:
            continue
        toks = [t for t in p4.split() if t.startswith("+")]
        toks = [t for t in toks if not t.startswith(("+towgs84", "+nadgrids"))]
        if helmert:
            ellps, tw = HELMERT[code]
            toks = [t for t in toks if not t.startswith(("+ellps", "+datum", "+a=", "+b=", "+rf="))]
            toks += [f"+ellps={ellps}", f"+towgs84={tw}"]
        keep = []
        for t in toks:
            k = t[1:].split("=")[0]
            if k in KEEP:
                keep.append(t)
        proj = " ".join(keep)
        if "+proj=" not in proj or "+proj=omerc" in proj:
            continue
        # Check point: the middle of the area, projected by PROJ, then taken back to longitude and
        # latitude on its own datum (none moved, which is what the app does for the equal ones) or,
        # for the curated ones, on WGS 84 by PROJ's Helmert transformation.
        clon, clat = (w + e) / 2, (s + n) / 2
        try:
            own = crs.geodetic_crs
            x, y = Transformer.from_crs(own, crs, always_xy=True).transform(clon, clat)
            target = "EPSG:4326" if helmert else own
            back = Transformer.from_crs(crs, target, always_xy=True).transform(x, y)
        except Exception:
            continue
        if not all(abs(v) < 1e12 for v in (x, y, *back)):
            continue
        kind = "helmert" if helmert else "equal"
        base = r.name.split(" / ", 1)[1] if " / " in r.name else r.name
        key = (base, unit, kind, norm(proj))
        g = groups.get(key)
        if g is None:
            groups[key] = {"unit": unit, "area": (w, s, e, n), "kind": kind, "check": back_check(
                x, y, back), "proj": proj, "variants": [(code, datum)]}
        else:
            g["variants"].append((code, datum))
            # The area is the union of the variants' areas.
            a = g["area"]
            g["area"] = (min(a[0], w), min(a[1], s), max(a[2], e), max(a[3], n))
    out = []
    for (base, unit, kind, _), g in groups.items():
        w, s, e, n = g["area"]
        var = ",".join(f"{c}:{d}" for c, d in sorted(g["variants"]))
        out.append((min(c for c, _ in g["variants"]), base, unit, f"{w:.2f}", f"{s:.2f}", f"{e:.2f}",
                    f"{n:.2f}", kind, g["check"], g["proj"], var))
    out.sort()
    print("# Derived from the EPSG Geodetic Parameter Dataset as distributed with PROJ; see THIRD_PARTY_NOTICES.md.")
    print("# Generated by tools/gen_crs_catalog.py from the EPSG registry as shipped with PROJ. Do not edit.")
    for row in out:
        print("\t".join(map(str, row[1:])))


if __name__ == "__main__":
    main()
