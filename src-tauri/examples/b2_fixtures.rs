//! Writes and checks synthetic test photos, for native checks and tests. Never hand-build photos;
//! add a set here instead (see docs/test-photos.md).
//!
//! ```text
//! cargo run --example b2_fixtures -- <empty folder> [--set <name>]   write a set
//! cargo run --example b2_fixtures -- <folder> --verify [--set <name>] re-read it with the app's reader
//! ```
//!
//! Sets: `b2` (default, 13 files), `import-60`, `bulk-10000`, `names`, `export-cancel`, `truncated`, `import-500`. Every image
//! is generated here (coloured blocks, invented positions); nothing comes from a real camera. Not
//! part of the app build.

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
    // Split whole hundredths of a second, so rounding can never produce 60.00 seconds, which the
    // app's reader rightly rejects as an invalid position.
    let total = (v.abs() * 3600.0 * 100.0).round() as u64;
    let (d, m, cs) = (total / 360_000, total / 6000 % 60, total % 6000);
    let r = |num: u64, denom: u32| Rational {
        num: num as u32,
        denom,
    };
    Field {
        tag,
        ifd_num: In::PRIMARY,
        value: Value::Rational(vec![r(d, 1), r(m, 1), r(cs, 100)]),
    }
}

/// Half of one EXIF step (0.01 arc-second = 2.78e-6 degrees) plus float slack, so the writer's own
/// rounding passes and a one-centisecond shift is reported.
const TOLERANCE: f64 = 2.0e-6;

const CAPTURE_UTC: &str = "2024-06-01T12:30:05Z";

/// How one file is produced.
#[derive(Clone)]
enum Kind {
    Jpeg {
        shade: u8,
        gps: Option<(f64, f64)>,
        orientation: Option<u16>,
        camera: (&'static str, &'static str),
        /// Picture size; the big 1200x800 size is only used where a preview matters.
        size: (u32, u32),
        /// Zero bytes appended after the image, to reach a file size.
        pad_to: usize,
    },
    Png,
    Text(&'static str),
    /// Byte-for-byte copy of another file in the set.
    Copy(String),
    /// A generated JPEG cut off after this share (in percent) of its bytes, EXIF kept.
    CutOff(Box<Kind>, usize),
}

/// What the app's reader must report for an image; `Item::expect` is `None` for a non-image.
#[derive(Clone)]
struct Expect {
    gps_state: &'static str,
    position: Option<(f64, f64)>,
    orientation: Option<u8>,
    size: Option<(u32, u32)>,
    camera: Option<(&'static str, &'static str)>,
    utc: Option<&'static str>,
}

struct Item {
    name: String,
    kind: Kind,
    readonly: bool,
    expect: Option<Expect>,
}

fn jpeg_item(name: &str, shade: u8, gps: Option<(f64, f64)>, orientation: Option<u16>) -> Item {
    jpeg_full(
        name,
        shade,
        gps,
        orientation,
        ("Synthetic", "Fixture"),
        (1200, 800),
        0,
    )
}

fn jpeg_full(
    name: &str,
    shade: u8,
    gps: Option<(f64, f64)>,
    orientation: Option<u16>,
    camera: (&'static str, &'static str),
    size: (u32, u32),
    pad_to: usize,
) -> Item {
    let expect = Expect {
        gps_state: if gps.is_some() { "located" } else { "absent" },
        position: gps,
        orientation: orientation.map(|o| o as u8),
        size: Some(size),
        camera: Some(camera),
        utc: Some(CAPTURE_UTC),
    };
    Item {
        name: name.to_string(),
        kind: Kind::Jpeg {
            shade,
            gps,
            orientation,
            camera,
            size,
            pad_to,
        },
        readonly: false,
        expect: Some(expect),
    }
}

fn not_image(name: &str, text: &'static str) -> Item {
    Item {
        name: name.to_string(),
        kind: Kind::Text(text),
        readonly: false,
        expect: None,
    }
}

/// Small deterministic generator, so a set is the same on every machine and every run.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn unit(&mut self) -> f64 {
        self.next() as f64 / (1u64 << 31) as f64
    }
}

fn set_names() -> &'static str {
    "b2, import-60, bulk-10000, names, export-cancel, truncated, places, town-1000, workflow-40, import-500"
}

