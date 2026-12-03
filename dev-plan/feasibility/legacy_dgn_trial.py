"""Optional legacy DGN round trip; unsupported writer is not a core failure."""
import sys

import geopandas as gpd
import pyogrio
from shapely.geometry import LineString
from scratch import new_trial_dir

root = new_trial_dir("CAD_TRIAL_DIR")
if not all(flag in pyogrio.list_drivers().get("DGN", "") for flag in "rw"):
    print("SKIP: legacy DGN reader/writer unavailable")
    sys.exit(77)

file = root / "reference.dgn"
expected = LineString([(10, 10), (20, 10)])
pyogrio.write_dataframe(gpd.GeoDataFrame(geometry=[expected]), file, driver="DGN")
read = pyogrio.read_dataframe(file)
assert len(read) == 1 and read.geometry.iloc[0].equals_exact(expected, 0.001)
print("Optional legacy DGN synthetic line PASS")
