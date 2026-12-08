//! ASCII DXF reader: lines, polylines (with bulges), circles, arcs and nested block references,
//! flattened to 2D geometry in the drawing's own coordinates. Written for untrusted input: the
//! file is bounded, block nesting and output are capped, and nothing outside the file is opened.
//! Coordinate systems are not decided here; DXF carries none.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::io::Read;
use std::path::Path;

use super::{arc_points, bulge_points, Drawing, Feature, Layer, Pt, Units, Warning, WarningCode};

/// Bump when the reader's output for the same file can change, so stored geometry is re-read.
pub const READER_VERSION: i64 = 1;
/// Largest file read. The whole file is held in memory as text and then as parsed pairs.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Features kept before reading stops with a `Truncated` warning.
pub const MAX_FEATURES: usize = 2_000_000;
const MAX_BLOCK_DEPTH: usize = 16;
/// Block references expanded in one drawing, whatever they produce.
const MAX_INSERTS: usize = 1_000_000;
const MAX_ARRAY_CELLS: f64 = 10_000.0;

#[derive(Debug, PartialEq, Eq)]
pub enum DxfError {
    Io(String),
    TooLarge,
    Binary,
    NotDxf,
    /// A pair line was not a number where one is required.
    BadLine(usize),
    BadTolerance,
}

impl fmt::Display for DxfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DxfError::Io(e) => write!(f, "The drawing file could not be read ({e})."),
            DxfError::TooLarge => write!(
                f,
                "The drawing file is larger than {} MiB.",
                MAX_FILE_BYTES / (1024 * 1024)
            ),
            DxfError::Binary => write!(f, "Binary DXF is not supported. Save an ASCII DXF."),
            DxfError::NotDxf => write!(f, "The file is not an ASCII DXF drawing."),
            DxfError::BadLine(n) => write!(f, "The drawing is damaged near line {n}."),
            DxfError::BadTolerance => write!(f, "The curve tolerance must be a positive number."),
        }
    }
}

impl std::error::Error for DxfError {}

/// Read a DXF file from disk. `tolerance` is the largest distance a flattened curve may stray from
/// the true curve: metres when the drawing declares a known unit, otherwise drawing units.
pub fn read_file(path: &Path, tolerance: f64) -> Result<Drawing, DxfError> {
    let file = std::fs::File::open(path).map_err(|e| DxfError::Io(e.kind().to_string()))?;
    let mut bytes = Vec::new();
    // Bounded by the read itself, not only by a metadata size that can change under us.
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DxfError::Io(e.kind().to_string()))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(DxfError::TooLarge);
    }
    parse_bytes(&bytes, tolerance)
}

/// Parse DXF bytes already read, so a caller can hash and parse exactly the same bytes.
pub fn parse_bytes(bytes: &[u8], tolerance: f64) -> Result<Drawing, DxfError> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(DxfError::Binary);
    }
    // R2007 and later are UTF-8; older files use a code page. Only names can differ.
    parse(&String::from_utf8_lossy(bytes), tolerance)
}

struct Raw {
    kind: String,
    data: Vec<(i32, String)>,
}

/// A coordinate, radius or angle that was present but not a finite number.
struct Bad;

impl Raw {
    fn s(&self, code: i32) -> Option<&str> {
        self.data
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_str())
    }

    fn num(&self, code: i32) -> Result<Option<f64>, Bad> {
        match self.s(code) {
            None => Ok(None),
            Some(v) => num(v).map(Some),
        }
    }

    fn num_or(&self, code: i32, default: f64) -> Result<f64, Bad> {
        Ok(self.num(code)?.unwrap_or(default))
    }

    fn need(&self, code: i32) -> Result<f64, Bad> {
        self.num(code)?.ok_or(Bad)
    }
}

fn num(v: &str) -> Result<f64, Bad> {
    v.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or(Bad)
}

fn parse_raw(text: &str) -> Result<Vec<Raw>, DxfError> {
    let mut raws: Vec<Raw> = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((n, code_line)) = lines.next() {
        if code_line.trim().is_empty() && raws.is_empty() {
            continue;
        }
        let code: i32 = code_line.trim().parse().map_err(|_| {
            if raws.is_empty() {
                DxfError::NotDxf
            } else {
                DxfError::BadLine(n + 1)
            }
        })?;
        let Some((_, value)) = lines.next() else {
            break;
        };
        let value = value.trim();
        if code == 999 {
            continue;
        }
        if code == 0 {
            raws.push(Raw {
                kind: value.to_string(),
                data: Vec::new(),
            });
        } else if let Some(last) = raws.last_mut() {
            last.data.push((code, value.to_string()));
        } else {
            return Err(DxfError::NotDxf);
        }
    }
    if raws.first().map(|r| r.kind.as_str()) != Some("SECTION") {
        return Err(DxfError::NotDxf);
    }
    Ok(raws)
}

