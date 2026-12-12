//! Print composer (#103, step 1). Turns a frozen scene (an extent, page settings, photo positions
//! and drawing paths, all already chosen) into a one-page vector PDF. It reads no files, opens no
//! network connection and draws no basemap; choosing the scene, the save dialog and the preview
//! come in later steps.
//!
//! The map is drawn north-up in Web Mercator, letterboxed so the whole extent shows and nothing is
//! cropped. Geometry is clipped to the map frame before it is written, so the file holds nothing
//! outside the printed area.

pub mod job;
mod pdf;
pub mod preview;

use crate::cad::Fill;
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
const MIN_PROJECTED_SPAN: f64 = 1e-7;
/// Web Mercator's latitude limit; extents and points beyond it are drawn at the limit.
const MAX_LAT: f64 = 85.051_128_78;
/// Height kept above the map for the title and below it for the scale bar and attribution: one
/// inch in total, as in the #103 layout reference.
const TITLE_PT: f64 = 40.0;
const FOOTER_PT: f64 = 32.0;
/// WGS 84 semi-major axis and first eccentricity squared, for the scale bar.
const WGS84_A: f64 = 6_378_137.0;
const WGS84_E2: f64 = 0.006_694_379_990_14;
const MARKER_COLOUR: [u8; 3] = [200, 48, 48];
const FRAME_GREY: [u8; 3] = [140, 140, 140];
const TEXT_BLACK: [u8; 3] = [0, 0, 0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    Letter,
    Legal,
    Tabloid,
    A4,
    A3,
}

impl Paper {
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
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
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

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub title: String,
    pub subtitle: String,
    pub attribution: Vec<String>,
    pub page: Page,
    pub extent: Extent,
    pub photos: Vec<Marker>,
    pub drawings: Vec<Path>,
}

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
            PrintError::Invalid(why) => write!(f, "cannot print this page: {why}"),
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
        return Err(invalid("the area is too small to print"));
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
            "the attribution has characters this PDF cannot print yet",
        ));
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
    validate_paths(&s.drawings)
}

/// Checks each path's shape and the fill groups, so incomplete geometry is refused rather than
/// drawn as something else.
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
            mid_lat: (2.0 * ((lo[1] + hi[1]) / 2.0).exp().atan() - std::f64::consts::FRAC_PI_2)
                .to_degrees(),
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
    c.circle([m + 3.0, m + 26.0], 3.0);
    c.fill_nonzero(true);
    c.fill_rgb(TEXT_BLACK);
    let noun = if photos == 1 { "photo" } else { "photos" };
    c.text(m + 10.0, m + 23.0, LEGEND_SIZE, &format!("{photos} {noun}"));
    // Scale bar with a middle tick, then its label and the latitude it holds at.
    let (x, y, len) = (m, m + 10.0, f.bar_len);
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
        let y = m + 1.0 + 9.0 * (f.credits.len() - 1 - i) as f64;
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

/// Composes the page. The PDF and the summary depend only on the scene.
pub fn render(scene: &Scene) -> Result<(Vec<u8>, Summary), PrintError> {
    validate(scene)?;
    let (w, h) = scene.page.size();
    let m = scene.page.margin_pt;
    let frame = [
        m,
        m + FOOTER_PT,
        w - 2.0 * m,
        h - 2.0 * m - TITLE_PT - FOOTER_PT,
    ];
    let v = View::new(frame, scene.extent);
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
    let paths = draw_drawings(&mut c, &v, &scene.drawings);
    let photos = draw_markers(&mut c, &v, &scene.photos);
    c.restore();
    c.stroke_rgb(FRAME_GREY);
    c.line_width(0.5);
    c.rect(bx, by, bw, bh);
    c.stroke();

    let top = h - m;
    draw_north_arrow(&mut c, w, top, m);
    c.fill_rgb(TEXT_BLACK);
    let title_w = w - 2.0 * m - 20.0;
    if !scene.title.is_empty() {
        c.text(m, top - 16.0, 16.0, &fit_text(&scene.title, 16.0, title_w));
    }
    if !scene.subtitle.is_empty() {
        c.text(
            m,
            top - 31.0,
            10.0,
            &fit_text(&scene.subtitle, 10.0, title_w),
        );
    }
    draw_footer(&mut c, &footer, photos, m, w);

    let summary = Summary {
        photos,
        paths,
        map_box: v.map_box,
        scale_bar_m: metres(footer.bar),
    };
    Ok((pdf::document(w, h, &c), summary))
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
        // #103: tabloid landscape, 0.5 in margins and a 1 in title/footer reserve give a 16x9 in
        // frame; 2:1, 1:2 and 16:9 extents fill 16x8, 4.5x9 and 16x9 in of it.
        let (w, h) = Page {
            paper: Paper::Tabloid,
            landscape: true,
            margin_pt: 36.0,
        }
        .size();
        let frame = [
            36.0,
            36.0 + FOOTER_PT,
            w - 72.0,
            h - 72.0 - TITLE_PT - FOOTER_PT,
        ];
        assert_eq!((frame[2] / INCH, frame[3] / INCH), (16.0, 9.0));
        for (ew, eh, want) in [
            (2.0, 1.0, (16.0, 8.0)),
            (1.0, 2.0, (4.5, 9.0)),
            (16.0, 9.0, (16.0, 9.0)),
        ] {
            let ([x, y, bw, bh], _) = fit(frame, ew, eh);
            assert!((bw / INCH - want.0).abs() < 1e-9 && (bh / INCH - want.1).abs() < 1e-9);
            assert!(x >= frame[0] && y >= frame[1]);
            assert!(x + bw <= frame[0] + frame[2] + 1e-9 && y + bh <= frame[1] + frame[3] + 1e-9);
        }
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
        assert!(render(&s).unwrap_err().to_string().contains("cannot print"));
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
}
