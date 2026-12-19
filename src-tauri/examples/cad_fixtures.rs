//! Writes and checks synthetic Civil 3D-style drawings, for native checks and tests. They stand in
//! for real Civil 3D exports, which hold the owner's partly proprietary work (owner decision,
//! 2026-12-19). Never use real exports in checks; add a drawing here instead.
//!
//! ```text
//! cargo run --example cad_fixtures -- <empty folder>           write the set, then verify it
//! cargo run --example cad_fixtures -- <folder> --verify         re-read it with the app's readers
//! ```
//!
//! The set is laid out the way Civil 3D exports such work (LandXML 1.2 alignments with lines,
//! clothoid spirals and circular curves, station equations and a coordinate system; an ASCII DXF
//! with Civil 3D-style layer names, blocks and bulged polylines), but every number is invented
//! here and nothing comes from Autodesk software. Verify reads each file with the app's own
//! readers and compares the drawn points with geometry worked out here independently, by fine
//! numeric integration rather than the readers' method. Not part of the app build.

use photo_mapper_lib::cad::{dxf, landxml, Drawing, Units};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::Path;

/// The readers' curve tolerance, as the app uses it.
const TOLERANCE: f64 = 0.01;

type Pt = [f64; 2];

/// One alignment piece, in file units, heading in radians from east (counterclockwise).
#[derive(Clone, Copy)]
enum Piece {
    Line {
        len: f64,
    },
    /// Clothoid from radius `r0` to `r1` (`f64::INFINITY` for a straight end).
    Spiral {
        len: f64,
        r0: f64,
        r1: f64,
        ccw: bool,
    },
    Curve {
        len: f64,
        radius: f64,
        ccw: bool,
    },
}

struct Alignment {
    name: &'static str,
    start: Pt,
    heading: f64,
    pieces: Vec<Piece>,
}

/// One file of the set: its name and what verify expects of it.
struct Item {
    name: &'static str,
    kind: ItemKind,
}

enum ItemKind {
    LandXml {
        units: Units,
        epsg: u32,
        alignments: Vec<Alignment>,
    },
    Dxf,
}

fn plan() -> Vec<Item> {
    use Piece::*;
    let main = |start: Pt, k: f64| Alignment {
        name: "C3D-Main",
        start,
        heading: 0.3,
        pieces: vec![
            Line { len: 100.0 * k },
            Spiral {
                len: 40.0 * k,
                r0: f64::INFINITY,
                r1: 150.0 * k,
                ccw: true,
            },
            Curve {
                len: 60.0 * k,
                radius: 150.0 * k,
                ccw: true,
            },
            Spiral {
                len: 40.0 * k,
                r0: 150.0 * k,
                r1: f64::INFINITY,
                ccw: true,
            },
            Line { len: 80.0 * k },
        ],
    };
    let reverse = |start: Pt, k: f64| Alignment {
        name: "C3D-Reverse",
        start,
        heading: -0.6,
        pieces: vec![
            Line { len: 50.0 * k },
            Spiral {
                len: 30.0 * k,
                r0: f64::INFINITY,
                r1: 100.0 * k,
                ccw: false,
            },
            Curve {
                len: 45.0 * k,
                radius: 100.0 * k,
                ccw: false,
            },
            Spiral {
                len: 30.0 * k,
                r0: 100.0 * k,
                r1: f64::INFINITY,
                ccw: false,
            },
            Line { len: 20.0 * k },
            Curve {
                len: 50.0 * k,
                radius: 120.0 * k,
                ccw: true,
            },
            Line { len: 60.0 * k },
        ],
    };
    vec![
        Item {
            name: "c3d-alignments-metric.xml",
            kind: ItemKind::LandXml {
                units: Units::Meters,
                epsg: 32610,
                alignments: vec![
                    main([512_340.0, 4_181_220.0], 1.0),
                    reverse([512_600.0, 4_181_500.0], 1.0),
                ],
            },
        },
        Item {
            name: "c3d-alignments-ussurveyfeet.xml",
            kind: ItemKind::LandXml {
                units: Units::UsSurveyFeet,
                epsg: 2227,
                alignments: vec![
                    main([6_012_340.0, 2_081_220.0], 3.28),
                    reverse([6_013_200.0, 2_082_150.0], 3.28),
                ],
            },
        },
        Item {
            name: "c3d-site-feet.dxf",
            kind: ItemKind::Dxf,
        },
    ]
}

