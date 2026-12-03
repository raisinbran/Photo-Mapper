import os
from pathlib import Path
import hashlib, math
import ezdxf, pyogrio
from shapely.geometry import Point, Polygon, LineString
from ezdxf import path as ezpath
p=Path(os.environ['CAD_TRIAL_DIR']) / 'reference.dxf'
d=ezdxf.new('R2013'); d.units=6
m=d.modelspace();
for name in ['LINEWORK','BOUNDARY','CURVE','SOLID_FILL','PATTERN_FILL','BLOCKS','SHEETS']:
 d.layers.new(name)
m.add_line((500000,0),(500020,0),dxfattribs={'layer':'LINEWORK','color':1,'lineweight':25})
m.add_lwpolyline([(500000,10),(500020,10),(500020,20),(500000,20)],close=True,dxfattribs={'layer':'BOUNDARY'})
m.add_lwpolyline([(500040,0,1),(500060,0,0)],format='xyb',dxfattribs={'layer':'CURVE'})
m.add_arc((500080,10),10,0,90,dxfattribs={'layer':'CURVE'})
for layer, pattern, x in [('SOLID_FILL',False,500100),('PATTERN_FILL',True,500130)]:
 h=m.add_hatch(dxfattribs={'layer':layer}); h.set_pattern_fill('ANSI31',scale=1) if pattern else h.set_solid_fill(color=3)
 h.paths.add_polyline_path([(x,0),(x+20,0),(x+20,20),(x,20)],is_closed=True,flags=1)
 h.paths.add_polyline_path([(x+5,5),(x+15,5),(x+15,15),(x+5,15)],is_closed=True,flags=0)
m.add_solid([(500160,0),(500170,0),(500160,10),(500170,10)],dxfattribs={'layer':'SOLID_FILL'})
inner=d.blocks.new('INNER');inner.add_line((0,0),(2,0))
outer=d.blocks.new('OUTER');outer.add_blockref('INNER',(5,0),dxfattribs={'rotation':90})
m.add_blockref('OUTER',(500200,10),dxfattribs={'layer':'BLOCKS','rotation':90,'xscale':2,'yscale':2,'zscale':2})
d.layout().add_line((0,0),(5,5),dxfattribs={'layer':'SHEETS'});d.saveas(p)
sha=lambda:hashlib.sha256(p.read_bytes()).hexdigest();before=sha()
print('Fixture DXF bytes',p.stat().st_size,'model entities',len(m))
info=pyogrio.read_info(p);g=pyogrio.read_dataframe(p)
print('GDAL CRS:',info['crs'],'columns:',list(g.columns))
for i,r in g.iterrows():
 geom=r.geometry
 print(i,r['Layer'],r.get('PaperSpace'),r.get('EntityHandle'),geom.geom_type,tuple(round(x,4) for x in geom.bounds),'length',round(geom.length,4),'area',round(geom.area,4),'holes',len(geom.interiors) if geom.geom_type=='Polygon' else '-')
# independently expected values
get=lambda layer:g.loc[g.Layer==layer,'geometry'].tolist()
assert info['crs'] is None
assert get('LINEWORK')[0].equals(LineString([(500000,0),(500020,0)]))
assert get('BOUNDARY')[0].is_ring
assert len(get('CURVE'))==2
for layer in ['SOLID_FILL','PATTERN_FILL']:
 polys=[a for a in get(layer) if a.geom_type=='Polygon' and len(a.interiors)==1]
 assert len(polys)==1 and abs(polys[0].area-300)<1e-8
assert get('BLOCKS')[0].equals_exact(LineString([(500200,20),(500196,20)]),1e-7)
assert len(get('SHEETS'))==1 and str(g.loc[g.Layer=='SHEETS','PaperSpace'].iloc[0]) in ('1','1.0')
assert sha()==before
print('GDAL baseline PASS: line/closed path, hole/fill boundary, nested transform, paper-space flag, unchanged source')
# Compare source-level metadata and curve approximation in ezdxf
r=ezdxf.readfile(p); ent=list(r.modelspace());line=ent[0];hatches=[e for e in ent if e.dxftype()=='HATCH'];print('ezdxf units',r.units,'line color',line.dxf.color,'lineweight',line.dxf.lineweight,'hatches',[(h.dxf.layer,h.dxf.solid_fill,h.dxf.pattern_name,len(h.paths)) for h in hatches]);assert r.units==6 and len(hatches)==2 and hatches[0].dxf.solid_fill==1 and hatches[1].dxf.pattern_name=='ANSI31'
# GDAL curve sagitta measured against independent circle center/radius; midpoint radial deficit
for geom,center in zip(get('CURVE'),[(500050,0),(500080,10)]):
 coords=list(geom.coords); deficit=max(abs(math.hypot((a[0]+b[0])/2-center[0],(a[1]+b[1])/2-center[1])-10) for a,b in zip(coords,coords[1:]));print('GDAL curve chord radial error',round(deficit,6),'vertices',len(coords));assert deficit<=.05
assert sha()==before
print('ezdxf source metadata PASS; GDAL curve error <= 0.05 drawing units PASS')