/// 2D affine map: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy)]
struct Xf {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Xf {
    const IDENTITY: Xf = Xf {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };
    /// Mirror in x, the effect of an extrusion direction of (0, 0, -1) on object coordinates.
    const FLIP_X: Xf = Xf {
        a: -1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn apply(&self, p: Pt) -> Pt {
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    /// The map that applies `self` first and `outer` second.
    fn then(&self, o: &Xf) -> Xf {
        Xf {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }
}

struct Block {
    base: Pt,
    ents: Vec<Raw>,
}

fn units_from_code(code: i64) -> Units {
    match code {
        0 => Units::Unitless,
        1 => Units::Inches,
        2 => Units::Feet,
        3 => Units::Miles,
        4 => Units::Millimeters,
        5 => Units::Centimeters,
        6 => Units::Meters,
        7 => Units::Kilometers,
        10 => Units::Yards,
        21 => Units::UsSurveyFeet,
        _ => Units::Other,
    }
}

#[derive(PartialEq)]
enum Section {
    Other,
    Tables,
    Blocks,
    Entities,
}

/// Parse ASCII DXF text. See [`read_file`] for `tolerance`.
pub fn parse(text: &str, tolerance: f64) -> Result<Drawing, DxfError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(DxfError::BadTolerance);
    }
    let raws = parse_raw(text)?;

    let mut units = Units::Unitless;
    let mut section = Section::Other;
    let mut hidden: BTreeSet<String> = BTreeSet::new();
    let mut declared: BTreeSet<String> = BTreeSet::new();
    let mut blocks: HashMap<String, Block> = HashMap::new();
    let mut open_block: Option<(String, Block)> = None;
    let mut top: Vec<Raw> = Vec::new();

    for raw in raws {
        match raw.kind.as_str() {
            "SECTION" => {
                section = match raw.s(2) {
                    Some("TABLES") => Section::Tables,
                    Some("BLOCKS") => Section::Blocks,
                    Some("ENTITIES") => Section::Entities,
                    _ => Section::Other,
                };
                // Header variables sit in the section's own pairs: a 9 name, then its value.
                if raw.s(2) == Some("HEADER") {
                    let mut it = raw.data.iter();
                    while let Some((code, name)) = it.next() {
                        if *code == 9 && name == "$INSUNITS" {
                            if let Some((70, v)) = it.next() {
                                units = units_from_code(v.parse::<i64>().unwrap_or(-1));
                            }
                        }
                    }
                }
            }
            "ENDSEC" => section = Section::Other,
            "EOF" => break,
            kind => match section {
                Section::Tables if kind == "LAYER" => {
                    if let Some(name) = raw.s(2) {
                        declared.insert(name.to_string());
                        let frozen =
                            raw.s(70).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) & 1 != 0;
                        let off = raw.s(62).and_then(|v| v.parse::<i64>().ok()).unwrap_or(1) < 0;
                        if frozen || off {
                            hidden.insert(name.to_string());
                        }
                    }
                }
                Section::Blocks => match kind {
                    "BLOCK" => {
                        let name = raw.s(2).unwrap_or("").to_uppercase();
                        let base = [
                            raw.num_or(10, 0.0).unwrap_or(0.0),
                            raw.num_or(20, 0.0).unwrap_or(0.0),
                        ];
                        open_block = Some((
                            name,
                            Block {
                                base,
                                ents: Vec::new(),
                            },
                        ));
                    }
                    "ENDBLK" => {
                        if let Some((name, block)) = open_block.take() {
                            blocks.insert(name, block);
                        }
                    }
                    _ => {
                        if let Some((_, block)) = open_block.as_mut() {
                            block.ents.push(raw);
                        }
                    }
                },
                Section::Entities => top.push(raw),
                _ => {}
            },
        }
    }

    let mut cx = Cx {
        blocks: &blocks,
        tol: units.meters_per_unit().map_or(tolerance, |m| tolerance / m),
        features: Vec::new(),
        warns: BTreeMap::new(),
        used_layers: BTreeSet::new(),
        inserts: 0,
        full: false,
    };
    cx.walk(&top, &Xf::IDENTITY, "0", 0, true);

    let mut names: BTreeSet<String> = declared;
    names.extend(cx.used_layers);
    let layers = names
        .into_iter()
        .map(|name| Layer {
            visible: !hidden.contains(&name),
            name,
        })
        .collect();

    let mut bounds: Option<[f64; 4]> = None;
    for p in cx.features.iter().flat_map(|f| f.points.iter()) {
        let b = bounds.get_or_insert([p[0], p[1], p[0], p[1]]);
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    let warnings = cx
        .warns
        .into_iter()
        .map(|((code, subject), count)| Warning {
            code,
            subject,
            count,
        })
        .collect();
    Ok(Drawing {
        units,
        layers,
        features: cx.features,
        warnings,
        bounds,
    })
}

struct Cx<'a> {
    blocks: &'a HashMap<String, Block>,
    tol: f64,
    features: Vec<Feature>,
    warns: BTreeMap<(WarningCode, String), usize>,
    used_layers: BTreeSet<String>,
    inserts: usize,
    full: bool,
}

/// Geometry of one entity in its own coordinate frame, before any block transform.
type Shapes = Vec<(Vec<Pt>, bool)>;

enum Skip {
    Warn(WarningCode, String),
    Silent,
}

impl From<Bad> for Skip {
    fn from(_: Bad) -> Skip {
        Skip::Warn(WarningCode::Malformed, String::new())
    }
}

impl Cx<'_> {
    fn warn(&mut self, code: WarningCode, subject: &str) {
        *self.warns.entry((code, subject.to_string())).or_insert(0) += 1;
    }

