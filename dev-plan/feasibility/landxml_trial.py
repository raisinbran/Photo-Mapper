import os
from pathlib import Path
import hashlib, math
from defusedxml.ElementTree import fromstring
from defusedxml.common import DefusedXmlException
from scipy.special import fresnel
from shapely.geometry import LineString,Point
p=Path(os.environ['CAD_TRIAL_DIR']) / 'reference.xml'
L,R=20.,20.; a=math.sqrt(math.pi*R*L); S,C=fresnel(L/a); spiralend=(500020+a*C,a*S)
xml=f'''<?xml version="1.0" encoding="UTF-8"?>
<LandXML xmlns="http://www.landxml.org/schema/LandXML-1.2" version="1.2" date="2026-12-02" time="00:00:00">
 <Units><Metric linearUnit="meter" areaUnit="squareMeter" volumeUnit="cubicMeter" temperatureUnit="celsius" pressureUnit="milliBars" angularUnit="decimal degrees" directionUnit="decimal degrees"/></Units>
 <CoordinateSystem name="WGS 84 / UTM zone 33N" epsgCode="32633"/>
 <Alignments>
  <Alignment name="Circular" length="35.707963267948966" staStart="0"><CoordGeom>
   <Line length="20"><Start>0 500000</Start><End>0 500020</End></Line>
   <Curve rot="ccw" radius="10" length="15.707963267948966"><Start>0 500020</Start><Center>10 500020</Center><End>10 500030</End></Curve>
  </CoordGeom></Alignment>
  <Alignment name="Transition" length="40" staStart="0"><CoordGeom>
   <Line length="20"><Start>0 500000</Start><End>0 500020</End></Line>
   <Spiral rot="ccw" spiType="clothoid" length="20" radiusStart="INF" radiusEnd="20"><Start>0 500020</Start><End>{spiralend[1]:.12f} {spiralend[0]:.12f}</End></Spiral>
  </CoordGeom></Alignment>
 </Alignments>
</LandXML>'''
p.write_text(xml);before=hashlib.sha256(p.read_bytes()).hexdigest();ns={'l':'http://www.landxml.org/schema/LandXML-1.2'}
root=fromstring(p.read_bytes(),forbid_dtd=True,forbid_entities=True,forbid_external=True)
assert root.find('l:Units/l:Metric',ns).get('linearUnit')=='meter';assert root.find('l:CoordinateSystem',ns).get('epsgCode')=='32633'
def point(el,name):
 v=el.find('l:'+name,ns);n,e,*_=map(float,v.text.split());assert math.isfinite(n) and math.isfinite(e);return e,n
for alignment in root.findall('l:Alignments/l:Alignment',ns):
 tangent=None
 for elem in alignment.find('l:CoordGeom',ns):
  start,end=point(elem,'Start'),point(elem,'End');kind=elem.tag.rsplit('}',1)[-1]
  if kind=='Line':
   tangent=math.atan2(end[1]-start[1],end[0]-start[0]);geom=LineString([start,end]);assert geom.length==20 and start==(500000.,0.) and end==(500020.,0.)
   print(alignment.get('name'),'line PASS')
  elif kind=='Curve':
   center=point(elem,'Center');radius=float(elem.get('radius'));ang0=math.atan2(start[1]-center[1],start[0]-center[0]);ang1=math.atan2(end[1]-center[1],end[0]-center[0]);sign=1 if elem.get('rot')=='ccw' else -1;sweep=sign*((sign*(ang1-ang0))%(2*math.pi));steps=math.ceil(abs(sweep)/math.radians(2));coords=[(center[0]+radius*math.cos(ang0+sweep*i/steps),center[1]+radius*math.sin(ang0+sweep*i/steps)) for i in range(steps+1)];geom=LineString(coords)
   assert math.dist(coords[-1],end)<1e-8;assert abs(geom.length-5*math.pi)<.01;mid=geom.interpolate(.5,normalized=True);assert mid.distance(Point(500020+10/math.sqrt(2),10-10/math.sqrt(2)))<.002;print('Circular arc PASS: length',round(geom.length,6),'midpoint residual',round(mid.distance(Point(500020+10/math.sqrt(2),10-10/math.sqrt(2))),6))
  elif kind=='Spiral':
   # One limited case: previous line gives start tangent, known clothoid curvature law.
   assert tangent is not None and elem.get('spiType')=='clothoid';length=float(elem.get('length'));sign=1 if elem.get('rot')=='ccw' else -1;k0=0. if elem.get('radiusStart')=='INF' else sign/float(elem.get('radiusStart'));k1=0. if elem.get('radiusEnd')=='INF' else sign/float(elem.get('radiusEnd'));nsteps=math.ceil(length/.05);ds=length/nsteps;x,y=start;coords=[start]
   for i in range(nsteps):
    s=(i+.5)*ds;theta=tangent+k0*s+(k1-k0)*s*s/(2*length);x+=ds*math.cos(theta);y+=ds*math.sin(theta);coords.append((x,y))
   error=math.dist(coords[-1],spiralend);assert error<.001 and math.dist(coords[-1],end)<.001;print('Clothoid prototype PASS: independent Fresnel endpoint error m',round(error,8),'vertices',len(coords))
  else:raise ValueError('Unsupported prototype geometry: '+kind)
try:
 fromstring(b'<!DOCTYPE foo [<!ENTITY x SYSTEM "file:///nonexistent">]><foo>&x;</foo>',forbid_dtd=True,forbid_entities=True,forbid_external=True)
 raise AssertionError('XML DTD was not blocked')
except DefusedXmlException:print('DTD/external-entity rejection PASS')
assert hashlib.sha256(p.read_bytes()).hexdigest()==before
print('LandXML synthetic prototype PASS; not a Civil 3D export, no general spiral/reference coverage claimed')