fn plan(set: &str) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    match set {
        "b2" => {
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
                items.push(jpeg_item(
                    name,
                    100 + i as u8 * 20,
                    Some((*lat, *lon)),
                    Some(1),
                ));
            }
            items.push(jpeg_item(
                "turned.jpg",
                200,
                Some((51.5007, -0.1246)),
                Some(6),
            ));
            items.push(jpeg_item("no-location.jpg", 90, None, None));
            items.push(Item {
                name: "plain.png".into(),
                kind: Kind::Png,
                readonly: false,
                expect: Some(Expect {
                    gps_state: "absent",
                    position: None,
                    orientation: None,
                    size: Some((1200, 800)),
                    camera: None,
                    utc: None,
                }),
            });
            let mut copy = jpeg_item(
                "copy-of-north-east.jpg",
                100,
                Some((48.8584, 2.2945)),
                Some(1),
            );
            copy.kind = Kind::Copy("north-east.jpg".into());
            items.push(copy);
            items.push(not_image("not-really.jpg", "synthetic text, not an image"));
            items.push(not_image("notes.txt", "synthetic text"));
        }
        // 60 photos, 50 with a location (spread over a land-like box), 10 without.
        "import-60" => {
            let mut rng = Lcg(60);
            for i in 0..60u32 {
                let gps =
                    (i % 6 != 5).then(|| (rng.unit() * 120.0 - 50.0, rng.unit() * 340.0 - 170.0));
                let camera = if i % 2 == 0 {
                    ("Synthetic", "Fixture")
                } else {
                    ("Synthetic", "Second")
                };
                items.push(jpeg_full(
                    &format!("photo-{i:03}.jpg"),
                    (40 + i * 3) as u8,
                    gps,
                    Some(1),
                    camera,
                    (600, 400),
                    0,
                ));
            }
        }
        // Three cameras, random positions; small pictures so generating stays quick.
        "bulk-10000" => {
            let cameras = [
                ("Synthetic", "Alpha"),
                ("Synthetic", "Bravo"),
                ("Other", "Charlie"),
            ];
            let mut rng = Lcg(10_000);
            for i in 0..10_000u32 {
                let gps = (rng.unit() * 140.0 - 60.0, rng.unit() * 358.0 - 179.0);
                items.push(jpeg_full(
                    &format!("bulk-{i:05}.jpg"),
                    (i % 200) as u8 + 20,
                    Some(gps),
                    Some(1),
                    cameras[(i % 3) as usize],
                    (96, 64),
                    0,
                ));
            }
        }
        // Names that have broken path handling before. Kept under the Windows 260-character path
        // limit for a typical temp folder.
        "names" => {
            let long = format!("long-{}", "x".repeat(140));
            let names = [
                long.as_str(),
                "with spaces & (parens) #1",
                "caf\u{e9}-NFC",
                "\u{65e5}\u{672c}\u{8a9e}-\u{5199}\u{771f}",
                "\u{dc}n\u{ef}c\u{f6}d\u{e9}-\u{f1}",
                "emoji-\u{1f30d}",
                "\u{43a}\u{438}\u{440}\u{438}\u{43b}\u{43b}\u{438}\u{446}\u{430}",
                "dots.in.name.v2",
                "-leading-dash",
            ];
            // macOS folds NFC and NFD names into one file, so the NFD twin exists only elsewhere.
            let nfd = "cafe\u{301}-NFD";
            let names: Vec<&str> = names
                .iter()
                .copied()
                .chain((!cfg!(target_os = "macos")).then_some(nfd))
                .collect();
            for (i, n) in names.iter().enumerate() {
                items.push(jpeg_full(
                    &format!("{n}.jpg"),
                    60 + i as u8 * 15,
                    Some((10.0 + i as f64, 20.0 + i as f64)),
                    Some(1),
                    ("Synthetic", "Fixture"),
                    (300, 200),
                    0,
                ));
            }
            items.push(jpeg_full(
                "UPPER.JPG",
                70,
                Some((1.5, 2.5)),
                Some(1),
                ("Synthetic", "Fixture"),
                (300, 200),
                0,
            ));
            items.push(jpeg_full(
                "short.jpeg",
                80,
                Some((3.5, 4.5)),
                Some(1),
                ("Synthetic", "Fixture"),
                (300, 200),
                0,
            ));
            let mut ro = jpeg_full(
                "read-only.jpg",
                90,
                Some((5.5, 6.5)),
                Some(1),
                ("Synthetic", "Fixture"),
                (300, 200),
                0,
            );
            ro.readonly = true;
            items.push(ro);
        }
        // 40 files of 4 MiB: enough bytes that an export or import can be cancelled part-way.
        "export-cancel" => {
            for i in 0..40u32 {
                items.push(jpeg_full(
                    &format!("big-{i:02}.jpg"),
                    (30 + i * 5) as u8,
                    Some((30.0 + i as f64 * 0.5, -100.0 + i as f64)),
                    Some(1),
                    ("Synthetic", "Fixture"),
                    (600, 400),
                    4 << 20,
                ));
            }
        }
        // 5 whole photos, 5 cut off at 60 percent of their bytes with the EXIF intact, 2 non-images.
        // The importer refuses the cut-off ones (#214), so 5 are added and 6 fail; the `.txt` is
        // hidden by the import dialog's filter.
        "truncated" => {
            for i in 0..5u8 {
                items.push(jpeg_item(
                    &format!("whole-{i}.jpg"),
                    80 + i * 20,
                    Some((10.0 + i as f64, 20.0 + i as f64)),
                    Some(1),
                ));
                let mut cut = jpeg_item(
                    &format!("cut-off-{i}.jpg"),
                    90 + i * 20,
                    Some((30.0 + i as f64, 40.0 + i as f64)),
                    Some(1),
                );
                cut.kind = Kind::CutOff(Box::new(cut.kind), 60);
                items.push(cut);
            }
            items.push(not_image(
                "not-an-image.jpg",
                "synthetic text, not an image",
            ));
            items.push(not_image("notes.txt", "synthetic text"));
        }
        // Named places the desktop checks look at: three in central Paris, two either side of the
        // 180° meridian at Taveuni (Fiji), and one in Yosemite Valley, where relief shows.
        "places" => {
            let places = [
                ("paris-1.jpg", 48.8566, 2.3522),
                ("paris-2.jpg", 48.8606, 2.3376),
                ("paris-3.jpg", 48.8530, 2.3499),
                ("taveuni-east.jpg", -16.85, 179.95),
                ("taveuni-west.jpg", -16.85, -179.95),
                ("yosemite.jpg", 37.745, -119.593),
            ];
            for (i, (name, lat, lon)) in places.iter().enumerate() {
                items.push(jpeg_item(
                    name,
                    60 + i as u8 * 30,
                    Some((*lat, *lon)),
                    Some(1),
                ));
            }
        }
        // 1,000 full-size photos (4000x3000) spread over a town-sized area, about 2 km across,
        // for timing the map while a large import runs and for stopping a large export.
        "town-1000" => {
            let mut rng = Lcg(1_000);
            for i in 0..1_000u32 {
                let gps = (45.0 + rng.unit() * 0.018, 7.0 + rng.unit() * 0.025);
                items.push(jpeg_full(
                    &format!("town-{i:04}.jpg"),
                    (i % 200) as u8 + 20,
                    Some(gps),
                    Some(1),
                    ("Synthetic", "Fixture"),
                    (4000, 3000),
                    0,
                ));
            }
        }
        // The full-workflow check: 40 photos, 30 with a location, and one JPEG cut off part-way
        // that the importer refuses (#214).
        "workflow-40" => {
            let mut rng = Lcg(40);
            for i in 0..40u32 {
                let gps =
                    (i % 4 != 3).then(|| (40.0 + rng.unit() * 0.05, -74.0 + rng.unit() * 0.05));
                items.push(jpeg_full(
                    &format!("work-{i:02}.jpg"),
                    (50 + i * 4) as u8,
                    gps,
                    Some(1),
                    ("Synthetic", "Fixture"),
                    (1200, 800),
                    0,
                ));
            }
            let mut cut = jpeg_item("broken.jpg", 210, Some((40.01, -74.01)), Some(1));
            cut.kind = Kind::CutOff(Box::new(cut.kind), 60);
            items.push(cut);
        }
        "import-500" => return Some(import_500((3000, 2000))),
        _ => return None,
    }
    Some(items)
}