    fn walk(&mut self, ents: &[Raw], xf: &Xf, inherit: &str, depth: usize, model_only: bool) {
        let mut i = 0;
        while i < ents.len() && !self.full {
            let ent = &ents[i];
            i += 1;
            if ent.kind == "POLYLINE" {
                let start = i;
                while i < ents.len() && ents[i].kind == "VERTEX" {
                    i += 1;
                }
                let verts = &ents[start..i];
                if i < ents.len() && ents[i].kind == "SEQEND" {
                    i += 1;
                }
                if model_only && ent.s(67) == Some("1") {
                    self.warn(WarningCode::PaperSpace, "POLYLINE");
                    continue;
                }
                let shapes = polyline(ent, verts, self.tol);
                self.emit(ent, shapes, xf, inherit);
                continue;
            }
            if model_only && ent.s(67) == Some("1") {
                self.warn(WarningCode::PaperSpace, &ent.kind);
                continue;
            }
            match ent.kind.as_str() {
                "SEQEND" => {}
                "INSERT" => self.insert(ent, xf, inherit, depth),
                _ => {
                    let shapes = simple(ent, self.tol);
                    self.emit(ent, shapes, xf, inherit);
                }
            }
        }
    }

    fn emit(&mut self, ent: &Raw, shapes: Result<Shapes, Skip>, xf: &Xf, inherit: &str) {
        let shapes = match shapes {
            Ok(s) => s,
            Err(Skip::Silent) => return,
            Err(Skip::Warn(code, subject)) => {
                let subject = if subject.is_empty() {
                    ent.kind.clone()
                } else {
                    subject
                };
                self.warn(code, &subject);
                return;
            }
        };
        let layer = match ent.s(8) {
            Some(l) if l != "0" => l.to_string(),
            _ => inherit.to_string(),
        };
        for (points, closed) in shapes {
            if self.features.len() >= MAX_FEATURES {
                self.full = true;
                self.warn(WarningCode::Truncated, "features");
                return;
            }
            self.used_layers.insert(layer.clone());
            self.features.push(Feature {
                layer: layer.clone(),
                points: points.into_iter().map(|p| xf.apply(p)).collect(),
                closed,
            });
        }
    }

    fn insert(&mut self, ent: &Raw, parent: &Xf, inherit: &str, depth: usize) {
        match self.insert_inner(ent, parent, inherit, depth) {
            Ok(()) => {}
            Err(Skip::Silent) => {}
            Err(Skip::Warn(code, subject)) => {
                let subject = if subject.is_empty() {
                    "INSERT".to_string()
                } else {
                    subject
                };
                self.warn(code, &subject);
            }
        }
    }

    fn insert_inner(
        &mut self,
        ent: &Raw,
        parent: &Xf,
        inherit: &str,
        depth: usize,
    ) -> Result<(), Skip> {
        let bad = || Skip::Warn(WarningCode::BadBlockReference, "INSERT".into());
        if depth >= MAX_BLOCK_DEPTH || self.inserts >= MAX_INSERTS {
            return Err(bad());
        }
        let name = ent.s(2).ok_or_else(bad)?.to_uppercase();
        let block = self.blocks.get(&name).ok_or_else(bad)?;
        let ocs = extrusion(ent)?;
        let (ix, iy) = (ent.num_or(10, 0.0)?, ent.num_or(20, 0.0)?);
        let (sx, sy) = (ent.num_or(41, 1.0)?, ent.num_or(42, 1.0)?);
        let rot = ent.num_or(50, 0.0)?.to_radians();
        let cols = ent.num_or(70, 1.0)?.max(1.0);
        let rows = ent.num_or(71, 1.0)?.max(1.0);
        if cols * rows > MAX_ARRAY_CELLS {
            return Err(bad());
        }
        let (dc, dr) = (ent.num_or(44, 0.0)?, ent.num_or(45, 0.0)?);
        let layer = match ent.s(8) {
            Some(l) if l != "0" => l.to_string(),
            _ => inherit.to_string(),
        };
        let (cos, sin) = (rot.cos(), rot.sin());
        for r in 0..rows as usize {
            for c in 0..cols as usize {
                if self.inserts >= MAX_INSERTS {
                    return Err(bad());
                }
                self.inserts += 1;
                // Array spacing is measured along the rotated axes.
                let (ox, oy) = (c as f64 * dc, r as f64 * dr);
                let (tx, ty) = (ix + cos * ox - sin * oy, iy + sin * ox + cos * oy);
                let (a, b, cc, d) = (cos * sx, sin * sx, -sin * sy, cos * sy);
                let local = Xf {
                    a,
                    b,
                    c: cc,
                    d,
                    e: tx - (a * block.base[0] + cc * block.base[1]),
                    f: ty - (b * block.base[0] + d * block.base[1]),
                };
                let total = local.then(&ocs).then(parent);
                self.walk(&block.ents, &total, &layer, depth + 1, false);
            }
        }
        Ok(())
    }
}

