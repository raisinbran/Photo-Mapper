//! Print composer (#103, step 1). Turns a frozen scene (an extent, page settings, photo positions
//! and drawing paths, all already chosen) into a one-page vector PDF. It reads no files, opens no
//! network connection and draws no basemap; choosing the scene, the save dialog and the preview
//! come in later steps.
//!
//! The map is drawn north-up in Web Mercator, letterboxed so the whole extent shows and nothing is
//! cropped. Geometry is clipped to the map frame before it is written, so the file holds nothing
//! outside the printed area.

mod pdf;

use crate::cad::Fill;
use pdf::{fit_text, text_width, Canvas};

/// Most photo markers one page takes.
pub const MAX_PHOTOS: usize = 200_000;
/// Most drawing paths one page takes.
pub const MAX_PATHS: usize = 100_000;
/// Most drawing points one page takes, over all paths.
pub const MAX_POINTS: usize = 2_000_000;
/// Longest title, subtitle or attribution line, in characters.
pub const MAX_TEXT_CHARS: usize = 300;
/// Most attribution lines; each one is printed, so a longer list is refused rather than hidden.
pub const MAX_ATTRIBUTION_LINES: usize = 3;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// Distinct photos with a marker on the page.
    pub photos: usize,
    /// Drawing paths with some part inside the map.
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
    for t in std::iter::once(&s.title)
        .chain([&s.subtitle])
        .chain(&s.attribution)
    {
        if t.chars().count() > MAX_TEXT_CHARS {
            return Err(invalid(format!("text over {MAX_TEXT_CHARS} characters")));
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
    if pts.len() == 1 {
        return false;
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
fn fill_area(c: &mut Canvas, v: &View, outer: &Path, holes: &[&Path]) -> bool {
    let shift = v.wrap(centre_lon(outer));
    let rings: Vec<Vec<[f64; 2]>> = std::iter::once(outer)
        .chain(holes.iter().copied())
        .map(|r| {
            let pts: Vec<_> = r
                .points
                .iter()
                .map(|p| v.page(p[0] + shift, p[1]))
                .collect();
            clip_ring(&pts, v.map_box)
        })
        .collect();
    if rings[0].len() < 3 {
        return false;
    }
    c.fill_rgb(tint(outer.colour));
    for ring in rings.iter().filter(|r| r.len() >= 3) {
        c.subpath(ring, true);
    }
    c.fill_even_odd(false);
    for r in std::iter::once(outer).chain(holes.iter().copied()) {
        stroke_path(c, v, r, shift);
    }
    true
}

fn centre_lon(p: &Path) -> f64 {
    let (lo, hi) = p.points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| {
        (lo.min(q[0]), hi.max(q[0]))
    });
    (lo + hi) / 2.0
}

/// Draws every drawing path in order. A `Hole` belongs to the `Outer` before it; a hole with no
/// outer area is drawn as a plain outline. Returns how many paths showed.
fn draw_drawings(c: &mut Canvas, v: &View, drawings: &[Path]) -> usize {
    let mut shown = 0;
    let mut i = 0;
    while i < drawings.len() {
        let path = &drawings[i];
        if path.fill == Fill::Outer && path.points.len() >= 3 {
            let holes: Vec<&Path> = drawings[i + 1..]
                .iter()
                .take_while(|h| h.fill == Fill::Hole)
                .filter(|h| h.points.len() >= 3)
                .collect();
            let group = 1 + drawings[i + 1..]
                .iter()
                .take_while(|h| h.fill == Fill::Hole)
                .count();
            if fill_area(c, v, path, &holes) {
                shown += 1 + holes.len();
            }
            i += group;
            continue;
        }
        if !path.points.is_empty() && stroke_path(c, v, path, v.wrap(centre_lon(path))) {
            shown += 1;
        }
        i += 1;
    }
    shown
}

/// Draws one marker per photo id, using the copy of the world that puts it inside the map.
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
    }
    c.fill_even_odd(true);
    points.len()
}

/// Ground metres per page point along the centre latitude. Web Mercator stretches east-west
/// distance by latitude, so this holds at that latitude only; the page says so.
fn metres_per_point(v: &View, lat: f64) -> f64 {
    let phi = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let n = WGS84_A / (1.0 - WGS84_E2 * phi.sin().powi(2)).sqrt();
    n * phi.cos() / v.k
}

/// The longest 1, 2 or 5 times a power of ten that is at most `max` metres.
fn nice_length(max: f64) -> f64 {
    let base = 10f64.powf(max.log10().floor());
    [5.0, 2.0, 1.0]
        .into_iter()
        .map(|m| m * base)
        .find(|l| *l <= max)
        .unwrap_or(base)
}

fn distance_label(m: f64) -> String {
    let (v, unit) = if m >= 1000.0 {
        (m / 1000.0, "km")
    } else {
        (m, "m")
    };
    let s = format!("{v:.3}");
    format!("{} {unit}", s.trim_end_matches('0').trim_end_matches('.'))
}