/// Heading change per unit length at distance `d` into a piece.
fn curvature(p: &Piece, d: f64) -> f64 {
    match *p {
        Piece::Line { .. } => 0.0,
        Piece::Curve { radius, ccw, .. } => sign(ccw) / radius,
        Piece::Spiral { len, r0, r1, ccw } => {
            let k = |r: f64| if r.is_infinite() { 0.0 } else { sign(ccw) / r };
            k(r0) + (k(r1) - k(r0)) * d / len
        }
    }
}

fn sign(ccw: bool) -> f64 {
    if ccw {
        1.0
    } else {
        -1.0
    }
}

fn piece_len(p: &Piece) -> f64 {
    match *p {
        Piece::Line { len } | Piece::Spiral { len, .. } | Piece::Curve { len, .. } => len,
    }
}

/// Walks a piece from `at`, heading `h`, in `n` midpoint steps of exact heading; returns the
/// points passed (start included) and the end heading.
fn walk(p: &Piece, at: Pt, h: f64, n: usize) -> (Vec<Pt>, f64) {
    let len = piece_len(p);
    let ds = len / n as f64;
    let heading = |d: f64| match *p {
        Piece::Line { .. } => h,
        Piece::Curve { .. } => h + curvature(p, 0.0) * d,
        Piece::Spiral { .. } => {
            let (k0, k1) = (curvature(p, 0.0), curvature(p, len));
            h + k0 * d + (k1 - k0) * d * d / (2.0 * len)
        }
    };
    let mut pts = vec![at];
    let mut q = at;
    for i in 0..n {
        // Simpson's rule on the unit tangent over one step.
        let (a, m, b) = (i as f64 * ds, (i as f64 + 0.5) * ds, (i + 1) as f64 * ds);
        let (ta, tm, tb) = (heading(a), heading(m), heading(b));
        q = [
            q[0] + ds / 6.0 * (ta.cos() + 4.0 * tm.cos() + tb.cos()),
            q[1] + ds / 6.0 * (ta.sin() + 4.0 * tm.sin() + tb.sin()),
        ];
        pts.push(q);
    }
    (pts, heading(len))
}

/// One piece as walked: its start, end, start heading and end heading.
type Walked = (Pt, Pt, f64, f64);

/// The dense true path of an alignment and each piece as walked.
fn trace(a: &Alignment) -> (Vec<Pt>, Vec<Walked>) {
    let mut dense = vec![a.start];
    let mut ends = Vec::new();
    let (mut at, mut h) = (a.start, a.heading);
    for p in &a.pieces {
        let n = (piece_len(p) / 0.01).ceil() as usize;
        let (pts, h1) = walk(p, at, h, n);
        let end = *pts.last().unwrap();
        dense.extend_from_slice(&pts[1..]);
        ends.push((at, end, h, h1));
        at = end;
        h = h1;
    }
    (dense, ends)
}

/// LandXML writes points north first.
fn ne(p: Pt) -> String {
    format!("{:.6} {:.6}", p[1], p[0])
}

