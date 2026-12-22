//! Print composer (#103). Turns frozen scenes (an extent, page settings, photo positions and
//! drawing paths, all already chosen) into a vector PDF of one page per scene. It reads no files, opens no
//! network connection and draws no basemap; choosing the scene, the save dialog and the preview
//! come in later steps.
//!
//! The map is drawn north-up in Web Mercator, letterboxed so the whole extent shows and nothing is
//! cropped. Geometry is clipped to the map frame before it is written, so the file holds nothing
//! outside the printed area.

pub mod areas;
pub mod google;
pub mod imagery;
pub mod job;
mod pdf;
pub mod preview;
pub mod publish;

use crate::cad::Fill;
pub use pdf::Jpeg;
use pdf::{encodable, fit_text, text_width, wrap, Canvas};
use serde::{Deserialize, Serialize};

/// Most photo markers one page takes.
pub const MAX_PHOTOS: usize = 200_000;
/// Most drawing paths one page takes.
pub const MAX_PATHS: usize = 100_000;
/// Most drawing points one page takes, over all paths.
pub const MAX_POINTS: usize = 2_000_000;
/// Longest title, subtitle or attribution line, in characters.
pub const MAX_TEXT_CHARS: usize = 300;
/// Most printed attribution lines, after wrapping. Credits are never cut or dropped, so a list
/// that needs more lines than this on the chosen page is refused.
pub const MAX_ATTRIBUTION_LINES: usize = 3;
/// Smallest width and height of the area once projected (radians of the unit-sphere Mercator,
/// about 0.6 m at the equator); anything smaller cannot be scaled onto a page.
pub(crate) const MIN_PROJECTED_SPAN: f64 = 1e-7;
/// Web Mercator's latitude limit; extents and points beyond it are drawn at the limit.
pub(crate) const MAX_LAT: f64 = 85.051_128_78;
/// Height kept above the map for the title and below it for the scale bar and attribution: one
/// inch in total, as in the #103 layout reference.
/// The bands above and below the map, in points: the title and subtitle with the north arrow, and
/// the photo count, scale bar and credits. Kept just tall enough for their text, so the map gets
/// the rest of the page (PR 247: the map is the page's centrepiece).
const TITLE_PT: f64 = 30.0;
const FOOTER_PT: f64 = 26.0;
/// WGS 84 semi-major axis and first eccentricity squared, for the scale bar.
const WGS84_A: f64 = 6_378_137.0;
const WGS84_E2: f64 = 0.006_694_379_990_14;
const MARKER_COLOUR: [u8; 3] = [200, 48, 48];
const FRAME_GREY: [u8; 3] = [140, 140, 140];
const TEXT_BLACK: [u8; 3] = [0, 0, 0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    Letter,
    Legal,
    Tabloid,
    A4,
    A3,
}

impl Paper {
    /// The name stored in the library, the same as the serialised one.
    pub fn as_str(self) -> &'static str {
        match self {
            Paper::Letter => "letter",
            Paper::Legal => "legal",
            Paper::Tabloid => "tabloid",
            Paper::A4 => "a4",
            Paper::A3 => "a3",
        }
    }

    pub fn parse(s: &str) -> Option<Paper> {
        [
            Paper::Letter,
            Paper::Legal,
            Paper::Tabloid,
            Paper::A4,
            Paper::A3,
        ]
        .into_iter()
        .find(|p| p.as_str() == s)
    }

    /// Portrait width and height in points.
    fn size(self) -> (f64, f64) {
        match self {
            Paper::Letter => (612.0, 792.0),
            Paper::Legal => (612.0, 1008.0),
            Paper::Tabloid => (792.0, 1224.0),
            Paper::A4 => (595.28, 841.89),
            Paper::A3 => (841.89, 1190.55),
        }
    }
}

/// The page margins a person can choose: the usual inch steps and their nearest whole millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Margin {
    #[serde(rename = "0.25in")]
    In025,
    #[serde(rename = "0.5in")]
    In050,
    #[serde(rename = "0.75in")]
    In075,
    #[serde(rename = "1in")]
    In100,
    #[serde(rename = "1.25in")]
    In125,
    #[serde(rename = "6mm")]
    Mm6,
    #[serde(rename = "13mm")]
    Mm13,
    #[serde(rename = "19mm")]
    Mm19,
    #[serde(rename = "25mm")]
    Mm25,
    #[serde(rename = "32mm")]
    Mm32,
}

impl Margin {
    pub const ALL: [Margin; 10] = [
        Margin::In025,
        Margin::In050,
        Margin::In075,
        Margin::In100,
        Margin::In125,
        Margin::Mm6,
        Margin::Mm13,
        Margin::Mm19,
        Margin::Mm25,
        Margin::Mm32,
    ];

    /// The name stored in the library, the same as the serialised one.
    pub fn as_str(self) -> &'static str {
        match self {
            Margin::In025 => "0.25in",
            Margin::In050 => "0.5in",
            Margin::In075 => "0.75in",
            Margin::In100 => "1in",
            Margin::In125 => "1.25in",
            Margin::Mm6 => "6mm",
            Margin::Mm13 => "13mm",
            Margin::Mm19 => "19mm",
            Margin::Mm25 => "25mm",
            Margin::Mm32 => "32mm",
        }
    }

    pub fn parse(s: &str) -> Option<Margin> {
        Margin::ALL.into_iter().find(|m| m.as_str() == s)
    }

    /// The margin in points.
    pub fn pt(self) -> f64 {
        let inch = |i: f64| i * 72.0;
        let mm = |m: f64| m * 72.0 / 25.4;
        match self {
            Margin::In025 => inch(0.25),
            Margin::In050 => inch(0.5),
            Margin::In075 => inch(0.75),
            Margin::In100 => inch(1.0),
            Margin::In125 => inch(1.25),
            Margin::Mm6 => mm(6.0),
            Margin::Mm13 => mm(13.0),
            Margin::Mm19 => mm(19.0),
            Margin::Mm25 => mm(25.0),
            Margin::Mm32 => mm(32.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page {
    pub paper: Paper,
    pub landscape: bool,
    /// Margin on every side, in points.
    pub margin_pt: f64,
}

impl Page {
    fn size(self) -> (f64, f64) {
        let (w, h) = self.paper.size();
        if self.landscape {
            (h, w)
        } else {
            (w, h)
        }
    }
}

/// The area to print, in degrees. `east` may pass 180 when the area crosses the antimeridian
/// (170 to 190 is the 20 degrees either side of it).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Extent {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// One photo's position. The same id twice (two copies of the world) is drawn once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub id: i64,
    pub lon: f64,
    pub lat: f64,
}

/// One drawing path in longitude and latitude, with the fill role it had in the drawing.
///
/// Longitudes must run continuously along the path (no jump of more than 180 degrees between
/// neighbouring points), so a path is drawn from the one copy of the world nearest the middle of
/// the map. A filled area is an `Outer` ring followed directly by its `Hole` rings, each closed
/// with at least 3 points, in the order the drawing reader produces.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
    pub fill: Fill,
    pub colour: [u8; 3],
}

/// An outlined, numbered area drawn over the map, as on a key page.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub number: usize,
    pub name: String,
    pub extent: Extent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub title: String,
    pub subtitle: String,
    pub attribution: Vec<String>,
    pub page: Page,
    pub extent: Extent,
    pub photos: Vec<Marker>,
    pub drawings: Vec<Path>,
    pub outlines: Vec<Outline>,
    /// Map imagery stretched over the whole map box, under everything else (`imagery`). Its
    /// credit is one of the `attribution` lines, or `map_credit`.
    pub backdrop: Option<Jpeg>,
    /// A credit printed over the map's bottom-right corner instead of in the footer (Google's map,
    /// `google`).
    pub map_credit: Option<MapCredit>,
}

/// A map credit printed over the bottom-right corner of the map, on top of everything drawn
/// there: a picture of the provider's own credit line at the corner, and a name typed beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct MapCredit {
    pub name: String,
    pub strip: Jpeg,
    /// The picture's printed width and height, in points; made smaller to fit the map.
    pub size: [f64; 2],
}

/// Most pages one file takes.
pub const MAX_PAGES: usize = 51;
/// Largest file the composer writes, over all its pages.
pub const MAX_DOCUMENT_BYTES: usize = 256 * 1024 * 1024;
/// The fixed scales an area can use, as denominators: 1" = 20', 40', 50' and 100' (1:240, 1:480,
/// 1:600, 1:1,200), then 1:500 and 1:1,000. The library table checks the same list.
pub const FIXED_SCALES: [u32; 6] = [240, 480, 600, 1200, 500, 1000];
const OUTLINE_BLUE: [u8; 3] = [30, 80, 170];
const OUTLINE_SIZE: f64 = 9.0;
const OUTLINE_WIDTH: f64 = 1.25;
/// The white under each outline and its label, so they read over dark imagery.
const OUTLINE_CASING: [u8; 3] = [255, 255, 255];
const OUTLINE_CASING_WIDTH: f64 = 3.25;
/// Subtitle text size, in points.
pub(crate) const SUBTITLE_PT: f64 = 10.0;

/// What was drawn, so a caller can compare it with the preview.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Distinct photos with a marker on the page.
    pub photos: usize,
    /// Drawing paths that put something on the page: an outline with a visible part, or a ring
    /// whose clipped area is not empty.
    pub paths: usize,
    /// The map's box on the page: x, y, width, height in points.
    pub map_box: [f64; 4],
    /// The scale bar's length on the ground, in metres.
    pub scale_bar_m: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintError {
    /// The scene breaks a rule; the text says which, in words a person can act on.
    Invalid(String),
}

impl std::fmt::Display for PrintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PrintError::Invalid(why) => write!(f, "cannot make this page: {why}"),
        }
    }
}

impl std::error::Error for PrintError {}