/// The map from an entity's object coordinates to world coordinates, for the two extrusion
/// directions that stay flat in the plan view.
fn extrusion(ent: &Raw) -> Result<Xf, Skip> {
    let nx = ent.num_or(210, 0.0)?;
    let ny = ent.num_or(220, 0.0)?;
    let nz = ent.num_or(230, 1.0)?;
    if nx.abs() > 1e-9 || ny.abs() > 1e-9 || nz.abs() < 1e-9 {
        return Err(Skip::Warn(WarningCode::TiltedPlane, ent.kind.clone()));
    }
    Ok(if nz < 0.0 { Xf::FLIP_X } else { Xf::IDENTITY })
}

fn flipped(shapes: Shapes, ocs: &Xf) -> Shapes {
    shapes
        .into_iter()
        .map(|(pts, closed)| (pts.into_iter().map(|p| ocs.apply(p)).collect(), closed))
        .collect()
}

fn simple(ent: &Raw, tol: f64) -> Result<Shapes, Skip> {
    match ent.kind.as_str() {
        "LINE" => {
            let p0 = [ent.need(10)?, ent.need(20)?];
            let p1 = [ent.need(11)?, ent.need(21)?];
            Ok(vec![(vec![p0, p1], false)])
        }
        "LWPOLYLINE" => {
            let ocs = extrusion(ent)?;
            let flags = ent.s(70).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let mut verts: Vec<(Pt, f64)> = Vec::new();
            let mut pending_x: Option<f64> = None;
            for (code, v) in &ent.data {
                match code {
                    10 => pending_x = Some(num(v)?),
                    20 => {
                        let x = pending_x.take().ok_or(Bad)?;
                        verts.push(([x, num(v)?], 0.0));
                    }
                    42 => {
                        verts.last_mut().ok_or(Bad)?.1 = num(v)?;
                    }
                    _ => {}
                }
            }
            if pending_x.is_some() || verts.len() < 2 {
                return Err(Bad.into());
            }
            Ok(flipped(vec![chain(&verts, flags & 1 != 0, tol)], &ocs))
        }
        "CIRCLE" => {
            let ocs = extrusion(ent)?;
            let c = [ent.need(10)?, ent.need(20)?];
            let r = ent.need(40)?;
            if r <= 0.0 {
                return Err(Bad.into());
            }
            let mut pts = arc_points(c, r, 0.0, std::f64::consts::TAU, tol);
            pts.pop(); // the last point repeats the first
            Ok(flipped(vec![(pts, true)], &ocs))
        }
        "ARC" => {
            let ocs = extrusion(ent)?;
            let c = [ent.need(10)?, ent.need(20)?];
            let r = ent.need(40)?;
            if r <= 0.0 {
                return Err(Bad.into());
            }
            let (a0, a1) = (ent.need(50)?, ent.need(51)?);
            let mut sweep = (a1 - a0).rem_euclid(360.0);
            if sweep == 0.0 {
                sweep = 360.0;
            }
            let pts = arc_points(c, r, a0.to_radians(), sweep.to_radians(), tol);
            Ok(flipped(vec![(pts, false)], &ocs))
        }
        // Layout and bookkeeping records that never draw anything.
        "ENDBLK" | "BLOCK" => Err(Skip::Silent),
        other => Err(Skip::Warn(WarningCode::Unsupported, other.to_string())),
    }
}

fn polyline(head: &Raw, verts: &[Raw], tol: f64) -> Result<Shapes, Skip> {
    let flags = head.s(70).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    // 16 is a mesh and 64 a polyface mesh; neither is a line.
    if flags & (16 | 64) != 0 {
        return Err(Skip::Warn(
            WarningCode::Unsupported,
            "POLYLINE (mesh)".into(),
        ));
    }
    // A 3D polyline's vertices are already world coordinates; a 2D one's are object coordinates.
    let ocs = if flags & 8 != 0 {
        Xf::IDENTITY
    } else {
        extrusion(head)?
    };
    let mut pts: Vec<(Pt, f64)> = Vec::new();
    for v in verts {
        let vflags = v.s(70).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
        if vflags & 16 != 0 {
            continue; // spline frame control point, not on the drawn curve
        }
        pts.push(([v.need(10)?, v.need(20)?], v.num_or(42, 0.0)?));
    }
    if pts.len() < 2 {
        return Err(Bad.into());
    }
    Ok(flipped(vec![chain(&pts, flags & 1 != 0, tol)], &ocs))
}