fn landxml_text(units: Units, epsg: u32, alignments: &[Alignment]) -> String {
    let unit = match units {
        Units::UsSurveyFeet => {
            r#"<Imperial linearUnit="USSurveyFoot" areaUnit="squareFoot" volumeUnit="cubicYard" angularUnit="decimal degrees" directionUnit="decimal degrees"/>"#
        }
        _ => {
            r#"<Metric linearUnit="meter" areaUnit="squareMeter" volumeUnit="cubicMeter" angularUnit="decimal degrees" directionUnit="decimal degrees"/>"#
        }
    };
    let mut s = String::new();
    let _ = write!(
        s,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<LandXML xmlns=\"http://www.landxml.org/schema/LandXML-1.2\" version=\"1.2\" date=\"2026-12-19\" time=\"00:00:00\">\n <Units>{unit}</Units>\n <CoordinateSystem desc=\"Synthetic fixture\" epsgCode=\"{epsg}\"/>\n <Project name=\"Synthetic site (not a real project)\"/>\n <Application name=\"Photo Mapper cad_fixtures\" desc=\"Synthetic Civil 3D-style export\" version=\"1\"/>\n <Alignments name=\"Site\">\n"
    );
    for a in alignments {
        let (_, ends) = trace(a);
        let total: f64 = a.pieces.iter().map(piece_len).sum();
        let _ = writeln!(
            s,
            "  <Alignment name=\"{}\" length=\"{total:.6}\" staStart=\"1000\">\n   <CoordGeom>",
            a.name
        );
        for (p, (start, end, h0, h1)) in a.pieces.iter().zip(&ends) {
            match *p {
                Piece::Line { len } => {
                    let _ = writeln!(
                        s,
                        "    <Line length=\"{len:.6}\"><Start>{}</Start><End>{}</End></Line>",
                        ne(*start),
                        ne(*end)
                    );
                }
                Piece::Curve { len, radius, ccw } => {
                    let left = h0 + sign(ccw) * PI / 2.0;
                    let c = [
                        start[0] + radius * left.cos(),
                        start[1] + radius * left.sin(),
                    ];
                    let _ = writeln!(
                        s,
                        "    <Curve rot=\"{}\" radius=\"{radius:.6}\" length=\"{len:.6}\" crvType=\"arc\"><Start>{}</Start><Center>{}</Center><End>{}</End></Curve>",
                        if ccw { "ccw" } else { "cw" },
                        ne(*start),
                        ne(c),
                        ne(*end)
                    );
                }
                Piece::Spiral { len, r0, r1, ccw } => {
                    // The PI is where the start and end tangents meet.
                    let (d0, d1) = ([h0.cos(), h0.sin()], [h1.cos(), h1.sin()]);
                    let cross = d0[0] * d1[1] - d0[1] * d1[0];
                    let w = [end[0] - start[0], end[1] - start[1]];
                    let t = (w[0] * d1[1] - w[1] * d1[0]) / cross;
                    let pi = [start[0] + t * d0[0], start[1] + t * d0[1]];
                    let r = |r: f64| {
                        if r.is_infinite() {
                            "INF".to_string()
                        } else {
                            format!("{r:.6}")
                        }
                    };
                    let _ = writeln!(
                        s,
                        "    <Spiral length=\"{len:.6}\" radiusStart=\"{}\" radiusEnd=\"{}\" rot=\"{}\" spiType=\"clothoid\"><Start>{}</Start><PI>{}</PI><End>{}</End></Spiral>",
                        r(r0),
                        r(r1),
                        if ccw { "ccw" } else { "cw" },
                        ne(*start),
                        ne(pi),
                        ne(*end)
                    );
                }
            }
        }
        let _ = writeln!(
            s,
            "   </CoordGeom>\n   <StaEquation staAhead=\"2000\" staBack=\"1100\" staInternal=\"1100\" desc=\"Synthetic station equation\"/>\n  </Alignment>"
        );
    }
    s.push_str(" </Alignments>\n</LandXML>\n");
    s
}

/// A DXF in feet laid out like a Civil 3D site plan: a road centreline with a bulged (arc)
/// segment, a closed property line, a block of a manhole inside a block of a structure, inserted
/// three times, and a plain line on a contour layer.
fn dxf_text() -> String {
    let mut s = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n2\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n",
    );
    s.push_str(
        "0\nBLOCK\n2\nMH\n70\n0\n10\n0\n20\n0\n0\nCIRCLE\n8\n0\n10\n0\n20\n0\n40\n2\n0\nENDBLK\n",
    );
    s.push_str("0\nBLOCK\n2\nSTRUCT\n70\n0\n10\n0\n20\n0\n0\nINSERT\n8\n0\n2\nMH\n10\n5\n20\n0\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n0\n0\nENDBLK\n");
    s.push_str("0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    // Road centreline: straight, then a quarter-circle bulge (tan(pi/8)), then straight.
    s.push_str("0\nLWPOLYLINE\n8\nC-ROAD-CNTR\n90\n4\n70\n0\n10\n6012000\n20\n2081000\n10\n6012200\n20\n2081000\n42\n0.41421356237309503\n10\n6012300\n20\n2081100\n10\n6012300\n20\n2081300\n");
    // Property line, closed.
    s.push_str("0\nLWPOLYLINE\n8\nV-PROP-LINE\n90\n4\n70\n1\n10\n6011950\n20\n2080950\n10\n6012400\n20\n2080950\n10\n6012400\n20\n2081350\n10\n6011950\n20\n2081350\n");
    for (x, y) in [
        (6012050.0, 2081020.0),
        (6012150.0, 2081020.0),
        (6012320.0, 2081200.0),
    ] {
        let _ = write!(
            s,
            "0\nINSERT\n8\nC-STRM-STRC\n2\nSTRUCT\n10\n{x}\n20\n{y}\n"
        );
    }
    s.push_str("0\nLINE\n8\nC-TOPO-MAJR\n10\n6011960\n20\n2081340\n11\n6012390\n21\n2080960\n");
    s.push_str("0\nENDSEC\n0\nEOF\n");
    s
}

