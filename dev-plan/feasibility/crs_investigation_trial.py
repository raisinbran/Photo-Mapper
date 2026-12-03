"""Synthetic CRS discovery checks; not a production wizard or survey tool."""
import math
import warnings

import numpy as np
from pyproj import CRS, Geod, Transformer, network
from pyproj.aoi import AreaOfInterest
from pyproj.database import query_crs_info
from pyproj.enums import PJType
from pyproj.transformer import TransformerGroup

network.set_network_enabled(False)


def regional_candidates(bounds, unit):
    """Return regional candidates, never silently select one."""
    rows = query_crs_info(auth_name="EPSG", pj_types=PJType.PROJECTED_CRS,
                          area_of_interest=AreaOfInterest(*bounds))
    return [row for row in rows if all(axis.unit_name == unit for axis in
                                      CRS.from_epsg(row.code).axis_info[:2])]


def similarity(source, target):
    """Fit 2D rotation, uniform scale and translation; reject degenerate input."""
    src, dst = np.asarray(source, dtype=float), np.asarray(target, dtype=float)
    if src.shape != dst.shape or src.ndim != 2 or src.shape[1] != 2 or len(src) < 2:
        raise ValueError("At least two paired controls required")
    if not np.isfinite(src).all() or not np.isfinite(dst).all():
        raise ValueError("Nonfinite control")
    a, b = src - src.mean(axis=0), dst - dst.mean(axis=0)
    den = np.sum(a * a)
    if den <= 1e-12:
        raise ValueError("Coincident controls")
    c = np.sum(a * b) / den
    s = np.sum(a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]) / den
    if math.hypot(c, s) <= 1e-12:
        raise ValueError("Degenerate scale")
    matrix = np.array([[c, -s], [s, c]])
    return matrix, dst.mean(axis=0) - np.matmul(matrix, src.mean(axis=0))


# Area of use is an explicit test independent of the mathematical projection.
ca = regional_candidates((-121.7, 37.3, -121.5, 37.5), "US survey foot")
assert "2227" in {r.code for r in ca} and len(ca) > 1
uk = regional_candidates((0.4, 50.4, 0.6, 50.6), "metre")
assert "27700" in {r.code for r in uk} and len(uk) > 1
assert "2227" not in {r.code for r in regional_candidates(
    (-120.6, 36.4, -120.4, 36.6), "US survey foot")}
assert "2227" not in {r.code for r in regional_candidates(
    (-121.7, 37.3, -121.5, 37.5), "metre")}
print("Regional candidates: CA feet", len(ca), "; UK meters", len(uk),
      "; ambiguous candidates remain unresolved")

# Independent published EPSG Guidance Note 7 example: same-datum inverse
# projection, not a WGS84 datum transformation or surveyed control.
t = Transformer.from_crs(27700, 4277, always_xy=True, allow_ballpark=False)
lon, lat = t.transform(577274.99, 69740.50, errcheck=True)
error = abs(Geod(ellps="airy").inv(lon, lat, 0.5, 50.5)[2])
assert error <= 0.05
print(f"Published non-origin UK inverse projection residual: {error:.6f} m")

# Explicitly decline automatic lower-accuracy fallback when best grids are absent.
with warnings.catch_warnings():
    warnings.simplefilter("ignore", UserWarning)
    group = TransformerGroup(27700, 4326, always_xy=True,
                             area_of_interest=AreaOfInterest(0.4, 50.4, 0.6, 50.6),
                             allow_ballpark=False)
missing = sorted({grid.short_name for op in group.unavailable_operations
                  for grid in op.grids if not grid.available})
if not group.best_available:
    assert missing
    print("Best datum transformation unavailable; block automatic placement:",
          ", ".join(missing))
else:
    print("Best datum transformation available; still requires confirmation")
assert not network.is_network_enabled()

# Four non-axis-aligned controls and an independent fifth control.
src = np.array([[1., 2.], [8., 4.], [3., 11.], [12., 9.]])
# Exact known rotation with cos=3/5, sin=4/5 and scale 2.
dst = np.array([[499998., 100004.], [500003.2, 100017.6],
                [499986., 100018.], [500000., 100030.]])
M, offset = similarity(src, dst)
check = np.matmul(M, np.array([7., 13.])) + offset
error = float(np.linalg.norm(check - np.array([499987.6, 100026.8])))
assert error < 1e-8
print(f"Independent rotated-grid control residual: {error:.9f} m")
for a, b in [([[1, 1], [1, 1]], [[0, 0], [1, 1]]),
             ([[1, 1], [2, 2]], [[0, 0], [0, 0]])]:
    try:
        similarity(a, b)
    except ValueError:
        continue
    raise AssertionError("Degenerate controls accepted")
print("Degenerate controls rejected; CRS discovery trial PASS")