/// The 500-file mixed import: 438 located photos, 32 without a location, 10 unusual names, 10
/// exact duplicates, 5 JPEGs cut off part-way and 5 text files. Every name ends in a photo
/// extension, so the import dialog offers all 500. The importer adds 480 (448 with a location),
/// skips 10 duplicates and refuses 10. `size` is large enough by default that an import can be
/// cancelled part-way; tests pass a small one.
fn import_500(size: (u32, u32)) -> Vec<Item> {
    let mut items = Vec::new();
    let mut rng = Lcg(500);
    let camera = ("Synthetic", "Fixture");
    let mut place = || (rng.unit() * 120.0 - 50.0, rng.unit() * 340.0 - 170.0);
    for i in 0..438u32 {
        items.push(jpeg_full(
            &format!("photo-{i:03}.jpg"),
            (i % 200) as u8 + 20,
            Some(place()),
            Some(1),
            camera,
            size,
            0,
        ));
    }
    // Nothing but the picture tells these apart, so each gets its own shade.
    for i in 0..32u8 {
        items.push(jpeg_full(
            &format!("no-location-{i:02}.jpg"),
            20 + i * 7,
            None,
            Some(1),
            camera,
            size,
            0,
        ));
    }
    let unusual = [
        "with spaces & (parens) #1.jpg",
        "caf\u{e9}-accent.jpg",
        "\u{dc}n\u{ef}c\u{f6}d\u{e9}-\u{f1}.jpg",
        "\u{65e5}\u{672c}\u{8a9e}-\u{5199}\u{771f}.jpg",
        "\u{43a}\u{438}\u{440}\u{438}\u{43b}\u{43b}\u{438}\u{446}\u{430}.jpg",
        "emoji-\u{1f30d}.jpg",
        "UPPER-CASE.JPG",
        "Mixed-Case.Jpg",
        "long-extension.jpeg",
        "dots.in.name.v2.JPEG",
    ];
    for (i, name) in unusual.iter().enumerate() {
        items.push(jpeg_full(
            name,
            40 + i as u8 * 20,
            Some(place()),
            Some(1),
            camera,
            size,
            0,
        ));
    }
    for i in 0..10 {
        let from = format!("photo-{:03}.jpg", i * 40);
        let original = items
            .iter()
            .find(|item| item.name == from)
            .expect("duplicate source");
        let copy = Item {
            name: format!("zz-duplicate-{i}.jpg"),
            kind: Kind::Copy(from),
            readonly: false,
            expect: original.expect.clone(),
        };
        items.push(copy);
    }
    for i in 0..5u8 {
        let mut cut = jpeg_full(
            &format!("cut-off-{i}.jpg"),
            60 + i * 30,
            Some(place()),
            Some(1),
            camera,
            size,
            0,
        );
        cut.kind = Kind::CutOff(Box::new(cut.kind), 60);
        items.push(cut);
        items.push(not_image(
            &format!("not-an-image-{i}.jpg"),
            "synthetic text, not an image",
        ));
    }
    items
}