/// Writes the set into `dir`. Every name is checked first, and each file is then created new
/// (never through an existing file or link), so a name already taken anywhere in the set leaves
/// nothing written; a write that fails part-way removes the files this call made.
fn write_set(dir: &Path, items: &[Item]) -> Result<(), String> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the folder: {e}"))?;
    for item in items {
        let path = dir.join(item.name);
        // symlink_metadata sees a link itself, even one pointing nowhere.
        if path.symlink_metadata().is_ok() {
            return Err(format!(
                "{} already exists; use an empty folder",
                path.display()
            ));
        }
    }
    let mut made = Vec::new();
    let result = items.iter().try_for_each(|item| {
        let path = dir.join(item.name);
        let text = match &item.kind {
            ItemKind::LandXml {
                units,
                epsg,
                alignments,
            } => landxml_text(*units, *epsg, alignments),
            ItemKind::Dxf => dxf_text(),
        };
        // create_new refuses any existing path, a link included, so nothing is written through one.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        let identity = file
            .metadata()
            .map_err(|e| format!("cannot read back {}: {e}", path.display()))?;
        made.push((path.clone(), identity));
        file.write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    });
    if let Err(e) = result {
        let left = roll_back(&made);
        if left.is_empty() {
            return Err(e);
        }
        return Err(format!("{e}; left in place: {}", left.join(", ")));
    }
    Ok(())
}

/// Removes the files this run created, each only while its path still names that very file, so a
/// file put there since by someone else is kept. Returns the names it left in place.
fn roll_back(made: &[(std::path::PathBuf, std::fs::Metadata)]) -> Vec<String> {
    let mut left = Vec::new();
    for (path, identity) in made {
        if same_file(path, identity) {
            if std::fs::remove_file(path).is_err() {
                left.push(path.display().to_string());
            }
        } else {
            left.push(path.display().to_string());
        }
    }
    left
}

/// Whether `path` (not following a link) is still the file `identity` was read from.
#[cfg(unix)]
fn same_file(path: &Path, identity: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    path.symlink_metadata()
        .map(|m| m.dev() == identity.dev() && m.ino() == identity.ino())
        .unwrap_or(false)
}

/// Elsewhere a file's identity is not readable on stable Rust, so nothing is removed.
#[cfg(not(unix))]
fn same_file(_path: &Path, _identity: &std::fs::Metadata) -> bool {
    false
}

/// Distance from `p` to the polyline `line`.
fn off_path(p: Pt, line: &[Pt]) -> f64 {
    line.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 == 0.0 {
                0.0
            } else {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
            };
            (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
        })
        .fold(f64::MAX, f64::min)
}

fn check_alignments(
    name: &str,
    d: &Drawing,
    units: Units,
    alignments: &[Alignment],
    problems: &mut Vec<String>,
) {
    if d.units != units {
        problems.push(format!("{name}: units {:?}, expected {units:?}", d.units));
    }
    if !d.warnings.is_empty() {
        problems.push(format!("{name}: warnings {:?}", d.warnings));
    }
    if d.features.len() != alignments.len() {
        problems.push(format!(
            "{name}: {} features, expected {} (one per alignment)",
            d.features.len(),
            alignments.len()
        ));
        return;
    }
    for (f, a) in d.features.iter().zip(alignments) {
        if f.layer != a.name {
            problems.push(format!("{name}: layer {}, expected {}", f.layer, a.name));
        }
        let (dense, ends) = trace(a);
        let (start, end) = (ends[0].0, ends.last().unwrap().1);
        let gap = |p: Pt, q: Pt| (p[0] - q[0]).hypot(p[1] - q[1]);
        // The file writes six decimals.
        if gap(f.points[0], start) > 1e-5 || gap(*f.points.last().unwrap(), end) > 1e-5 {
            problems.push(format!(
                "{name}: {} does not start and end where it should",
                a.name
            ));
        }
        let worst = f
            .points
            .iter()
            .map(|p| off_path(*p, &dense))
            .fold(0.0, f64::max);
        if worst > 1e-3 {
            problems.push(format!(
                "{name}: {} strays {worst:.4} units from the true path",
                a.name
            ));
        }
    }
}