fn invalid(why: impl Into<String>) -> PrintError {
    PrintError::Invalid(why.into())
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn validate(s: &Scene) -> Result<(), PrintError> {
    let (w, h) = s.page.size();
    let m = s.page.margin_pt;
    if !m.is_finite() || m < 0.0 || m > w.min(h) / 4.0 {
        return Err(invalid(
            "the margin must be between 0 and a quarter of the page",
        ));
    }
    let e = s.extent;
    if !finite(&[e.west, e.south, e.east, e.north]) {
        return Err(invalid("the area has a missing coordinate"));
    }
    if e.west < -540.0 || e.east > 540.0 || e.east <= e.west || e.east - e.west > 360.0 {
        return Err(invalid(
            "the area must run west to east and be at most 360 degrees wide",
        ));
    }
    if e.south < -90.0 || e.north > 90.0 || e.north <= e.south {
        return Err(invalid(
            "the area must run south to north between the poles",
        ));
    }
    if e.north.min(MAX_LAT) <= e.south.max(-MAX_LAT) {
        return Err(invalid("the area lies beyond the map's latitude limit"));
    }
    let (lo, hi) = (mercator(e.west, e.south), mercator(e.east, e.north));
    if hi[0] - lo[0] < MIN_PROJECTED_SPAN || hi[1] - lo[1] < MIN_PROJECTED_SPAN {
        return Err(invalid("the area is too small to publish"));
    }
    for t in std::iter::once(&s.title)
        .chain([&s.subtitle])
        .chain(&s.attribution)
    {
        if t.chars().count() > MAX_TEXT_CHARS {
            return Err(invalid(format!("text over {MAX_TEXT_CHARS} characters")));
        }
    }
    if s.attribution.iter().any(|t| !encodable(t)) {
        return Err(invalid(
            "the attribution has characters this PDF cannot show yet",
        ));
    }
    if let Some(c) = &s.map_credit {
        let shown = c.name.chars().count() <= MAX_TEXT_CHARS && encodable(&c.name);
        if !shown || !finite(&c.size) || c.size[0] <= 0.0 || c.size[1] <= 0.0 {
            return Err(invalid("the map's credit cannot be put on the page"));
        }
    }
    if s.attribution.len() > MAX_ATTRIBUTION_LINES {
        return Err(invalid(format!(
            "more than {MAX_ATTRIBUTION_LINES} attribution lines"
        )));
    }
    if s.photos.len() > MAX_PHOTOS {
        return Err(invalid(format!("more than {MAX_PHOTOS} photos")));
    }
    if s.photos
        .iter()
        .any(|p| !finite(&[p.lon, p.lat]) || p.lat.abs() > 90.0 || p.lon.abs() > 540.0)
    {
        return Err(invalid("a photo has a missing or impossible position"));
    }
    if s.drawings.len() > MAX_PATHS {
        return Err(invalid(format!("more than {MAX_PATHS} drawing paths")));
    }
    let points: usize = s.drawings.iter().map(|d| d.points.len()).sum();
    if points > MAX_POINTS {
        return Err(invalid(format!("more than {MAX_POINTS} drawing points")));
    }
    let bad = |p: &[f64; 2]| !finite(p) || p[1].abs() > 90.0 || p[0].abs() > 540.0;
    if s.drawings.iter().flat_map(|d| &d.points).any(bad) {
        return Err(invalid(
            "a drawing point has a missing or impossible position",
        ));
    }
    validate_outlines(&s.outlines)?;
    validate_paths(&s.drawings)
}

/// Checks each path's shape and the fill groups, so incomplete geometry is refused rather than
/// drawn as something else.
fn validate_outlines(outlines: &[Outline]) -> Result<(), PrintError> {
    for o in outlines {
        let e = o.extent;
        if !finite(&[e.west, e.south, e.east, e.north])
            || e.east <= e.west
            || e.east - e.west > 360.0
            || e.north <= e.south
        {
            return Err(invalid(
                "an outlined area is not a west-to-east, south-to-north box",
            ));
        }
        if o.name.chars().count() > MAX_TEXT_CHARS {
            return Err(invalid(format!("text over {MAX_TEXT_CHARS} characters")));
        }
    }
    Ok(())
}

fn validate_paths(drawings: &[Path]) -> Result<(), PrintError> {
    let mut in_area = false;
    for d in drawings {
        if d.points.is_empty() {
            return Err(invalid("a drawing path has no points"));
        }
        let closing = d
            .closed
            .then(|| [d.points[d.points.len() - 1], d.points[0]]);
        let jumps = d
            .points
            .windows(2)
            .map(|w| [w[0], w[1]])
            .chain(closing)
            .any(|[a, b]| (a[0] - b[0]).abs() > 180.0);
        if jumps {
            return Err(invalid(
                "a drawing path jumps across the antimeridian instead of running continuously",
            ));
        }
        let ring_ok = d.closed && d.points.len() >= 3;
        match d.fill {
            Fill::None => in_area = false,
            Fill::Outer if !ring_ok => {
                return Err(invalid(
                    "a filled area's edge is open or has fewer than 3 points",
                ))
            }
            Fill::Outer => in_area = true,
            Fill::Hole if !in_area => {
                return Err(invalid(
                    "a hole comes without the filled area it belongs to",
                ))
            }
            Fill::Hole if !ring_ok => {
                return Err(invalid(
                    "a hole in a filled area is open or has fewer than 3 points",
                ))
            }
            Fill::Hole => {}
        }
    }
    Ok(())
}

/// Web Mercator on a unit sphere: x is longitude in radians, y grows northward.
fn mercator(lon: f64, lat: f64) -> [f64; 2] {
    let phi = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    [
        lon.to_radians(),
        (std::f64::consts::FRAC_PI_4 + phi / 2.0).tan().ln(),
    ]
}

fn unmercator(y: f64) -> f64 {
    (2.0 * y.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees()
}

/// The middle of an extent as the map sees it: halfway in longitude, and halfway up the
/// projected map rather than halfway in latitude.
pub fn centre(e: Extent) -> (f64, f64) {
    let (lo, hi) = (mercator(e.west, e.south), mercator(e.east, e.north));
    ((e.west + e.east) / 2.0, unmercator((lo[1] + hi[1]) / 2.0))
}

/// Whether the extent is wide and tall enough, once projected, to scale onto a page.
pub(crate) fn projects_large_enough(e: Extent) -> bool {
    let (lo, hi) = (mercator(e.west, e.south), mercator(e.east, e.north));
    hi[0] - lo[0] >= MIN_PROJECTED_SPAN && hi[1] - lo[1] >= MIN_PROJECTED_SPAN
}

/// The box the map fills on the scene's page, in points (x, y, width, height), and the extent's
/// corners on the unit-sphere Web Mercator (south-west, north-east), as the composer draws them.
pub(crate) fn map_placement(scene: &Scene) -> ([f64; 4], [f64; 2], [f64; 2]) {
    let e = scene.extent;
    let v = View::new(map_frame(scene.page), e);
    (
        v.map_box,
        mercator(e.west, e.south),
        mercator(e.east, e.north),
    )
}

/// Width the title and subtitle may use on a page, beside the north arrow.
pub(crate) fn subtitle_room(page: Page) -> f64 {
    page.size().0 - 2.0 * page.margin_pt - 20.0
}

/// The box the map may use on a page: inside the margins, below the title and above the footer.
fn map_frame(page: Page) -> [f64; 4] {
    let (w, h) = page.size();
    let m = page.margin_pt;
    [
        m,
        m + FOOTER_PT,
        w - 2.0 * m,
        h - 2.0 * m - TITLE_PT - FOOTER_PT,
    ]
}

/// The area that fills the page's map box exactly at scale 1:`scale` around a centre, with the
/// scale true at the centre's latitude (the same ground distance the scale bar uses). The map is
/// Web Mercator, so ground scale drifts away from that latitude; the page says where it holds.
pub fn fixed_extent(lon: f64, lat: f64, page: Page, scale: u32) -> Result<Extent, PrintError> {
    if !FIXED_SCALES.contains(&scale) {
        return Err(invalid("that scale is not one the app offers"));
    }
    if !finite(&[lon, lat]) || !(-MAX_LAT..=MAX_LAT).contains(&lat) {
        return Err(invalid(
            "the area's centre is beyond the map's latitude limit",
        ));
    }
    let [_, _, fw, fh] = map_frame(page);
    if fw <= 0.0 || fh <= 0.0 {
        return Err(invalid("the page has no room for the map"));
    }
    let ground_per_pt = f64::from(scale) * 0.0254 / 72.0;
    let phi = lat.to_radians();
    let n = WGS84_A / (1.0 - WGS84_E2 * phi.sin().powi(2)).sqrt();
    // Projected units (radians on the unit-sphere Mercator) per page point at this latitude.
    let per_pt = ground_per_pt / (n * phi.cos());
    let (half_x, half_y) = (fw * per_pt / 2.0, fh * per_pt / 2.0);
    let y0 = mercator(lon, lat)[1];
    let (south, north) = (unmercator(y0 - half_y), unmercator(y0 + half_y));
    if south < -MAX_LAT || north > MAX_LAT {
        return Err(invalid("the area reaches beyond the map's latitude limit"));
    }
    let half_lon = half_x.to_degrees();
    Ok(Extent {
        west: lon - half_lon,
        south,
        east: lon + half_lon,
        north,
    })
}

/// The area grown, around its middle, to the shape of the page's map box, so a fitted map fills
/// the box instead of leaving blank bands beside or above it. Only the shorter side grows, so the
/// whole area still shows at the same size. The growth stops at one world's width and at the
/// map's latitude limit (moving the box away from the limit first); past those the map is
/// letterboxed as before. An area that already has the box's shape, such as a fixed-scale one,
/// comes back as it was.
pub fn filled_extent(e: Extent, page: Page) -> Extent {
    let [_, _, fw, fh] = map_frame(page);
    let (lo, hi) = (mercator(e.west, e.south), mercator(e.east, e.north));
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(fw > 0.0 && fh > 0.0 && w > 0.0 && h > 0.0) || !finite(&[w, h]) {
        return e;
    }
    let shape = fw / fh;
    // A relative tolerance, so rounding never moves an area that already fits.
    if (w / h - shape).abs() <= shape * 1e-9 {
        return e;
    }
    if w / h < shape {
        let grown = (h * shape).min(std::f64::consts::TAU);
        let half = (grown - w).to_degrees() / 2.0;
        Extent {
            west: e.west - half,
            east: e.east + half,
            ..e
        }
    } else {
        let limit = mercator(0.0, MAX_LAT)[1];
        let grown = (w / shape).min(2.0 * limit);
        let mid = (lo[1] + hi[1]) / 2.0;
        let (mut bottom, mut top) = (mid - grown / 2.0, mid + grown / 2.0);
        if top > limit {
            bottom -= top - limit;
            top = limit;
        }
        if bottom < -limit {
            top += -limit - bottom;
            bottom = -limit;
        }
        Extent {
            south: unmercator(bottom).max(-MAX_LAT).min(e.south),
            north: unmercator(top).min(MAX_LAT).max(e.north),
            ..e
        }
    }
}

/// The largest box with the extent's shape that fits the frame, centred in it (letterboxing).
/// Returns the box and the scale in points per projected unit.
fn fit(frame: [f64; 4], extent_w: f64, extent_h: f64) -> ([f64; 4], f64) {
    let [x, y, w, h] = frame;
    let k = (w / extent_w).min(h / extent_h);
    let (bw, bh) = (extent_w * k, extent_h * k);
    ([x + (w - bw) / 2.0, y + (h - bh) / 2.0, bw, bh], k)
}

/// Maps longitude and latitude to page points for one fitted map.
struct View {
    origin: [f64; 2],
    k: f64,
    map_box: [f64; 4],
    centre_lon: f64,
    /// The latitude through the vertical middle of the map, where the scale bar holds.
    mid_lat: f64,
}

impl View {
    fn new(frame: [f64; 4], e: Extent) -> View {
        let lo = mercator(e.west, e.south);
        let hi = mercator(e.east, e.north);
        let (map_box, k) = fit(frame, hi[0] - lo[0], hi[1] - lo[1]);
        View {
            origin: lo,
            k,
            map_box,
            centre_lon: (e.west + e.east) / 2.0,
            mid_lat: unmercator((lo[1] + hi[1]) / 2.0),
        }
    }
    fn page(&self, lon: f64, lat: f64) -> [f64; 2] {
        let [x, y] = mercator(lon, lat);
        [
            self.map_box[0] + (x - self.origin[0]) * self.k,
            self.map_box[1] + (y - self.origin[1]) * self.k,
        ]
    }
    /// The whole-turn shift that puts longitude `lon` nearest the middle of the map.
    fn wrap(&self, lon: f64) -> f64 {
        ((self.centre_lon - lon) / 360.0).round() * 360.0
    }
    fn inside(&self, p: [f64; 2]) -> bool {
        let [x, y, w, h] = self.map_box;
        p[0] >= x && p[0] <= x + w && p[1] >= y && p[1] <= y + h
    }
}

/// Liang–Barsky: the part of segment `a`–`b` inside `r`, as the fractions along it.
fn clip_segment(a: [f64; 2], b: [f64; 2], r: [f64; 4]) -> Option<(f64, f64)> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut t0: f64 = 0.0;
    let mut t1: f64 = 1.0;
    for (p, q) in [
        (-dx, a[0] - r[0]),
        (dx, r[0] + r[2] - a[0]),
        (-dy, a[1] - r[1]),
        (dy, r[1] + r[3] - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then_some((t0, t1))
}

fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The runs of a polyline that lie inside `r`.
fn clip_polyline(pts: &[[f64; 2]], r: [f64; 4]) -> Vec<Vec<[f64; 2]>> {
    let mut runs: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut open = false;
    for seg in pts.windows(2) {
        match clip_segment(seg[0], seg[1], r) {
            Some((t0, t1)) => {
                let (a, b) = (lerp(seg[0], seg[1], t0), lerp(seg[0], seg[1], t1));
                match runs.last_mut() {
                    Some(run) if open && t0 == 0.0 => run.push(b),
                    _ => runs.push(vec![a, b]),
                }
                open = t1 == 1.0;
            }
            None => open = false,
        }
    }
    runs
}

/// Sutherland–Hodgman: a closed ring cut to `r`. The result may run along the edge of `r`, which
/// is right for a fill; outlines are clipped separately so those edges are not stroked.
fn clip_ring(ring: &[[f64; 2]], r: [f64; 4]) -> Vec<[f64; 2]> {
    let (x0, y0, x1, y1) = (r[0], r[1], r[0] + r[2], r[1] + r[3]);
    let mut out = ring.to_vec();
    // Each edge: the axis it cuts, where, and whether the kept side is above it.
    for (axis, at, above) in [(0, x0, true), (0, x1, false), (1, y0, true), (1, y1, false)] {
        let keep = |p: [f64; 2]| if above { p[axis] >= at } else { p[axis] <= at };
        let input = std::mem::take(&mut out);
        let Some(&last) = input.last() else { break };
        let mut prev = last;
        for &cur in &input {
            let (pin, cin) = (keep(prev), keep(cur));
            if cin != pin {
                let t = (at - prev[axis]) / (cur[axis] - prev[axis]);
                out.push(lerp(prev, cur, t));
            }
            if cin {
                out.push(cur);
            }
            prev = cur;
        }
    }
    out
}

/// A copy of `colour` mixed 70% toward white, so filled areas stay light enough to read over.
fn tint(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| (f64::from(v) + (255.0 - f64::from(v)) * 0.7).round() as u8)
}

/// Twice the signed area of a ring, in square points.
fn area2(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// Draws a drawing path's outline: the visible runs only.
fn stroke_path(c: &mut Canvas, v: &View, path: &Path, shift: f64) -> bool {
    let mut pts: Vec<[f64; 2]> = path
        .points
        .iter()
        .map(|p| v.page(p[0] + shift, p[1]))
        .collect();
    if path.closed && pts.len() > 2 {
        pts.push(pts[0]);
    }
    let runs = clip_polyline(&pts, v.map_box);
    if runs.is_empty() {
        return false;
    }
    c.stroke_rgb(path.colour);
    for run in &runs {
        c.subpath(run, false);
    }
    c.stroke();
    true
}

/// Draws one filled area (an outer ring and its holes) with the even-odd rule, then its outlines.
/// Returns how many of its rings put something on the page.
fn fill_area(c: &mut Canvas, v: &View, rings: &[Path]) -> usize {
    let outer_centre = centre_lon(&rings[0]);
    let shift = v.wrap(outer_centre);
    // Every hole is drawn from the copy of the world nearest its outer ring, so a group sent with
    // a hole a whole turn away still fills as one area.
    let shifts: Vec<f64> = rings
        .iter()
        .map(|r| shift + ((outer_centre - centre_lon(r)) / 360.0).round() * 360.0)
        .collect();
    let clipped: Vec<Vec<[f64; 2]>> = rings
        .iter()
        .zip(&shifts)
        .map(|(r, &dx)| {
            let pts: Vec<_> = r.points.iter().map(|p| v.page(p[0] + dx, p[1])).collect();
            let cut = clip_ring(&pts, v.map_box);
            if cut.len() >= 3 && area2(&cut).abs() > 1e-9 {
                cut
            } else {
                Vec::new()
            }
        })
        .collect();
    if !clipped[0].is_empty() {
        c.fill_rgb(tint(rings[0].colour));
        for ring in clipped.iter().filter(|r| !r.is_empty()) {
            c.subpath(ring, true);
        }
        c.fill_even_odd();
    }
    // Outlines are drawn even when no filled area is left inside the map, so an area whose edge
    // only grazes the map still shows that edge, as it does on screen.
    let mut shown = 0;
    for ((r, cut), &dx) in rings.iter().zip(&clipped).zip(&shifts) {
        let outline = stroke_path(c, v, r, dx);
        if outline || !cut.is_empty() {
            shown += 1;
        }
    }
    shown
}

fn centre_lon(p: &Path) -> f64 {
    let (lo, hi) = p.points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| {
        (lo.min(q[0]), hi.max(q[0]))
    });
    (lo + hi) / 2.0
}

/// Draws every drawing path in order; each `Outer` and the `Hole` rings after it make one filled
/// area. The paths were checked by `validate_paths`. Returns how many paths showed.
fn draw_drawings(c: &mut Canvas, v: &View, drawings: &[Path]) -> usize {
    let mut shown = 0;
    let mut i = 0;
    while i < drawings.len() {
        let path = &drawings[i];
        if path.fill == Fill::Outer {
            let group = 1 + drawings[i + 1..]
                .iter()
                .take_while(|h| h.fill == Fill::Hole)
                .count();
            shown += fill_area(c, v, &drawings[i..i + group]);
            i += group;
            continue;
        }
        if stroke_path(c, v, path, v.wrap(centre_lon(path))) {
            shown += 1;
        }
        i += 1;
    }
    shown
}

/// Draws one marker per photo id, using the copy of the world that puts it inside the map. Each
/// circle is filled with the nonzero rule, so markers that overlap or coincide stay solid.
fn draw_markers(c: &mut Canvas, v: &View, photos: &[Marker]) -> usize {
    let mut seen = std::collections::HashSet::new();
    let mut points = Vec::new();
    for p in photos {
        let at = v.page(p.lon + v.wrap(p.lon), p.lat);
        if v.inside(at) && seen.insert(p.id) {
            points.push(at);
        }
    }
    if points.is_empty() {
        return 0;
    }
    c.fill_rgb(MARKER_COLOUR);
    c.stroke_rgb([255, 255, 255]);
    c.line_width(0.75);
    for at in &points {
        c.circle(*at, 3.0);
        c.fill_nonzero(true);
    }
    points.len()
}

/// Ground metres per page point along latitude `lat`. Web Mercator stretches east-west distance
/// by latitude, so this holds at that latitude only; the page says which.
fn metres_per_point(v: &View, lat: f64) -> f64 {
    let phi = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let n = WGS84_A / (1.0 - WGS84_E2 * phi.sin().powi(2)).sqrt();
    n * phi.cos() / v.k
}

/// The longest 1, 2 or 5 times a power of ten that is at most `max` metres, as that multiple
/// and power, so its label is written exactly.
fn nice_length(max: f64) -> (u32, i32) {
    let exp = max.log10().floor() as i32;
    let fits = |m: u32| f64::from(m) * 10f64.powi(exp) <= max * (1.0 + 1e-12);
    let mult = [5, 2, 1].into_iter().find(|&m| fits(m)).unwrap_or(1);
    (mult, exp)
}

fn metres(len: (u32, i32)) -> f64 {
    f64::from(len.0) * 10f64.powi(len.1)
}

/// "500 m", "2 km", "0.05 m": built from digits, so a positive length never shows as zero.
fn distance_label((mult, exp): (u32, i32)) -> String {
    let (exp, unit) = if exp >= 3 {
        (exp - 3, "km")
    } else {
        (exp, "m")
    };
    let digits = if exp >= 0 {
        format!("{mult}{}", "0".repeat(exp.unsigned_abs() as usize))
    } else {
        format!("0.{}{mult}", "0".repeat((exp.unsigned_abs() - 1) as usize))
    };
    format!("{digits} {unit}")
}

fn latitude_note(lat: f64) -> String {
    let rounded = (lat * 10.0).round() / 10.0;
    let hemisphere = match rounded {
        r if r > 0.0 => " N",
        r if r < 0.0 => " S",
        _ => "",
    };
    format!(
        "Scale true at latitude {:.1}\u{b0}{hemisphere}",
        rounded.abs()
    )
}

const LEGEND_SIZE: f64 = 8.0;
const CREDIT_SIZE: f64 = 7.0;
const NOTE_SIZE: f64 = 6.5;
const FOOTER_GAP: f64 = 12.0;
/// Distance between the baselines of the credit lines, in points.
const CREDIT_LEADING: f64 = 8.0;

/// The footer, measured before anything is drawn: a left column (photo count, scale bar, the
/// latitude note) and the credits, wrapped to the width left beside it.
struct Footer {
    bar: (u32, i32),
    bar_len: f64,
    note: String,
    credit_x: f64,
    credits: Vec<String>,
}

/// Lays out the footer, or refuses when the credits cannot all be printed in full.
fn footer(scene: &Scene, v: &View, page_w: f64) -> Result<Footer, PrintError> {
    let m = scene.page.margin_pt;
    let usable = page_w - 2.0 * m;
    let mpp = metres_per_point(v, v.mid_lat);
    let bar = nice_length(144f64.min(usable * 0.3) * mpp);
    let bar_len = metres(bar) / mpp;
    let note = latitude_note(v.mid_lat);
    // The count is measured at its widest so the layout does not depend on it.
    let legend_w = 10.0 + text_width(&format!("{MAX_PHOTOS} photos"), LEGEND_SIZE);
    let left_w = (bar_len + 4.0 + text_width(&distance_label(bar), LEGEND_SIZE))
        .max(text_width(&note, NOTE_SIZE))
        .max(legend_w);
    let credit_x = m + left_w + FOOTER_GAP;
    let credit_w = page_w - m - credit_x;
    let mut credits = Vec::new();
    for line in &scene.attribution {
        let wrapped = (credit_w > 0.0)
            .then(|| wrap(line, CREDIT_SIZE, credit_w))
            .flatten();
        credits.extend(wrapped.ok_or_else(|| {
            invalid("the attribution does not fit beside the scale bar on this page")
        })?);
    }
    if credits.len() > MAX_ATTRIBUTION_LINES {
        return Err(invalid(format!(
            "the attribution needs more than {MAX_ATTRIBUTION_LINES} lines on this page"
        )));
    }
    Ok(Footer {
        bar,
        bar_len,
        note,
        credit_x,
        credits,
    })
}

fn draw_footer(c: &mut Canvas, f: &Footer, photos: usize, m: f64, page_w: f64) {
    // Photo count, top of the left column.
    c.fill_rgb(MARKER_COLOUR);
    c.stroke_rgb([255, 255, 255]);
    c.line_width(0.75);
    c.circle([m + 3.0, m + 20.0], 3.0);
    c.fill_nonzero(true);
    c.fill_rgb(TEXT_BLACK);
    let noun = if photos == 1 { "photo" } else { "photos" };
    c.text(m + 10.0, m + 17.0, LEGEND_SIZE, &format!("{photos} {noun}"));
    // Scale bar with a middle tick, then its label and the latitude it holds at.
    let (x, y, len) = (m, m + 9.0, f.bar_len);
    c.stroke_rgb(TEXT_BLACK);
    c.line_width(1.0);
    c.subpath(
        &[[x, y + 4.0], [x, y], [x + len, y], [x + len, y + 4.0]],
        false,
    );
    c.subpath(&[[x + len / 2.0, y], [x + len / 2.0, y + 3.0]], false);
    c.stroke();
    c.text(x + len + 4.0, y - 1.0, LEGEND_SIZE, &distance_label(f.bar));
    c.text(x, m + 1.0, NOTE_SIZE, &f.note);
    // Credits, right-aligned in their own column, bottom line on the margin.
    for (i, line) in f.credits.iter().enumerate() {
        let y = m + 1.0 + CREDIT_LEADING * (f.credits.len() - 1 - i) as f64;
        // Wrapping keeps each line inside the column, so this never moves a line left of it.
        let x = (page_w - m - text_width(line, CREDIT_SIZE)).max(f.credit_x);
        c.text(x, y, CREDIT_SIZE, line);
    }
}

/// A north arrow at the right of the title band, outside the map so it never covers anything.
/// The map is always drawn north-up.
fn draw_north_arrow(c: &mut Canvas, page_w: f64, top: f64, m: f64) {
    let cx = page_w - m - 6.0;
    c.fill_rgb(TEXT_BLACK);
    c.subpath(
        &[
            [cx, top - 2.0],
            [cx + 5.0, top - 16.0],
            [cx, top - 12.0],
            [cx - 5.0, top - 16.0],
        ],
        true,
    );
    c.fill_nonzero(false);
    c.text(cx - text_width("N", 8.0) / 2.0, top - 26.0, 8.0, "N");
}

/// Composes a one-page file. The PDF and the summary depend only on the scene.
pub fn render(scene: &Scene) -> Result<(Vec<u8>, Summary), PrintError> {
    let (pdf, mut summaries) = render_pages([scene])?;
    Ok((pdf, summaries.remove(0)))
}

/// Composes one file with a page per scene, in order, and a summary for each page. Scenes are
/// taken one at a time, so a caller can build each page's scene only when it is drawn.
pub fn render_pages<I>(scenes: I) -> Result<(Vec<u8>, Vec<Summary>), PrintError>
where
    I: IntoIterator,
    I::Item: std::borrow::Borrow<Scene>,
{
    let mut pages = Vec::new();
    let mut summaries = Vec::new();
    let mut bytes = 0usize;
    for scene in scenes {
        if pages.len() == MAX_PAGES {
            return Err(invalid(format!(
                "a file can hold at most {MAX_PAGES} pages"
            )));
        }
        let (size, canvas, summary) = compose(std::borrow::Borrow::borrow(&scene))?;
        bytes = bytes.saturating_add(canvas.byte_len());
        if bytes > MAX_DOCUMENT_BYTES {
            return Err(invalid(
                "the pages hold too much drawing detail to save in one file; print fewer areas \
                 or hide some drawings or layers",
            ));
        }
        pages.push((size, canvas));
        summaries.push(summary);
    }
    if pages.is_empty() {
        return Err(invalid("there is no page to make"));
    }
    Ok((pdf::document_pages(&pages), summaries))
}

/// One page's size, drawing and summary.
/// Runs the checks `compose` makes before it draws anything: the text, the scale and the footer
/// layout with every credit. Lets a caller refuse a page before it downloads imagery for it.
pub fn check_layout(scene: &Scene) -> Result<(), PrintError> {
    validate(scene)?;
    let (w, _) = scene.page.size();
    let v = View::new(map_frame(scene.page), scene.extent);
    if !finite(&v.map_box) || !v.k.is_finite() || v.k <= 0.0 {
        return Err(invalid("the area cannot be scaled onto this page"));
    }
    if v.map_box[2] < 1.0 || v.map_box[3] < 1.0 {
        return Err(invalid("the area is too narrow to show on this page"));
    }
    footer(scene, &v, w).map(|_| ())
}

fn compose(scene: &Scene) -> Result<((f64, f64), Canvas, Summary), PrintError> {
    validate(scene)?;
    let (w, h) = scene.page.size();
    let m = scene.page.margin_pt;
    let v = View::new(map_frame(scene.page), scene.extent);
    if !finite(&v.map_box) || !v.k.is_finite() || v.k <= 0.0 {
        return Err(invalid("the area cannot be scaled onto this page"));
    }
    // The writer rounds to 0.01 pt; a map narrower than a point would draw as a line or nothing.
    if v.map_box[2] < 1.0 || v.map_box[3] < 1.0 {
        return Err(invalid("the area is too narrow to show on this page"));
    }
    let footer = footer(scene, &v, w)?;
    let mut c = Canvas::default();

    let [bx, by, bw, bh] = v.map_box;
    c.save();
    c.rect(bx, by, bw, bh);
    c.clip();
    if let Some(image) = &scene.backdrop {
        c.image(image.clone(), bx, by, bw, bh);
    }
    let paths = draw_drawings(&mut c, &v, &scene.drawings);
    let photos = draw_markers(&mut c, &v, &scene.photos);
    draw_outlines(&mut c, &v, &scene.outlines);
    if let Some(credit) = &scene.map_credit {
        draw_map_credit(&mut c, v.map_box, credit);
    }
    c.restore();
    c.stroke_rgb(FRAME_GREY);
    c.line_width(0.5);
    c.rect(bx, by, bw, bh);
    c.stroke();

    let top = h - m;
    draw_north_arrow(&mut c, w, top, m);
    c.fill_rgb(TEXT_BLACK);
    let title_w = subtitle_room(scene.page);
    if !scene.title.is_empty() {
        c.text(m, top - 14.0, 16.0, &fit_text(&scene.title, 16.0, title_w));
    }
    if !scene.subtitle.is_empty() {
        c.text(
            m,
            top - 26.0,
            SUBTITLE_PT,
            &fit_text(&scene.subtitle, SUBTITLE_PT, title_w),
        );
    }
    draw_footer(&mut c, &footer, photos, m, w);

    let summary = Summary {
        photos,
        paths,
        map_box: v.map_box,
        scale_bar_m: metres(footer.bar),
    };
    Ok(((w, h), c, summary))
}

/// Size of the name typed beside a map credit, in points.
const MAP_CREDIT_NAME_PT: f64 = 7.0;
/// Space between the name and the credit line, in points.
const MAP_CREDIT_GAP: f64 = 3.0;
/// The name's shadow, so white text reads over pale imagery as well as dark.
const MAP_CREDIT_SHADOW: [u8; 3] = [40, 40, 40];
const MAP_CREDIT_TEXT: [u8; 3] = [255, 255, 255];

/// The map's credit at the bottom right of the map, over the imagery and anything drawn on it:
/// the captured line in the corner (made smaller only where the map is narrower or shorter), the
/// name to its left, or above it when the map has no room beside it. The map keeps its size.
fn draw_map_credit(c: &mut Canvas, map_box: [f64; 4], credit: &MapCredit) {
    let [bx, by, bw, bh] = map_box;
    let [w, h] = credit.size;
    let fit = (bw / w).min(bh / h).min(1.0);
    let (w, h) = (w * fit, h * fit);
    let x = bx + bw - w;
    c.image(credit.strip.clone(), x, by, w, h);
    let name_w = text_width(&credit.name, MAP_CREDIT_NAME_PT);
    let (nx, ny) = if x - MAP_CREDIT_GAP - name_w >= bx {
        (
            x - MAP_CREDIT_GAP - name_w,
            by + (h - MAP_CREDIT_NAME_PT * 0.7) / 2.0,
        )
    } else {
        (bx + bw - name_w - MAP_CREDIT_GAP, by + h + MAP_CREDIT_GAP)
    };
    c.fill_rgb(MAP_CREDIT_SHADOW);
    c.text(nx + 0.4, ny - 0.4, MAP_CREDIT_NAME_PT, &credit.name);
    c.fill_rgb(MAP_CREDIT_TEXT);
    c.text(nx, ny, MAP_CREDIT_NAME_PT, &credit.name);
}

/// Each outline as a blue rectangle with its number, and its name where the name fits, inside
/// its top-left corner. An outline is drawn on the copy of the world nearest the middle of the
/// map and on the copies either side, so one that crosses the map's edge on a whole-world key
/// shows in both parts. The label goes on the widest visible part and is kept inside the map.
/// Each rectangle has a white casing under it and each label a white box behind it, so both read
/// over dark imagery as well as on white (#192).
fn draw_outlines(c: &mut Canvas, v: &View, outlines: &[Outline]) {
    if outlines.is_empty() {
        return;
    }
    let [bx, by, bw, bh] = v.map_box;
    let mut rects = Vec::new();
    let mut labels = Vec::with_capacity(outlines.len());
    for o in outlines {
        let e = o.extent;
        let nearest = v.wrap((e.west + e.east) / 2.0);
        // Visible left, right and top of the widest part drawn.
        let mut widest: Option<(f64, f64, f64)> = None;
        for turn in [-360.0, 0.0, 360.0] {
            let lo = v.page(e.west + nearest + turn, e.south);
            let hi = v.page(e.east + nearest + turn, e.north);
            let (left, right) = (lo[0].max(bx), hi[0].min(bx + bw));
            if right <= left {
                continue;
            }
            rects.push([lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]);
            if widest.is_none_or(|(l, r, _)| right - left > r - l) {
                widest = Some((left, right, hi[1].min(by + bh)));
            }
        }
        if let Some((left, right, top)) = widest {
            let full = format!("{} {}", o.number, o.name);
            let label = if text_width(&full, OUTLINE_SIZE) <= right - left - 6.0 {
                full
            } else {
                o.number.to_string()
            };
            let width = text_width(&label, OUTLINE_SIZE);
            let x = (left + 3.0).min(bx + bw - width - 2.0).max(bx + 2.0);
            let y = (top - 11.0).max(by + 2.0);
            labels.push((x, y, width, label));
        }
    }
    // White casing, then the blue frames on it. The white label boxes come after every frame, so a
    // frame of an overlapping sheet never crosses a label, and the blue text goes last.
    c.stroke_rgb(OUTLINE_CASING);
    c.line_width(OUTLINE_CASING_WIDTH);
    for [x, y, w, h] in &rects {
        c.rect(*x, *y, *w, *h);
        c.stroke();
    }
    c.stroke_rgb(OUTLINE_BLUE);
    c.line_width(OUTLINE_WIDTH);
    for [x, y, w, h] in &rects {
        c.rect(*x, *y, *w, *h);
        c.stroke();
    }
    c.fill_rgb(OUTLINE_CASING);
    for (x, y, width, _) in &labels {
        c.rect(x - 1.5, y - 2.5, width + 3.0, OUTLINE_SIZE + 3.0);
        c.fill_nonzero(false);
    }
    c.fill_rgb(OUTLINE_BLUE);
    for (x, y, _, label) in &labels {
        c.text(*x, *y, OUTLINE_SIZE, label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INCH: f64 = 72.0;

    fn scene() -> Scene {
        Scene {
            title: "Site walk".into(),
            subtitle: "Synthetic test page".into(),
            attribution: vec!["Drawing: synthetic fixture".into()],
            page: Page {
                paper: Paper::Tabloid,
                landscape: true,
                margin_pt: 0.5 * INCH,
            },
            extent: Extent {
                west: -1.0,
                south: -1.0,
                east: 1.0,
                north: 1.0,
            },
            photos: vec![],
            drawings: vec![],
            backdrop: None,
            map_credit: None,
            outlines: vec![],
        }
    }

    fn line(points: &[[f64; 2]]) -> Path {
        Path {
            points: points.to_vec(),
            closed: false,
            fill: Fill::None,
            colour: [0, 0, 255],
        }
    }

    fn ring(points: &[[f64; 2]], fill: Fill) -> Path {
        Path {
            points: points.to_vec(),
            closed: true,
            fill,
            colour: [0, 128, 0],
        }
    }

    fn pdf_text(s: &Scene) -> (String, Summary) {
        let (bytes, summary) = render(s).unwrap();
        (String::from_utf8_lossy(&bytes).into_owned(), summary)
    }

    #[test]
    fn the_layout_reference_letterboxes_without_cropping() {
        // #103, with the bands and margins of PR 247: tabloid landscape, quarter-inch margins,
        // a 30 pt title band and a 26 pt footer give a 1188 x 700 pt frame; 2:1, 1:2 and
        // 1188:700 extents fill 1188 x 594, 350 x 700 and all of it.
        let page = Page {
            paper: Paper::Tabloid,
            landscape: true,
            margin_pt: 18.0,
        };
        let (w, h) = page.size();
        let frame = map_frame(page);
        assert_eq!(frame, [18.0, 18.0 + 26.0, w - 36.0, h - 36.0 - 30.0 - 26.0]);
        assert_eq!((frame[2], frame[3]), (1188.0, 700.0));
        for (ew, eh, want) in [
            (2.0, 1.0, (1188.0, 594.0)),
            (1.0, 2.0, (350.0, 700.0)),
            (1188.0, 700.0, (1188.0, 700.0)),
        ] {
            let ([x, y, bw, bh], _) = fit(frame, ew, eh);
            assert!((bw - want.0).abs() < 1e-9 && (bh - want.1).abs() < 1e-9);
            assert!(x >= frame[0] && y >= frame[1]);
            assert!(x + bw <= frame[0] + frame[2] + 1e-9 && y + bh <= frame[1] + frame[3] + 1e-9);
        }
    }

    fn letter(landscape: bool) -> Page {
        Page {
            paper: Paper::Letter,
            landscape,
            margin_pt: 18.0,
        }
    }

    /// The extent's width over its height on the map, in Web Mercator.
    fn shape(e: Extent) -> f64 {
        let (lo, hi) = (mercator(e.west, e.south), mercator(e.east, e.north));
        (hi[0] - lo[0]) / (hi[1] - lo[1])
    }

    fn frame_shape(page: Page) -> f64 {
        let [_, _, w, h] = map_frame(page);
        w / h
    }

    fn contains(outer: Extent, inner: Extent) -> bool {
        outer.west <= inner.west
            && outer.east >= inner.east
            && outer.south <= inner.south
            && outer.north >= inner.north
    }

    #[test]
    fn a_fitted_area_grows_to_fill_the_map_box_around_its_middle() {
        // About the shape of the Paris view printed in the Mac run: a little taller than wide.
        let area = Extent {
            west: 2.30,
            south: 48.840,
            east: 2.36,
            north: 48.8825,
        };
        for page in [letter(true), letter(false)] {
            let e = filled_extent(area, page);
            assert!((shape(e) / frame_shape(page) - 1.0).abs() < 1e-9, "{e:?}");
            assert!(contains(e, area));
            // Grown evenly either side, so the area stays in the middle.
            assert!(((e.west + e.east) - (area.west + area.east)).abs() < 1e-9);
            let mid = |e: Extent| mercator(0.0, e.south)[1] + mercator(0.0, e.north)[1];
            assert!((mid(e) - mid(area)).abs() < 1e-9);
            // The map fills the frame: no blank band either side.
            let mut s = scene();
            s.page = page;
            s.extent = e;
            let (map_box, _, _) = map_placement(&s);
            let frame = map_frame(page);
            for i in 0..4 {
                assert!(
                    (map_box[i] - frame[i]).abs() < 1e-6,
                    "{map_box:?} {frame:?}"
                );
            }
        }
        // On a landscape page the width grows; on a portrait page the height does.
        let wide = filled_extent(area, letter(true));
        assert!(wide.east - wide.west > area.east - area.west);
        assert_eq!((wide.south, wide.north), (area.south, area.north));
        let tall = filled_extent(area, letter(false));
        assert_eq!((tall.west, tall.east), (area.west, area.east));
    }

    #[test]
    fn an_area_with_the_box_s_shape_is_left_as_it_is() {
        let page = letter(true);
        let fixed = fixed_extent(2.33, 48.86, page, 1200).unwrap();
        assert_eq!(filled_extent(fixed, page), fixed);
    }

    #[test]
    fn growth_stops_at_one_world_and_at_the_latitude_limit() {
        // A thin, tall strip on a landscape page would need more than one world's width.
        let strip = Extent {
            west: 10.0,
            south: -80.0,
            east: 10.5,
            north: 80.0,
        };
        let e = filled_extent(strip, letter(true));
        assert!((e.east - e.west - 360.0).abs() < 1e-9);
        assert_eq!((e.south, e.north), (strip.south, strip.north));
        // A wide band next to the latitude limit grows away from the limit.
        let band = Extent {
            west: -60.0,
            south: 84.0,
            east: 60.0,
            north: 85.0,
        };
        let e = filled_extent(band, letter(false));
        assert!(e.north <= MAX_LAT && e.north >= band.north);
        assert!(e.south < band.south);
        assert!((shape(e) / frame_shape(letter(false)) - 1.0).abs() < 1e-6);
        // The whole world on a portrait page is as tall as the map goes, and no taller.
        let world = Extent {
            west: -180.0,
            south: -10.0,
            east: 180.0,
            north: 10.0,
        };
        let e = filled_extent(world, letter(false));
        assert!((e.south + MAX_LAT).abs() < 1e-9 && (e.north - MAX_LAT).abs() < 1e-9);
        assert!(render(&Scene {
            extent: e,
            page: letter(false),
            ..scene()
        })
        .is_ok());
    }

    #[test]
    fn an_area_over_the_antimeridian_grows_on_both_sides_and_keeps_its_photos() {
        // Taveuni, Fiji: the area runs from 179.85 E to 179.85 W (east past 180).
        let area = Extent {
            west: 179.85,
            south: -16.9,
            east: 180.15,
            north: -16.6,
        };
        let e = filled_extent(area, letter(true));
        assert!(e.west < area.west && e.east > 180.15);
        let mut s = scene();
        s.page = letter(true);
        s.extent = e;
        s.photos = vec![
            Marker {
                id: 1,
                lon: 179.9,
                lat: -16.8,
            },
            Marker {
                id: 2,
                lon: -179.9,
                lat: -16.8,
            },
        ];
        let (_, summary) = render(&s).unwrap();
        assert_eq!(summary.photos, 2);
    }

    #[test]
    fn the_bands_hold_their_text_inside_them() {
        // The tallest footer (three credit lines) and both title lines stay out of the map box.
        let mut s = scene();
        s.page = letter(true);
        s.attribution = vec![
            "First credit line for a synthetic test page".into(),
            "Second credit line for a synthetic test page".into(),
            "Third credit line for a synthetic test page".into(),
        ];
        let (pdf, summary) = pdf_text(&s);
        let [_, by, _, bh] = summary.map_box;
        let (_, h) = s.page.size();
        // Text baselines written by the composer: "x y Td" after "BT".
        let ys: Vec<f64> = pdf
            .split("BT")
            .skip(1)
            .filter_map(|t| {
                let td = t.find(" Td")?;
                t[..td].split_whitespace().nth_back(0)?.parse().ok()
            })
            .collect();
        assert!(ys.len() >= 6, "{ys:?}");
        for y in ys {
            let below = y + 8.0 <= by;
            let above = y - 3.0 >= by + bh && y + 12.0 <= h - 18.0;
            assert!(
                below || above,
                "text at {y} meets the map box {by}..{}",
                by + bh
            );
        }
    }

    #[test]
    fn map_imagery_fills_the_map_box_under_everything_else() {
        let mut s = scene();
        s.photos = vec![Marker {
            id: 1,
            lon: 0.0,
            lat: 0.0,
        }];
        s.drawings = vec![line(&[[-0.5, -0.5], [0.5, 0.5]])];
        s.backdrop = Some(Jpeg {
            bytes: vec![0xff, 0xd8, 0xff, 0xd9],
            width: 4,
            height: 3,
        });
        let (pdf, summary) = render(&s).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let [x, y, w, h] = summary.map_box;
        let place = format!(
            "{} 0 0 {} {} {} cm\n/Im0 Do",
            pdf::num_for_test(w),
            pdf::num_for_test(h),
            pdf::num_for_test(x),
            pdf::num_for_test(y)
        );
        let at = text
            .find(&place)
            .expect("the image is placed on the map box");
        // After the map's clip, and before the drawing's line and the photo's marker.
        assert!(text.find("W n").unwrap() < at);
        assert!(at < text.find(" l\n").unwrap());
        assert!(at < text.find(" c\n").unwrap());
        assert_eq!((summary.photos, summary.paths), (1, 1));
        let svg = preview::preview(&pdf).unwrap().svg;
        assert!(svg.contains("<image ") && svg.contains("data:image/jpeg;base64,"));
        // Without imagery the page holds no image at all.
        let (plain, _) = render(&scene()).unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("/XObject"));
    }

    fn google_credit(size: [f64; 2]) -> MapCredit {
        MapCredit {
            name: "Google".into(),
            strip: Jpeg {
                bytes: vec![0xff, 0xd8, 0xff, 0xd9],
                width: 120,
                height: 14,
            },
            size,
        }
    }

    #[test]
    fn a_map_credit_sits_over_the_map_s_bottom_right_on_top_of_everything() {
        let mut s = scene();
        s.photos = vec![Marker {
            id: 1,
            lon: 0.0,
            lat: 0.0,
        }];
        s.backdrop = Some(Jpeg {
            bytes: vec![0xff, 0xd8, 0xff, 0xd9],
            width: 4,
            height: 3,
        });
        s.map_credit = Some(google_credit([67.5, 7.875]));
        let (text, summary) = pdf_text(&s);
        let [x, y, w, _] = summary.map_box;
        let place = format!(
            "{} 0 0 {} {} {} cm\n/Im1 Do",
            pdf::num_for_test(67.5),
            pdf::num_for_test(7.875),
            pdf::num_for_test(x + w - 67.5),
            pdf::num_for_test(y)
        );
        let at = text.find(&place).expect("the credit is in the corner");
        // Over the imagery and the photo's marker, inside the map's clip.
        assert!(text.find("/Im0 Do").unwrap() < at);
        assert!(text.find(" c\n").unwrap() < at);
        let name = text
            .match_indices("(Google) Tj")
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        assert_eq!(name.len(), 2, "shadow and name");
        // Before the clip ends and the map's frame is drawn.
        let frame = at + text[at..].find(" re\nS").unwrap();
        assert!(name.iter().all(|&i| at < i && i < frame));
        // Typed just left of the line, never in the footer.
        let name_x = x + w - 67.5 - MAP_CREDIT_GAP - text_width("Google", MAP_CREDIT_NAME_PT);
        assert!(text.contains(&format!("Tf {} ", pdf::num_for_test(name_x))));
        assert!(s.attribution.iter().all(|a| !a.contains("Google")));
    }

    #[test]
    fn a_map_credit_wider_than_the_map_shrinks_and_puts_the_name_above_it() {
        let mut s = scene();
        let (_, summary) = pdf_text(&s);
        let [x, y, w, _] = summary.map_box;
        s.map_credit = Some(google_credit([w * 2.0, 16.0]));
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.map_box, [x, y, w, summary.map_box[3]]);
        let place = format!(
            "{} 0 0 {} {} {} cm",
            pdf::num_for_test(w),
            pdf::num_for_test(8.0),
            pdf::num_for_test(x),
            pdf::num_for_test(y)
        );
        assert!(text.contains(&place), "made to fit the map's width");
        let above = pdf::num_for_test(y + 8.0 + MAP_CREDIT_GAP);
        assert!(text.contains(&format!(" {above} Td (Google) Tj")));
    }

    #[test]
    fn a_map_credit_wider_than_the_map_keeps_its_one_row_height_or_less() {
        // A long row of lines is made smaller in proportion; it is never made taller than the
        // single line it started as, so it cannot grow down over the map.
        let mut s = scene();
        let (_, summary) = pdf_text(&s);
        let [x, y, w, _] = summary.map_box;
        s.map_credit = Some(google_credit([w * 3.0, 7.875]));
        let (text, _) = pdf_text(&s);
        let place = format!(
            "{} 0 0 {} {} {} cm",
            pdf::num_for_test(w),
            pdf::num_for_test(7.875 / 3.0),
            pdf::num_for_test(x),
            pdf::num_for_test(y)
        );
        assert!(text.contains(&place), "{place}");
    }

    #[test]
    fn a_map_credit_that_cannot_be_printed_is_refused() {
        for size in [[0.0, 7.0], [10.0, f64::NAN], [-1.0, 7.0]] {
            let mut s = scene();
            s.map_credit = Some(google_credit(size));
            assert!(render(&s).unwrap_err().to_string().contains("credit"));
        }
        let mut s = scene();
        let mut c = google_credit([10.0, 7.0]);
        c.name = "地図".into();
        s.map_credit = Some(c);
        assert!(render(&s).is_err());
    }

    #[test]
    fn page_sizes_follow_paper_and_orientation() {
        let mut s = scene();
        s.page = Page {
            paper: Paper::A4,
            landscape: false,
            margin_pt: 20.0,
        };
        assert!(pdf_text(&s).0.contains("/MediaBox [0 0 595.28 841.89]"));
        s.page.paper = Paper::Letter;
        s.page.landscape = true;
        assert!(pdf_text(&s).0.contains("/MediaBox [0 0 792 612]"));
    }

    #[test]
    fn segments_are_cut_at_the_frame() {
        let r = [0.0, 0.0, 10.0, 10.0];
        assert_eq!(
            clip_segment([-5.0, 5.0], [15.0, 5.0], r),
            Some((0.25, 0.75))
        );
        assert_eq!(clip_segment([-5.0, -5.0], [-1.0, 20.0], r), None);
        // In, out and back in again makes two runs; a fully outside polyline makes none.
        let runs = clip_polyline(&[[2.0, 2.0], [20.0, 2.0], [20.0, 8.0], [2.0, 8.0]], r);
        assert_eq!(
            runs,
            vec![vec![[2.0, 2.0], [10.0, 2.0]], vec![[10.0, 8.0], [2.0, 8.0]]]
        );
        assert!(clip_polyline(&[[20.0, 20.0], [30.0, 30.0]], r).is_empty());
    }

    #[test]
    fn rings_are_cut_to_the_frame_for_filling() {
        let r = [0.0, 0.0, 10.0, 10.0];
        let cut = clip_ring(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], r);
        let mut xs: Vec<_> = cut.iter().map(|p| (p[0], p[1])).collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        xs.dedup();
        assert_eq!(xs, vec![(0.0, 0.0), (0.0, 5.0), (5.0, 0.0), (5.0, 5.0)]);
        assert!(clip_ring(&[[20.0, 20.0], [30.0, 20.0], [30.0, 30.0]], r).is_empty());
    }

    #[test]
    fn nothing_outside_the_map_reaches_the_file() {
        let mut s = scene();
        // A line far outside the area and one crossing it: only the crossing part is written.
        s.drawings = vec![
            line(&[[50.0, 50.0], [60.0, 60.0]]),
            line(&[[-3.0, 0.0], [3.0, 0.0]]),
        ];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.paths, 1);
        let [x, y, w, h] = summary.map_box;
        let map = &text[text.find("W n\n").unwrap()..text.find("\nQ\n").unwrap()];
        let moves: Vec<&str> = map
            .lines()
            .filter(|l| l.ends_with(" m") || l.ends_with(" l"))
            .collect();
        assert_eq!(moves.len(), 2);
        for l in moves {
            let n: Vec<f64> = l.split(' ').take(2).map(|v| v.parse().unwrap()).collect();
            assert!(n[0] >= x - 0.01 && n[0] <= x + w + 0.01, "{l}");
            assert!(n[1] >= y - 0.01 && n[1] <= y + h + 0.01, "{l}");
        }
    }

    #[test]
    fn holes_are_filled_with_the_even_odd_rule() {
        let mut s = scene();
        let outer = ring(
            &[[-0.8, -0.8], [0.8, -0.8], [0.8, 0.8], [-0.8, 0.8]],
            Fill::Outer,
        );
        let hole = ring(
            &[[-0.2, -0.2], [0.2, -0.2], [0.2, 0.2], [-0.2, 0.2]],
            Fill::Hole,
        );
        s.drawings = vec![outer, hole, line(&[[0.0, 0.0], [0.5, 0.5]])];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.paths, 3);
        // One even-odd fill holding two closed rings, filled with the tinted colour.
        assert_eq!(text.matches("\nf*\n").count(), 1);
        let fill_at = text.find("0.7 0.85 0.7 rg").unwrap();
        let body = &text[fill_at..text[fill_at..].find("f*").unwrap() + fill_at];
        assert_eq!(body.matches("\nh\n").count(), 2);
    }

    #[test]
    fn photos_are_drawn_once_each_from_the_copy_inside_the_map() {
        let mut s = scene();
        s.extent = Extent {
            west: 170.0,
            south: -10.0,
            east: 190.0,
            north: 10.0,
        };
        s.photos = vec![
            Marker {
                id: 1,
                lon: -175.0,
                lat: 0.0,
            }, // shown at 185 east
            Marker {
                id: 1,
                lon: 185.0,
                lat: 0.0,
            }, // the same photo again
            Marker {
                id: 2,
                lon: 175.0,
                lat: 5.0,
            },
            Marker {
                id: 3,
                lon: 0.0,
                lat: 0.0,
            }, // outside the area
        ];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.photos, 2);
        assert!(text.contains("(2 photos) Tj"));
    }

    #[test]
    fn drawings_crossing_the_antimeridian_use_the_nearest_copy() {
        let mut s = scene();
        s.extent = Extent {
            west: 170.0,
            south: -10.0,
            east: 190.0,
            north: 10.0,
        };
        s.drawings = vec![line(&[[-178.0, 0.0], [-176.0, 0.0]])];
        assert_eq!(pdf_text(&s).1.paths, 1);
    }

    #[test]
    fn the_scale_bar_uses_ground_distance_at_the_middle_latitude() {
        assert_eq!(nice_length(1234.0), (1, 3));
        assert_eq!(nice_length(4.9), (2, 0));
        assert_eq!(nice_length(0.6), (5, -1));
        assert_eq!(nice_length(1000.0), (1, 3));
        assert_eq!(distance_label((2, 3)), "2 km");
        assert_eq!(distance_label((5, 2)), "500 m");
        assert_eq!(distance_label((2, -1)), "0.2 m");
        assert_eq!(distance_label((5, -4)), "0.0005 m");
        assert_eq!(distance_label((1, 5)), "100 km");
        assert_eq!(latitude_note(-0.01), "Scale true at latitude 0.0\u{b0}");
        assert_eq!(latitude_note(37.76), "Scale true at latitude 37.8\u{b0} N");
        // A wide page further north gets a shorter bar for the same width of longitude.
        let mut s = scene();
        s.extent = Extent {
            west: -10.0,
            south: -0.5,
            east: 10.0,
            north: 0.5,
        };
        let equator = render(&s).unwrap().1;
        s.extent = Extent {
            west: -10.0,
            south: 59.5,
            east: 10.0,
            north: 60.5,
        };
        let north = render(&s).unwrap().1;
        assert!(north.scale_bar_m < equator.scale_bar_m);
        // On a tall extent the reference is the latitude at the map's middle, not the mean.
        let v = View::new(
            [0.0, 0.0, 1000.0, 1000.0],
            Extent {
                west: 0.0,
                south: 0.0,
                east: 1.0,
                north: 80.0,
            },
        );
        assert!(v.mid_lat > 50.0 && v.mid_lat < 70.0, "{}", v.mid_lat);
        let v = View::new(
            [0.0, 0.0, 1000.0, 1000.0],
            Extent {
                west: 0.0,
                south: -1.0,
                east: 1.0,
                north: 1.0,
            },
        );
        // One degree of longitude at the equator is about 111.32 km on WGS 84.
        let one_degree = metres_per_point(&v, 0.0) * v.k * 1f64.to_radians();
        assert!((one_degree - 111_319.5).abs() < 1.0, "{one_degree}");
        let at_60 = metres_per_point(&v, 60.0) * v.k * 1f64.to_radians();
        assert!((at_60 - 55_800.0).abs() < 100.0, "{at_60}");
    }

    #[test]
    fn titles_and_attribution_are_printed_and_cut_to_fit() {
        let mut s = scene();
        s.title = "A (very) long title ".repeat(10);
        s.attribution = vec!["Map data: synthetic".into(), "Drawing: synthetic".into()];
        let (text, _) = pdf_text(&s);
        assert!(text.contains(r"A \(very\) long"));
        assert!(text.contains("...) Tj"));
        assert!(text.contains("(Map data: synthetic) Tj"));
        assert!(text.contains("(Drawing: synthetic) Tj"));
    }

    #[test]
    fn output_depends_only_on_the_scene() {
        let mut s = scene();
        s.photos = (0..50)
            .map(|i| Marker {
                id: i,
                lon: i as f64 / 50.0,
                lat: 0.1,
            })
            .collect();
        assert_eq!(render(&s).unwrap().0, render(&s).unwrap().0);
    }

    #[test]
    fn coincident_and_overlapping_markers_stay_solid() {
        let mut s = scene();
        s.photos = vec![
            Marker {
                id: 1,
                lon: 0.0,
                lat: 0.0,
            },
            Marker {
                id: 2,
                lon: 0.0,
                lat: 0.0,
            },
            Marker {
                id: 3,
                lon: 0.0005,
                lat: 0.0,
            },
        ];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.photos, 3);
        // Each circle is painted on its own with the nonzero rule; even-odd would cancel them.
        let map = &text[text.find("W n\n").unwrap()..text.find("\nQ\n").unwrap()];
        assert_eq!(map.lines().filter(|l| *l == "B").count(), 3);
        assert!(!text.contains("B*"));
    }

    #[test]
    fn long_credits_wrap_in_full_beside_the_scale_bar() {
        let mut s = scene();
        let credit = "Drawing: synthetic fixture prepared for this test, shown with permission";
        s.attribution = vec![credit.into()];
        // The narrowest page allowed: A4 portrait with the largest margin.
        s.page = Page {
            paper: Paper::A4,
            landscape: false,
            margin_pt: 595.28 / 4.0,
        };
        let v = View::new([0.0, 0.0, 297.0, 200.0], s.extent);
        let f = footer(&s, &v, 595.28).unwrap();
        assert!(f.credits.len() > 1);
        assert_eq!(f.credits.join(" "), credit);
        let m = s.page.margin_pt;
        let legend_right = m + 10.0 + text_width(&format!("{MAX_PHOTOS} photos"), LEGEND_SIZE);
        let bar_right = m + f.bar_len + 4.0 + text_width(&distance_label(f.bar), LEGEND_SIZE);
        let note_right = m + text_width(&f.note, NOTE_SIZE);
        for line in &f.credits {
            let x = 595.28 - m - text_width(line, CREDIT_SIZE);
            assert!(x >= f.credit_x);
            assert!(x > legend_right && x > bar_right && x > note_right);
        }
        let (text, _) = pdf_text(&s);
        for line in &f.credits {
            assert!(text.contains(&format!("({line}) Tj")), "{line}");
        }
        // A credit that cannot be printed in full is refused, never cut.
        s.attribution = vec!["word ".repeat(60)];
        assert!(render(&s).unwrap_err().to_string().contains("attribution"));
        s.attribution = vec!["Map data: ".to_string() + &"x".repeat(80)];
        assert!(render(&s).unwrap_err().to_string().contains("attribution"));
    }

    #[test]
    fn incomplete_fill_groups_are_refused() {
        let square = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let cases: Vec<(&str, Vec<Path>)> = vec![
            (
                "hole in a filled area",
                vec![
                    ring(&square, Fill::Outer),
                    ring(&[[0.0, 0.0], [0.1, 0.0]], Fill::Hole),
                ],
            ),
            ("without the filled area", vec![ring(&square, Fill::Hole)]),
            (
                "without the filled area",
                vec![
                    ring(&square, Fill::Outer),
                    line(&[[0.0, 0.0], [0.1, 0.1]]),
                    ring(&square, Fill::Hole),
                ],
            ),
            (
                "edge is open",
                vec![Path {
                    closed: false,
                    ..ring(&square, Fill::Outer)
                }],
            ),
            ("no points", vec![line(&[])]),
            ("antimeridian", vec![line(&[[179.0, 0.0], [-179.0, 0.0]])]),
        ];
        for (want, drawings) in cases {
            let mut s = scene();
            s.drawings = drawings;
            let err = render(&s).unwrap_err().to_string();
            assert!(err.contains(want), "{want}: {err}");
        }
    }

    #[test]
    fn only_rings_that_show_are_counted() {
        let mut s = scene();
        // The outer area runs off the map to the east; its hole lies wholly off the map.
        let outer = ring(
            &[[0.0, -0.5], [5.0, -0.5], [5.0, 0.5], [0.0, 0.5]],
            Fill::Outer,
        );
        let hole = ring(
            &[[3.0, -0.2], [4.0, -0.2], [4.0, 0.2], [3.0, 0.2]],
            Fill::Hole,
        );
        s.drawings = vec![outer, hole];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.paths, 1);
        let fill_at = text.find("0.7 0.85 0.7 rg").unwrap();
        let body = &text[fill_at..text[fill_at..].find("f*").unwrap() + fill_at];
        assert_eq!(body.matches("\nh\n").count(), 1);
    }

    #[test]
    fn a_collapsed_area_is_refused_and_tiny_ones_keep_a_positive_scale() {
        let mut s = scene();
        let tiny = f64::from_bits(1);
        s.extent = Extent {
            west: 0.0,
            south: 0.0,
            east: tiny,
            north: tiny,
        };
        assert!(render(&s).unwrap_err().to_string().contains("too small"));
        // About 2 m across: the bar is a fraction of a metre and labelled as such.
        s.extent = Extent {
            west: 0.0,
            south: 0.0,
            east: 0.00002,
            north: 0.00001,
        };
        let (text, summary) = pdf_text(&s);
        assert!(summary.scale_bar_m > 0.0 && summary.scale_bar_m < 1.0);
        assert!(text.contains(" m) Tj") && !text.contains("(0 m) Tj"));
    }

    #[test]
    fn unprintable_credits_are_refused_but_titles_may_be_lossy() {
        let mut s = scene();
        s.title = "東京 site walk".into();
        assert!(pdf_text(&s).0.contains("(?? site walk) Tj"));
        s.attribution = vec!["地図データ".into()];
        assert!(render(&s).unwrap_err().to_string().contains("cannot show"));
    }

    #[test]
    fn a_hole_a_whole_turn_away_still_fills_with_its_outer_ring() {
        let mut s = scene();
        let outer = ring(
            &[[-0.8, -0.8], [0.8, -0.8], [0.8, 0.8], [-0.8, 0.8]],
            Fill::Outer,
        );
        let hole = ring(
            &[[359.8, -0.2], [360.2, -0.2], [360.2, 0.2], [359.8, 0.2]],
            Fill::Hole,
        );
        s.drawings = vec![outer, hole];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.paths, 2);
        let fill_at = text.find("0.7 0.85 0.7 rg").unwrap();
        let body = &text[fill_at..text[fill_at..].find("f*").unwrap() + fill_at];
        assert_eq!(body.matches("\nh\n").count(), 2);
    }

    #[test]
    fn an_edge_that_only_grazes_the_map_is_still_outlined() {
        let mut s = scene();
        // A thin area whose outline runs along inside the map's north edge but whose clipped
        // fill has no area left: the map runs to latitude 1, the area from 1 to 2.
        let outer = ring(
            &[[-0.5, 1.0], [0.5, 1.0], [0.5, 2.0], [-0.5, 2.0]],
            Fill::Outer,
        );
        s.drawings = vec![outer];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.paths, 1);
        assert!(!text.contains("f*"));
    }

    #[test]
    fn a_map_too_thin_for_the_page_is_refused() {
        let mut s = scene();
        // About 1,000 to 1 on a 16x9 in frame leaves the map under a point wide.
        s.extent = Extent {
            west: 0.0,
            south: -10.0,
            east: 0.00001,
            north: 10.0,
        };
        assert!(render(&s).unwrap_err().to_string().contains("too narrow"));
    }

    #[test]
    fn bad_scenes_are_refused_with_a_reason() {
        type Change = Box<dyn Fn(&mut Scene)>;
        let cases: Vec<(&str, Change)> = vec![
            ("margin", Box::new(|s| s.page.margin_pt = -1.0)),
            ("margin", Box::new(|s| s.page.margin_pt = f64::NAN)),
            ("west to east", Box::new(|s| s.extent.east = s.extent.west)),
            ("360", Box::new(|s| s.extent.east = s.extent.west + 361.0)),
            ("south to north", Box::new(|s| s.extent.north = 95.0)),
            (
                "latitude limit",
                Box::new(|s| {
                    s.extent = Extent {
                        west: 0.0,
                        south: 86.0,
                        east: 1.0,
                        north: 89.0,
                    }
                }),
            ),
            (
                "missing coordinate",
                Box::new(|s| s.extent.south = f64::INFINITY),
            ),
            (
                "characters",
                Box::new(|s| s.title = "x".repeat(MAX_TEXT_CHARS + 1)),
            ),
            (
                "attribution",
                Box::new(|s| s.attribution = vec!["a".into(); MAX_ATTRIBUTION_LINES + 1]),
            ),
            (
                "photo",
                Box::new(|s| {
                    s.photos = vec![Marker {
                        id: 1,
                        lon: f64::NAN,
                        lat: 0.0,
                    }]
                }),
            ),
            (
                "drawing point",
                Box::new(|s| s.drawings = vec![line(&[[0.0, 0.0], [0.0, 91.0]])]),
            ),
            (
                "drawing points",
                Box::new(|s| s.drawings = vec![line(&vec![[0.0, 0.0]; MAX_POINTS + 1])]),
            ),
        ];
        for (want, change) in cases {
            let mut s = scene();
            change(&mut s);
            let err = render(&s).unwrap_err().to_string();
            assert!(err.contains(want), "{want}: {err}");
        }
    }

    #[test]
    fn a_fixed_scale_extent_fills_the_map_box_at_that_scale() {
        for (scale, lat, paper, landscape) in [
            (240, 40.7, Paper::Letter, true),
            (1200, -33.9, Paper::Tabloid, false),
            (500, 60.2, Paper::A3, true),
            (1000, 0.0, Paper::A4, false),
        ] {
            let page = Page {
                paper,
                landscape,
                margin_pt: 36.0,
            };
            let e = fixed_extent(-73.9, lat, page, scale).unwrap();
            let (lon, mid) = centre(e);
            assert!((lon - -73.9).abs() < 1e-9 && (mid - lat).abs() < 1e-9);
            let frame = map_frame(page);
            let v = View::new(frame, e);
            for (got, want) in v.map_box.iter().zip(frame) {
                assert!((got - want).abs() < 1e-6, "{scale} {:?}", v.map_box);
            }
            // One page point is `scale` points on the ground at the centre's latitude.
            let want = f64::from(scale) * 0.0254 / 72.0;
            let got = metres_per_point(&v, v.mid_lat);
            assert!((got / want - 1.0).abs() < 1e-9, "{scale}: {got} vs {want}");
        }
        let page = Page {
            paper: Paper::Letter,
            landscape: true,
            margin_pt: 36.0,
        };
        assert!(fixed_extent(0.0, 0.0, page, 250).is_err());
        assert!(fixed_extent(0.0, 86.0, page, 240).is_err());
        assert!(fixed_extent(f64::NAN, 0.0, page, 240).is_err());
    }

    #[test]
    fn scenes_become_one_file_with_a_page_each_in_order() {
        let mut letter = scene();
        letter.page.paper = Paper::Letter;
        letter.title = "First".into();
        let mut key = scene();
        key.title = "Second".into();
        key.outlines = vec![Outline {
            number: 1,
            name: "North".into(),
            extent: Extent {
                west: -0.5,
                south: -0.5,
                east: 0.5,
                north: 0.5,
            },
        }];
        let (pdf, summaries) = render_pages([&letter, &key]).unwrap();
        assert_eq!(summaries.len(), 2);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 2"));
        assert!(text.find("(First)").unwrap() < text.find("(Second)").unwrap());
        let first = preview::preview_page(&pdf, 0).unwrap();
        let second = preview::preview_page(&pdf, 1).unwrap();
        assert_eq!((first.width_pt, first.height_pt), (792.0, 612.0));
        assert_eq!((second.width_pt, second.height_pt), (1224.0, 792.0));
        assert!(second.svg.contains(">1 North<"), "{}", second.svg);
        assert!(!first.svg.contains("North"));
        assert!(preview::preview_page(&pdf, 2).is_err());
        // The one-page file is the same as a one-scene list.
        assert_eq!(
            render(&letter).unwrap().0,
            render_pages([&letter]).unwrap().0
        );
    }

    #[test]
    fn a_file_holds_a_limited_number_of_pages_and_at_least_one() {
        let s = scene();
        assert!(render_pages(std::iter::repeat_n(&s, MAX_PAGES)).is_ok());
        let err = render_pages(std::iter::repeat_n(&s, MAX_PAGES + 1)).unwrap_err();
        assert!(err.to_string().contains("at most"));
        assert!(render_pages(Vec::<Scene>::new()).is_err());
        let mut bad = scene();
        bad.outlines = vec![Outline {
            number: 1,
            name: "x".repeat(MAX_TEXT_CHARS + 1),
            extent: s.extent,
        }];
        assert!(render(&bad).is_err());
    }
}
