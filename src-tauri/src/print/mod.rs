//! Print composer (#103). Turns frozen scenes (an extent, page settings, photo positions and
//! drawing paths, all already chosen) into a vector PDF of one page per scene. It reads no files, opens no
//! network connection and draws no basemap; choosing the scene, the save dialog and the preview
//! come in later steps.
//!
//! The map is drawn north-up in Web Mercator, letterboxed so the whole extent shows and nothing is
//! cropped. Geometry is clipped to the map frame before it is written, so the file holds nothing
//! outside the printed area.

pub mod areas;
mod furniture;
pub mod google;
mod highlights;
pub mod imagery;
mod items;
pub mod job;
pub mod logo;
mod paper;
mod pdf;
mod photopages;
mod pins;
pub mod preview;
pub mod progress;
pub mod publish;
pub mod setview;

use crate::cad::Fill;
pub use highlights::{Frame as HighlightFrame, HighlightStyle, MapSide, MAX_HIGHLIGHTS};
pub use items::{
    Corner, Day, HighlightSpot, Items, LogoSize, Notes, PageItems, Places, Side, Slot,
};
pub use paper::Paper;
pub use pdf::Jpeg;
use pdf::{encodable, fit_text, text_width, Canvas};
pub use photopages::{Entry as PhotoEntry, PhotoPages};
pub use pins::Picture;
use pins::MAX_PINS;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
/// The bands above and below the map, in points: the title and subtitle, and what the page holds
/// with the caption and logos. Kept just tall enough for them, so the map gets the rest of the
/// page (PR 247: the map is the page's centrepiece). The foot holds a line of details over a large
/// logo inside the margin (owner, 2026-12-29: logos keep to the margin). The map's box never
/// depends on what is on the page.
const TITLE_PT: f64 = 30.0;
const FOOTER_PT: f64 = 44.0;
/// WGS 84 semi-major axis and first eccentricity squared, for the scale bar.
const WGS84_A: f64 = 6_378_137.0;
const WGS84_E2: f64 = 0.006_694_379_990_14;
const MARKER_COLOUR: [u8; 3] = [200, 48, 48];
/// A photo's mark: a red disc with a white camera and a white ring round it. The radius is the
/// whole mark's, ring included, which is what the pins' pictures must keep clear.
const MARKER_DISC: f64 = 4.5;
const MARKER_RING: f64 = 1.25;
const MARKER_RADIUS: f64 = MARKER_DISC + MARKER_RING;
const FRAME_GREY: [u8; 3] = [140, 140, 140];
const TEXT_BLACK: [u8; 3] = [0, 0, 0];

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
    /// The bearing the area is turned to about its middle.
    pub bearing: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub title: String,
    pub subtitle: String,
    pub attribution: Vec<String>,
    pub page: Page,
    pub extent: Extent,
    /// The compass direction at the top of the map, in degrees; 0 is north up. The map shows the
    /// extent's rectangle turned to this about its middle.
    pub bearing: f64,
    pub photos: Vec<Marker>,
    pub drawings: Vec<Path>,
    pub outlines: Vec<Outline>,
    /// Map imagery stretched over the whole map box, under everything else (`imagery`). Its
    /// credit is one of the `attribution` lines, or `map_credit`.
    pub backdrop: Option<Jpeg>,
    /// A credit captured as a picture (Google's map, `google`), printed where the `attribution`
    /// lines go: the bottom right of the map.
    pub map_credit: Option<MapCredit>,
    pub items: Items,
}

/// A map credit printed over the bottom-right corner of the map, on top of everything drawn
/// there: a picture of the provider's own credit line, and a name typed beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct MapCredit {
    pub name: String,
    pub strip: Jpeg,
    /// The picture's printed width and height, in points; made smaller to fit the map.
    pub size: [f64; 2],
}