fn check_dxf(name: &str, d: &Drawing, problems: &mut Vec<String>) {
    if d.units != Units::Feet {
        problems.push(format!("{name}: units {:?}, expected Feet", d.units));
    }
    if !d.warnings.is_empty() {
        problems.push(format!("{name}: warnings {:?}", d.warnings));
    }
    let on = |layer: &str| d.features.iter().filter(|f| f.layer == layer).count();
    for (layer, want) in [("C-ROAD-CNTR", 1), ("V-PROP-LINE", 1), ("C-TOPO-MAJR", 1)] {
        if on(layer) != want {
            problems.push(format!(
                "{name}: {} features on {layer}, expected {want}",
                on(layer)
            ));
        }
    }
    // Three structures, each a manhole ring and a line, wherever the reader files block contents.
    let rings = d
        .features
        .iter()
        .filter(|f| f.closed && f.layer != "V-PROP-LINE")
        .count();
    if rings != 3 {
        problems.push(format!("{name}: {rings} manhole rings, expected 3"));
    }
    if let Some(road) = d.features.iter().find(|f| f.layer == "C-ROAD-CNTR") {
        // The bulged segment is a quarter circle of radius 100 about (6012200, 2081100).
        let arc: Vec<&Pt> = road
            .points
            .iter()
            .filter(|p| p[0] > 6012200.0 && p[1] < 2081100.0)
            .collect();
        if arc.is_empty() {
            problems.push(format!("{name}: the bulge was not drawn as an arc"));
        }
        for p in arc {
            let r = (p[0] - 6012200.0).hypot(p[1] - 2081100.0);
            if (r - 100.0).abs() > 1e-6 {
                problems.push(format!(
                    "{name}: an arc point is {r:.6} from the centre, expected 100"
                ));
                break;
            }
        }
    }
    if d.bounds != Some([6011950.0, 2080950.0, 6012400.0, 2081350.0]) {
        problems.push(format!("{name}: bounds {:?}", d.bounds));
    }
}

fn verify(dir: &Path, items: &[Item]) -> Vec<String> {
    let mut problems = Vec::new();
    for item in items {
        let path = dir.join(item.name);
        match &item.kind {
            ItemKind::LandXml {
                units, alignments, ..
            } => match landxml::read_file(&path, TOLERANCE) {
                Ok(x) => {
                    check_alignments(item.name, &x.drawing, *units, alignments, &mut problems);
                    if x.alignments != alignments.len() {
                        problems.push(format!("{}: {} alignments read", item.name, x.alignments));
                    }
                }
                Err(e) => problems.push(format!("{}: cannot read: {e}", item.name)),
            },
            ItemKind::Dxf => match dxf::read_file(&path, TOLERANCE) {
                Ok(d) => check_dxf(item.name, &d, &mut problems),
                Err(e) => problems.push(format!("{}: cannot read: {e}", item.name)),
            },
        }
    }
    problems
}

fn usage() -> ! {
    eprintln!("usage: cad_fixtures <folder> [--verify]");
    std::process::exit(2);
}

