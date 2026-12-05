//! Reads catalog metadata from one photo: EXIF capture time, camera, orientation and GPS, the
//! pixel size from the image header, and a content hash. Never writes to the file. Bad or missing
//! metadata becomes an explicit "absent"/"invalid" value rather than an error.

use crate::catalog::{Capture, Gps};
use exif::{In, Tag, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, ErrorKind, Read, Seek, SeekFrom};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extracted {
    pub gps: Option<Gps>,
    pub captured: Option<Capture>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub orientation: Option<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Extracted {
    pub fn gps(&self) -> Gps {
        self.gps.clone().unwrap_or(Gps::Absent)
    }
}

/// Hex SHA-256 of the whole file (the fingerprint named in the library plan), read in fixed chunks so memory use does not grow with file size.
pub fn content_hash<R: Read>(mut reader: R) -> std::io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    let hex = hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            use std::fmt::Write;
            let _ = write!(out, "{b:02x}");
            out
        });
    Ok((hex, total))
}

/// Reads what the catalog stores. A stream that is not a recognised image comes back empty, for
/// the caller to reject. Read failures are errors, never an "absent" result. An EXIF block that
/// exists but cannot be parsed makes GPS invalid, since its absence cannot be confirmed.
pub fn extract<R: BufRead + Seek>(reader: &mut R) -> std::io::Result<Extracted> {
    let mut out = Extracted::default();
    match imagesize::reader_size(&mut *reader) {
        Ok(size) => {
            out.width = u32::try_from(size.width).ok().filter(|w| *w > 0);
            out.height = u32::try_from(size.height).ok().filter(|h| *h > 0);
        }
        // A header cut short is a damaged file, not a failed read.
        Err(imagesize::ImageError::IoError(e)) if e.kind() != ErrorKind::UnexpectedEof => {
            return Err(e)
        }
        Err(_) => return Ok(out),
    }
    reader.seek(SeekFrom::Start(0))?;
    let exif = match exif::Reader::new().read_from_container(reader) {
        Ok(exif) => exif,
        Err(exif::Error::NotFound(_)) => {
            out.gps = Some(Gps::Absent);
            return Ok(out);
        }
        Err(exif::Error::Io(e)) if e.kind() != ErrorKind::UnexpectedEof => return Err(e),
        Err(_) => {
            out.gps = Some(Gps::Invalid);
            return Ok(out);
        }
    };
    out.make = text(&exif, Tag::Make);
    out.model = text(&exif, Tag::Model);
    out.orientation = exif
        .get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|v| (1..=8).contains(v));
    out.captured = capture(&exif);
    out.gps = Some(gps(&exif));
    Ok(out)
}

fn ascii(exif: &exif::Exif, tag: Tag) -> Option<Vec<u8>> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => parts.first().cloned(),
        _ => None,
    }
}

fn text(exif: &exif::Exif, tag: Tag) -> Option<String> {
    let raw = ascii(exif, tag)?;
    let s = String::from_utf8_lossy(&raw);
    let s = s.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!s.is_empty()).then(|| s.to_string())
}

/// Capture time from DateTimeOriginal, else DateTime. The text is kept as written; the UTC instant
/// is filled only when an offset tag is present and both parse as real calendar values.
fn capture(exif: &exif::Exif) -> Option<Capture> {
    let (tag, offset_tag) = if ascii(exif, Tag::DateTimeOriginal).is_some() {
        (Tag::DateTimeOriginal, Tag::OffsetTimeOriginal)
    } else {
        (Tag::DateTime, Tag::OffsetTime)
    };
    let wall = text(exif, tag)?;
    let offset_text = text(exif, offset_tag);
    let mut dt = exif::DateTime::from_ascii(wall.as_bytes()).ok();
    let offset = match (dt.as_mut(), &offset_text) {
        (Some(dt), Some(o)) => dt
            .parse_offset(o.as_bytes())
            .ok()
            .and(dt.offset)
            .filter(|m| m.abs() <= 14 * 60),
        _ => None,
    };
    let utc = match (&dt, offset) {
        (Some(dt), Some(minutes)) => to_utc(dt, minutes),
        _ => None,
    };
    Some(Capture {
        wall,
        offset: offset.map(format_offset),
        utc,
    })
}