/// Most map pages one file takes: a full sheet set and its key page.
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
    /// Highlighted photos that, placed as well as they could be, still cover a line or other
    /// item. The person can drag them elsewhere.
    pub highlights_covering: usize,
    /// Each highlight's frame, for the window's drag handles.
    pub highlight_frames: Vec<HighlightFrame>,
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
    if !s.bearing.is_finite() || s.bearing.abs() > 360.0 {
        return Err(invalid("the map's turn is not an angle"));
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
        if !finite(&[e.west, e.south, e.east, e.north, o.bearing])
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

/// The north-up box around `e` turned to `bearing` about its middle: the ground a turned page or
/// area can show.
pub(crate) fn turned_extent(e: Extent, bearing: f64) -> Extent {
    if bearing == 0.0 {
        return e;
    }
    let (sw, ne) = (mercator(e.west, e.south), mercator(e.east, e.north));
    let (sin, cos) = bearing.to_radians().sin_cos();
    let (sin, cos) = (sin.abs(), cos.abs());
    let (w, h) = (ne[0] - sw[0], ne[1] - sw[1]);
    let (wide, high) = (w * cos + h * sin, w * sin + h * cos);
    let (x, y) = ((sw[0] + ne[0]) / 2.0, (sw[1] + ne[1]) / 2.0);
    Extent {
        west: (x - wide / 2.0).to_degrees(),
        east: (x + wide / 2.0).to_degrees(),
        south: unmercator(y - high / 2.0),
        north: unmercator(y + high / 2.0),
    }
}

/// The north-up picture a page's imagery must cover: its box on the page before turning, in
/// points, and its corners on the unit-sphere Web Mercator (south-west, north-east). For a page
/// that is north up this is the map's own box; for a turned one, the upright box round it.
pub(crate) fn map_placement(scene: &Scene) -> ([f64; 4], [f64; 2], [f64; 2]) {
    let e = scene.extent;
    let v = View::new(map_frame(scene.page), e, scene.bearing);
    let (sw, ne) = (mercator(e.west, e.south), mercator(e.east, e.north));
    let [sin, cos] = v.turn.map(f64::abs);
    let [x, y, w, h] = v.map_box;
    let (wide, high) = (w * cos + h * sin, w * sin + h * cos);
    let around = [x - (wide - w) / 2.0, y - (high - h) / 2.0, wide, high];
    let mid = [(sw[0] + ne[0]) / 2.0, (sw[1] + ne[1]) / 2.0];
    let half = [wide / v.k / 2.0, high / v.k / 2.0];
    (
        around,
        [mid[0] - half[0], mid[1] - half[1]],
        [mid[0] + half[0], mid[1] + half[1]],
    )
}

/// Width the title and subtitle may use on a page.
pub(crate) fn subtitle_room(page: Page) -> f64 {
    page.size().0 - 2.0 * page.margin_pt
}

/// The box the map uses on a page: the room inside the margins, below the title and above the
/// footer, rounded down to whole eighths of an inch, or whole millimetres on metric paper (owner
/// rule, 2026-12-27), and centred in that room.
fn map_frame(page: Page) -> [f64; 4] {
    let (w, h) = page.size();
    let m = page.margin_pt;
    let step = if page.paper.metric() {
        72.0 / 25.4
    } else {
        9.0
    };
    let clean = |room: f64| (room / step + 1e-6).floor() * step;
    let (aw, ah) = (w - 2.0 * m, h - 2.0 * m - TITLE_PT - FOOTER_PT);
    let (fw, fh) = (clean(aw), clean(ah));
    [m + (aw - fw) / 2.0, m + FOOTER_PT + (ah - fh) / 2.0, fw, fh]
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
/// comes back as it was, as does one within rounding of that shape (drawn on screen to it).
pub fn filled_extent(e: Extent, page: Page) -> Extent {
    let [_, _, fw, fh] = map_frame(page);
    let (lo, hi) = (mercator(e.west, e.south), mercator(e.east, e.north));
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(fw > 0.0 && fh > 0.0 && w > 0.0 && h > 0.0) || !finite(&[w, h]) {
        return e;
    }
    if ((w / h) / (fw / fh) - 1.0).abs() < 5e-4 {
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
    /// The latitudes of the map's bottom and top, before any turn.
    south: f64,
    north: f64,
    /// The sine and cosine of the bearing.
    turn: [f64; 2],
}

impl View {
    fn new(frame: [f64; 4], e: Extent, bearing: f64) -> View {
        let lo = mercator(e.west, e.south);
        let hi = mercator(e.east, e.north);
        let (map_box, k) = fit(frame, hi[0] - lo[0], hi[1] - lo[1]);
        let (sin, cos) = bearing.to_radians().sin_cos();
        View {
            turn: [sin, cos],
            origin: lo,
            k,
            map_box,
            centre_lon: (e.west + e.east) / 2.0,
            mid_lat: unmercator((lo[1] + hi[1]) / 2.0),
            south: unmercator(lo[1]),
            north: unmercator(hi[1]),
        }
    }
    fn page(&self, lon: f64, lat: f64) -> [f64; 2] {
        self.turned(self.north_up(lon, lat))
    }
    /// Where the place would be on the page were it north up.
    fn north_up(&self, lon: f64, lat: f64) -> [f64; 2] {
        let [x, y] = mercator(lon, lat);
        [
            self.map_box[0] + (x - self.origin[0]) * self.k,
            self.map_box[1] + (y - self.origin[1]) * self.k,
        ]
    }
    /// A point of the north-up drawing as the turned map shows it: turned counterclockwise by
    /// the bearing about the middle of the map, which brings that compass direction to the top.
    fn turned(&self, p: [f64; 2]) -> [f64; 2] {
        let [sin, cos] = self.turn;
        let [x, y, w, h] = self.map_box;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (dx, dy) = (p[0] - cx, p[1] - cy);
        [cx + dx * cos - dy * sin, cy + dx * sin + dy * cos]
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

/// Every drawn line of the drawings as page segments: outlines and the edges of filled areas.
fn drawing_segments(v: &View, drawings: &[Path]) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = Vec::new();
    for path in drawings {
        let shift = v.wrap(centre_lon(path));
        let mut pts: Vec<[f64; 2]> = path
            .points
            .iter()
            .map(|p| v.page(p[0] + shift, p[1]))
            .collect();
        if path.closed && pts.len() > 2 {
            pts.push(pts[0]);
        }
        out.extend(pts.windows(2).map(|w| (w[0], w[1])));
    }
    out
}

/// Where the page's highlighted photos go. Each is placed, by hand where the person dragged it,
/// else clear of the drawings' lines and the page's furniture, else where it covers least. The
/// photos are taken in the order of their spots along the side the cards stand on, so their lines
/// to the cards do not cross one another.
fn place_highlights(
    scene: &Scene,
    v: &View,
    layout: &furniture::Layout,
    north: [f64; 2],
    shown: &[i64],
    points: &[[f64; 2]],
) -> Vec<highlights::Placed> {
    let items = &scene.items;
    if items.highlight_style == HighlightStyle::Off || items.plain_dots {
        return Vec::new();
    }
    let [bx, by, bw, bh] = v.map_box;
    let mut wants: Vec<highlights::Want> = shown
        .iter()
        .copied()
        .zip(points.iter().copied())
        .filter(|(id, _)| items.highlights.contains(id))
        .map(|(id, tip)| {
            let own = items.highlight_spots.iter().find(|s| s.id == id);
            highlights::Want {
                id,
                tip,
                style: own
                    .and_then(|s| s.style)
                    .filter(|s| *s != HighlightStyle::Off)
                    .unwrap_or(items.highlight_style),
                at: own.and_then(|s| s.at).map(|a| {
                    [
                        bx + a[0].clamp(0.0, 1.0) * bw,
                        by + (1.0 - a[1].clamp(0.0, 1.0)) * bh,
                    ]
                }),
            }
        })
        .collect();
    let axis = usize::from(matches!(
        items.highlight_side,
        MapSide::Left | MapSide::Right
    ));
    wants.sort_by(|a, b| a.tip[axis].total_cmp(&b.tip[axis]));
    let mut obstacles = highlights::Obstacles {
        rects: layout.taken(),
        segments: Vec::new(),
    };
    let r = furniture::NORTH_R;
    obstacles.rects.push(furniture::Rect {
        x: north[0] - r,
        y: north[1] - r,
        w: 2.0 * r,
        h: 2.0 * r,
    });
    if items.keep_clear {
        obstacles.segments = drawing_segments(v, &scene.drawings);
    }
    highlights::place(
        items.highlight_side,
        v.map_box,
        &wants,
        pins::side(items.pin_size),
        &obstacles,
    )
}

/// Where each photo's marker goes on the page: one per photo id, on the copy of the world that
/// puts it inside the map.
fn marker_points(v: &View, photos: &[Marker]) -> Vec<(i64, [f64; 2])> {
    let mut seen = std::collections::HashSet::new();
    let mut points = Vec::new();
    for p in photos {
        let at = v.page(p.lon + v.wrap(p.lon), p.lat);
        if v.inside(at) && seen.insert(p.id) {
            points.push((p.id, at));
        }
    }
    points
}

/// One photo's mark at `at`. The camera keeps a clear gap to the disc's edge at every corner.
fn draw_marker(c: &mut Canvas, at: [f64; 2]) {
    let [x, y] = at;
    let r = MARKER_DISC;
    c.fill_rgb([255, 255, 255]);
    c.circle(at, MARKER_RADIUS);
    c.fill_nonzero(false);
    c.fill_rgb(MARKER_COLOUR);
    c.circle(at, r);
    c.fill_nonzero(false);
    // The body, the bump on top, then the lens cut back to the disc's colour.
    let (w, h) = (1.1 * r, 0.72 * r);
    let cy = y + 0.05 * r;
    c.fill_rgb([255, 255, 255]);
    c.rect(x - w / 2.0, cy - h / 2.0, w, h);
    c.fill_nonzero(false);
    c.rect(x - 0.22 * w, cy + h / 2.0, 0.32 * w, 0.2 * r);
    c.fill_nonzero(false);
    c.fill_rgb(MARKER_COLOUR);
    c.circle([x, cy], 0.22 * r);
    c.fill_nonzero(false);
}

/// Marks drawn later cover the ones before, so overlapping marks stay whole discs.
fn draw_markers(c: &mut Canvas, points: &[[f64; 2]]) {
    for at in points {
        draw_marker(c, *at);
    }
}

/// Ground metres per page point along latitude `lat`. Web Mercator stretches east-west distance
/// by latitude, so this holds at that latitude only; the page says which.
fn metres_per_point(v: &View, lat: f64) -> f64 {
    let phi = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let n = WGS84_A / (1.0 - WGS84_E2 * phi.sin().powi(2)).sqrt();
    n * phi.cos() / v.k
}

/// Whether one written scale holds over the whole map: the ground a point stands for differs
/// by under 1% between its bottom and top.
fn scale_holds(v: &View) -> bool {
    let across = |lat| metres_per_point(v, lat);
    ((across(v.south) - across(v.north)) / across(v.mid_lat)).abs() < 0.01
}

/// The metric sheet scale, 1:n, that the map is at, if any.
fn metric_scale(mpp: f64) -> Option<u32> {
    let ratio = mpp / (0.0254 / 72.0);
    [500, 1000]
        .into_iter()
        .find(|&n| (ratio / f64::from(n) - 1.0).abs() < 0.005)
}

/// Whether `feet` to the inch is a round number a survey drawing would state, to within the
/// rounding error of the arithmetic.
fn is_round_scale(feet: f64) -> bool {
    let unit = 10f64.powi(feet.log10().floor() as i32 - 1);
    [
        10.0, 12.5, 15.0, 17.5, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 60.0, 70.0, 75.0, 80.0,
        90.0, 100.0,
    ]
    .into_iter()
    // 12.5 and 17.5 serve only as 125, 175 and up, never as a fraction of a foot.
    .filter(|m: &f64| m.fract() == 0.0 || unit >= 10.0)
    .any(|m| (m * unit / feet - 1.0).abs() < 1e-4)
}

/// The longest 1, 2, 2.5 or 5 times a power of ten that is at most `max` metres, as whole digits
/// and a power, so its label is written exactly.
fn nice_length(max: f64) -> (u32, i32) {
    let exp = max.log10().floor() as i32;
    // At a round scale a round length fills the room exactly, give or take rounding error.
    let reach = 1.0 + 1e-6;
    let fits = |m: u32| f64::from(m) * 10f64.powi(exp) <= max * reach;
    if !fits(5) && max * reach >= 25.0 * 10f64.powi(exp - 1) {
        return (25, exp - 1);
    }
    let mult = [5, 2, 1].into_iter().find(|&m| fits(m)).unwrap_or(1);
    (mult, exp)
}

fn metres(len: (u32, i32)) -> f64 {
    f64::from(len.0) * 10f64.powi(len.1)
}

/// `n` times ten to the `exp`, written from its digits, so a positive figure never shows as
/// zero, with commas between thousands.
fn figure(n: u32, exp: i32) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut digits = n.to_string();
    let mut places = 0;
    if exp >= 0 {
        digits.push_str(&"0".repeat(exp.unsigned_abs() as usize));
    } else {
        places = exp.unsigned_abs() as usize;
        if digits.len() <= places {
            digits = format!("{}{digits}", "0".repeat(places + 1 - digits.len()));
        }
    }
    let (whole, part) = digits.split_at(digits.len() - places);
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    let part = part.trim_end_matches('0');
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    out
}

/// Feet to the inch, to three figures or the nearest whole foot, whichever is finer, so the
/// written scale is within half a percent of the bar.
fn feet(v: f64) -> String {
    let exp: i32 = match v {
        v if v >= 99.95 => 0,
        v if v >= 9.995 => -1,
        v if v >= 0.9995 => -2,
        _ => -3,
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (v * 10f64.powi(-exp)).round() as u32;
    figure(n, exp)
}

/// The scale written under the bar, which every scale bar carries (owner, 2026-12-29): the map's
/// true value, so a round number where the map is at a round scale. The map is never resized to
/// reach one (owner rule, 2026-12-27). Where the scale varies 1% or more over the map, it names the
/// latitude it holds at.
fn written_scale(v: &View, mpp: f64, metric: Option<u32>, unit: f64) -> String {
    let feet_per_inch = mpp * 72.0 / FOOT_M;
    let value = if metric.is_some() {
        let ratio = mpp / (0.0254 / 72.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = ratio.round() as u32;
        format!("1:{}", figure(n, 0))
    } else if is_round_scale(feet_per_inch) {
        format!("1\" = {}'", feet(feet_per_inch))
    } else if unit == MILE_M {
        format!("1\" = {} MI", feet(feet_per_inch * FOOT_M / MILE_M))
    } else {
        format!("1\" = {}'", feet(feet_per_inch))
    };
    if scale_holds(v) {
        format!("SCALE: {value}")
    } else {
        format!("SCALE: {value} {}", latitude_note(v.mid_lat))
    }
}

fn latitude_note(lat: f64) -> String {
    let rounded = (lat * 10.0).round() / 10.0;
    let hemisphere = match rounded {
        r if r > 0.0 => " N",
        r if r < 0.0 => " S",
        _ => "",
    };
    format!("AT LATITUDE {:.1}\u{b0}{hemisphere}", rounded.abs())
}

/// The size of the lines under the map.
const LEGEND_SIZE: f64 = 8.0;

const FOOT_M: f64 = 0.3048;
const MILE_M: f64 = 1609.344;
/// The divisions of a 1, 2 or 5 long bar, in hundredths of it, as survey drawings cut them.
fn divisions(mult: u32) -> [u32; 5] {
    match mult {
        1 => [0, 10, 20, 50, 100],
        2 => [0, 10, 25, 50, 100],
        _ => [0, 10, 20, 40, 100],
    }
}

/// The graphic scale, measured before anything is drawn.
struct Bar {
    /// The bar's length on the ground, in metres.
    ground: f64,
    points: f64,
    ticks: Vec<(f64, String)>,
    caption: String,
}

impl Bar {
    fn new(scene: &Scene, v: &View) -> Bar {
        let usable = scene.page.size().0 - 2.0 * scene.page.margin_pt;
        let mpp = metres_per_point(v, v.mid_lat);
        // A very tall area makes a map far narrower than the page; the bar has to fit on the map.
        let map_w = v.map_box[2];
        let room = (map_w - 60.0).max(map_w * 0.2);
        let max = 144f64.min(usable * 0.3).min(room) * mpp;
        // A sheet at a metric scale is read in metres; anything else in feet, as North American
        // survey drawings are (owner rule, 2026-12-27), and in miles from a mile up.
        let metric = metric_scale(mpp);
        let (unit, suffix) = match metric {
            Some(_) => (1.0, " m"),
            None if max >= MILE_M => (MILE_M, " MI"),
            None => (FOOT_M, " FT"),
        };
        let (mult, exp) = nice_length(max / unit);
        let ticks = divisions(mult)
            .into_iter()
            .map(|d| {
                let mut label = figure(d * mult, exp - 2);
                if d == 100 {
                    label.push_str(suffix);
                }
                (f64::from(d) / 100.0, label)
            })
            .collect();
        let ground = metres((mult, exp)) * unit;
        let caption = written_scale(v, mpp, metric, unit);
        Bar {
            ground,
            points: ground / mpp,
            ticks,
            caption,
        }
    }

    fn scale(&self) -> furniture::Scale<'_> {
        furniture::Scale {
            bar_len: self.points,
            ticks: &self.ticks,
            caption: &self.caption,
        }
    }
}

/// Places the credits and the scale bar on the map, or refuses when the credits cannot all be
/// printed in full.
fn place(scene: &Scene, v: &View, bar: &Bar) -> Result<furniture::Layout, PrintError> {
    let mut layout = furniture::layout(
        v.map_box,
        &scene.attribution,
        scene.map_credit.as_ref(),
        &bar.scale(),
    )?;
    let width = furniture::caption_width(v.map_box);
    let lines = scene
        .items
        .notes_lines(width)
        .ok_or_else(|| invalid("the notes do not fit on this page; shorten them"))?;
    if let (Some(notes), Some(lines)) = (&scene.items.notes, lines) {
        layout.place_caption(v.map_box, notes.corner, lines)?;
    }
    // Checked here too, so a page that cannot take them is refused before any download.
    let shown: Vec<i64> = marker_points(v, &scene.photos)
        .into_iter()
        .map(|p| p.0)
        .collect();
    around(scene, under(scene, v), &shown)?;
    Ok(layout)
}

/// Space between two logos, and between anything else that shares a row.
const APART: f64 = 8.0;
/// Space between the map and what is under it, and the height of a row of details.
const UNDER: f64 = 2.0;
const ROW: f64 = 10.0;
/// The least width the title, and the caption, are given.
const MIN_TITLE_W: f64 = 72.0;
const MIN_CAPTION_W: f64 = 72.0;
/// Clear space over a logo and beside its caption (owner, 2026-12-30).
const LOGO_PAD: f64 = 6.0;

/// The details of one place as drawn, from the left of the map's box.
#[derive(Default)]
struct Footer {
    /// Where the legend dot's space starts, and its row, when the photo count is here.
    dot: Option<(f64, usize)>,
    /// Each line's offset, row and text.
    lines: Vec<(f64, usize, String)>,
}

/// Everything around the map but the title: where each detail, logo and caption line goes.
struct Around {
    /// Under the map.
    foot: Footer,
    /// Above it, beside the title.
    head: Footer,
    /// Each logo and its box on the page.
    logos: Vec<(Jpeg, [f64; 4])>,
    /// Each caption line's left end, baseline and text.
    caption: Vec<(f64, f64, String)>,
    /// How wide the title and subtitle may be.
    title_w: f64,
}

/// The logos of one corner and their sizes, each at most `height` tall and `room` wide together,
/// and how wide they are together. A logo keeps its shape however it is limited.
fn corner_logos<'a>(
    logos: &[&'a Jpeg],
    height: f64,
    room: f64,
) -> (Vec<(&'a Jpeg, [f64; 2])>, f64) {
    let sizes: Vec<[f64; 2]> = logos
        .iter()
        .map(|l| {
            let shape = f64::from(l.width.max(1)) / f64::from(l.height.max(1));
            let width = height * shape;
            [width, width / shape]
        })
        .collect();
    let gaps = APART * logos.len().saturating_sub(1) as f64;
    let wide: f64 = sizes.iter().map(|s| s[0]).sum();
    let fit = (((room - gaps).max(0.0)) / wide.max(1e-9)).min(1.0);
    let total = if logos.is_empty() {
        0.0
    } else {
        wide * fit + gaps
    };
    let sized = logos
        .iter()
        .zip(sizes)
        .map(|(&l, [w, h])| (l, [w * fit, h * fit]))
        .collect();
    (sized, total)
}

/// Fits the details of three places (left, centre, right) into `width` points, as many lines each
/// as `taken` has rows. The page is refused rather than leave out, cut or overprint anything the person asked
/// for.
fn detail_lines(
    parts: &[(Slot, String)],
    slots: [Option<Slot>; 3],
    legend: Option<Slot>,
    width: f64,
    taken: &mut [Vec<(f64, f64)>],
) -> Result<[Footer; 3], PrintError> {
    let refused = || {
        invalid(
            "the details around the map do not fit on this page; move or turn some off, \
             or use a wider paper",
        )
    };
    let mut out: [Footer; 3] = Default::default();
    for (column, slot) in slots.into_iter().enumerate() {
        // The count comes first in the parts, and its place carries the legend dot.
        let Some(slot) = slot else {
            continue;
        };
        let indent = if legend == Some(slot) { 13.0 } else { 0.0 };
        let room = width - indent;
        let mut lines: Vec<String> = Vec::new();
        for (_, part) in parts.iter().filter(|p| p.0 == slot) {
            match lines.last_mut() {
                Some(line)
                    if text_width(&format!("{line}   \u{b7}   {part}"), LEGEND_SIZE) <= room =>
                {
                    line.push_str("   \u{b7}   ");
                    line.push_str(part);
                }
                _ => lines.push(part.clone()),
            }
        }
        if lines.is_empty() {
            continue;
        }
        let widest = lines
            .iter()
            .map(|l| text_width(l, LEGEND_SIZE))
            .fold(0.0, f64::max);
        if lines.len() > taken.len() || widest > room {
            return Err(refused());
        }
        for (row, line) in lines.into_iter().enumerate() {
            let w = text_width(&line, LEGEND_SIZE);
            let start = match column {
                0 => 0.0,
                1 => (width - w - indent) / 2.0,
                _ => width - w - indent,
            };
            let end = start + indent + w;
            if taken[row]
                .iter()
                .any(|&(a, b)| start < b + APART && a < end + APART)
            {
                return Err(refused());
            }
            taken[row].push((start, end));
            if indent > 0.0 && row == 0 {
                out[column].dot = Some((start, row));
            }
            out[column].lines.push((start + indent, row, line));
        }
    }
    Ok(out)
}

fn joined(parts: [Footer; 3]) -> Footer {
    let mut all = Footer::default();
    for p in parts {
        all.dot = all.dot.or(p.dot);
        all.lines.extend(p.lines);
    }
    all
}

/// The box what goes around the map is laid out against: as wide as the page's map box, from the
/// foot of the map as drawn, which is higher where the area does not fill the box.
fn under(scene: &Scene, v: &View) -> [f64; 4] {
    let [x, _, w, _] = map_frame(scene.page);
    [x, v.map_box[1], w, v.map_box[3]]
}

/// Lays out what goes around the map. Under it, each corner holds its details first and its logos
/// directly below them, or directly under the map where it has none, all inside the margins and
/// flush with the map's sides; the caption takes the room between the two corners.
fn around(scene: &Scene, map: [f64; 4], shown: &[i64]) -> Result<Around, PrintError> {
    let [mx, my, mw, _] = map;
    let m = scene.page.margin_pt;
    let parts = scene.items.footer_parts(shown);
    let legend = (!scene.items.hide_count)
        .then(|| parts.first().map(|p| p.0))
        .flatten();

    let refused = || {
        invalid(
            "the details, caption and logos do not all fit on this page; move or turn some off, \
             shorten the caption or use a wider paper",
        )
    };

    // Above the map, beside the title: three rows. The title has the left.
    let mut taken: [Vec<(f64, f64)>; 3] = Default::default();
    let head = joined(detail_lines(
        &parts,
        [None, Some(Slot::TopCentre), Some(Slot::TopRight)],
        legend,
        mw,
        &mut taken,
    )?);
    let head_start = head
        .lines
        .iter()
        .map(|l| l.0)
        .chain(head.dot.map(|d| d.0))
        .fold(f64::INFINITY, f64::min);
    let title_w = (head_start - APART).min(mw);
    if title_w < MIN_TITLE_W && !(scene.title.is_empty() && scene.subtitle.is_empty()) {
        return Err(refused());
    }

    // Under the map, down to the margin: two rows of details at most.
    let mut taken: [Vec<(f64, f64)>; 2] = Default::default();
    let columns = detail_lines(
        &parts,
        [Some(Slot::Left), Some(Slot::Centre), Some(Slot::Right)],
        legend,
        mw,
        &mut taken,
    )?;
    let top = my - UNDER;
    let rows = |f: &Footer| f.lines.iter().map(|l| l.1 + 1).max().unwrap_or(0);
    let mut logos: Vec<(Jpeg, [f64; 4])> = Vec::new();
    // Each corner's logos: how wide together, and how high they reach.
    let mut corners = [(0.0, f64::NEG_INFINITY); 2];
    for (k, side) in [Side::Left, Side::Right].into_iter().enumerate() {
        let here: Vec<&Jpeg> = scene
            .items
            .logos
            .iter()
            .filter(|l| l.0 == side)
            .map(|l| &l.1)
            .collect();
        if here.is_empty() {
            continue;
        }
        let logo_top = top - rows(&columns[2 * k]) as f64 * ROW - LOGO_PAD;
        let height = scene.items.logo_size.height().min(logo_top - m);
        let (sized, total) = corner_logos(&here, height, mw / 2.0 - APART);
        // Logos stand on the margin line, bottom justified (owner, 2026-12-31).
        let tallest = sized.iter().map(|s| s.1[1]).fold(0.0, f64::max);
        corners[k] = (total, m + tallest);
        let mut x = if side == Side::Left {
            mx
        } else {
            mx + mw - total
        };
        for (logo, [width, height]) in sized {
            logos.push((logo.clone(), [x, m, width, height]));
            x += width + APART;
        }
    }
    // A centred line never runs through a logo that stands directly under the map.
    for &(x, row, ref line) in &columns[1].lines {
        let below = top - (row + 1) as f64 * ROW;
        let end = x + text_width(line, LEGEND_SIZE);
        let [(left, left_top), (right, right_top)] = corners;
        if (left > 0.0 && left_top > below && x < left + APART)
            || (right > 0.0 && right_top > below && end > mw - right - APART)
        {
            return Err(refused());
        }
    }

    let mut caption = Vec::new();
    if let Some(text) = &scene.items.caption {
        // The room between what the two corners hold; the text starts at its left (owner,
        // 2026-12-30: long text is never centred).
        let beside = |logos: f64| if logos > 0.0 { logos + LOGO_PAD } else { 0.0 };
        let left = columns[0]
            .lines
            .iter()
            .map(|l| l.0 + text_width(&l.2, LEGEND_SIZE))
            .fold(beside(corners[0].0), f64::max);
        let right = columns[2]
            .lines
            .iter()
            .map(|l| l.0)
            .fold(mw - beside(corners[1].0), f64::min);
        let left = if left > 0.0 { left + APART } else { 0.0 };
        let right = if right < mw { right - APART } else { mw };
        let width = right - left;
        let cap_top = top - rows(&columns[1]) as f64 * ROW;
        let lines = (width >= MIN_CAPTION_W)
            .then(|| items::lines_of(text, width))
            .flatten()
            .filter(|l| l.len() as f64 * ROW <= cap_top - m + 1e-6)
            .ok_or_else(refused)?;
        for (i, line) in lines.into_iter().enumerate() {
            caption.push((mx + left, cap_top - (i + 1) as f64 * ROW + 2.5, line));
        }
    }

    Ok(Around {
        foot: joined(columns),
        head,
        logos,
        caption,
        title_w: title_w.max(0.0),
    })
}

/// Draws the details of one band; `baseline` is that of its first row.
fn draw_details(c: &mut Canvas, details: &Footer, left: f64, baseline: f64) {
    if let Some((dot, row)) = details.dot {
        draw_marker(
            c,
            [
                left + dot + MARKER_RADIUS,
                baseline - ROW * row as f64 + 3.0,
            ],
        );
    }
    c.fill_rgb(TEXT_BLACK);
    for (x, row, line) in &details.lines {
        c.text(left + x, baseline - ROW * *row as f64, LEGEND_SIZE, line);
    }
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
    render_pages_and(scenes, None)
}

/// As `render_pages`, with the photo pages after the maps.
pub fn render_pages_and<I>(
    scenes: I,
    photo_pages: Option<&PhotoPages>,
) -> Result<(Vec<u8>, Vec<Summary>), PrintError>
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
        let scene = std::borrow::Borrow::borrow(&scene);
        let (size, canvas, summary) = compose(scene)?;
        bytes = bytes.saturating_add(canvas.byte_len());
        if bytes > MAX_DOCUMENT_BYTES {
            return Err(invalid(
                "the pages hold too much drawing detail to save in one file; print fewer areas \
                 hide some drawings or layers, or switch Photo pins off",
            ));
        }
        pages.push((size, canvas));
        summaries.push(summary);
    }
    if pages.is_empty() {
        return Err(invalid("there is no page to make"));
    }
    for (size, canvas, summary) in photo_pages.map(PhotoPages::compose).unwrap_or_default() {
        if pages.len() == MAX_PAGES {
            return Err(invalid(format!(
                "a file can hold at most {MAX_PAGES} pages, photo pages included"
            )));
        }
        bytes = bytes.saturating_add(canvas.byte_len());
        if bytes > MAX_DOCUMENT_BYTES {
            return Err(invalid("the photo pages hold too much to save in one file"));
        }
        pages.push((size, canvas));
        summaries.push(summary);
    }
    Ok((pdf::document_pages(&pages), summaries))
}

/// One page's size, drawing and summary.
/// Runs the checks `compose` makes before it draws anything: the text, the scale and the room
/// for every credit. Lets a caller refuse a page before it downloads imagery for it.
pub fn check_layout(scene: &Scene) -> Result<(), PrintError> {
    validate(scene)?;
    let v = View::new(map_frame(scene.page), scene.extent, scene.bearing);
    if !finite(&v.map_box) || !v.k.is_finite() || v.k <= 0.0 {
        return Err(invalid("the area cannot be scaled onto this page"));
    }
    if v.map_box[2] < 1.0 || v.map_box[3] < 1.0 {
        return Err(invalid("the area is too narrow to show on this page"));
    }
    place(scene, &v, &Bar::new(scene, &v)).map(|_| ())
}

/// The ids of the photos whose pictures the scene's pins show.
pub(crate) fn pin_ids(
    scene: &Scene,
    photos: &[Marker],
    pictures: &HashMap<i64, Picture>,
) -> Vec<i64> {
    let v = View::new(map_frame(scene.page), scene.extent, scene.bearing);
    let side = pins::side(scene.items.pin_size);
    let laid = pins::lay(&marker_points(&v, photos), pictures, side);
    laid.into_iter().map(|p| p.id).collect()
}

/// The ids of those of `photos` that show on the scene's map, once each, by the test that draws
/// their dots.
pub(crate) fn ids_on_page(scene: &Scene, photos: &[Marker]) -> Vec<i64> {
    let v = View::new(map_frame(scene.page), scene.extent, scene.bearing);
    marker_points(&v, photos).into_iter().map(|p| p.0).collect()
}

type Composed = ((f64, f64), Canvas, Summary);

/// One page.
fn compose(scene: &Scene) -> Result<Composed, PrintError> {
    validate(scene)?;
    let (w, h) = scene.page.size();
    let m = scene.page.margin_pt;
    let v = View::new(map_frame(scene.page), scene.extent, scene.bearing);
    if !finite(&v.map_box) || !v.k.is_finite() || v.k <= 0.0 {
        return Err(invalid("the area cannot be scaled onto this page"));
    }
    // The writer rounds to 0.01 pt; a map narrower than a point would draw as a line or nothing.
    if v.map_box[2] < 1.0 || v.map_box[3] < 1.0 {
        return Err(invalid("the area is too narrow to show on this page"));
    }
    let bar = Bar::new(scene, &v);
    let layout = place(scene, &v, &bar)?;
    let mut c = Canvas::default();

    let [bx, by, bw, bh] = v.map_box;
    c.save();
    c.rect(bx, by, bw, bh);
    c.clip();
    if let Some(image) = &scene.backdrop {
        if scene.bearing == 0.0 {
            c.image(image.clone(), bx, by, bw, bh);
        } else {
            let ([x, y, w, h], _, _) = map_placement(scene);
            c.image_turned(
                image.clone(),
                [x + w / 2.0, y + h / 2.0],
                [w, h],
                scene.bearing,
            );
        }
    }
    let paths = draw_drawings(&mut c, &v, &scene.drawings);
    let (shown, points): (Vec<i64>, Vec<[f64; 2]>) =
        marker_points(&v, &scene.photos).into_iter().unzip();
    let photos = points.len();
    let north = furniture::north_spot(v.map_box, &layout, &points);
    // Highlights go first, so the other photos are laid out without them.
    let highlighted = place_highlights(scene, &v, &layout, north, &shown, &points);
    // The page that shows where the sheets are keeps plain dots.
    let pictures = scene
        .items
        .pictures
        .as_ref()
        .filter(|_| !scene.items.plain_dots);
    // Dots lie under the pins (owner, 2026-12-30: "Red dots should NOT appear on top of pins");
    // each pin's own spot is marked again where no pin's picture is over it.
    draw_markers(&mut c, &points);
    if let Some(numbers) = scene
        .items
        .numbers
        .as_ref()
        .filter(|_| !scene.items.plain_dots)
    {
        let dots: Vec<(i64, [f64; 2])> = shown
            .iter()
            .copied()
            .zip(points.clone())
            .filter(|(id, _)| !highlighted.iter().any(|p| p.id == *id))
            .collect();
        let unit = photopages::unit(scene.items.pin_size);
        let laid = photopages::lay(&dots, unit);
        photopages::draw(&mut c, v.map_box, &laid, numbers, unit);
    } else if let Some(pictures) = pictures {
        let dots: Vec<(i64, [f64; 2])> = shown
            .iter()
            .copied()
            .zip(points.clone())
            .filter(|(id, _)| !highlighted.iter().any(|p| p.id == *id))
            .collect();
        let side = pins::side(scene.items.pin_size);
        let laid = pins::lay(&dots, pictures, side);
        pins::draw(&mut c, v.map_box, &laid, pictures, side);
        draw_markers(
            &mut c,
            &pins::clear_tips(v.map_box, &laid, side, MARKER_RADIUS),
        );
    }
    if !highlighted.is_empty() {
        let none = HashMap::new();
        highlights::draw(
            &mut c,
            &highlighted,
            scene.items.highlight_pictures.as_deref().unwrap_or(&none),
            scene.items.numbers.as_deref(),
        );
    }
    draw_outlines(&mut c, &v, &scene.outlines);
    c.restore();
    c.stroke_rgb(FRAME_GREY);
    c.line_width(0.5);
    c.rect(bx, by, bw, bh);
    c.stroke();

    furniture::draw(
        &mut c,
        &layout,
        &bar.scale(),
        scene.map_credit.as_ref(),
        north,
        scene.bearing,
    );

    let top = h - m;
    let under = under(scene, &v);
    let [mx, my, ..] = under;
    let around = around(scene, under, &shown)?;
    c.fill_rgb(TEXT_BLACK);
    if !scene.title.is_empty() {
        let title = fit_text(&scene.title, 16.0, around.title_w);
        c.text(mx, top - 14.0, 16.0, &title);
    }
    if !scene.subtitle.is_empty() {
        let subtitle = fit_text(&scene.subtitle, SUBTITLE_PT, around.title_w);
        c.text(mx, top - 26.0, SUBTITLE_PT, &subtitle);
    }
    draw_details(&mut c, &around.head, mx, top - 9.0);
    for (logo, [x, y, lw, lh]) in &around.logos {
        c.image(logo.clone(), *x, *y, *lw, *lh);
    }
    draw_details(&mut c, &around.foot, mx, my - UNDER - ROW + 2.5);
    for (x, y, line) in &around.caption {
        c.text(*x, *y, items::CAPTION_SIZE, line);
    }
    let summary = Summary {
        photos,
        paths,
        map_box: v.map_box,
        scale_bar_m: bar.ground,
        highlights_covering: highlighted.iter().filter(|p| p.covers).count(),
        highlight_frames: highlighted
            .iter()
            .map(|p| HighlightFrame {
                id: p.id,
                rect: [p.frame.x, p.frame.y, p.frame.w, p.frame.h],
                by_hand: scene
                    .items
                    .highlight_spots
                    .iter()
                    .any(|s| s.id == p.id && s.at.is_some()),
            })
            .collect(),
    };
    Ok(((w, h), c, summary))
}

/// Adds an outline to the path: a rectangle when it is upright on the page.
fn trace(c: &mut Canvas, corners: &[[f64; 2]; 4]) {
    let [a, b, d, e] = *corners;
    if a[1] == b[1] && b[0] == d[0] && d[1] == e[1] {
        c.rect(a[0], a[1], d[0] - a[0], d[1] - a[1]);
    } else {
        c.subpath(corners, true);
    }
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
    let mut shapes = Vec::new();
    let mut labels = Vec::with_capacity(outlines.len());
    for o in outlines {
        let e = o.extent;
        let nearest = v.wrap((e.west + e.east) / 2.0);
        let (sin, cos) = o.bearing.to_radians().sin_cos();
        // Visible left, right and top of the widest part drawn.
        let mut widest: Option<(f64, f64, f64)> = None;
        for turn in [-360.0, 0.0, 360.0] {
            let at = |lon: f64, lat: f64| v.north_up(lon + nearest + turn, lat);
            let (lo, hi) = (at(e.west, e.south), at(e.east, e.north));
            let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            // The area turns clockwise by its bearing on the ground; then the page turns it back.
            let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]].map(|p| {
                let (dx, dy) = (p[0] - cx, p[1] - cy);
                v.turned([cx + dx * cos + dy * sin, cy - dx * sin + dy * cos])
            });
            let reach = |axis: usize, pick: fn(f64, f64) -> f64| {
                corners.iter().map(|p| p[axis]).reduce(pick).unwrap_or(0.0)
            };
            let (left, right) = (reach(0, f64::min).max(bx), reach(0, f64::max).min(bx + bw));
            if right <= left {
                continue;
            }
            shapes.push(corners);
            if widest.is_none_or(|(l, r, _)| right - left > r - l) {
                widest = Some((left, right, reach(1, f64::max).min(by + bh)));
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
    for corners in &shapes {
        trace(c, corners);
        c.stroke();
    }
    c.stroke_rgb(OUTLINE_BLUE);
    c.line_width(OUTLINE_WIDTH);
    for corners in &shapes {
        trace(c, corners);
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
    use super::furniture::{INSET, MAP_CREDIT_GAP, MAP_CREDIT_NAME_PT, NORTH_R};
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
            bearing: 0.0,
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
            items: Default::default(),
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
        // #103: tabloid landscape, quarter-inch margins, a 30 pt title band and a 44 pt footer
        // leave 1188 x 682 pt, and the window is the whole eighths of an inch in it, 1188 x 675;
        // 2:1, 1:2 and 1188:675 extents fill 1188 x 594, 337.5 x 675 and all of it.
        let page = Page {
            paper: Paper::Tabloid,
            landscape: true,
            margin_pt: 18.0,
        };
        let (w, h) = page.size();
        let frame = map_frame(page);
        assert_eq!(frame, [18.0, 18.0 + 44.0 + 3.5, w - 36.0, 675.0]);
        assert_eq!((frame[2], frame[3]), (w - 36.0, 675.0));
        assert!(h - 36.0 - 30.0 - 44.0 - 675.0 < 9.0);
        for (ew, eh, want) in [
            (2.0, 1.0, (1188.0, 594.0)),
            (1.0, 2.0, (337.5, 675.0)),
            (1188.0, 675.0, (1188.0, 675.0)),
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
            bearing: 0.0,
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
        // The title, subtitle and photo count stay out of the map box; the rest is on the map.
        let mut s = scene();
        s.page = letter(true);
        let (pdf, summary) = pdf_text(&s);
        let [_, by, _, bh] = summary.map_box;
        let (_, h) = s.page.size();
        for text in ["(Site walk)", "(Synthetic test page)", "(0 photos)"] {
            let end = pdf.find(&format!(" Td {text} Tj")).unwrap();
            let y: f64 = pdf[..end]
                .split_whitespace()
                .last()
                .unwrap()
                .parse()
                .unwrap();
            let below = y + 8.0 <= by;
            let above = y - 3.0 >= by + bh && y + 12.0 <= h - 18.0;
            assert!(below || above, "{text} at {y} meets {by}..{}", by + bh);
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
        let strip_x = x + w - INSET - 67.5;
        let place = format!(
            "{} 0 0 {} {} {} cm\n/Im1 Do",
            pdf::num_for_test(67.5),
            pdf::num_for_test(7.875),
            pdf::num_for_test(strip_x),
            pdf::num_for_test(y + INSET)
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
        assert!(name.iter().all(|&i| at < i));
        // Typed just left of the line, inside the map.
        let name_x = strip_x - MAP_CREDIT_GAP - text_width("Google", MAP_CREDIT_NAME_PT);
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
        let full = w - 2.0 * INSET;
        let tall = 16.0 * full / (2.0 * w);
        let place = format!(
            "{} 0 0 {} {} {} cm",
            pdf::num_for_test(full),
            pdf::num_for_test(tall),
            pdf::num_for_test(x + INSET),
            pdf::num_for_test(y + INSET)
        );
        assert!(text.contains(&place), "made to fit the map's width");
        let above = pdf::num_for_test(y + INSET + tall + MAP_CREDIT_GAP);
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
        let full = w - 2.0 * INSET;
        let place = format!(
            "{} 0 0 {} {} {} cm",
            pdf::num_for_test(full),
            pdf::num_for_test(7.875 * full / (3.0 * w)),
            pdf::num_for_test(x + INSET),
            pdf::num_for_test(y + INSET)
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
    fn the_scale_is_a_survey_graphic_scale_in_feet_with_no_box() {
        let mut s = scene();
        // About 1,100 by 1,100 feet at the equator.
        s.extent = Extent {
            west: 0.0,
            south: 0.0,
            east: 0.003,
            north: 0.003,
        };
        let bar = Bar::new(&s, &View::new(map_frame(s.page), s.extent, 0.0));
        let figures: Vec<&str> = bar.ticks.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(figures, ["0", "20", "50", "100", "200 FT"]);
        assert!((bar.ground - 200.0 * 0.3048).abs() < 1e-9);
        // The map stays as asked; the line states its true scale, checked here against the ground
        // the map spans and the width it prints at.
        let ground_feet = 0.003f64.to_radians() * WGS84_A / FOOT_M;
        let inches = View::new(map_frame(s.page), s.extent, 0.0).map_box[2] / 72.0;
        let written: f64 = bar.caption["SCALE: 1\" = ".len()..]
            .trim_end_matches('\'')
            .parse()
            .unwrap();
        assert!((written * inches / ground_feet - 1.0).abs() < 0.005);
        assert_eq!(bar.caption, "SCALE: 1\" = 123'");
        // Each figure is outlined in white and then lettered; nothing is boxed behind them.
        let text = pdf_text(&s).0;
        assert_eq!(text.matches("(200 FT) Tj 0 Tr ET").count(), 1);
        assert_eq!(text.matches("(200 FT) Tj ET").count(), 1);
        assert!(!text.contains("latitude"));
        assert!(text.contains("SCALE: "));
        // A fixed scale is round, and written.
        s.extent = fixed_extent(0.0015, 0.0015, s.page, 240).unwrap();
        let fixed = Bar::new(&s, &View::new(map_frame(s.page), s.extent, 0.0));
        assert_eq!(fixed.caption, "SCALE: 1\" = 20'");
    }

    #[test]
    fn a_map_of_a_wide_region_states_no_single_written_scale() {
        let mut s = scene();
        s.extent = Extent {
            west: -10.0,
            south: 30.0,
            east: 10.0,
            north: 45.0,
        };
        let bar = Bar::new(&s, &View::new(map_frame(s.page), s.extent, 0.0));
        assert!(bar.caption.starts_with("SCALE: 1\" = "));
        assert!(bar.caption.contains(" MI AT LATITUDE "));
        assert!(bar.ticks.last().unwrap().1.ends_with(" MI"));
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
        assert_eq!(nice_length(4.9), (25, -1));
        assert_eq!(nice_length(2.4), (2, 0));
        assert_eq!(nice_length(0.6), (5, -1));
        assert_eq!(nice_length(1000.0), (1, 3));
        assert_eq!(figure(0, -2), "0");
        assert_eq!(figure(500, 0), "500");
        assert_eq!(figure(100, 1), "1,000");
        assert_eq!(figure(20, -2), "0.2");
        assert_eq!(figure(50, -6), "0.00005");
        assert_eq!(
            (feet(9.96), feet(9.44), feet(1234.4)),
            ("9.96".into(), "9.44".into(), "1,234".into())
        );
        // Rounding to the whole foot would put 12.4 three percent out.
        assert_eq!(
            (feet(12.4), feet(10.49), feet(40.0), feet(114.4)),
            ("12.4".into(), "10.5".into(), "40".into(), "114".into())
        );
        assert!([10.0, 20.0, 40.0, 125.0, 20_000.0]
            .into_iter()
            .all(is_round_scale));
        assert!(![12.4, 20.04, 114.0, 12.5, 19_016.0]
            .into_iter()
            .any(is_round_scale));
        assert_eq!(latitude_note(-0.01), "AT LATITUDE 0.0\u{b0}");
        assert_eq!(latitude_note(37.76), "AT LATITUDE 37.8\u{b0} N");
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
            0.0,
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
            0.0,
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
        // Each mark's five shapes are painted on their own with the nonzero rule; even-odd would
        // cancel marks that coincide.
        let map = &text[text.find("W n\n").unwrap()..text.find("\nQ\n").unwrap()];
        assert_eq!(map.lines().filter(|l| *l == "f").count(), 3 * 5);
        assert!(!text.contains("B*") && !map.contains("f*"));
    }

    #[test]
    fn long_credits_wrap_in_full_on_the_map() {
        let mut s = scene();
        let credit = "Drawing: synthetic fixture prepared for this test, shown with permission";
        s.attribution = vec![credit.into()];
        // The narrowest page allowed: A4 portrait with the largest margin.
        s.page = Page {
            paper: Paper::A4,
            landscape: false,
            margin_pt: 595.28 / 4.0,
        };
        let v = View::new(map_frame(s.page), s.extent, 0.0);
        let at = place(&s, &v, &Bar::new(&s, &v)).unwrap();
        let (r, lines) = at.credits.unwrap();
        assert_eq!(lines.join(" "), credit);
        let [x, y, w, h] = v.map_box;
        assert!(r.x >= x + INSET - 1e-9 && r.x + r.w <= x + w - INSET + 1e-9);
        assert!(r.y >= y && r.y + r.h <= y + h);
        assert!(at.scale.y >= r.y + r.h, "the scale bar is above the credit");
        let (text, _) = pdf_text(&s);
        for line in &lines {
            assert!(text.contains(&format!("({line}) Tj")), "{line}");
        }
        // A credit that cannot be printed in full is refused, never cut.
        s.attribution = vec!["word ".repeat(55), "word ".repeat(55)];
        assert!(render(&s).unwrap_err().to_string().contains("credit"));
        s.attribution = vec!["Map data: ".to_string() + &"x".repeat(150)];
        assert!(render(&s).unwrap_err().to_string().contains("credit"));
    }

    #[test]
    fn the_north_arrow_is_on_the_map_clear_of_its_photos() {
        let mut s = scene();
        let (text, summary) = pdf_text(&s);
        let [x, y, w, h] = summary.map_box;
        let n = |cx: f64| {
            format!(
                " Tf {} ",
                pdf::num_for_test(cx - text_width("N", 7.0) / 2.0)
            )
        };
        let (right, left) = (x + w - INSET - NORTH_R, x + INSET + NORTH_R);
        let top = y + h - INSET - NORTH_R;
        let label = |cx: f64| format!("{}{} Td (N) Tj", n(cx), pdf::num_for_test(top - 9.0));
        assert!(text.contains(&label(right)), "top right by default");
        // A photo in the map's top right corner sends it to the top left.
        s.photos = vec![Marker {
            id: 1,
            lon: s.extent.east - 0.055,
            lat: s.extent.north - 0.055,
        }];
        assert!(pdf_text(&s).0.contains(&label(left)));
    }

    #[test]
    fn the_asked_items_are_printed_and_the_caption_stays_off_the_arrow() {
        let mut s = scene();
        s.items = Items::new(
            &PageItems {
                printed: Some("2026-12-25".into()),
                notes: Some(Notes {
                    text: "North lot".into(),
                    corner: Corner::TopRight,
                }),
                ..PageItems::default()
            },
            Default::default(),
        )
        .unwrap();
        let (text, summary) = pdf_text(&s);
        assert!(
            text.contains("(0 photos   \\267   Printed 2026/12/25) Tj"),
            "{text}"
        );
        assert!(text.contains("(North lot) Tj"));
        // The arrow leaves the top right corner to the caption.
        let [x, _, _, _] = summary.map_box;
        let n = x + INSET + NORTH_R - text_width("N", 7.0) / 2.0;
        assert!(text.contains(&format!(" Tf {} ", pdf::num_for_test(n))));
        // Nothing asked for leaves the band under the map empty.
        s.items.hide_count = true;
        s.items.printed = None;
        assert!(!pdf_text(&s).0.contains("photos"));
    }

    fn logo(width: u32, height: u32) -> Jpeg {
        Jpeg {
            bytes: vec![0xff, 0xd8, 0xff, 0xd9],
            width,
            height,
        }
    }

    fn placed(s: &Scene) -> Around {
        around(s, map_frame(s.page), &[]).unwrap()
    }

    #[test]
    fn logos_keep_inside_the_margins_under_the_details_of_their_corner() {
        let mut s = scene();
        s.page = letter(true);
        let m = s.page.margin_pt;
        let [mx, my, mw, _] = map_frame(s.page);
        s.items.logo_size = LogoSize::Large;
        s.items.logos = vec![(Side::Left, logo(300, 100)), (Side::Right, logo(100, 100))];
        s.items.printed = items::Day::parse("2026-12-25");
        s.items.places.printed = Slot::Right;
        s.items.places.count = Slot::Right;
        let a = placed(&s);
        let [left, right] = [a.logos[0].1, a.logos[1].1];
        // Both stand on the margin line, bottom justified.
        assert_eq!(left, [mx, m, 96.0, 32.0]);
        // The right one stays under the details, flush with the map's right side.
        assert_eq!(right[1], m);
        assert!(right[1] + right[3] <= my - UNDER - ROW - LOGO_PAD + 1e-9);
        assert!((right[0] + right[2] - (mx + mw)).abs() < 1e-9);
        assert!(left[1] >= m && right[1] >= m);
        // The details end where the map does: no room is kept for the logo beside them.
        let (x, _, line) = &a.foot.lines[0];
        assert!((x + text_width(line, LEGEND_SIZE) - mw).abs() < 1e-9);
        assert!(preview::preview(&render(&s).unwrap().0).is_ok());
    }

    #[test]
    fn a_logo_gives_way_to_two_rows_and_three_share_a_corner() {
        let mut s = scene();
        s.page = letter(false);
        s.items.logo_size = LogoSize::Large;
        s.items.logos = vec![(Side::Left, logo(600, 100)); 3];
        let [_, _, mw, _] = map_frame(s.page);
        let a = placed(&s);
        assert_eq!(a.logos.len(), 3);
        let end = a.logos[2].1[0] + a.logos[2].1[2] - a.logos[0].1[0];
        assert!(end <= mw / 2.0 - APART + 1e-9, "{end}");
        assert!(a.logos[1].1[0] >= a.logos[0].1[0] + a.logos[0].1[2] + APART - 1e-9);
        // Made to fit the corner, they keep their shape.
        for (_, [_, _, w, h]) in &a.logos {
            assert!((w / h - 6.0).abs() < 1e-9, "{w} x {h}");
        }
        // A very wide logo is not capped in width: it keeps the chosen height (owner, 2026-12-31).
        s.items.logos = vec![(Side::Left, logo(1000, 100))];
        let [_, _, w, h] = placed(&s).logos[0].1;
        // Only the corner's room limits it, so it prints wider than the old 180 pt cap.
        assert!(w > 180.0 && w <= mw / 2.0 - APART + 1e-9, "{w} x {h}");
        assert!((w / h - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_caption_takes_the_room_between_the_logos_and_is_never_cut() {
        let mut s = scene();
        s.page = letter(true);
        s.items.logos = vec![(Side::Left, logo(300, 100)), (Side::Right, logo(300, 100))];
        s.items.caption = Some("Roof survey, north lot. ".repeat(10));
        let [mx, my, mw, _] = map_frame(s.page);
        let a = placed(&s);
        assert!(a.caption.len() > 1);
        for (x, y, line) in &a.caption {
            // Left justified, beside the left logo and its clear space.
            assert!((x - (mx + 72.0 + LOGO_PAD + APART)).abs() < 1e-9, "{x}");
            assert!(x + text_width(line, items::CAPTION_SIZE) <= mx + mw - 72.0 - APART + 1e-9);
            assert!(*y < my && *y > s.page.margin_pt);
        }
        s.page = Page {
            paper: Paper::parse("custom:4x8in").unwrap(),
            landscape: false,
            margin_pt: 18.0,
        };
        // The map fills its box, as a published page does, so only the foot is left.
        s.extent = filled_extent(s.extent, s.page);
        let err = render(&s).unwrap_err().to_string();
        assert!(err.contains("do not all fit"), "{err}");
        assert!(check_layout(&s).is_err());
    }

    #[test]
    fn details_above_the_map_stand_beside_the_title_and_shorten_it() {
        let mut s = scene();
        s.page = letter(true);
        s.title = "A very long title ".repeat(12);
        s.items.places.count = Slot::TopRight;
        s.items.places.printed = Slot::TopCentre;
        s.items.printed = items::Day::parse("2026-12-25");
        let [_, _, mw, _] = map_frame(s.page);
        let a = placed(&s);
        assert!(a.foot.lines.is_empty());
        assert_eq!(a.head.lines.len(), 2);
        assert!(a.head.dot.is_some());
        let centre = &a.head.lines[0];
        assert!(a.title_w <= centre.0 - APART);
        let right = &a.head.lines[1];
        assert!((right.0 + text_width(&right.2, LEGEND_SIZE) - mw).abs() < 1e-9);
        assert!(render(&s).is_ok());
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
        // Zero is the bar's first figure alone: its far end never reads as zero.
        assert_eq!(text.matches("(0) Tj ET").count(), 1);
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
            let v = View::new(frame, e, 0.0);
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
            bearing: 0.0,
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
            bearing: 0.0,
            number: 1,
            name: "x".repeat(MAX_TEXT_CHARS + 1),
            extent: s.extent,
        }];
        assert!(render(&bad).is_err());
    }

    fn footer(parts: &[(Slot, String)], width: f64) -> Result<Footer, PrintError> {
        let mut taken: [Vec<(f64, f64)>; 2] = Default::default();
        let columns = [Slot::Left, Slot::Centre, Slot::Right].map(Some);
        detail_lines(
            parts,
            columns,
            parts.first().map(|p| p.0),
            width,
            &mut taken,
        )
        .map(joined)
    }

    #[test]
    fn details_that_do_not_fit_under_the_map_are_refused_not_dropped() {
        let at = |slot: Slot| {
            [
                "Photos taken Dec 25, 2025 to Dec 25, 2026",
                "Printed Dec 25, 2026",
                "Last revised Dec 25, 2026",
            ]
            .map(|p| (slot, p.to_string()))
            .to_vec()
        };
        let parts = at(Slot::Left);
        assert_eq!(footer(&parts, 600.0).unwrap().lines.len(), 1);
        assert_eq!(footer(&parts, 300.0).unwrap().lines.len(), 2);
        for width in [180.0, 100.0] {
            let err = footer(&parts, width).err().unwrap().to_string();
            assert!(err.contains("do not fit"), "{err}");
        }
    }

    #[test]
    fn each_detail_stands_where_it_was_put_and_none_overprints_another() {
        // The count's place carries the legend dot.
        let parts = [
            (Slot::Right, "14 photos".to_string()),
            (Slot::Left, "Printed Dec 25, 2026".to_string()),
            (Slot::Centre, "Last revised Dec 24, 2026".to_string()),
        ];
        let footer_at = footer(&parts, 700.0).unwrap();
        let w = |s: &str| text_width(s, LEGEND_SIZE);
        assert_eq!(footer_at.lines[0].0, 0.0);
        assert_eq!(footer_at.lines[1].0, (700.0 - w(&parts[2].1)) / 2.0);
        assert_eq!(footer_at.lines[2].0, 700.0 - w("14 photos"));
        assert_eq!(footer_at.dot, Some((700.0 - w("14 photos") - 13.0, 0)));
        assert!(footer(&parts, 200.0).is_err());
    }

    #[test]
    fn a_turned_page_turns_the_places_the_north_arrow_and_the_imagery() {
        let mut s = scene();
        let north_of_middle = Marker {
            id: 1,
            lon: 0.0,
            lat: 0.5,
        };
        s.photos = vec![north_of_middle];
        let upright = View::new(map_frame(s.page), s.extent, 0.0);
        let [x, y, w, h] = upright.map_box;
        let middle = [x + w / 2.0, y + h / 2.0];
        let up = upright.page(0.0, 0.5);
        assert!(up[1] > middle[1] && (up[0] - middle[0]).abs() < 1e-6);
        // East at the top puts north on the left.
        let turned = View::new(map_frame(s.page), s.extent, 90.0);
        let left = turned.page(0.0, 0.5);
        assert!(left[0] < middle[0] && (left[1] - middle[1]).abs() < 1e-6);
        assert!((middle[0] - left[0] - (up[1] - middle[1])).abs() < 1e-6);

        // The picture under a turned map is the upright box round it.
        s.bearing = 30.0;
        let (around, sw, ne) = map_placement(&s);
        assert!(around[2] > w && around[3] > h);
        let v = View::new(map_frame(s.page), s.extent, 30.0);
        for corner in [[x, y], [x + w, y], [x, y + h], [x + w, y + h]] {
            // Turning a corner of the map back lands inside that box.
            let back = View::new(map_frame(s.page), s.extent, -30.0).turned(corner);
            assert!(back[0] >= around[0] - 1e-6 && back[0] <= around[0] + around[2] + 1e-6);
            assert!(back[1] >= around[1] - 1e-6 && back[1] <= around[1] + around[3] + 1e-6);
        }
        assert!(((ne[0] - sw[0]) * v.k - around[2]).abs() < 1e-6);

        s.backdrop = Some(imagery::encode(&image::RgbImage::new(8, 8)).unwrap());
        let (pdf, _) = render(&s).unwrap();
        let svg = preview::preview(&pdf).unwrap().svg;
        let image = &svg[svg.find("<image transform=\"matrix(").unwrap()..];
        let numbers: Vec<f64> = image["<image transform=\"matrix(".len()..]
            .split(')')
            .next()
            .unwrap()
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect();
        // Turned 30 degrees: the picture's width now climbs as it goes right.
        assert!((numbers[1] / numbers[0] - 30f64.to_radians().tan()).abs() < 1e-3);

        s.bearing = f64::NAN;
        assert!(render(&s).is_err());
    }
}
