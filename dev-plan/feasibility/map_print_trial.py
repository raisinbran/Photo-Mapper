"""Local synthetic map/PDF composition proof, not the desktop application."""
import hashlib
import os
from pathlib import Path

import ezdxf
import fitz
import numpy as np
import pyogrio
import rasterio
from PIL import Image, ImageDraw, TiffImagePlugin
from pyproj import Transformer, network
from rasterio.transform import from_origin
from rasterio.windows import from_bounds
from reportlab.lib.utils import ImageReader
from reportlab.pdfgen import canvas
from shapely.geometry import box

root = Path(os.environ["PM_TRIAL_DIR"])
if not root.is_dir() or any(root.iterdir()):
    raise ValueError("Use a newly created empty scratch directory")
network.set_network_enabled(False)
crs = "EPSG:32633"
origin_x, origin_y = 500000, 4983000
bounds = (origin_x, origin_y, origin_x + 800, origin_y + 500)
current = (origin_x + 50, origin_y + 50, origin_x + 550, origin_y + 350)
custom = bounds

# Fabricated raster; explicitly not satellite imagery or a real location.
image = Image.new("RGB", (1600, 1000), "#819078")
d = ImageDraw.Draw(image)
for rect, color in [((40, 35, 520, 410), "#9da282"),
                    ((600, 50, 1540, 410), "#b4b096"),
                    ((25, 615, 530, 965), "#8c9c72"),
                    ((780, 600, 1570, 965), "#a8ab8c")]:
    d.rectangle(rect, fill=color)
d.line([(0, 530), (600, 480), (1600, 580)], fill="#bdbab0", width=65)
d.line([(550, 0), (650, 1000)], fill="#aaa69e", width=38)
for i in range(5):
    x = 850 + i * 125
    d.rectangle((x, 120, x + 75, 200), fill="#737b78")
raster = root / "synthetic.tif"
with rasterio.open(raster, "w", driver="GTiff", height=1000, width=1600,
                   count=3, dtype="uint8", crs=crs,
                   transform=from_origin(bounds[0], bounds[3], 0.5, 0.5)) as out:
    out.write(np.moveaxis(np.asarray(image), 2, 0))

# Real DXF file, locally imported; no fabricated reader output.
drawing = root / "overlay.dxf"
doc = ezdxf.new("R2013")
for layer in ["Alignment", "Site boundary", "Hidden layer"]:
    doc.layers.new(layer)
m = doc.modelspace()
xy = lambda x, y: (origin_x + x, origin_y + y)
m.add_lwpolyline([xy(30, 180), xy(260, 250), xy(490, 225), xy(760, 160)],
                 dxfattribs={"layer": "Alignment"})
hatch = m.add_hatch(dxfattribs={"layer": "Site boundary"})
hatch.set_solid_fill(color=3)
hatch.paths.add_polyline_path([xy(250, 260), xy(400, 260), xy(400, 320), xy(250, 320)], is_closed=True, flags=1)
hatch.paths.add_polyline_path([xy(285, 275), xy(365, 275), xy(365, 305), xy(285, 305)], is_closed=True, flags=0)
m.add_line(xy(10, 10), xy(780, 480), dxfattribs={"layer": "Hidden layer"})
doc.saveas(drawing)
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
before = sha(drawing)
features = pyogrio.read_dataframe(drawing)
assert len(features) == 3 and sha(drawing) == before
assert len(features.loc[features.Layer == "Site boundary"].geometry.iloc[0].interiors) == 1

# Actual EXIF GPS metadata on synthetic thumbnails, not real photographs.
to_ll = Transformer.from_crs(crs, 4326, always_xy=True)
to_grid = Transformer.from_crs(4326, crs, always_xy=True)
rat = TiffImagePlugin.IFDRational

def dms(value):
    degree = int(abs(value))
    minute = int((abs(value) - degree) * 60)
    second = ((abs(value) - degree) * 60 - minute) * 60
    return (rat(degree), rat(minute), rat(round(second * 1000000), 1000000))

photos = []
for name, x, y, date, model in [("P01", 150, 180, "2026:11:01", "Demo A"),
                                ("P02", 290, 145, "2026:11:01", "Demo A"),
                                ("P03", 475, 275, "2026:11:02", "Demo A"),
                                ("P04", 670, 390, "2026:11:02", "Demo A"),
                                ("P05", 350, 100, "2026:11:01", "Demo B"),
                                ("P06", None, None, "2026:11:02", "Demo A"),
                                ("P07", 430, 160, "2026:10:01", "Demo A")]:
    photo = Image.new("RGB", (192, 128), "#a4bac9")
    p = ImageDraw.Draw(photo)
    p.polygon([(0, 110), (58, 40), (100, 85), (152, 30), (192, 75), (192, 128), (0, 128)], fill="#586f63")
    p.rectangle((65, 74, 136, 115), fill="#bcb7a6")
    p.text((9, 8), name + " SYNTHETIC", fill="#26353a")
    exif = Image.Exif()
    exif[272], exif[306] = model, date + " 12:00:00"
    exif[34665] = {36867: date + " 12:00:00"}
    if x is not None:
        lon, lat = to_ll.transform(*xy(x, y))
        exif[34853] = {1: "N" if lat >= 0 else "S", 2: dms(lat),
                       3: "E" if lon >= 0 else "W", 4: dms(lon)}
    file = root / (name + ".jpg")
    photo.save(file, exif=exif)
    with Image.open(file) as check:
        data = check.getexif()
        gps = data.get_ifd(34853)
        captured = data.get_ifd(34665)[36867]
        pos = None
        if gps:
            def decimal(values, direction):
                a, b, c = map(float, values)
                return (a + b / 60 + c / 3600) * (-1 if direction in "SW" else 1)
            pos = to_grid.transform(decimal(gps[4], gps[3]), decimal(gps[2], gps[1]))
            assert np.linalg.norm(np.asarray(pos) - xy(x, y)) < 0.01
        photos.append((name, file, captured, data[272], pos))