fn format_offset(minutes: i16) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let m = minutes.unsigned_abs();
    format!("{sign}{:02}:{:02}", m / 60, m % 60)
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn to_utc(dt: &exif::DateTime, offset_minutes: i16) -> Option<String> {
    let (y, mo, d) = (i64::from(dt.year), i64::from(dt.month), i64::from(dt.day));
    let valid_day = (1..=12).contains(&mo)
        && d >= 1
        && d <= days_from_civil(y + i64::from(mo == 12), mo % 12 + 1, 1)
            - days_from_civil(y, mo, 1);
    if !valid_day || dt.hour > 23 || dt.minute > 59 || dt.second > 59 {
        return None;
    }
    let local = days_from_civil(y, mo, d) * 86_400
        + i64::from(dt.hour) * 3600
        + i64::from(dt.minute) * 60
        + i64::from(dt.second);
    let t = local - i64::from(offset_minutes) * 60;
    let (yy, mm, dd) = civil_from_days(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    Some(format!(
        "{yy:04}-{mm:02}-{dd:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    ))
}

/// None of the four position tags: absent. Any of them present but not forming a complete,
/// valid position (including a hemisphere reference on its own): invalid.
fn gps(exif: &exif::Exif) -> Gps {
    let lat = exif.get_field(Tag::GPSLatitude, In::PRIMARY);
    let lon = exif.get_field(Tag::GPSLongitude, In::PRIMARY);
    let refs = [Tag::GPSLatitudeRef, Tag::GPSLongitudeRef]
        .iter()
        .any(|t| exif.get_field(*t, In::PRIMARY).is_some());
    if lat.is_none() && lon.is_none() && !refs {
        return Gps::Absent;
    }
    let coord = |field: Option<&exif::Field>, ref_tag: Tag, pos: u8, neg: u8, max: f64| {
        let Value::Rational(parts) = &field?.value else {
            return None;
        };
        if parts.len() != 3 || parts.iter().any(|r| r.denom == 0) {
            return None;
        }
        let (deg, min, sec) = (parts[0].to_f64(), parts[1].to_f64(), parts[2].to_f64());
        if min >= 60.0 || sec >= 60.0 {
            return None;
        }
        let value = deg + min / 60.0 + sec / 3600.0;
        // Exactly one hemisphere letter; "NORTH" or "N1" is malformed, not north.
        let sign = match text(exif, ref_tag)?.as_bytes() {
            [c] if c.to_ascii_uppercase() == pos => 1.0,
            [c] if c.to_ascii_uppercase() == neg => -1.0,
            _ => return None,
        };
        (value.is_finite() && value <= max).then_some(sign * value)
    };
    match (
        coord(lat, Tag::GPSLatitudeRef, b'N', b'S', 90.0),
        coord(lon, Tag::GPSLongitudeRef, b'E', b'W', 180.0),
    ) {
        (Some(lat), Some(lon)) => Gps::Located {
            lat,
            // -180 and 180 are one meridian; the catalog stores it once.
            lon: if lon == 180.0 { -180.0 } else { lon },
        },
        _ => Gps::Invalid,
    }
}

#[cfg(test)]
pub mod fixtures {
    //! Synthetic JPEG- and PNG-shaped files with text-defined EXIF, built in memory. They carry valid
    //! headers and metadata but no image data, which is enough for the metadata reader.
    use exif::experimental::Writer;
    use exif::{Field, In, Rational, Tag, Value};

    #[derive(Default, Clone)]
    pub struct Spec {
        pub datetime_original: Option<&'static str>,
        pub offset_original: Option<&'static str>,
        pub make: Option<&'static str>,
        pub model: Option<&'static str>,
        pub orientation: Option<u16>,
        /// ((d, m, s), ref) using whole-number rationals; `None` leaves the tag out.
        pub lat: Option<([(u32, u32); 3], &'static str)>,
        pub lon: Option<([(u32, u32); 3], &'static str)>,
        pub size: (u16, u16),
        /// A latitude hemisphere tag with no latitude, for malformed-GPS cases.
        pub lat_ref_only: Option<&'static str>,
    }

    fn ascii(tag: Tag, s: &str) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![s.as_bytes().to_vec()]),
        }
    }

    fn dms(tag: Tag, parts: [(u32, u32); 3]) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(
                parts
                    .iter()
                    .map(|&(num, denom)| Rational { num, denom })
                    .collect(),
            ),
        }
    }

    /// The EXIF block (a TIFF structure) for `spec`.
    fn tiff(spec: &Spec) -> Vec<u8> {
        let mut fields = Vec::new();
        if let Some(v) = spec.datetime_original {
            fields.push(ascii(Tag::DateTimeOriginal, v));
        }
        if let Some(v) = spec.offset_original {
            fields.push(ascii(Tag::OffsetTimeOriginal, v));
        }
        if let Some(v) = spec.make {
            fields.push(ascii(Tag::Make, v));
        }
        if let Some(v) = spec.model {
            fields.push(ascii(Tag::Model, v));
        }
        if let Some(v) = spec.orientation {
            fields.push(Field {
                tag: Tag::Orientation,
                ifd_num: In::PRIMARY,
                value: Value::Short(vec![v]),
            });
        }
        if let Some((parts, r)) = spec.lat {
            fields.push(dms(Tag::GPSLatitude, parts));
            fields.push(ascii(Tag::GPSLatitudeRef, r));
        }
        if let Some((parts, r)) = spec.lon {
            fields.push(dms(Tag::GPSLongitude, parts));
            fields.push(ascii(Tag::GPSLongitudeRef, r));
        }
        if let Some(r) = spec.lat_ref_only {
            fields.push(ascii(Tag::GPSLatitudeRef, r));
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        let mut writer = Writer::new();
        for f in &fields {
            writer.push_field(f);
        }
        writer.write(&mut tiff, false).expect("write exif");
        tiff.into_inner()
    }

    /// A decodable JPEG of `spec.size` (red top-left quarter, blue elsewhere) carrying `spec`'s EXIF.
    pub fn real_jpeg(spec: &Spec) -> Vec<u8> {
        let (w, h) = (u32::from(spec.size.0), u32::from(spec.size.1));
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            if x < w / 2 && y < h / 2 {
                image::Rgb([220, 30, 30])
            } else {
                image::Rgb([40, 60, 160])
            }
        });
        let mut body = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut body, 85)
            .encode_image(&img)
            .expect("encode jpeg");
        let tiff = tiff(spec);
        let mut out = body[..2].to_vec(); // SOI
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&tiff);
        out.extend_from_slice(&body[2..]);
        out
    }

    /// Header and EXIF only, with no pixel data: enough for the metadata reader, not a usable image.
    pub fn jpeg(spec: &Spec) -> Vec<u8> {
        let tiff = tiff(spec);

        let mut out = vec![0xFF, 0xD8]; // SOI
        let app1_len = (2 + 6 + tiff.len()) as u16;
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&app1_len.to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&tiff);
        // SOF0 header: 8-bit precision, height, width, one component.
        let (w, h) = spec.size;
        out.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        out.extend_from_slice(&h.to_be_bytes());
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&[0x01, 0x01, 0x11, 0x00]);
        out.extend_from_slice(&[0xFF, 0xD9]); // EOI
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    fn png_with(width: u32, height: u32, exif: Option<&[u8]>) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = width.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 0, 0, 0, 0]); // 8-bit greyscale
        chunk(&mut out, b"IHDR", &ihdr);
        if let Some(tiff) = exif {
            chunk(&mut out, b"eXIf", tiff);
        }
        chunk(&mut out, b"IEND", &[]);
        out
    }

    /// A PNG header with `spec`'s EXIF in an eXIf chunk and no pixel data.
    pub fn png(spec: &Spec) -> Vec<u8> {
        let (w, h) = spec.size;
        png_with(u32::from(w), u32::from(h), Some(&tiff(spec)))
    }

    pub fn png_without_exif(width: u32, height: u32) -> Vec<u8> {
        png_with(width, height, None)
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{jpeg, png, png_without_exif, Spec};
    use super::*;
    use std::io::Cursor;

    fn read(spec: &Spec) -> Extracted {
        extract(&mut Cursor::new(jpeg(spec))).unwrap()
    }

    fn full() -> Spec {
        Spec {
            datetime_original: Some("2024:06:01 14:30:05"),
            offset_original: Some("+02:00"),
            make: Some("Fabricated Camera Co"),
            model: Some("FC-1"),
            orientation: Some(6),
            lat: Some(([(48, 1), (51, 1), (30, 1)], "N")),
            lon: Some(([(2, 1), (17, 1), (40, 1)], "E")),
            size: (4000, 3000),
            lat_ref_only: None,
        }
    }

    #[test]
    fn reads_every_field_and_the_full_timestamp() {
        let e = read(&full());
        // The whole timestamp and offset are compared, not only the year (PR #8 review note).
        assert_eq!(
            e.captured,
            Some(Capture {
                wall: "2024:06:01 14:30:05".into(),
                offset: Some("+02:00".into()),
                utc: Some("2024-06-01T12:30:05Z".into()),
            })
        );
        assert_eq!(e.make.as_deref(), Some("Fabricated Camera Co"));
        assert_eq!(e.model.as_deref(), Some("FC-1"));
        assert_eq!(e.orientation, Some(6));
        assert_eq!((e.width, e.height), (Some(4000), Some(3000)));
        let Gps::Located { lat, lon } = e.gps() else {
            panic!("expected a location, got {:?}", e.gps)
        };
        assert!((lat - (48.0 + 51.0 / 60.0 + 30.0 / 3600.0)).abs() < 1e-9);
        assert!((lon - (2.0 + 17.0 / 60.0 + 40.0 / 3600.0)).abs() < 1e-9);
    }

    #[test]
    fn offset_crossing_midnight_and_negative_offsets() {
        let mut s = full();
        s.datetime_original = Some("2024:01:01 01:15:00");
        s.offset_original = Some("+05:30");
        assert_eq!(
            read(&s).captured.unwrap().utc.as_deref(),
            Some("2023-12-31T19:45:00Z")
        );
        s.datetime_original = Some("2024:02:28 22:00:00");
        s.offset_original = Some("-03:00");
        assert_eq!(
            read(&s).captured.unwrap().utc.as_deref(),
            Some("2024-02-29T01:00:00Z")
        );
    }

    #[test]
    fn no_offset_keeps_wall_time_without_inventing_an_instant() {
        let mut s = full();
        s.offset_original = None;
        let c = read(&s).captured.unwrap();
        assert_eq!(c.wall, "2024:06:01 14:30:05");
        assert_eq!((c.offset, c.utc), (None, None));
    }

    #[test]
    fn impossible_dates_keep_text_but_no_instant() {
        let mut s = full();
        s.datetime_original = Some("2023:02:29 10:00:00");
        let c = read(&s).captured.unwrap();
        assert_eq!(c.wall, "2023:02:29 10:00:00");
        assert_eq!(c.utc, None);
    }

    #[test]
    fn zero_position_is_located_not_absent() {
        let mut s = full();
        s.lat = Some(([(0, 1), (0, 1), (0, 1)], "N"));
        s.lon = Some(([(0, 1), (0, 1), (0, 1)], "E"));
        assert_eq!(read(&s).gps(), Gps::Located { lat: 0.0, lon: 0.0 });
    }

    #[test]
    fn southern_and_western_positions_are_negative() {
        let mut s = full();
        s.lat = Some(([(33, 1), (52, 1), (0, 1)], "S"));
        s.lon = Some(([(151, 1), (12, 1), (0, 1)], "W"));
        let Gps::Located { lat, lon } = read(&s).gps() else {
            panic!()
        };
        assert!(lat < 0.0 && lon < 0.0);
    }

    #[test]
    fn missing_gps_is_absent_and_broken_gps_is_invalid() {
        let mut s = full();
        s.lat = None;
        s.lon = None;
        assert_eq!(read(&s).gps(), Gps::Absent);

        let broken = [
            // Only one coordinate.
            Spec {
                lon: None,
                ..full()
            },
            // Zero denominator.
            Spec {
                lat: Some(([(48, 0), (0, 1), (0, 1)], "N")),
                ..full()
            },
            // Out of range.
            Spec {
                lat: Some(([(95, 1), (0, 1), (0, 1)], "N")),
                ..full()
            },
            // Minutes of 60 or more.
            Spec {
                lon: Some(([(2, 1), (75, 1), (0, 1)], "E")),
                ..full()
            },
            // Unknown reference letter.
            Spec {
                lat: Some(([(48, 1), (0, 1), (0, 1)], "X")),
                ..full()
            },
        ];
        for (i, spec) in broken.iter().enumerate() {
            assert_eq!(read(spec).gps(), Gps::Invalid, "case {i}");
        }
    }

    #[test]
    fn antimeridian_is_stored_once() {
        let s = Spec {
            lon: Some(([(180, 1), (0, 1), (0, 1)], "E")),
            ..full()
        };
        let Gps::Located { lon, .. } = read(&s).gps() else {
            panic!()
        };
        assert_eq!(lon, -180.0);
    }

    #[test]
    fn out_of_range_orientation_is_dropped() {
        let s = Spec {
            orientation: Some(9),
            ..full()
        };
        assert_eq!(read(&s).orientation, None);
    }

    #[test]
    fn corrupt_and_non_image_input_never_panics() {
        let mut good = jpeg(&full());
        for cut in [0, 2, 10, 40, good.len() / 2] {
            let e = extract(&mut Cursor::new(good[..cut].to_vec())).unwrap();
            assert_eq!(e.captured, None, "cut at {cut}");
        }
        let e = extract(&mut Cursor::new(b"plain text, not an image".to_vec())).unwrap();
        assert_eq!(
            e,
            Extracted::default(),
            "not an image: nothing, for the caller to reject"
        );
        good[20] ^= 0xFF;
        let _ = extract(&mut Cursor::new(good));
    }

    #[test]
    fn no_exif_is_absent_but_a_broken_exif_block_is_invalid() {
        // SOI + SOF0 + EOI: a JPEG header with no EXIF at all.
        let mut bare = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0, 10, 0, 20];
        bare.extend_from_slice(&[0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        let e = extract(&mut Cursor::new(bare)).unwrap();
        assert_eq!(
            (e.width, e.height, e.gps()),
            (Some(20), Some(10), Gps::Absent)
        );

        // A real EXIF segment whose TIFF header is damaged.
        let mut broken = jpeg(&full());
        let tiff = broken.windows(6).position(|w| w == b"Exif\0\0").unwrap() + 6;
        broken[tiff..tiff + 4].copy_from_slice(b"XXXX");
        let e = extract(&mut Cursor::new(broken)).unwrap();
        assert_eq!((e.width, e.gps()), (Some(4000), Gps::Invalid));
    }

    #[test]
    fn reference_only_or_wordy_hemispheres_are_invalid() {
        let ref_only = Spec {
            lat: None,
            lon: None,
            lat_ref_only: Some("N"),
            ..full()
        };
        assert_eq!(read(&ref_only).gps(), Gps::Invalid);
        for wordy in ["NORTH", "N1", ""] {
            let s = Spec {
                lat: Some(([(48, 1), (0, 1), (0, 1)], wordy)),
                ..full()
            };
            assert_eq!(read(&s).gps(), Gps::Invalid, "{wordy:?}");
        }
    }

    #[test]
    fn png_with_exif_reads_like_jpeg() {
        let e = extract(&mut Cursor::new(png(&full()))).unwrap();
        let c = e.captured.clone().unwrap();
        assert_eq!((e.width, e.height), (Some(4000), Some(3000)));
        assert_eq!(c.utc.as_deref(), Some("2024-06-01T12:30:05Z"));
        assert_eq!(c.offset.as_deref(), Some("+02:00"));
        let Gps::Located { lat, lon } = e.gps() else {
            panic!("{:?}", e.gps)
        };
        assert!((lat - (48.0 + 51.0 / 60.0 + 30.0 / 3600.0)).abs() < 1e-9);
        assert!((lon - (2.0 + 17.0 / 60.0 + 40.0 / 3600.0)).abs() < 1e-9);

        let plain = extract(&mut Cursor::new(png_without_exif(16, 9))).unwrap();
        assert_eq!(
            (plain.width, plain.height, plain.gps()),
            (Some(16), Some(9), Gps::Absent)
        );
    }

    #[test]
    fn hash_is_stable_and_streams() {
        let data = vec![7u8; 200_000];
        let (a, size) = content_hash(Cursor::new(&data)).unwrap();
        let (b, _) = content_hash(Cursor::new(&data)).unwrap();
        assert_eq!((a.len(), size), (64, 200_000));
        assert_eq!(a, b);
        let (c, _) = content_hash(Cursor::new(&data[1..])).unwrap();
        assert_ne!(a, c);
        // FIPS 180-2 known answer, so the fingerprint matches `sha256sum` output.
        let (abc, _) = content_hash(Cursor::new(b"abc")).unwrap();
        assert_eq!(
            abc,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
