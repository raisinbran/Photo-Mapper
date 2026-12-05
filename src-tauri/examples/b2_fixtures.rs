//! Writes synthetic photos for the native B2 import check into an empty folder:
//! `cargo run --example b2_fixtures -- <empty folder>`. Every image is generated here (coloured
//! blocks, invented positions); nothing comes from a real camera. Not part of the app build.

use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, Rgb, RgbImage};
use std::path::Path;

fn ascii(tag: Tag, s: &str) -> Field {
    Field {
        tag,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![s.as_bytes().to_vec()]),
    }
}

fn dms(tag: Tag, v: f64) -> Field {
    let v = v.abs();
    let d = v.trunc();
    let m = ((v - d) * 60.0).trunc();
    let s = ((v - d) * 60.0 - m) * 60.0;
    let r = |num: u32, denom: u32| Rational { num, denom };
    Field {
        tag,
        ifd_num: In::PRIMARY,
        value: Value::Rational(vec![
            r(d as u32, 1),
            r(m as u32, 1),
            r((s * 100.0).round() as u32, 100),
        ]),
    }
}

/// A 1200x800 image, red in the top-left quarter so orientation is visible in previews.
fn picture(shade: u8) -> RgbImage {
    RgbImage::from_fn(1200, 800, |x, y| {
        if x < 600 && y < 400 {
            Rgb([220, 30, 30])
        } else {
            Rgb([40, 60, shade])
        }
    })
}

fn jpeg(shade: u8, gps: Option<(f64, f64)>, orientation: Option<u16>) -> Vec<u8> {
    let mut fields = vec![
        ascii(Tag::Make, "Synthetic"),
        ascii(Tag::Model, "Fixture"),
        ascii(Tag::DateTimeOriginal, "2024:06:01 14:30:05"),
        ascii(Tag::OffsetTimeOriginal, "+02:00"),
    ];
    if let Some(o) = orientation {
        fields.push(Field {
            tag: Tag::Orientation,
            ifd_num: In::PRIMARY,
            value: Value::Short(vec![o]),
        });
    }
    if let Some((lat, lon)) = gps {
        fields.push(dms(Tag::GPSLatitude, lat));
        fields.push(ascii(
            Tag::GPSLatitudeRef,
            if lat < 0.0 { "S" } else { "N" },
        ));
        fields.push(dms(Tag::GPSLongitude, lon));
        fields.push(ascii(
            Tag::GPSLongitudeRef,
            if lon < 0.0 { "W" } else { "E" },
        ));
    }
    let mut tiff = std::io::Cursor::new(Vec::new());
    let mut writer = Writer::new();
    for f in &fields {
        writer.push_field(f);
    }
    writer.write(&mut tiff, false).expect("write exif");
    let tiff = tiff.into_inner();

    let mut body = Vec::new();
    JpegEncoder::new_with_quality(&mut body, 85)
        .encode_image(&picture(shade))
        .expect("encode jpeg");
    let mut out = body[..2].to_vec(); // SOI
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out.extend_from_slice(&body[2..]);
    out
}

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: b2_fixtures <empty folder>");
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).expect("create folder");
    assert!(
        std::fs::read_dir(dir)
            .expect("read folder")
            .next()
            .is_none(),
        "the folder must be empty"
    );
    let write = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).expect(name);
    // Invented positions: two hemispheres each way, a pair close together, and 0,0.
    let places = [
        ("north-east.jpg", 48.8584, 2.2945),
        ("north-west.jpg", 40.6892, -74.0445),
        ("south-east.jpg", -33.8568, 151.2153),
        ("south-west.jpg", -22.9519, -43.2105),
        ("near-a.jpg", 35.6586, 139.7454),
        ("near-b.jpg", 35.6590, 139.7460),
        ("zero.jpg", 0.0, 0.0),
    ];
    for (i, (name, lat, lon)) in places.iter().enumerate() {
        write(name, &jpeg(100 + i as u8 * 20, Some((*lat, *lon)), Some(1)));
    }
    write("turned.jpg", &jpeg(200, Some((51.5007, -0.1246)), Some(6)));
    write("no-location.jpg", &jpeg(90, None, None));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(picture(160))
        .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
        .expect("encode png");
    write("plain.png", &png);
    write(
        "copy-of-north-east.jpg",
        &std::fs::read(dir.join("north-east.jpg")).unwrap(),
    );
    write("not-really.jpg", b"synthetic text, not an image");
    write("notes.txt", b"synthetic text");
    println!("wrote 13 synthetic files to {}", dir.display());
}