fn main() {
    let mut folder = None;
    let mut check = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--verify" => check = true,
            _ if folder.is_none() => folder = Some(a),
            _ => usage(),
        }
    }
    let dir = folder.unwrap_or_else(|| usage());
    let dir = Path::new(&dir);
    let items = plan();
    if !check {
        if let Err(e) = write_set(dir, &items) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        println!(
            "wrote {} synthetic drawings to {}",
            items.len(),
            dir.display()
        );
    }
    let problems = verify(dir, &items);
    println!(
        "verify: {} files, {} mismatches",
        items.len(),
        problems.len()
    );
    for p in &problems {
        println!("  {p}");
    }
    if !problems.is_empty() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder this test made itself, under the temp folder, removed when dropped. It is created
    /// with a name no other run uses, and never takes over a folder that already exists.
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Scratch {
            Scratch::new_in(&std::env::temp_dir(), name).expect("cannot make a test folder")
        }
        /// A new folder under `base` with a name no other run uses. Only a name already taken
        /// is retried; any other error (no permission, no space, no `base`) is returned at once.
        fn new_in(base: &Path, name: &str) -> std::io::Result<Scratch> {
            for n in 0u32.. {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let p = base.join(format!(
                    "pm-cad-fixtures-{name}-{}-{nanos}-{n}",
                    std::process::id()
                ));
                if let Some(s) = Scratch::at(p)? {
                    return Ok(s);
                }
            }
            unreachable!()
        }
        /// None when `path` exists already: then it is not this test's to remove.
        fn at(path: std::path::PathBuf) -> std::io::Result<Option<Scratch>> {
            match std::fs::create_dir(&path) {
                Ok(()) => Ok(Some(Scratch(path))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
                Err(e) => Err(e),
            }
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_set_reads_back_as_planned() {
        let dir = Scratch::new("ok");
        let items = plan();
        write_set(&dir.0, &items).unwrap();
        let problems = verify(&dir.0, &items);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn verify_catches_a_moved_spiral_end() {
        let dir = Scratch::new("moved");
        let items = plan();
        write_set(&dir.0, &items).unwrap();
        let path = dir.0.join("c3d-alignments-metric.xml");
        let text = std::fs::read_to_string(&path).unwrap();
        // Rotate the first spiral the other way: the reader must refuse it, and verify notice.
        let bad = text.replacen("rot=\"ccw\" spiType", "rot=\"cw\" spiType", 1);
        assert_ne!(bad, text);
        std::fs::write(&path, bad).unwrap();
        assert!(!verify(&dir.0, &items).is_empty());
    }

    #[test]
    fn a_later_name_already_taken_leaves_nothing_written_and_keeps_its_file() {
        // Review P232-FILE-1: the last file of the set exists; nothing may be written, and the
        // existing file must keep its contents.
        let dir = Scratch::new("taken");
        let items = plan();
        let last = dir.0.join(items.last().unwrap().name);
        std::fs::write(&last, "mine").unwrap();
        assert!(write_set(&dir.0, &items).is_err());
        assert_eq!(std::fs::read_to_string(&last).unwrap(), "mine");
        for item in &items[..items.len() - 1] {
            assert!(!dir.0.join(item.name).exists(), "{} was written", item.name);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_is_never_written_through() {
        // Review P232-FILE-1: a link to a file that does not exist yet must not create that file.
        let dir = Scratch::new("link");
        let outside = Scratch::new("outside");
        let target = outside.0.join("target.xml");
        let items = plan();
        std::os::unix::fs::symlink(&target, dir.0.join(items[0].name)).unwrap();
        assert!(write_set(&dir.0, &items).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn a_scratch_folder_never_takes_over_an_existing_one() {
        // Review P232-TEMP-1: a folder that already exists is not this test's and keeps its contents.
        let mine = Scratch::new("existing");
        std::fs::write(mine.0.join("keep.txt"), "keep").unwrap();
        assert!(Scratch::at(mine.0.clone()).unwrap().is_none());
        assert_eq!(
            std::fs::read_to_string(mine.0.join("keep.txt")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn a_scratch_folder_stops_at_once_on_an_error_other_than_a_taken_name() {
        // Review P232-TEMP-2: a missing parent is not a name collision, so no retry loop.
        let gone = Scratch::new("parent").0.join("missing");
        assert!(Scratch::new_in(&gone, "x").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn roll_back_keeps_a_file_put_in_place_of_one_it_made() {
        // Review P232-FILE-2: after this run made a file, someone replaced it; rolling back must
        // keep the replacement, and still remove a file of its own.
        let dir = Scratch::new("rollback");
        let ours = dir.0.join("ours.xml");
        let theirs = dir.0.join("theirs.xml");
        std::fs::write(&ours, "made here").unwrap();
        std::fs::write(&theirs, "made here").unwrap();
        let made = vec![
            (ours.clone(), std::fs::metadata(&ours).unwrap()),
            (theirs.clone(), std::fs::metadata(&theirs).unwrap()),
        ];
        let other = dir.0.join("other");
        std::fs::write(&other, "someone else's").unwrap();
        std::fs::rename(&other, &theirs).unwrap();
        let left = roll_back(&made);
        assert!(!ours.exists());
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "someone else's");
        assert_eq!(left.len(), 1);
    }

    #[test]
    fn spirals_turn_as_their_curvature_law_says() {
        // A clothoid from straight to radius R over L turns L / (2R).
        let p = Piece::Spiral {
            len: 40.0,
            r0: f64::INFINITY,
            r1: 150.0,
            ccw: true,
        };
        let (_, h1) = walk(&p, [0.0, 0.0], 0.0, 4000);
        assert!((h1 - 40.0 / 300.0).abs() < 1e-12);
    }
}