matching = [p for p in photos if p[3] == "Demo A" and p[2].startswith("2026:11:")]

def visible(extent):
    x0, y0, x1, y1 = extent
    return [p for p in matching if p[4] and x0 <= p[4][0] <= x1 and y0 <= p[4][1] <= y1]

ids = lambda rows: [p[0] for p in rows]
assert ids(matching) == ["P01", "P02", "P03", "P04", "P06"]
assert ids(visible(current)) == ["P01", "P02", "P03"]
assert ids(visible(custom)) == ["P01", "P02", "P03", "P04"]

# Same filter set, independent print extent. Vector CAD over cropped raster.
pdf = root / "map-proof.pdf"
c = canvas.Canvas(str(pdf), pagesize=(1224, 792), pageCompression=1)
c.setTitle("Photo Mapper - synthetic local print proof")
for label, extent in [("Current view", current), ("Selected print area", custom)]:
    x0, y0, x1, y1 = extent
    scale = min(1152 / (x1 - x0), 620 / (y1 - y0))
    w, h = (x1 - x0) * scale, (y1 - y0) * scale
    left, bottom = (1224 - w) / 2, 92 + (620 - h) / 2
    project = lambda x, y: (left + (x - x0) * scale, bottom + (y - y0) * scale)
    c.setFillColorRGB(.13, .16, .20)
    c.setFont("Helvetica-Bold", 23)
    c.drawString(36, 752, "Photo Mapper | " + label)
    c.setFont("Helvetica", 12)
    c.drawString(36, 729, "Synthetic data only  |  November 2026  |  Camera: Demo A")
    with rasterio.open(raster) as src:
        pixels = src.read(window=from_bounds(*extent, transform=src.transform))
    c.saveState()
    clip = c.beginPath()
    clip.rect(left, bottom, w, h)
    c.clipPath(clip, stroke=0)
    c.drawImage(ImageReader(Image.fromarray(np.moveaxis(pixels, 0, 2))), left, bottom, w, h)
    for row in features.itertuples():
        if row.Layer == "Hidden layer":
            continue
        geom = row.geometry.intersection(box(*extent))
        if geom.is_empty:
            continue
        assert geom.geom_type in ("LineString", "Polygon")
        path = c.beginPath()
        rings = [geom.coords] if geom.geom_type == "LineString" else [geom.exterior.coords] + [r.coords for r in geom.interiors]
        for ring in rings:
            path.moveTo(*project(*ring[0][:2]))
            for coord in list(ring)[1:]:
                path.lineTo(*project(*coord[:2]))
            if geom.geom_type == "Polygon":
                path.close()
        c.setStrokeColorRGB(.82, .31, .12)
        c.setLineWidth(2.6)
        c.setFillColorRGB(.98, .81, .36)
        c.drawPath(path, stroke=1, fill=int(geom.geom_type == "Polygon"), fillMode=0)
    for name, file, date, model, pos in visible(extent):
        x, y = project(*pos)
        c.setFillColorRGB(.12, .16, .20)
        c.circle(x, y, 4, stroke=0, fill=1)
        c.roundRect(x - 29, y + 7, 58, 50, 4, stroke=0, fill=1)
        with Image.open(file) as photo:
            c.drawImage(ImageReader(photo.copy()), x - 25, y + 20, 50, 33)
        c.setFillColorRGB(1, 1, 1)
        c.setFont("Helvetica-Bold", 9)
        c.drawCentredString(x, y + 10, name)
    c.restoreState()
    c.setStrokeColorRGB(.15, .2, .23)
    c.setLineWidth(1)
    c.rect(left, bottom, w, h, stroke=1, fill=0)
    c.setFillColorRGB(.13, .16, .20)
    c.setFont("Helvetica", 12)
    c.drawString(36, 66, f"{len(visible(extent))} in print area / {len(matching)} matching photos (1 without GPS)")
    c.drawString(36, 46, "CAD: alignment and site boundary | 100 m projected-grid scale | north up")
    c.drawString(36, 26, "Fabricated raster (not aerial imagery) | EPSG:32633 | no external map provider")
    c.setLineWidth(3)
    c.line(1160 - 100 * scale, 61, 1160, 61)
    c.drawRightString(1160, 43, "100 m")
    c.showPage()
c.save()
assert sha(drawing) == before
with fitz.open(pdf) as result:
    assert len(result) == 2
    for page, extent in zip(result, [current, custom]):
        text = page.get_text()
        assert (page.rect.width, page.rect.height) == (1224, 792)
        assert all((p[0] in text) == (p[0] in ids(visible(extent))) for p in photos)
        assert len(page.get_drawings()) >= 4 and len(page.get_images()) >= 2
        print("PDF page", page.number + 1, "matching IDs", ids(visible(extent)), "vector paths", len(page.get_drawings()))
print("EXIF + DXF + local GeoTIFF + shared-filter print proof PASS")