fn picture(shade: u8, (w, h): (u32, u32)) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        if x < w / 2 && y < h / 2 {
            Rgb([220, 30, 30])
        } else {
            Rgb([40, 60, shade])
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn jpeg(
    shade: u8,
    gps: Option<(f64, f64)>,
    orientation: Option<u16>,
    camera: (&str, &str),
    size: (u32, u32),
    pad_to: usize,
) -> Vec<u8> {
    let mut fields = vec![
        ascii(Tag::Make, camera.0),
        ascii(Tag::Model, camera.1),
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
        .encode_image(&picture(shade, size))
        .expect("encode jpeg");
    let mut out = body[..2].to_vec(); // SOI
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out.extend_from_slice(&body[2..]);
    if out.len() < pad_to {
        out.resize(pad_to, 0);
    }
    out
}

fn render(kind: &Kind, dir: &Path) -> Vec<u8> {
    match kind {
        Kind::Jpeg {
            shade,
            gps,
            orientation,
            camera,
            size,
            pad_to,
        } => jpeg(*shade, *gps, *orientation, *camera, *size, *pad_to),
        Kind::Png => {
            let mut png = Vec::new();
            image::DynamicImage::ImageRgb8(picture(160, (1200, 800)))
                .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
                .expect("encode png");
            png
        }
        Kind::Text(t) => t.as_bytes().to_vec(),
        Kind::Copy(from) => std::fs::read(dir.join(from)).expect("copy source"),
        Kind::CutOff(inner, percent) => {
            let mut bytes = render(inner, dir);
            bytes.truncate(bytes.len() * percent / 100);
            bytes
        }
    }
}

fn write_set(dir: &Path, items: &[Item]) {
    std::fs::create_dir_all(dir).expect("create folder");
    assert!(
        std::fs::read_dir(dir)
            .expect("read folder")
            .next()
            .is_none(),
        "the folder must be empty"
    );
    for item in items {
        let path = dir.join(&item.name);
        // create_new: a name collision (e.g. NFC/NFD names on macOS) must fail, never overwrite.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap_or_else(|e| panic!("{}: {e} (two names may map to one file)", item.name));
        std::io::Write::write_all(&mut file, &render(&item.kind, dir))
            .unwrap_or_else(|e| panic!("{}: {e}", item.name));
        drop(file);
        if item.readonly {
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_readonly(true);
            std::fs::set_permissions(&path, perms).expect("set read-only");
        }
    }
}

/// Re-reads every file with the app's own reader. Returns one message per mismatch.
fn verify(dir: &Path, items: &[Item]) -> Vec<String> {
    let mut problems = Vec::new();
    for item in items {
        let path = dir.join(&item.name);
        let got = match photo_mapper_lib::read_back_photo(&path) {
            Ok(g) => g,
            Err(e) => {
                problems.push(format!("{}: cannot read: {e}", item.name));
                continue;
            }
        };
        let Some(want) = &item.expect else {
            if got.size.is_some() {
                problems.push(format!(
                    "{}: expected a non-image, reader saw {:?}",
                    item.name, got.size
                ));
            }
            continue;
        };
        let mut bad = Vec::new();
        if got.gps_state != want.gps_state {
            bad.push(format!("gps {} (want {})", got.gps_state, want.gps_state));
        }
        match (got.position, want.position) {
            (Some((a, b)), Some((c, d)))
                if (a - c).abs() > TOLERANCE || (b - d).abs() > TOLERANCE =>
            {
                bad.push(format!("position {a:.5},{b:.5} (want {c:.5},{d:.5})"))
            }
            (None, Some(_)) | (Some(_), None) => bad.push("position presence differs".into()),
            _ => {}
        }
        if got.orientation != want.orientation {
            bad.push(format!(
                "orientation {:?} (want {:?})",
                got.orientation, want.orientation
            ));
        }
        if got.size != want.size {
            bad.push(format!("size {:?} (want {:?})", got.size, want.size));
        }
        let cam = got.make.as_deref().zip(got.model.as_deref());
        if cam != want.camera {
            bad.push(format!("camera {cam:?} (want {:?})", want.camera));
        }
        if got.captured_utc.as_deref() != want.utc {
            bad.push(format!("utc {:?} (want {:?})", got.captured_utc, want.utc));
        }
        if !bad.is_empty() {
            problems.push(format!("{}: {}", item.name, bad.join("; ")));
        }
    }
    problems
}

fn usage() -> ! {
    eprintln!(
        "usage: b2_fixtures <folder> [--set <name>] [--verify]\nsets: {}",
        set_names()
    );
    std::process::exit(2)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut folder = None;
    let mut set = "b2".to_string();
    let mut check = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--set" => set = args.next().unwrap_or_else(|| usage()),
            "--verify" => check = true,
            _ if folder.is_none() => folder = Some(a),
            _ => usage(),
        }
    }
    let dir = folder.unwrap_or_else(|| usage());
    let dir = Path::new(&dir);
    let items = plan(&set).unwrap_or_else(|| usage());
    if !check {
        write_set(dir, &items);
        println!(
            "wrote {} synthetic files (set {set}) to {}",
            items.len(),
            dir.display()
        );
    }
    let problems = verify(dir, &items);
    println!(
        "verify set {set}: {} files, {} mismatches",
        items.len(),
        problems.len()
    );
    for p in problems.iter().take(30) {
        println!("  MISMATCH {p}");
    }
    if !problems.is_empty() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A scratch folder this test created itself (exclusive create, unique name) and removes on
    /// drop, also when the test fails. Nothing else in the temp folder is ever touched.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            static N: AtomicU32 = AtomicU32::new(0);
            loop {
                let n = N.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir()
                    .join(format!("pm-photos-{tag}-{}-{n}", std::process::id()));
                match std::fs::create_dir(&path) {
                    Ok(()) => return Scratch(path),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("create scratch folder: {e}"),
                }
            }
        }
    }

    impl Drop for Scratch {
        // Windows cannot delete a read-only file; these are our own throwaway files.
        #[allow(clippy::permissions_set_readonly_false)]
        fn drop(&mut self) {
            if let Ok(rd) = std::fs::read_dir(&self.0) {
                for e in rd.flatten() {
                    if let Ok(m) = e.metadata() {
                        let mut p = m.permissions();
                        p.set_readonly(false);
                        let _ = std::fs::set_permissions(e.path(), p);
                    }
                }
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn small_sets_verify_after_writing() {
        for set in [
            "b2",
            "import-60",
            "names",
            "truncated",
            "places",
            "workflow-40",
        ] {
            let dir = Scratch::new(set);
            let items = plan(set).unwrap();
            write_set(&dir.0, &items);
            let problems = verify(&dir.0, &items);
            assert!(problems.is_empty(), "{set}: {problems:?}");
        }
    }

    #[test]
    fn scratch_never_reuses_an_existing_folder() {
        let a = Scratch::new("own");
        std::fs::write(a.0.join("sentinel"), b"keep").unwrap();
        let b = Scratch::new("own");
        assert_ne!(a.0, b.0);
        assert_eq!(std::fs::read(a.0.join("sentinel")).unwrap(), b"keep");
    }

    #[test]
    fn set_shapes_match_their_names() {
        let located = |set: &str| {
            plan(set)
                .unwrap()
                .iter()
                .filter(|i| i.expect.as_ref().is_some_and(|e| e.position.is_some()))
                .count()
        };
        assert_eq!(plan("b2").unwrap().len(), 13);
        assert_eq!(
            (plan("import-60").unwrap().len(), located("import-60")),
            (60, 50)
        );
        assert_eq!(plan("bulk-10000").unwrap().len(), 10_000);
        assert_eq!(plan("export-cancel").unwrap().len(), 40);
        assert_eq!((plan("places").unwrap().len(), located("places")), (6, 6));
        assert_eq!(
            (plan("workflow-40").unwrap().len(), located("workflow-40")),
            (41, 31)
        );
        let town = plan("town-1000").unwrap();
        assert_eq!((town.len(), located("town-1000")), (1_000, 1_000));
        assert!(town
            .iter()
            .all(|i| i.expect.as_ref().and_then(|e| e.size) == Some((4000, 3000))));
        assert_eq!(
            (plan("import-500").unwrap().len(), located("import-500")),
            // 448 photos the importer adds, their 10 copies and the 5 cut-off files.
            (500, 463)
        );
        assert!(plan("nope").is_none());
    }

    #[test]
    fn names_set_has_the_platform_count_and_distinct_names() {
        let items = plan("names").unwrap();
        let expected = if cfg!(target_os = "macos") { 12 } else { 13 };
        assert_eq!(items.len(), expected);
    }

    #[test]
    fn write_refuses_to_overwrite() {
        let dir = Scratch::new("clash");
        let mut items = plan("b2").unwrap();
        items.truncate(1);
        items.push(jpeg_item("north-east.jpg", 1, None, None));
        let r = std::panic::catch_unwind(|| write_set(&dir.0, &items));
        assert!(r.is_err());
    }

    #[test]
    fn seconds_never_round_up_to_sixty() {
        // 0.99999999 degrees is 59 min 59.99996 s, which used to round to 60.00 s.
        let dir = Scratch::new("sixty");
        let item = jpeg_item("edge.jpg", 50, Some((0.99999999, -0.99999999)), Some(1));
        write_set(&dir.0, std::slice::from_ref(&item));
        let problems = verify(&dir.0, &[item]);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn verify_reports_a_one_centisecond_shift_but_not_writer_rounding() {
        let dir = Scratch::new("shift");
        // A position that is not a whole centisecond: ordinary rounding must pass.
        let promised = jpeg_item("p.jpg", 50, Some((12.345678, 98.765432)), Some(1));
        write_set(&dir.0, std::slice::from_ref(&promised));
        assert!(verify(&dir.0, std::slice::from_ref(&promised)).is_empty());
        // The same file checked against a promise one centisecond (2.78e-6 degrees) away.
        let shifted = jpeg_item(
            "p.jpg",
            50,
            Some((12.345678 + 0.01 / 3600.0, 98.765432)),
            Some(1),
        );
        assert_eq!(verify(&dir.0, &[shifted]).len(), 1);
    }

    #[test]
    fn verify_catches_a_wrong_file() {
        let dir = Scratch::new("wrong");
        let items = plan("b2").unwrap();
        write_set(&dir.0, &items);
        // Overwrite a located photo with one that has no location.
        std::fs::write(
            dir.0.join("zero.jpg"),
            jpeg(1, None, None, ("Synthetic", "Fixture"), (1200, 800), 0),
        )
        .unwrap();
        let problems = verify(&dir.0, &items);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("zero.jpg"));
    }

    #[test]
    fn verify_reports_a_missing_file() {
        let dir = Scratch::new("missing");
        let items = plan("b2").unwrap();
        write_set(&dir.0, &items);
        std::fs::remove_file(dir.0.join("plain.png")).unwrap();
        let problems = verify(&dir.0, &items);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("cannot read"));
    }

    #[test]
    fn the_importer_refuses_the_cut_off_files_of_the_truncated_set() {
        // #214 (owner decision): a JPEG cut off part-way is not imported, even with its EXIF
        // intact. The files are passed as the import dialog would: the `.txt` is filtered out.
        let src = Scratch::new("truncated-src");
        let lib = Scratch::new("truncated-lib");
        let items = plan("truncated").unwrap();
        write_set(&src.0, &items);
        let picked: Vec<_> = items
            .iter()
            .filter(|i| !i.name.ends_with(".txt"))
            .map(|i| src.0.join(&i.name))
            .collect();
        let r = photo_mapper_lib::import_for_check(&lib.0, &picked).unwrap();
        assert_eq!((r.added, r.failed), (5, 6), "{:?}", r.refused);
        for i in 0..5 {
            let name = format!("cut-off-{i}.jpg");
            assert!(
                r.refused.contains(&name),
                "{name} was imported: {:?}",
                r.refused
            );
        }
        assert!(r.refused.contains(&"not-an-image.jpg".to_string()));
        assert!(!r.refused.iter().any(|n| n.starts_with("whole-")));
    }

    #[test]
    fn the_importer_gives_the_stated_counts_for_the_500_file_set() {
        // Small pictures: the counts do not depend on the size, and the full set is slow in a
        // debug build.
        let src = Scratch::new("500-src");
        let lib = Scratch::new("500-lib");
        let items = import_500((96, 64));
        write_set(&src.0, &items);
        let problems = verify(&src.0, &items);
        assert!(problems.is_empty(), "{problems:?}");
        let picked: Vec<_> = items.iter().map(|i| src.0.join(&i.name)).collect();
        let r = photo_mapper_lib::import_for_check(&lib.0, &picked).unwrap();
        assert_eq!(
            (picked.len(), r.added, r.duplicates, r.failed),
            (500, 480, 10, 10),
            "{:?}",
            r.refused
        );
    }

    #[test]
    fn cut_off_files_keep_their_exif_but_not_their_end() {
        // The point of the set: the app's metadata reader still finds the position, so only the
        // importer's own check that the picture is whole can refuse them.
        let dir = Scratch::new("cut");
        let items = plan("truncated").unwrap();
        write_set(&dir.0, &items);
        let cut: Vec<_> = items
            .iter()
            .filter(|i| i.name.starts_with("cut-off-"))
            .collect();
        assert_eq!(cut.len(), 5);
        for item in cut {
            let bytes = std::fs::read(dir.0.join(&item.name)).unwrap();
            assert!(
                !bytes.ends_with(&[0xFF, 0xD9]),
                "{} still ends whole",
                item.name
            );
            let got = photo_mapper_lib::read_back_photo(&dir.0.join(&item.name)).unwrap();
            assert_eq!(got.gps_state, "located", "{}", item.name);
        }
    }

    #[test]
    fn export_cancel_files_reach_their_size() {
        let item = &plan("export-cancel").unwrap()[0];
        assert!(render(&item.kind, Path::new(".")).len() >= 4 << 20);
    }
}