/// Join vertices into one point list, replacing each bulged segment with its arc.
fn chain(verts: &[(Pt, f64)], closed: bool, tol: f64) -> (Vec<Pt>, bool) {
    let mut pts = vec![verts[0].0];
    let segs = if closed { verts.len() } else { verts.len() - 1 };
    for i in 0..segs {
        let (p0, bulge) = verts[i];
        let p1 = verts[(i + 1) % verts.len()].0;
        pts.extend(bulge_points(p0, p1, bulge, tol).into_iter().skip(1));
    }
    if closed {
        pts.pop(); // the closing segment ends on the first vertex again
    }
    (pts, closed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    /// Build ASCII DXF text from `(code, value)` pairs.
    fn dxf(pairs: &[(i32, &str)]) -> String {
        let mut s = String::new();
        for (c, v) in pairs {
            s.push_str(&format!("{c}\n{v}\n"));
        }
        s
    }

    fn entities(body: &[(i32, &str)]) -> String {
        let mut p = vec![(0, "SECTION"), (2, "ENTITIES")];
        p.extend_from_slice(body);
        p.extend_from_slice(&[(0, "ENDSEC"), (0, "EOF")]);
        dxf(&p)
    }

    fn with_blocks(blocks: &[(i32, &str)], body: &[(i32, &str)]) -> String {
        let mut p = vec![(0, "SECTION"), (2, "BLOCKS")];
        p.extend_from_slice(blocks);
        p.extend_from_slice(&[(0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")]);
        p.extend_from_slice(body);
        p.extend_from_slice(&[(0, "ENDSEC"), (0, "EOF")]);
        dxf(&p)
    }

    fn near(a: Pt, b: Pt) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    #[test]
    fn line_layer_units_and_bounds() {
        let text = dxf(&[
            (0, "SECTION"),
            (2, "HEADER"),
            (9, "$INSUNITS"),
            (70, "2"),
            (0, "ENDSEC"),
            (0, "SECTION"),
            (2, "TABLES"),
            (0, "TABLE"),
            (2, "LAYER"),
            (0, "LAYER"),
            (2, "ROAD"),
            (70, "0"),
            (62, "7"),
            (0, "LAYER"),
            (2, "OLD"),
            (70, "1"),
            (62, "7"),
            (0, "LAYER"),
            (2, "OFF"),
            (70, "0"),
            (62, "-3"),
            (0, "ENDTAB"),
            (0, "ENDSEC"),
            (0, "SECTION"),
            (2, "ENTITIES"),
            (0, "LINE"),
            (8, "ROAD"),
            (10, "0.0"),
            (20, "0.0"),
            (30, "0.0"),
            (11, "20.0"),
            (21, "0.0"),
            (31, "0.0"),
            (0, "ENDSEC"),
            (0, "EOF"),
        ]);
        let d = parse(&text, 0.01).unwrap();
        assert_eq!(d.units, Units::Feet);
        assert_eq!(d.features.len(), 1);
        assert_eq!(d.features[0].layer, "ROAD");
        assert_eq!(d.bounds, Some([0.0, 0.0, 20.0, 0.0]));
        let vis: Vec<(&str, bool)> = d
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.visible))
            .collect();
        assert_eq!(vis, [("OFF", false), ("OLD", false), ("ROAD", true)]);
        assert!(d.warnings.is_empty());
    }

    #[test]
    fn crlf_and_leading_comments_are_accepted() {
        let text = format!(
            "999\r\ncomment\r\n{}",
            entities(&[(0, "LINE"), (10, "1"), (20, "2"), (11, "3"), (21, "4")])
        )
        .replace('\n', "\r\n")
        .replace("\r\r\n", "\r\n");
        let d = parse(&text, 0.01).unwrap();
        assert_eq!(d.features[0].points, vec![[1.0, 2.0], [3.0, 4.0]]);
    }

    #[test]
    fn closed_rectangle_and_bulge_semicircle() {
        let rect = entities(&[
            (0, "LWPOLYLINE"),
            (8, "A"),
            (90, "4"),
            (70, "1"),
            (10, "0"),
            (20, "0"),
            (10, "30"),
            (20, "0"),
            (10, "30"),
            (20, "10"),
            (10, "0"),
            (20, "10"),
        ]);
        let d = parse(&rect, 0.01).unwrap();
        assert!(d.features[0].closed);
        assert_eq!(
            d.features[0].points,
            vec![[0.0, 0.0], [30.0, 0.0], [30.0, 10.0], [0.0, 10.0]]
        );

        let half = entities(&[
            (0, "LWPOLYLINE"),
            (90, "2"),
            (70, "0"),
            (10, "0"),
            (20, "0"),
            (42, "1.0"),
            (10, "10"),
            (20, "0"),
        ]);
        let d = parse(&half, 0.005).unwrap();
        let f = &d.features[0];
        assert!(!f.closed && f.points.len() > 10);
        assert!(near(f.points[0], [0.0, 0.0]) && near(*f.points.last().unwrap(), [10.0, 0.0]));
        assert!(f
            .points
            .iter()
            .all(|p| ((p[0] - 5.0).hypot(p[1]) - 5.0).abs() < 1e-9 && p[1] <= 1e-9));
    }

    #[test]
    fn closed_polyline_with_bulge_on_the_closing_segment() {
        // Triangle whose closing segment (last vertex back to first) bulges.
        let t = entities(&[
            (0, "LWPOLYLINE"),
            (70, "1"),
            (10, "0"),
            (20, "0"),
            (10, "10"),
            (20, "0"),
            (10, "10"),
            (20, "10"),
            (42, "0.5"),
        ]);
        let d = parse(&t, 0.01).unwrap();
        let f = &d.features[0];
        assert!(f.closed && f.points.len() > 3);
        assert!(near(f.points[0], [0.0, 0.0]));
        assert!(!near(*f.points.last().unwrap(), [0.0, 0.0]));
    }

    #[test]
    fn circle_and_arc_and_mirrored_extrusion() {
        let d = parse(
            &entities(&[(0, "CIRCLE"), (10, "5"), (20, "5"), (40, "2")]),
            0.001,
        )
        .unwrap();
        let f = &d.features[0];
        assert!(f.closed);
        assert!(f
            .points
            .iter()
            .all(|p| ((p[0] - 5.0).hypot(p[1] - 5.0) - 2.0).abs() < 1e-9));
        assert!(!near(f.points[0], *f.points.last().unwrap()));

        // Quarter arc 0..90 degrees about the origin, then the same arc with extrusion (0,0,-1):
        // the object plane is mirrored, so it lands in the second quadrant, running 180 to 90.
        let arc = [
            (0, "ARC"),
            (10, "0"),
            (20, "0"),
            (40, "10"),
            (50, "0"),
            (51, "90"),
        ];
        let up = parse(&entities(&arc), 0.001).unwrap();
        assert!(near(up.features[0].points[0], [10.0, 0.0]));
        assert!(near(*up.features[0].points.last().unwrap(), [0.0, 10.0]));
        let mut down = arc.to_vec();
        down.extend_from_slice(&[(210, "0"), (220, "0"), (230, "-1")]);
        let d = parse(&entities(&down), 0.001).unwrap();
        assert!(near(d.features[0].points[0], [-10.0, 0.0]));
        assert!(near(*d.features[0].points.last().unwrap(), [0.0, 10.0]));
    }

    #[test]
    fn tilted_extrusion_is_reported_not_drawn() {
        let t = entities(&[
            (0, "CIRCLE"),
            (10, "0"),
            (20, "0"),
            (40, "1"),
            (210, "0.7"),
            (220, "0"),
            (230, "0.7"),
        ]);
        let d = parse(&t, 0.01).unwrap();
        assert!(d.features.is_empty());
        assert_eq!(
            d.warnings,
            vec![Warning {
                code: WarningCode::TiltedPlane,
                subject: "CIRCLE".into(),
                count: 1
            }]
        );
    }

    #[test]
    fn old_style_polyline_with_vertices() {
        let t = entities(&[
            (0, "POLYLINE"),
            (8, "P"),
            (66, "1"),
            (70, "1"),
            (0, "VERTEX"),
            (10, "0"),
            (20, "0"),
            (0, "VERTEX"),
            (10, "4"),
            (20, "0"),
            (0, "VERTEX"),
            (10, "4"),
            (20, "3"),
            (0, "SEQEND"),
            (0, "LINE"),
            (10, "0"),
            (20, "0"),
            (11, "1"),
            (21, "1"),
        ]);
        let d = parse(&t, 0.01).unwrap();
        assert_eq!(d.features.len(), 2);
        assert!(d.features[0].closed);
        assert_eq!(d.features[0].points.len(), 3);
        assert_eq!(d.features[1].layer, "0");
    }

    #[test]
    fn mesh_polyline_is_unsupported() {
        let t = entities(&[
            (0, "POLYLINE"),
            (70, "64"),
            (0, "VERTEX"),
            (10, "0"),
            (20, "0"),
            (0, "SEQEND"),
        ]);
        let d = parse(&t, 0.01).unwrap();
        assert!(d.features.is_empty());
        assert_eq!(d.warnings[0].subject, "POLYLINE (mesh)");
    }

    #[test]
    fn nested_blocks_apply_base_rotation_scale_and_inherit_layer() {
        let text = with_blocks(
            &[
                // INNER: a 2-unit line from its base point (1,1) to (3,1).
                (0, "BLOCK"),
                (2, "inner"),
                (10, "1"),
                (20, "1"),
                (0, "LINE"),
                (8, "0"),
                (10, "1"),
                (20, "1"),
                (11, "3"),
                (21, "1"),
                (0, "ENDBLK"),
                // OUTER places INNER at (10,0), rotated 90 degrees, scaled 2.
                (0, "BLOCK"),
                (2, "OUTER"),
                (10, "0"),
                (20, "0"),
                (0, "INSERT"),
                (8, "0"),
                (2, "INNER"),
                (10, "10"),
                (20, "0"),
                (41, "2"),
                (42, "2"),
                (50, "90"),
                (0, "ENDBLK"),
            ],
            &[
                (0, "INSERT"),
                (8, "SITE"),
                (2, "outer"),
                (10, "100"),
                (20, "200"),
            ],
        );
        let d = parse(&text, 0.01).unwrap();
        assert_eq!(d.features.len(), 1);
        // Inner line, relative to its base: (0,0)->(2,0). Scaled 2: (0,0)->(4,0). Rot 90: (0,0)->(0,4).
        // At (10,0) in OUTER: (10,0)->(10,4). Outer at (100,200): (110,200)->(110,204).
        assert_eq!(d.features[0].layer, "SITE");
        assert!(near(d.features[0].points[0], [110.0, 200.0]));
        assert!(near(d.features[0].points[1], [110.0, 204.0]));
    }

    #[test]
    fn mirrored_scale_flips_arc_direction() {
        let text = with_blocks(
            &[
                (0, "BLOCK"),
                (2, "Q"),
                (10, "0"),
                (20, "0"),
                (0, "ARC"),
                (10, "0"),
                (20, "0"),
                (40, "10"),
                (50, "0"),
                (51, "90"),
                (0, "ENDBLK"),
            ],
            &[(0, "INSERT"), (2, "Q"), (10, "0"), (20, "0"), (41, "-1")],
        );
        let d = parse(&text, 0.001).unwrap();
        assert!(near(d.features[0].points[0], [-10.0, 0.0]));
        assert!(near(*d.features[0].points.last().unwrap(), [0.0, 10.0]));
    }

    #[test]
    fn insert_array_uses_rotated_spacing() {
        let text = with_blocks(
            &[
                (0, "BLOCK"),
                (2, "L"),
                (10, "0"),
                (20, "0"),
                (0, "LINE"),
                (10, "0"),
                (20, "0"),
                (11, "1"),
                (21, "0"),
                (0, "ENDBLK"),
            ],
            &[
                (0, "INSERT"),
                (2, "L"),
                (10, "0"),
                (20, "0"),
                (50, "90"),
                (70, "3"),
                (71, "2"),
                (44, "5"),
                (45, "7"),
            ],
        );
        let d = parse(&text, 0.01).unwrap();
        assert_eq!(d.features.len(), 6);
        // Column step 5 along the rotated x axis (world +y); row step 7 along rotated y (world -x).
        let starts: Vec<Pt> = d.features.iter().map(|f| f.points[0]).collect();
        assert!(starts.iter().any(|p| near(*p, [0.0, 10.0])));
        assert!(starts.iter().any(|p| near(*p, [-7.0, 5.0])));
    }

    #[test]
    fn broken_block_references_are_reported_and_bounded() {
        let text = with_blocks(
            &[
                (0, "BLOCK"),
                (2, "LOOP"),
                (10, "0"),
                (20, "0"),
                (0, "INSERT"),
                (2, "LOOP"),
                (10, "0"),
                (20, "0"),
                (0, "LINE"),
                (10, "0"),
                (20, "0"),
                (11, "1"),
                (21, "1"),
                (0, "ENDBLK"),
            ],
            &[
                (0, "INSERT"),
                (2, "LOOP"),
                (10, "0"),
                (20, "0"),
                (0, "INSERT"),
                (2, "MISSING"),
                (10, "0"),
                (20, "0"),
            ],
        );
        let d = parse(&text, 0.01).unwrap();
        assert_eq!(d.features.len(), MAX_BLOCK_DEPTH);
        let w = d
            .warnings
            .iter()
            .find(|w| w.code == WarningCode::BadBlockReference)
            .unwrap();
        assert_eq!(w.count, 2);
    }

    #[test]
    fn exponential_nesting_is_cut_off() {
        let mut pairs: Vec<(i32, String)> = Vec::new();
        for lvl in 0..12 {
            pairs.extend([
                (0, "BLOCK".to_string()),
                (2, format!("B{lvl}")),
                (10, "0".into()),
                (20, "0".into()),
            ]);
            for _ in 0..8 {
                pairs.extend([
                    (0, "INSERT".to_string()),
                    (2, format!("B{}", lvl + 1)),
                    (10, "0".into()),
                    (20, "0".into()),
                ]);
            }
            pairs.push((0, "ENDBLK".to_string()));
        }
        pairs.extend([
            (0, "BLOCK".to_string()),
            (2, "B12".into()),
            (0, "LINE".to_string()),
            (10, "0".into()),
            (20, "0".into()),
            (11, "1".into()),
            (21, "1".into()),
            (0, "ENDBLK".to_string()),
        ]);
        let blocks: Vec<(i32, &str)> = pairs.iter().map(|(c, v)| (*c, v.as_str())).collect();
        let text = with_blocks(&blocks, &[(0, "INSERT"), (2, "B0"), (10, "0"), (20, "0")]);
        let d = parse(&text, 0.01).unwrap();
        assert!(d.features.len() <= MAX_INSERTS);
        assert!(d
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::BadBlockReference));
    }

    #[test]
    fn paper_space_and_unsupported_entities_are_counted() {
        let t = entities(&[
            (0, "LINE"),
            (67, "1"),
            (10, "0"),
            (20, "0"),
            (11, "1"),
            (21, "1"),
            (0, "SPLINE"),
            (10, "0"),
            (20, "0"),
            (0, "SPLINE"),
            (10, "0"),
            (20, "0"),
            (0, "HATCH"),
            (10, "0"),
            (20, "0"),
            (0, "LINE"),
            (10, "0"),
            (20, "0"),
            (11, "5"),
            (21, "0"),
        ]);
        let d = parse(&t, 0.01).unwrap();
        assert_eq!(d.features.len(), 1);
        let got: Vec<(WarningCode, &str, usize)> = d
            .warnings
            .iter()
            .map(|w| (w.code, w.subject.as_str(), w.count))
            .collect();
        assert_eq!(
            got,
            [
                (WarningCode::Unsupported, "HATCH", 1),
                (WarningCode::Unsupported, "SPLINE", 2),
                (WarningCode::PaperSpace, "LINE", 1),
            ]
        );
    }

    #[test]
    fn malformed_numbers_skip_that_entity_only() {
        let t = entities(&[
            (0, "LINE"),
            (10, "abc"),
            (20, "0"),
            (11, "1"),
            (21, "1"),
            (0, "LINE"),
            (10, "NaN"),
            (20, "0"),
            (11, "1"),
            (21, "1"),
            (0, "LINE"),
            (10, "0"),
            (20, "0"),
            (11, "1"),
            (21, "1"),
        ]);
        let d = parse(&t, 0.01).unwrap();
        assert_eq!(d.features.len(), 1);
        assert_eq!(d.warnings[0].code, WarningCode::Malformed);
        assert_eq!(d.warnings[0].count, 2);
    }

    #[test]
    fn rejects_non_dxf_and_bad_tolerance() {
        assert_eq!(parse("hello\nworld\n", 0.01), Err(DxfError::NotDxf));
        assert_eq!(parse("", 0.01), Err(DxfError::NotDxf));
        assert_eq!(parse("0\nLINE\n", 0.01), Err(DxfError::NotDxf));
        let ok = entities(&[]);
        assert_eq!(parse(&ok, 0.0), Err(DxfError::BadTolerance));
        assert_eq!(parse(&ok, f64::NAN), Err(DxfError::BadTolerance));
        let damaged = format!("{}x\ny\n", dxf(&[(0, "SECTION"), (2, "ENTITIES")]));
        assert!(matches!(parse(&damaged, 0.01), Err(DxfError::BadLine(_))));
    }

    #[test]
    fn tolerance_is_metres_when_units_are_declared() {
        let circle = [(0, "CIRCLE"), (10, "0"), (20, "0"), (40, "100")];
        let mut feet = vec![
            (0, "SECTION"),
            (2, "HEADER"),
            (9, "$INSUNITS"),
            (70, "2"),
            (0, "ENDSEC"),
        ];
        feet.extend([(0, "SECTION"), (2, "ENTITIES")]);
        feet.extend(circle);
        feet.extend([(0, "ENDSEC"), (0, "EOF")]);
        let in_feet = parse(&dxf(&feet), 0.01).unwrap();
        let unitless = parse(&entities(&circle), 0.01).unwrap();
        // 0.01 m is about 0.0328 ft, a looser limit than 0.01 drawing units: fewer segments.
        assert!(in_feet.features[0].points.len() < unitless.features[0].points.len());
        // Every chord midpoint stays within 0.01 m = 0.0328 ft of the circle.
        let p = &in_feet.features[0].points;
        for w in p.windows(2) {
            let mid = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            assert!(100.0 - mid[0].hypot(mid[1]) <= 0.01 / 0.3048 + 1e-9);
        }
    }

    #[test]
    fn empty_drawing_has_no_bounds() {
        let d = parse(&entities(&[]), 0.01).unwrap();
        assert!(d.features.is_empty() && d.bounds.is_none());
    }

    #[test]
    fn reads_files_and_rejects_binary_and_oversize() {
        let dir = Scratch::new("dxf");
        let ok = dir.path().join("a.dxf");
        std::fs::write(
            &ok,
            entities(&[(0, "LINE"), (10, "0"), (20, "0"), (11, "1"), (21, "1")]),
        )
        .unwrap();
        assert_eq!(read_file(&ok, 0.01).unwrap().features.len(), 1);

        let bin = dir.path().join("b.dxf");
        std::fs::write(&bin, b"AutoCAD Binary DXF\r\n\x1a\x00").unwrap();
        assert_eq!(read_file(&bin, 0.01), Err(DxfError::Binary));

        assert!(matches!(
            read_file(&dir.path().join("none.dxf"), 0.01),
            Err(DxfError::Io(_))
        ));

        let big = dir.path().join("c.dxf");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_FILE_BYTES + 1).unwrap();
        assert_eq!(read_file(&big, 0.01), Err(DxfError::TooLarge));
    }

    #[test]
    fn errors_do_not_echo_paths() {
        let e = read_file(Path::new("/nonexistent/secret-name.dxf"), 0.01).unwrap_err();
        assert!(!e.to_string().contains("secret-name"));
    }
}
