"""Bounded synthetic image and metadata trial; not a production importer."""
from collections import Counter
from datetime import datetime
import hashlib
import json
import math
from pathlib import Path
import statistics
import tempfile
import time

from PIL import Image, ImageDraw, ImageOps, TiffImagePlugin

FORMATS = (("JPEG", ".jpg"), ("PNG", ".png"), ("WEBP", ".webp"), ("TIFF", ".tif"))


def coordinate(gps, tags, limit, refs):
    ref, values = (gps[tag] for tag in tags)
    if ref not in refs or len(values) != 3:
        raise ValueError("invalid coordinate metadata")
    deg, minute, sec = map(float, values)
    if not all(math.isfinite(x) for x in (deg, minute, sec)) or not (
        0 <= deg <= limit and 0 <= minute < 60 and 0 <= sec < 60
    ):
        raise ValueError("invalid DMS")
    result = deg + minute / 60 + sec / 3600
    if result > limit:
        raise ValueError("coordinate out of range")
    return result if ref == refs[0] else -result


def metadata(path):
    with Image.open(path) as image:
        exif = image.getexif()
        gps = exif.get_ifd(34853)
        date = exif.get_ifd(34665)
        captured = datetime.strptime(date[36867], "%Y:%m:%d %H:%M:%S")
        assert date[36881] == "+00:00"
        assert exif[271] == "Synthetic" and exif[272] == "Fixture"
        assert captured.year == 2026
        try:
            coords = (coordinate(gps, (1, 2), 90, ("N", "S")),
                      coordinate(gps, (3, 4), 180, ("E", "W"))) if gps else None
            status = "located" if gps else "missing"
        except (ValueError, KeyError, TypeError, ZeroDivisionError):
            status, coords = "invalid", None
        # TIFF may normalize orientation during load; use the post-load EXIF.
        image.load()
        preview = ImageOps.exif_transpose(image)
        assert preview.size == (64, 96)
        assert preview.getpixel((53, 10))[0] > 180
        preview.thumbnail((48, 48))
        assert preview.size == (32, 48)
        return status, coords


def run():
    if not __debug__:
        raise RuntimeError("Run with assertions enabled")
    with tempfile.TemporaryDirectory(prefix="pm-codec-") as folder:
        root = Path(folder)
        cases = []
        rational = lambda v: tuple(TiffImagePlugin.IFDRational(x, 1) for x in v)
        for fmt, suffix in FORMATS:
            for i in range(125):
                exif = Image.Exif()
                exif[271], exif[272], exif[274] = "Synthetic", "Fixture", 6
                exif[34665] = {36867: "2026:01:02 03:04:05", 36881: "+00:00"}
                case = i % 5
                lat, lon = (12, 34, 56), (34, 12, 3)
                lat_ref, lon_ref = "N", "E"
                status = "located"
                if case == 1:
                    lat_ref, lon_ref = "S", "W"
                elif case == 2:
                    lat, lon = (0, 0, 0), (0, 0, 0)
                elif case == 3:
                    status = "missing"
                elif case == 4:
                    lat, status = (91, 0, 0), "invalid"
                if status != "missing":
                    exif[34853] = {1: lat_ref, 2: rational(lat), 3: lon_ref, 4: rational(lon)}
                expected = None
                if status == "located":
                    expected = ((12 + 34/60 + 56/3600), (34 + 12/60 + 3/3600))
                    if case == 1:
                        expected = tuple(-v for v in expected)
                    if case == 2:
                        expected = (0.0, 0.0)
                image = Image.new("RGB", (96, 64), (0, 0, i))
                ImageDraw.Draw(image).rectangle((0, 0, 24, 24), fill=(255, 0, 0))
                path = root / (fmt + "-" + str(i) + suffix)
                image.save(path, fmt, exif=exif.tobytes())
                cases.append((path, fmt, status, expected, hashlib.sha256(path.read_bytes()).hexdigest()))
        times = []
        counts = Counter()
        for path, fmt, status, expected, digest in cases:
            started = time.perf_counter()
            actual, coordinates = metadata(path)
            times.append((time.perf_counter() - started) * 1000)
            assert actual == status, (fmt, actual, status)
            if expected is not None:
                assert max(abs(a-b) for a, b in zip(coordinates, expected)) < 1e-6
            else:
                assert coordinates is None
            assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
            counts[fmt + ":" + status] += 1
        damaged = root / "damaged.jpg"
        damaged.write_bytes(b"not an image")
        try:
            metadata(damaged)
        except (OSError, ValueError):
            corrupt_rejected = True
        else:
            corrupt_rejected = False
        assert corrupt_rejected
        print(json.dumps({"pillow": Image.__version__, "files": len(cases),
                          "outcomes": dict(sorted(counts.items())),
                          "source_hashes_unchanged": len(cases),
                          "corrupt_file_rejected": corrupt_rejected,
                          "decode_metadata_preview_p50_ms": statistics.median(times),
                          "decode_metadata_preview_p95_ms": statistics.quantiles(times, n=100)[94],
                          "maximum_ms": max(times)}, indent=2))


if __name__ == "__main__":
    run()