/// The scale bar at the bottom left. Returns its ground length in metres.
fn draw_scale_bar(c: &mut Canvas, v: &View, lat: f64, x: f64, y: f64) -> f64 {
    let mpp = metres_per_point(v, lat);
    let metres = nice_length(144.0 * mpp);
    let len = metres / mpp;
    c.stroke_rgb(TEXT_BLACK);
    c.line_width(1.0);
    c.subpath(
        &[
            [x, y + 14.0],
            [x, y + 10.0],
            [x + len, y + 10.0],
            [x + len, y + 14.0],
        ],
        false,
    );
    c.subpath(
        &[[x + len / 2.0, y + 10.0], [x + len / 2.0, y + 13.0]],
        false,
    );
    c.stroke();
    c.fill_rgb(TEXT_BLACK);
    c.text(x + len + 4.0, y + 9.0, 8.0, &distance_label(metres));
    c.text(
        x,
        y + 1.0,
        6.5,
        "Scale along the centre latitude; it changes north and south of it.",
    );
    metres
}

/// A north arrow in the map's top right corner. The map is always drawn north-up.
fn draw_north_arrow(c: &mut Canvas, map_box: [f64; 4]) {
    let [x, y, w, h] = map_box;
    let (cx, top) = (x + w - 14.0, y + h - 8.0);
    // A white backing keeps the arrow readable over a filled area.
    c.fill_rgb([255, 255, 255]);
    c.rect(cx - 8.0, top - 27.0, 16.0, 30.0);
    c.fill_even_odd(false);
    c.fill_rgb(TEXT_BLACK);
    c.subpath(
        &[
            [cx, top],
            [cx + 5.0, top - 14.0],
            [cx, top - 10.0],
            [cx - 5.0, top - 14.0],
        ],
        true,
    );
    c.fill_even_odd(false);
    c.text(cx - text_width("N", 8.0) / 2.0, top - 24.0, 8.0, "N");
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
    let e = scene.extent;
    let v = View::new(frame, e);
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
    draw_north_arrow(&mut c, v.map_box);

    let top = h - m;
    c.fill_rgb(TEXT_BLACK);
    if !scene.title.is_empty() {
        c.text(
            m,
            top - 16.0,
            16.0,
            &fit_text(&scene.title, 16.0, w - 2.0 * m),
        );
    }
    if !scene.subtitle.is_empty() {
        c.text(
            m,
            top - 31.0,
            10.0,
            &fit_text(&scene.subtitle, 10.0, w - 2.0 * m),
        );
    }

    let centre_lat = (e.south.max(-MAX_LAT) + e.north.min(MAX_LAT)) / 2.0;
    let scale_bar_m = draw_scale_bar(&mut c, &v, centre_lat, m, m);
    let legend_x = m + 230.0;
    c.fill_rgb(MARKER_COLOUR);
    c.stroke_rgb([255, 255, 255]);
    c.circle([legend_x + 3.0, m + 13.0], 3.0);
    c.fill_even_odd(true);
    c.fill_rgb(TEXT_BLACK);
    let noun = if photos == 1 { "photo" } else { "photos" };
    c.text(legend_x + 10.0, m + 10.0, 8.0, &format!("{photos} {noun}"));
    let attribution_w = (w - 2.0 * m - 330.0).max(72.0);
    for (i, line) in scene.attribution.iter().enumerate() {
        let line = fit_text(line, 7.0, attribution_w);
        let y = m + 1.0 + 9.0 * (scene.attribution.len() - 1 - i) as f64;
        c.text(w - m - text_width(&line, 7.0), y, 7.0, &line);
    }

    let summary = Summary {
        photos,
        paths,
        map_box: v.map_box,
        scale_bar_m,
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
        let stray = ring(&[[0.5, 0.5], [0.6, 0.5], [0.6, 0.6]], Fill::Hole);
        s.drawings = vec![outer, hole, line(&[[0.0, 0.0], [0.5, 0.5]]), stray];
        let (text, summary) = pdf_text(&s);
        assert_eq!(summary.paths, 4);
        // One even-odd fill holding two closed rings, filled with the tinted colour.
        assert_eq!(
            text.matches("\nf*\n").count(),
            3,
            "area, arrow backing, arrow"
        );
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
    fn the_scale_bar_uses_ground_distance_at_the_centre_latitude() {
        assert_eq!(nice_length(1234.0), 1000.0);
        assert_eq!(nice_length(4.9), 2.0);
        assert_eq!(nice_length(0.6), 0.5);
        assert_eq!(distance_label(2000.0), "2 km");
        assert_eq!(distance_label(500.0), "500 m");
        assert_eq!(distance_label(0.2), "0.2 m");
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
            west: -1.0,
            south: 59.0,
            east: 1.0,
            north: 61.0,
        };
        let north = render(&s).unwrap().1;
        assert!(north.scale_bar_m < equator.scale_bar_m);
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
