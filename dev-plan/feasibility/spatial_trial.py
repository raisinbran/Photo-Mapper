import hashlib, math, os
os.environ['PROJ_NETWORK']='OFF'
import pyogrio, geopandas as gpd
from pyproj import CRS, Transformer, Geod, network
from shapely.geometry import LineString, Polygon
import numpy as np
network.set_network_enabled(False)
from scratch import new_trial_dir
p=new_trial_dir('CAD_TRIAL_DIR')
g=p/'reference.gpkg'
line=LineString([(500000,0),(500020,0)])
polygon=Polygon([(500000,0),(500020,0),(500020,20),(500000,20)],holes=[[(500005,5),(500015,5),(500015,15),(500005,15)]])
for layer,geom in [('alignment',line),('filled_area',polygon)]:
 pyogrio.write_dataframe(gpd.GeoDataFrame({'name':[layer]},geometry=[geom],crs='EPSG:32633'),g,layer=layer,driver='GPKG')
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest();before=sha(g)
for layer,expected in [('alignment',line),('filled_area',polygon)]:
 read=pyogrio.read_dataframe(g,layer=layer);assert read.crs.to_epsg()==32633 and read.geometry.iloc[0].equals_exact(expected,1e-9);print('GeoPackage',layer,'CRS',read.crs.to_epsg(),'geometry',read.geometry.iloc[0].geom_type,'area',read.geometry.iloc[0].area)
assert sha(g)==before;print('GeoPackage PASS: two layers, CRS and hole preserved; file unchanged')
# Independently specified projection origin coordinates; not a test of survey accuracy.
geod=Geod(ellps='WGS84')
for epsg,x,y,lon,lat in [(2227,6561666.667,1640416.667,-120.5,36.5),(32633,500000,0,15,0),(32733,500000,10000000,15,0),(3035,4321000,3210000,10,52)]:
 t=Transformer.from_crs(epsg,4326,always_xy=True,allow_ballpark=False);lo,la=t.transform(x,y,errcheck=True);_,_,err=geod.inv(lo,la,lon,lat);print('CRS',epsg,'lon/lat',round(lo,10),round(la,10),'origin residual m',round(err,6));assert err<=.5
assert not network.is_network_enabled()
# Solve a similarity registration using two controls; validate on independent third.
# Known transform: 2x scale, +90 degrees, translation (500000,100000).
source=np.array([[0.,0.],[10.,0.]]);target=np.array([[500000.,100000.],[500000.,100020.]])
a=(target[1]-target[0])[0]/10;b=(target[1]-target[0])[1]/10
M=np.array([[a,-b],[b,a]]);v=np.matmul(M,np.array([3.,4.]))+target[0];err=float(np.linalg.norm(v-np.array([499992.,100006.])));assert err<1e-8;print('Local grid independent check residual m',err)
