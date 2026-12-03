"""Small offline Phase 0 evidence trial; not application acceptance."""
import hashlib
import json
import os
from pathlib import Path
import resource
import sqlite3
import time
import warnings

os.environ['PROJ_NETWORK'] = 'OFF'
import numpy as np
import pyproj
from pyproj import CRS, Geod, datadir, network
from pyproj.transformer import AreaOfInterest, TransformerGroup

network.set_network_enabled(False)
area = AreaOfInterest(170, -46, 176, -35)
with warnings.catch_warnings():
    warnings.simplefilter('ignore')
    without = TransformerGroup(4272, 4167, always_xy=True,
                               allow_ballpark=False, area_of_interest=area)
# Use the installed legacy NTv2 grid; no network retrieval.
grid = Path('/usr/share/proj/nzgd2kgrid0005.gsb')
datadir.append_data_dir(str(grid.parent))
with_grid = TransformerGroup(4272, 4167, always_xy=True,
                             allow_ballpark=False, area_of_interest=area)
assert not without.best_available
assert with_grid.best_available
transform = with_grid.transformers[0]
assert any('nzgd2kgrid0005' in g.short_name and g.available
           for o in transform.operations for g in o.grids)
# Published LINZ distortion-grid control results (latitude/longitude DMS).
points = [(175, -36.5), (174.75, -41.25), (170.5, -45)]
expected = [(175+0.69469/3600, -(36+29/60+53.48482/3600)),
            (174.75+0.68926/3600, -(41+14/60+53.78522/3600)),
            (170.5+0.32652/3600, -(44+59/60+54.10356/3600))]
geod = Geod(ellps='GRS80')
residuals = [geod.inv(*transform.transform(*p, errcheck=True), *q)[2]
             for p, q in zip(points, expected)]
assert max(residuals) < .01
try:
    transform.transform(points[0][1], points[0][0], errcheck=True)
except pyproj.exceptions.ProjError:
    axis_rejected = True
else:
    axis_rejected = False
assert axis_rejected
bounds = CRS.from_epsg(4272).area_of_use.bounds
# First control is within NZGD49 area of use; a point in Europe is not.
def within(p):
    x, y = p
    west, south, east, north = bounds
    return south <= y <= north and (west <= x <= east if west <= east else x >= west or x <= east)
assert all(within(p) for p in points) and not within((10, 50))
assert CRS.from_epsg(2227).axis_info[0].unit_name == 'US survey foot'
assert CRS.from_epsg(2193).axis_info[0].unit_name == 'metre'
print(json.dumps({'datum': {'best_without_grid': without.best_available,
                            'best_with_grid': with_grid.best_available,
                            'operation': transform.description,
                            'stated_accuracy_m': transform.accuracy,
                            'grid_sha256': hashlib.sha256(grid.read_bytes()).hexdigest(),
                            'residuals_m': residuals,
                            'wrong_axis_rejected': axis_rejected,
                            'area_check_passed': True,
                            'unit_metadata_check_passed': True}}, indent=2))

# Fit a 2D similarity to noisy control pairs; independent held-out points.
rng = np.random.default_rng(3107)
source = np.array([[0,0], [100,0], [0,100], [100,100], [30,60], [70,20]], float)
held = np.array([[20,20], [80,70], [120,50]], float)
a,b = 1.001*np.cos(.3), 1.001*np.sin(.3)
rotation = np.array([[a,-b],[b,a]])
translation = np.array([3000.,7000.])
truth = lambda p: p @ rotation.T + translation
y = truth(source) + rng.normal(0,.04,source.shape)
def fit(p, q):
    rows = np.array([[x,-y,1,0] if k==0 else [y,x,0,1]
                     for x,y in p for k in range(2)])
    values, _, rank, _ = np.linalg.lstsq(rows,q.ravel(),rcond=None)
    assert rank == 4
    a,b,tx,ty = values
    return lambda r: r @ np.array([[a,-b],[b,a]]).T + [tx,ty]
model = fit(source,y)
train = np.linalg.norm(model(source)-y,axis=1)
check = np.linalg.norm(model(held)-truth(held),axis=1)
bad = y.copy(); bad[0] += [5,0]
bad_model = fit(source,bad)
bad_resid = np.linalg.norm(bad_model(source)-bad,axis=1)
assert max(train) < .5 and max(check) < .5 and max(bad_resid) > .5
print(json.dumps({'registration':{'control_rms_m': float(np.sqrt(np.mean(train**2))),
                                  'held_out_max_m':float(max(check)),
                                  'gross_outlier_max_control_residual_m':float(max(bad_resid)),
                                  'gross_outlier_would_block_at_0_5m':True}},indent=2))

# In-memory SQLite R-trees: synthetic local coordinates, no actual photos/CAD.
# 100k two-vertex line bounding boxes, 10k photo records, 1k plotted subset.
rng = np.random.default_rng(20261203)
starts = rng.uniform(0,10000,(100000,2))
ends = starts + rng.uniform(-80,80,(100000,2))
lows = np.minimum(starts,ends); highs = np.maximum(starts,ends)
photos = rng.uniform(0,10000,(10000,2))
cameras = rng.integers(0,4,10000); days = rng.integers(0,365,10000)
con = sqlite3.connect(':memory:')
con.executescript('CREATE VIRTUAL TABLE cad USING rtree(id,x0,x1,y0,y1); CREATE TABLE photo(id INTEGER PRIMARY KEY, camera INTEGER, day INTEGER); CREATE VIRTUAL TABLE photo_xy USING rtree(id,x0,x1,y0,y1);')
t = time.perf_counter()
con.executemany('INSERT INTO cad VALUES(?,?,?,?,?)',((i,float(lo[0]),float(hi[0]),float(lo[1]),float(hi[1])) for i,(lo,hi) in enumerate(zip(lows,highs))))
con.executemany('INSERT INTO photo VALUES(?,?,?)',((i,int(c),int(d)) for i,(c,d) in enumerate(zip(cameras,days))))
con.executemany('INSERT INTO photo_xy VALUES(?,?,?,?,?)',((i,float(x),float(x),float(y),float(y)) for i,(x,y) in enumerate(photos)))
con.commit(); build_ms=(time.perf_counter()-t)*1000
cad_sql='SELECT id FROM cad WHERE x0<=? AND x1>=? AND y0<=? AND y1>=?'
photo_sql='SELECT p.id FROM photo_xy r JOIN photo p ON p.id=r.id WHERE r.x0<=? AND r.x1>=? AND r.y0<=? AND r.y1>=? AND p.camera=? AND p.day BETWEEN ? AND ?'
latencies=[]; counts=[]; candidate_extras=[0,0]
for i,(x,y) in enumerate(rng.uniform(0,9000,(120,2))):
    xmax,ymax=x+1000,y+1000; cam=i%4
    args=(float(xmax),float(x),float(ymax),float(y))
    t=time.perf_counter()
    cad_raw={row[0] for row in con.execute(cad_sql,args)}
    photo_raw={row[0] for row in con.execute(photo_sql,args+(cam,50,250))}
    # R-tree float32 bounds are outward-rounded. Verify candidate hits
    # against the original float64 geometry/position bounds.
    cad_ids={j for j in cad_raw if lows[j,0]<=xmax and highs[j,0]>=x
             and lows[j,1]<=ymax and highs[j,1]>=y}
    photo_ids={j for j in photo_raw if x<=photos[j,0]<=xmax and y<=photos[j,1]<=ymax}
    plotted={p for p in photo_ids if p<1000}
    latencies.append((time.perf_counter()-t)*1000)
    candidate_extras[0]+=len(cad_raw-cad_ids)
    candidate_extras[1]+=len(photo_raw-photo_ids)
    want_cad=set(np.flatnonzero((lows[:,0]<=xmax)&(highs[:,0]>=x)&(lows[:,1]<=ymax)&(highs[:,1]>=y)))
    want_photos=set(np.flatnonzero((photos[:,0]<=xmax)&(photos[:,0]>=x)&(photos[:,1]<=ymax)&(photos[:,1]>=y)&(cameras==cam)&(days>=50)&(days<=250)))
    assert want_cad <= cad_raw and want_photos <= photo_raw
    assert cad_ids==want_cad and photo_ids==want_photos and plotted=={p for p in want_photos if p<1000}
    counts.append((len(cad_ids),len(photo_ids),len(plotted)))
print(json.dumps({'benchmark':{'sqlite': sqlite3.sqlite_version,
                                'cad_bbox_count':100000,'catalog_rows':10000,'plotted_subset':1000,
                                'verified_view_queries':120,'index_build_ms':build_ms,
                                'candidate_false_positives':candidate_extras,
                                'query_fetch_p50_ms':float(np.percentile(latencies,50)),
                                'query_fetch_p95_ms':float(np.percentile(latencies,95)),
                                'query_fetch_max_ms':max(latencies),
                                'max_cad_candidates':max(c[0] for c in counts),
                                'max_photo_matches':max(c[1] for c in counts),
                                'database_pages_bytes':con.execute('PRAGMA page_count').fetchone()[0]*con.execute('PRAGMA page_size').fetchone()[0],
                                'peak_process_rss_kib':resource.getrusage(resource.RUSAGE_SELF).ru_maxrss}},indent=2))
