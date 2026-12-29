//! Google's map under a printed page. Google offers no tiles the app may fetch, so its imagery
//! comes from the app's own window: a view nobody sees (`crate::google_view`) shows Google's
//! embedded map over each page's area, native code takes a picture of it (`crate::snapshot`), and
//! each picture is drawn into the page's imagery at the place it shows. The window says where a
//! picture lies; it never sends
//! an address. Google's credit is printed once, over the bottom right of the page's map: Google's
//! name and the provider credit captured from the foot of its map, as Google asks for screenshots.
//! Nothing similar goes in the page's footer.

use super::{map_placement, unmercator, Extent, Jpeg, MapCredit, Scene, MAX_LAT};
use image::RgbImage;
use serde::{Deserialize, Serialize};

/// Most pictures one file may take, so a print cannot keep the window busy for hours.
pub const MAX_CAPTURES: usize = 600;
/// The name printed beside the captured credit line where that line may name only the providers:
/// seen over open water (owner, 2026-12-29: over a map, the line's own "Google" is the credit).
pub const NAME: &str = "Google";
/// Points per CSS pixel, which gives the captured credit line's size on screen.
const PT_PER_CSS: f64 = 72.0 / 96.0;
/// The credit line's printed size against its size on screen: Google's 10 px text prints at 5 pt.
const CREDIT_SCALE: f64 = 2.0 / 3.0;
const WHITE: [u8; 3] = [255, 255, 255];
/// Edges of Google's map, in CSS pixels (top, right, bottom, left), that Google's own buttons,
/// boxes and credit may cover; they are never printed as imagery. Google's "View larger map" box
/// sits top left, its zoom buttons bottom right and its logo and credit along the foot.
pub const MARGIN: [f64; 4] = [100.0, 64.0, 48.0, 12.0];
/// Height of Google's credit bar along the foot of its map, in CSS pixels. Anything taller takes in
/// imagery and Google's buttons, which differ in every picture.
pub const CREDIT_HEIGHT: f64 = 14.0;
/// Most CSS pixels a window picture may run on below the page. macOS takes the whole web view,
/// whose foot the title bar's height leaves blank.
const ROWS_BELOW: f64 = 64.0;
/// Most looks at one view before it is taken as it is (see `Session::settled`).
const MAX_LOOKS: u32 = 30;
/// Smallest usable part of the map, in CSS pixels; a smaller map is refused.
pub const MIN_USABLE: [f64; 2] = [240.0, 160.0];

/// Where Google's map sits in the window, in CSS pixels: its box (left, top, width, height) and
/// the window's size. Fixed when a print starts: every picture keeps the same parts of the window,
/// chosen here, and a window that has changed is refused.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Frame {
    pub map: [f64; 4],
    pub viewport: [f64; 2],
}

/// Said when the window changed while Google's map was being captured.
pub const FRAME_CHANGED: &str = "The window changed size while Google's map was being captured. \
                                 Keep the window as it is until the capture is done, then try \
                                 again.";

impl Frame {
    pub fn check(&self) -> Result<(), String> {
        let [x, y, w, h] = self.map;
        let [vw, vh] = self.viewport;
        let fits = [x, y, w, h, vw, vh].iter().all(|v| v.is_finite())
            && vw >= 1.0
            && vh >= 1.0
            && x >= 0.0
            && y >= 0.0
            && x + w <= vw + 0.5
            && y + h <= vh + 0.5;
        if !fits {
            return Err("The map's place in the window was not usable.".into());
        }
        let [_, _, uw, uh] = self.usable();
        if uw < MIN_USABLE[0] || uh < MIN_USABLE[1] {
            return Err(
                "The map is too small to capture Google's map from. Make the window \
                        larger, then try again."
                    .into(),
            );
        }
        Ok(())
    }

    /// The part of the map that pictures keep, in the window's CSS pixels: left, top, width,
    /// height.
    pub fn usable(&self) -> [f64; 4] {
        let [x, y, w, h] = self.map;
        let [top, right, bottom, left] = MARGIN;
        [x + left, y + top, w - left - right, h - top - bottom]
    }

    /// Google's credit line along the foot of the map, in the window's CSS pixels.
    pub fn credit(&self) -> [f64; 4] {
        let [x, y, w, h] = self.map;
        [x, y + h - CREDIT_HEIGHT, w, CREDIT_HEIGHT]
    }

    /// The map's usable part and Google's credit bar from one window picture. With `rows_below`
    /// (macOS), up to `ROWS_BELOW` rows under the page are dropped first; any other difference in
    /// shape still means the window changed.
    pub fn parts(&self, shot: &RgbImage, rows_below: bool) -> Result<(RgbImage, Credit), String> {
        let [vw, vh] = self.viewport;
        let page = f64::from(shot.width()) / vw;
        let extra = f64::from(shot.height()) / page - vh;
        let trimmed;
        let shot = if rows_below && extra > 0.0 && extra <= ROWS_BELOW {
            let height = (vh * page).round() as u32;
            trimmed = image::imageops::crop_imm(shot, 0, 0, shot.width(), height).to_image();
            &trimmed
        } else {
            shot
        };
        let (part, _) = crop(shot, self.viewport, self.usable())?;
        let (strip, css) = crop(shot, self.viewport, self.credit())?;
        Ok((part, (credit_bar(&strip), css)))
    }

    /// Whether the map and window are where they were, to half a CSS pixel.
    pub fn same(&self, other: &Frame) -> bool {
        let a = self.map.iter().chain(&self.viewport);
        let b = other.map.iter().chain(&other.viewport);
        a.zip(b).all(|(a, b)| (a - b).abs() <= 0.5)
    }
}

/// What one page needs captured: the area its map shows, in degrees (east may pass 180 when the
/// map crosses the antimeridian), and the size of its imagery in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagePlan {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
    pub width: u32,
    pub height: u32,
}

/// Where one picture lies on the map, in degrees, as the window's map reports it.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Bounds {
    fn check(&self) -> Result<(), String> {
        let ok = [self.west, self.south, self.east, self.north]
            .iter()
            .all(|v| v.is_finite())
            && self.west < self.east
            && self.east - self.west <= 360.0
            && (-90.0..=90.0).contains(&self.south)
            && (-90.0..=90.0).contains(&self.north)
            && self.south < self.north;
        ok.then_some(())
            .ok_or_else(|| "The map's position was not usable.".to_string())
    }
}

/// The north-up ground a page's pictures must cover: its own extent, or for a turned page the
/// upright box round it, whose picture the composer then turns.
fn ground(scene: &Scene) -> Extent {
    if scene.bearing == 0.0 {
        return scene.extent;
    }
    let (_, sw, ne) = map_placement(scene);
    Extent {
        west: sw[0].to_degrees(),
        east: ne[0].to_degrees(),
        south: unmercator(sw[1]),
        north: unmercator(ne[1]),
    }
}

/// Refuses a turned page whose corners reach past the end of the map, where Google has nothing
/// to picture.
pub(crate) fn turn_fits(scene: &Scene) -> Result<(), String> {
    let e = ground(scene);
    if scene.bearing != 0.0 && (e.north > MAX_LAT || e.south < -MAX_LAT) {
        return Err("Turned this far out, the page reaches past the end of Google's map. Zoom in, or turn north up.".into());
    }
    Ok(())
}

/// The page's map box at `dpi`, no larger than `max_side` pixels on its long side. A turned
/// page's box is the upright one round it.
pub fn plans(scenes: &[Scene], dpi: f64, max_side: u32) -> Vec<PagePlan> {
    scenes
        .iter()
        .map(|scene| {
            let (map_box, _, _) = map_placement(scene);
            let mut px = [map_box[2] / 72.0 * dpi, map_box[3] / 72.0 * dpi];
            let long = px[0].max(px[1]);
            if long > f64::from(max_side) {
                px = px.map(|v| v * f64::from(max_side) / long);
            }
            let size = |v: f64| (v.round() as u32).clamp(1, max_side);
            let e = ground(scene);
            PagePlan {
                west: e.west,
                south: e.south,
                east: e.east,
                north: e.north,
                width: size(px[0]),
                height: size(px[1]),
            }
        })
        .collect()
}

/// A place as a fraction of the Web Mercator world: x east from 180° W, y south from the top,
/// with latitude held within `max_lat`.
fn world(lon: f64, lat: f64, max_lat: f64) -> [f64; 2] {
    let lat = lat.clamp(-max_lat, max_lat).to_radians();
    [
        (lon + 180.0) / 360.0,
        (1.0 - (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln() / std::f64::consts::PI) / 2.0,
    ]
}

/// A page's edges as world fractions: west, north, east, south. The map ends at 85°.
fn edges(west: f64, south: f64, east: f64, north: f64) -> [f64; 4] {
    let [x0, y0] = world(west, north, 85.051_128_78);
    let [x1, y1] = world(east, south, 85.051_128_78);
    [x0, y0, x1, y1]
}

/// A picture's edges as world fractions. Zoomed far out, a picture reaches past the end of the
/// map, so its latitudes are not held at 85° (y then runs below 0 or above 1).
fn picture_edges(at: &Bounds) -> [f64; 4] {
    let [x0, y0] = world(at.west, at.north, 89.999);
    let [x1, y1] = world(at.east, at.south, 89.999);
    [x0, y0, x1, y1]
}

/// The part of the page (first and last column, first and last row), in pixels.
type Span = [u32; 4];

/// The part two spans share, if any.
fn shared(a: &Span, b: &Span) -> Option<Span> {
    let s = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (s[0] <= s[2] && s[1] <= s[3]).then_some(s)
}

/// A copy of the page's pixels in `span`.
fn copy_of(canvas: &RgbImage, [x0, y0, x1, y1]: Span) -> RgbImage {
    image::imageops::crop_imm(canvas, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

/// Draws `shot`, which shows `at`, into `canvas`, which shows `page`. Each page pixel the picture
/// covers takes the picture's colour there (bilinear); the rest is left as it was. Returns the
/// page pixels covered, or `None` when the picture misses the page. `before` sees the page and
/// those pixels just before they are drawn.
fn paint(
    canvas: &mut RgbImage,
    page: &PagePlan,
    shot: &RgbImage,
    at: &Bounds,
    before: impl FnOnce(&RgbImage, Span),
) -> Option<Span> {
    let [px0, py0, px1, py1] = edges(page.west, page.south, page.east, page.north);
    let [mut cx0, cy0, mut cx1, cy1] = picture_edges(at);
    // The copy of the picture nearest the page, so both sides of the 180° meridian line up.
    let shift = (((px0 + px1) - (cx0 + cx1)) / 2.0).round();
    cx0 += shift;
    cx1 += shift;
    let (w, h) = (f64::from(canvas.width()), f64::from(canvas.height()));
    let (sw, sh) = (f64::from(shot.width()), f64::from(shot.height()));
    // Page pixel columns and rows whose centres the picture may cover.
    let col = |x: f64| (x - px0) / (px1 - px0) * w - 0.5;
    let row = |y: f64| (y - py0) / (py1 - py0) * h - 0.5;
    let i0 = col(cx0).ceil().max(0.0) as u32;
    let i1 = (col(cx1).floor().min(w - 1.0)).max(-1.0);
    let j0 = row(cy0).ceil().max(0.0) as u32;
    let j1 = (row(cy1).floor().min(h - 1.0)).max(-1.0);
    if i1 < f64::from(i0) || j1 < f64::from(j0) {
        return None;
    }
    let span = [i0, j0, i1 as u32, j1 as u32];
    before(canvas, span);
    let texel = |x: i64, y: i64| -> [f64; 3] {
        let x = x.clamp(0, i64::from(shot.width()) - 1) as u32;
        let y = y.clamp(0, i64::from(shot.height()) - 1) as u32;
        shot.get_pixel(x, y).0.map(f64::from)
    };
    for j in j0..=j1 as u32 {
        let wy = py0 + (f64::from(j) + 0.5) / h * (py1 - py0);
        let y = (wy - cy0) / (cy1 - cy0) * sh - 0.5;
        for i in i0..=i1 as u32 {
            let wx = px0 + (f64::from(i) + 0.5) / w * (px1 - px0);
            let x = (wx - cx0) / (cx1 - cx0) * sw - 0.5;
            let (fx, fy) = (x.floor(), y.floor());
            let (ax, ay) = (x - fx, y - fy);
            let (ix, iy) = (fx as i64, fy as i64);
            let (a, b) = (texel(ix, iy), texel(ix + 1, iy));
            let (c, d) = (texel(ix, iy + 1), texel(ix + 1, iy + 1));
            let mix = |k: usize| {
                let top = a[k] + (b[k] - a[k]) * ax;
                let bottom = c[k] + (d[k] - c[k]) * ax;
                (top + (bottom - top) * ay).round().clamp(0.0, 255.0) as u8
            };
            canvas.put_pixel(i, j, image::Rgb([mix(0), mix(1), mix(2)]));
        }
    }
    Some(span)
}

/// Whether `rects` (as `paint` returns) together cover every pixel of a `w` by `h` picture.
fn covers(rects: &[Span], w: u32, h: u32) -> bool {
    let cuts = |a: usize, b: usize, end: u32| {
        let mut v: Vec<u32> = vec![0, end];
        v.extend(rects.iter().flat_map(|r| [r[a], r[b] + 1]));
        v.retain(|&c| c <= end);
        v.sort_unstable();
        v.dedup();
        v
    };
    let (xs, ys) = (cuts(0, 2, w), cuts(1, 3, h));
    // Every rectangle edge is a cut, so each cell lies wholly inside or outside each rectangle.
    xs.windows(2).all(|x| {
        ys.windows(2).all(|y| {
            rects
                .iter()
                .any(|r| r[0] <= x[0] && x[1] - 1 <= r[2] && r[1] <= y[0] && y[1] - 1 <= r[3])
        })
    })
}

/// Whether the foot of the map carries Google's credit bar, which Google's map always shows there,
/// over open water too: at least three items of dark text on pale boxes (as in the data credit,
/// terms and report), one of them as long as a data credit. A page that did not load (as with no
/// network) or has not drawn yet is flat there, or shows placeholder artwork without that row.
fn shows_credit(bar: &RgbImage) -> bool {
    let items = bar_items(bar);
    items.len() >= 3 && items.iter().any(|(a, b)| b - a >= 4 * bar.height())
}

/// Most that a colour may differ, in each of red, green and blue, and still be the same colour.
const SAME_COLOUR: u8 = 10;
/// The grey of Google's page where its map has not drawn.
const NOT_DRAWN: [u8; 3] = [229, 227, 223];

fn same_colour(a: &[u8; 3], b: &[u8; 3], within: u8) -> bool {
    (0..3).all(|k| a[k].abs_diff(b[k]) <= within)
}

/// The one colour nearly all of a picture has, as Google's map has where it has not drawn, and as
/// open water or empty land also has. `None` for a picture with detail in it.
fn flat_colour(shot: &RgbImage) -> Option<[u8; 3]> {
    let (w, h) = shot.dimensions();
    let step = |n: u32| (n / 64).max(1);
    let samples: Vec<[u8; 3]> = (0..h)
        .step_by(step(h) as usize)
        .flat_map(|y| (0..w).step_by(step(w) as usize).map(move |x| (x, y)))
        .map(|(x, y)| shot.get_pixel(x, y).0)
        .collect();
    let median = |k: usize| {
        let mut v: Vec<u8> = samples.iter().map(|p| p[k]).collect();
        v.sort_unstable();
        v.get(v.len() / 2).copied()
    };
    let m = [median(0)?, median(1)?, median(2)?];
    let near = samples
        .iter()
        .filter(|p| same_colour(p, &m, SAME_COLOUR))
        .count();
    (near * 100 >= samples.len() * 97).then_some(m)
}

/// Whether two pictures of the same place show the same map there: at least half of it has the
/// same colours. Where a map has not drawn beside one that has, next to none of it does.
fn agree(a: &RgbImage, b: &RgbImage) -> bool {
    let same = a
        .pixels()
        .zip(b.pixels())
        .filter(|(p, q)| same_colour(&p.0, &q.0, SAME_COLOUR))
        .count();
    same * 2 >= a.pixels().len()
}

/// A 16 by 16 grey copy of a picture, to tell whether two pictures show the same thing.
fn thumbnail(shot: &RgbImage) -> Vec<u8> {
    let grey = image::imageops::grayscale(shot);
    image::imageops::resize(&grey, 16, 16, image::imageops::FilterType::Triangle).into_raw()
}

fn alike(a: &[u8], b: &[u8]) -> bool {
    let diff: u32 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u32::from(a.abs_diff(*b)))
        .sum();
    a.len() == b.len() && f64::from(diff) / a.len() as f64 <= 2.0
}

/// Whether two pictures show places at least a quarter of a picture apart.
fn apart(a: &Bounds, b: &Bounds) -> bool {
    let [ax0, ay0, ax1, ay1] = picture_edges(a);
    let [bx0, by0, bx1, by1] = picture_edges(b);
    // The world repeats east to west: pictures one world apart show the same place.
    let dx = ((ax0 + ax1) - (bx0 + bx1)).abs() / 2.0 % 1.0;
    let dx = dx.min(1.0 - dx);
    let dy = ((ay0 + ay1) - (by0 + by1)).abs() / 2.0;
    dx > (ax1 - ax0) / 4.0 || dy > (ay1 - ay0) / 4.0
}

/// The dark, sharp-edged pixels of a credit line: its text. Imagery shows through Google's credit
/// box, so the box's own shade varies from picture to picture; text is found by its contrast. The
/// outermost CSS pixel is left out: a bar drawn a pixel off lets the dark map edge into it.
fn text_mask(strip: &RgbImage) -> Vec<bool> {
    let (w, h) = strip.dimensions();
    let lum = |x: u32, y: u32| {
        let [r, g, b] = strip.get_pixel(x, y).0.map(u32::from);
        (r * 299 + g * 587 + b * 114) / 1000
    };
    let edge = (h / 14).max(1);
    let mut mask = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let inside = y >= edge && y + edge < h;
        for x in 0..w {
            let l = lum(x, y);
            let lightest = (y.saturating_sub(1)..(y + 2).min(h))
                .flat_map(|ny| (x.saturating_sub(1)..(x + 2).min(w)).map(move |nx| (nx, ny)))
                .map(|(nx, ny)| lum(nx, ny))
                .max()
                .unwrap_or(l);
            mask.push(inside && l < 128 && lightest >= l + 70);
        }
    }
    mask
}

/// The data credit ("Map data © … Imagery © …") out of Google's credit bar, without the links
/// beside it, and whether it was cut out. The bar's items are told apart by their text, as the
/// gaps between their boxes vanish over pale imagery. The bar reads: keyboard shortcuts, data
/// credit, terms, and, except with the map zoomed far out, report a map error. "Terms" is the
/// shortest of these, so whether the bar ends in it says where the credit is. The credit is taken
/// only when it is the widest item, or is short and follows the keyboard shortcuts link alone;
/// otherwise the whole bar is kept, so that a link is never printed in its place.
fn data_credit(bar: &RgbImage) -> (RgbImage, bool) {
    let (w, h) = bar.dimensions();
    let items = bar_items(bar);
    let width = |i: usize| items[i].1 - items[i].0;
    let n = items.len();
    let widest = (0..n).max_by_key(|&i| width(i));
    // How many items follow the credit: terms, or terms and the report link.
    let after = if n >= 2 && width(n - 1) < width(n - 2) {
        1
    } else {
        2
    };
    match n.checked_sub(after + 1) {
        Some(i) if widest == Some(i) || (after == 1 && i == 1 && widest == Some(0)) => {
            let pad = h * 5 / 14;
            let left = items[i].0.saturating_sub(pad);
            let right = (items[i].1 + pad + 1).min(w);
            let line = image::imageops::crop_imm(bar, left, 0, right - left, h).to_image();
            (line, true)
        }
        _ => (bar.clone(), false),
    }
}

/// Where each item's text in Google's credit bar starts and ends, left to right.
fn bar_items(bar: &RgbImage) -> Vec<(u32, u32)> {
    let (w, h) = bar.dimensions();
    let mask = text_mask(bar);
    // Word spaces are narrower than this; the padding between two items is wider.
    let max_space = h / 2;
    // Text never reaches as high as h / 8, where a box is pale: a darker column there is the
    // imagery in the gap between two boxes.
    let columns: Vec<u32> = (0..w)
        .filter(|&x| {
            let [r, g, b] = bar.get_pixel(x, h / 8).0.map(u32::from);
            (r * 299 + g * 587 + b * 114) / 1000 >= 170
                && (0..h).any(|y| mask[(y * w + x) as usize])
        })
        .collect();
    // Imagery in such a gap can be pale that high and dark below, which would join a link to the
    // credit. It shows as a sliver with a box's padding, wider than a word space, on both sides;
    // no letter of the credit stands that alone.
    let runs: Vec<&[u32]> = columns.chunk_by(|a, b| b - a == 1).collect();
    let alone = |i: usize| {
        let (run, apart) = (runs[i], h / 4);
        run.len() as u32 <= h / 7
            && i > 0
            && i + 1 < runs.len()
            && run[0] - runs[i - 1][runs[i - 1].len() - 1] > apart
            && runs[i + 1][0] - run[run.len() - 1] > apart
    };
    let mut items: Vec<(u32, u32)> = Vec::new();
    for &x in (0..runs.len()).filter(|&i| !alone(i)).flat_map(|i| runs[i]) {
        match items.last_mut() {
            Some((_, end)) if x - *end <= max_space => *end = x,
            _ => items.push((x, x)),
        }
    }
    items
}

/// Google's credit bar alone: the pale box at the right of the strip, without the imagery beside
/// it. It is followed leftwards along a row above its text, over the narrow gaps between its
/// parts. A strip with no such box is kept whole.
fn credit_bar(strip: &RgbImage) -> RgbImage {
    let (w, h) = strip.dimensions();
    let max_gap = h / 4;
    let (mut left, mut gap) = (w, 0);
    for x in (0..w).rev() {
        let [r, g, b] = strip.get_pixel(x, h / 8).0.map(u32::from);
        if (r * 299 + g * 587 + b * 114) / 1000 >= 140 {
            (left, gap) = (x, 0);
        } else {
            gap += 1;
            if gap > max_gap {
                break;
            }
        }
    }
    if w - left < h * 4 {
        return strip.clone();
    }
    image::imageops::crop_imm(strip, left, 0, w - left, h).to_image()
}

/// Google's credit line from one picture, with that picture's pixels per CSS pixel.
pub type Credit = (RgbImage, f64);

/// One credit line seen on a page: the picture, its pixels per CSS pixel, and whether the data
/// credit was cut out of Google's bar.
#[derive(Clone)]
struct Line {
    image: RgbImage,
    per_css: f64,
    cut: bool,
}

/// Most a line's pixels may differ, on average, from another's for the two to count as the same
/// line at once (the same text drawn again over different imagery behind it).
const SAME_LINE_TOLERANCE: f64 = 2.0;
/// How far, in pixels, the same line may sit from itself in two pictures (the page is placed at
/// fractions of a pixel, so the text lands a pixel or two off and is smoothed differently), and
/// how much wider or taller its cut-out may come out.
const SAME_LINE_SHIFT: i64 = 3;
/// The share of one line's text pixels that must lie on the other's (within a pixel) to be the
/// same line, both ways round, and the share every stretch about one letter wide must reach on its
/// own, so that one different word or letter in a long line is not lost among the rest.
const SAME_LINE_OVERLAP: f64 = 0.92;
const SAME_LINE_STRETCH: f64 = 0.8;
/// Blank pixels, with a thin rule in the middle, between two lines side by side in one credit.
const LINE_SEPARATOR: u32 = 7;
impl Line {
    fn from(credit: &Credit) -> Line {
        let (image, cut) = data_credit(&credit.0);
        Line {
            image,
            per_css: credit.1,
            cut,
        }
    }

    /// Whether `other` shows the same text at the same size. Pictures of one line taken on a real
    /// screen are rarely equal pixel for pixel: the cut-out can differ by a pixel in size, the text
    /// can sit a pixel off and be smoothed differently, and the imagery behind the box differs.
    /// Lines of the same size whose pixels hardly differ are the same at once; otherwise their text
    /// (the dark strokes) is compared, allowing a small shift. Different text, or a different size
    /// by more than a few pixels, is a different line, and every different line is kept.
    fn same_as(&self, other: &Line) -> bool {
        if (self.per_css - other.per_css).abs() > self.per_css.max(other.per_css) * 0.01 {
            return false;
        }
        if self.image.dimensions() == other.image.dimensions() {
            let total: u64 = self
                .image
                .as_raw()
                .iter()
                .zip(other.image.as_raw())
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            if (total as f64) / (self.image.as_raw().len().max(1) as f64) <= SAME_LINE_TOLERANCE {
                return true;
            }
        }
        let (aw, ah) = self.image.dimensions();
        let (bw, bh) = other.image.dimensions();
        let slack_w = SAME_LINE_SHIFT.max(i64::from(aw.max(bw)) / 50);
        if (i64::from(aw) - i64::from(bw)).abs() > slack_w
            || (i64::from(ah) - i64::from(bh)).abs() > SAME_LINE_SHIFT
        {
            return false;
        }
        let a = Ink::of(&self.image);
        let b = Ink::of(&other.image);
        match (a.count, b.count) {
            (0, 0) => return true,
            (0, _) | (_, 0) => return false,
            _ => {}
        }
        // The amount of text must be alike too, so that a line is not the same as a longer one.
        let (small, large) = (a.count.min(b.count), a.count.max(b.count));
        if (small as f64) < (large as f64) * 0.75 {
            return false;
        }
        (-SAME_LINE_SHIFT..=SAME_LINE_SHIFT).any(|dx| {
            (-SAME_LINE_SHIFT..=SAME_LINE_SHIFT).any(|dy| {
                a.lies_on(&b, dx, dy).is_some_and(|(all, worst)| {
                    all >= SAME_LINE_OVERLAP && worst >= SAME_LINE_STRETCH
                }) && b.lies_on(&a, -dx, -dy).is_some_and(|(all, worst)| {
                    all >= SAME_LINE_OVERLAP && worst >= SAME_LINE_STRETCH
                })
            })
        })
    }
}

/// The text pixels of a line, and the same grown by a pixel all round.
struct Ink {
    w: i64,
    h: i64,
    text: Vec<bool>,
    near: Vec<bool>,
    count: usize,
}

impl Ink {
    fn of(image: &RgbImage) -> Ink {
        let (w, h) = (i64::from(image.width()), i64::from(image.height()));
        let text = text_mask(image);
        let mut near = vec![false; text.len()];
        for y in 0..h {
            for x in 0..w {
                if text[(y * w + x) as usize] {
                    for ny in (y - 1).max(0)..(y + 2).min(h) {
                        for nx in (x - 1).max(0)..(x + 2).min(w) {
                            near[(ny * w + nx) as usize] = true;
                        }
                    }
                }
            }
        }
        let count = text.iter().filter(|t| **t).count();
        Ink {
            w,
            h,
            text,
            near,
            count,
        }
    }

    /// The share of this line's text that lies within a pixel of `other`'s text when this line is
    /// moved by (`dx`, `dy`), over the whole line and in its worst stretch about a letter wide
    /// that holds text.
    fn lies_on(&self, other: &Ink, dx: i64, dy: i64) -> Option<(f64, f64)> {
        let stretch = (self.h / 2).max(4);
        let n = (self.w / stretch + 1) as usize;
        let (mut hits, mut of) = (vec![0usize; n], vec![0usize; n]);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.text[(y * self.w + x) as usize] {
                    let (ox, oy) = (x + dx, y + dy);
                    let k = (x / stretch) as usize;
                    of[k] += 1;
                    if ox >= 0
                        && oy >= 0
                        && ox < other.w
                        && oy < other.h
                        && other.near[(oy * other.w + ox) as usize]
                    {
                        hits[k] += 1;
                    }
                }
            }
        }
        let all = hits.iter().sum::<usize>() as f64 / self.count.max(1) as f64;
        let worst = (0..n)
            .filter(|&k| of[k] >= 4)
            .map(|k| hits[k] as f64 / of[k] as f64)
            .fold(1.0, f64::min);
        Some((all, worst))
    }
}

/// Every different credit line a page's pictures showed, as one row over the map's bottom right. The lines are pictures, so the app cannot read which providers they
/// name, and Google asks for its credit "as it appears in the image": nothing is shortened, and a
/// line is left out only when another picture showed the same one. A line cut out of Google's bar
/// is used before a whole bar (which would carry Google's links). The lines sit side by side, in
/// one row no taller than a single line, at one scale, so the credit never grows downward over the
/// map; the row is made smaller to fit the map's width (see `draw_map_credit`) and no line is left
/// off, however small that makes the text. The page is never refused for how many lines there are.
fn combine(lines: &[Line], bare: bool) -> Result<Option<MapCredit>, String> {
    let any_cut = lines.iter().any(|l| l.cut);
    let kept: Vec<&Line> = lines.iter().filter(|l| l.cut == any_cut).collect();
    let Some(per_css) = kept.iter().map(|l| l.per_css).reduce(f64::max) else {
        return Ok(None);
    };
    let scale = PT_PER_CSS * CREDIT_SCALE;
    let sized: Vec<RgbImage> = kept
        .iter()
        .map(|l| {
            if (l.per_css - per_css).abs() < 1e-6 {
                l.image.clone()
            } else {
                let k = per_css / l.per_css;
                image::imageops::resize(
                    &l.image,
                    ((f64::from(l.image.width()) * k).round() as u32).max(1),
                    ((f64::from(l.image.height()) * k).round() as u32).max(1),
                    image::imageops::FilterType::Triangle,
                )
            }
        })
        .collect();
    let height = sized.iter().map(RgbImage::height).max().unwrap_or(1);
    let width = sized.iter().map(RgbImage::width).sum::<u32>()
        + LINE_SEPARATOR * (sized.len() as u32).saturating_sub(1);
    let mut row = RgbImage::from_pixel(width, height, image::Rgb(WHITE));
    let mut x = 0;
    for (k, img) in sized.iter().enumerate() {
        if k > 0 {
            // A thin grey rule in the middle of the gap tells the lines apart.
            let rule = x + LINE_SEPARATOR / 2;
            for y in 0..height {
                row.put_pixel(rule, y, image::Rgb([150, 150, 150]));
            }
            x += LINE_SEPARATOR;
        }
        let top = (height - img.height()) / 2;
        image::imageops::replace(&mut row, img, i64::from(x), i64::from(top));
        x += img.width();
    }
    Ok(Some(MapCredit {
        name: if bare {
            NAME.to_string()
        } else {
            String::new()
        },
        strip: super::imagery::encode(&row)?,
        size: [
            f64::from(width) / per_css * scale,
            f64::from(height) / per_css * scale,
        ],
    }))
}

/// Said when a picture of `page` (from 0) was taken before Google's map had drawn.
fn not_drawn(page: usize) -> String {
    format!(
        "Google's map did not finish drawing part of page {}, so no PDF was made. Check the \
         network connection, then try again.",
        page + 1
    )
}

/// Whether two pictures of one view show no more than stray differences: fewer than one pixel in a
/// thousand has changed. One map tile still to come changes far more than that.
fn still(a: &RgbImage, b: &RgbImage) -> bool {
    if a.dimensions() != b.dimensions() {
        return false;
    }
    let changed = a
        .pixels()
        .zip(b.pixels())
        .filter(|(p, q)| (0..3).any(|k| p.0[k].abs_diff(q.0[k]) > 16))
        .count();
    changed * 1000 < a.pixels().len()
}

/// The last look at a view whose map may still be drawing.
struct Look {
    page: usize,
    at: Bounds,
    shot: RgbImage,
    looks: u32,
}

/// A finished page: its imagery, the credit lines seen for it, and whether every picture of it was
/// one colour (open water or empty land).
type PageImagery = (Jpeg, Vec<Line>, bool);

/// Most that the preview's page may be zoomed in from the one its pictures were taken for before new
/// ones are taken.
const MOST_ENLARGED: f64 = 1.25;

/// A picture kept to draw the page again once the map has moved a little. Kept as it was taken:
/// compressing it would make every capture slower.
struct Kept {
    at: Bounds,
    shot: RgbImage,
    line: Line,
    flat: Option<[u8; 3]>,
}

/// The page being drawn: its imagery so far, the parts pictures covered, the one colour each of
/// them has if it has only one, and the credit lines seen for it.
struct Current {
    page: usize,
    canvas: RgbImage,
    covered: Vec<Span>,
    flat: Vec<Option<[u8; 3]>>,
    lines: Vec<Line>,
}

impl Current {
    fn new(page: usize, plan: &PagePlan) -> Current {
        Current {
            page,
            canvas: RgbImage::from_pixel(plan.width, plan.height, image::Rgb(WHITE)),
            covered: Vec::new(),
            flat: Vec::new(),
            lines: Vec::new(),
        }
    }

    fn add_line(&mut self, line: &Line) {
        if !self.lines.iter().any(|kept| kept.same_as(line)) {
            self.lines.push(line.clone());
        }
    }

    /// The page's imagery and credit lines, once its pictures cover it all and hold a map.
    fn finish(self) -> Result<PageImagery, String> {
        let Current {
            page,
            canvas,
            covered,
            flat,
            lines,
        } = self;
        if !covers(&covered, canvas.width(), canvas.height()) {
            return Err(format!(
                "Google's map did not cover all of page {}: the map could not be moved over \
                 part of it, or the window changed. Make the pages again.",
                page + 1
            ));
        }
        // With no drawn picture beside them to tell by, pictures that are all the grey Google
        // shows before its map draws hold no map. Any other one colour is water or empty land.
        if flat
            .iter()
            .all(|c| c.is_some_and(|c| same_colour(&c, &NOT_DRAWN, 3)))
        {
            return Err(format!(
                "Google's map was plain grey over all of page {}: it did not draw, or has \
                 nothing to show there. Try again, or untick \"Include the map imagery\".",
                page + 1
            ));
        }
        let bare = flat.iter().all(Option::is_some);
        Ok((super::imagery::encode(&canvas)?, lines, bare))
    }
}

/// One picture taken: where, a small grey copy of it, and whether it is nearly one colour.
struct Seen {
    at: Bounds,
    thumb: Vec<u8>,
    flat: bool,
}

/// The pages of one print over Google's map and the pictures taken for them so far, page by page,
/// in order. A session belongs to one print: its number, the Google map it was started for, the
/// online-maps consent it was started under and where the map sat in the window. Pictures and the
/// print that uses them must name the same session, under the same consent.
pub struct Session {
    id: u64,
    source: String,
    epoch: u64,
    frame: Frame,
    plans: Vec<PagePlan>,
    done: Vec<Option<PageImagery>>,
    current: Option<Current>,
    captures: usize,
    seen: Vec<Seen>,
    look: Option<Look>,
    /// The pictures themselves, for a preview whose map may move a little; `None` for a file to save.
    kept: Option<Vec<Kept>>,
}

impl Session {
    pub fn new(id: u64, source: &str, epoch: u64, frame: Frame, plans: Vec<PagePlan>) -> Session {
        Session {
            id,
            source: source.to_string(),
            epoch,
            frame,
            done: vec![None; plans.len()],
            plans,
            current: None,
            captures: 0,
            seen: Vec::new(),
            look: None,
            kept: None,
        }
    }

    /// Keeps the pictures too, so the preview can be drawn again after a small move (see `moved`).
    pub fn for_preview(mut self) -> Session {
        self.kept = Some(Vec::new());
        self
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn plans(&self) -> &[PagePlan] {
        &self.plans
    }

    /// Whether Google's map has finished drawing this view of `page`, so the picture can be added:
    /// its credit bar shows and the picture is the same as the last look at the view. Otherwise the
    /// view is to be looked at again. After `MAX_LOOKS` a map that still changes is refused, and one
    /// with no credit bar is left for `add` to refuse.
    pub fn settled(
        &mut self,
        page: usize,
        shot: &RgbImage,
        at: Bounds,
        credit: &Credit,
    ) -> Result<bool, String> {
        let last = self.look.take().filter(|l| l.page == page && l.at == at);
        let looks = last.as_ref().map_or(0, |l| l.looks) + 1;
        let credited = shows_credit(&credit.0);
        if credited && last.is_some_and(|l| still(&l.shot, shot)) {
            return Ok(true);
        }
        if looks >= MAX_LOOKS {
            return if credited {
                Err(not_drawn(page))
            } else {
                Ok(true)
            };
        }
        self.look = Some(Look {
            page,
            at,
            shot: shot.clone(),
            looks,
        });
        Ok(false)
    }

    /// Adds one picture of `page`: `shot` is the map's usable part, which shows `at`, and
    /// `credit` Google's credit line from the same picture. The different lines a page's
    /// pictures show are all printed, as one credit (see `combine`). A page's pictures come together:
    /// moving on to another page finishes the one before. Refused when the place does not match
    /// the part of the window kept, misses the page, has nothing written at its foot (see `shows_credit`),
    /// or is one colour where a picture beside it shows something else (its map had not drawn).
    pub fn add(
        &mut self,
        page: usize,
        shot: &RgbImage,
        at: Bounds,
        credit: Credit,
    ) -> Result<(), String> {
        at.check()?;
        let plan = *self
            .plans
            .get(page)
            .ok_or("That page is not part of this PDF.")?;
        if self.captures >= MAX_CAPTURES {
            return Err(format!(
                "Google's map took more than {MAX_CAPTURES} pictures for this file. Print fewer \
                 or smaller pages."
            ));
        }
        let [x0, y0, x1, y1] = picture_edges(&at);
        let [_, _, uw, uh] = self.frame.usable();
        let ratio = ((x1 - x0) / (y1 - y0)) / (uw / uh);
        if !(0.98..=1.02).contains(&ratio) {
            return Err(
                "The map's position did not match the part of the window captured. \
                        Keep the map facing north and flat, then try again."
                    .into(),
            );
        }
        if !shows_credit(&credit.0) {
            return Err(format!(
                "Google's map did not load for page {}, so no PDF was made. Check the network \
                 connection and that Google's map shows in the window, then try again.",
                page + 1
            ));
        }
        let flat = flat_colour(shot);
        if self.current.as_ref().is_some_and(|c| c.page != page) {
            self.finish_current()?;
        }
        if self.done[page].is_some() {
            return Err("That page's map was already captured. Make the pages again.".into());
        }
        let current = self
            .current
            .get_or_insert_with(|| Current::new(page, &plan));
        // Pictures beside each other share a strip of the map. What it showed before this picture,
        // wherever this picture or the other one is a single colour.
        let mut strips: Vec<(Span, RgbImage)> = Vec::new();
        let (parts, flats) = (&current.covered, &current.flat);
        let covered = paint(&mut current.canvas, &plan, shot, &at, |canvas, span| {
            strips.extend(
                parts
                    .iter()
                    .zip(flats)
                    .filter(|(_, other)| flat.is_some() || other.is_some())
                    .filter_map(|(part, _)| shared(part, &span))
                    .map(|strip| (strip, copy_of(canvas, strip))),
            );
        })
        .ok_or_else(|| {
            format!(
                "A picture of Google's map was outside page {}. Make the pages again.",
                page + 1
            )
        })?;
        if strips
            .iter()
            .any(|(strip, was)| !agree(was, &copy_of(&current.canvas, *strip)))
        {
            return Err(not_drawn(page));
        }
        current.covered.push(covered);
        current.flat.push(flat);
        let line = Line::from(&credit);
        current.add_line(&line);
        if let Some(kept) = &mut self.kept {
            kept.push(Kept {
                at,
                shot: shot.clone(),
                line,
                flat,
            });
        }
        self.seen.push(Seen {
            at,
            thumb: thumbnail(shot),
            flat: flat.is_some(),
        });
        self.captures += 1;
        Ok(())
    }

    fn finish_current(&mut self) -> Result<(), String> {
        if let Some(current) = self.current.take() {
            let page = current.page;
            self.done[page] = Some(current.finish()?);
        }
        Ok(())
    }

    /// Page `k` drawn again from the pictures kept, now that it shows `plan`: its imagery, and the
    /// credit lines of the pictures that reach it. Refused when they do not cover it all, or it is
    /// zoomed in past `MOST_ENLARGED`.
    fn moved(&self, k: usize, plan: &PagePlan) -> Result<PageImagery, String> {
        let detail = |p: &PagePlan| f64::from(p.width) / (p.east - p.west);
        if detail(plan) > detail(&self.plans[k]) * MOST_ENLARGED {
            return Err(
                "The map was zoomed in past Google's pictures. Make the page again.".into(),
            );
        }
        let mut page = Current::new(k, plan);
        for kept in self.kept.iter().flatten() {
            if let Some(span) = paint(&mut page.canvas, plan, &kept.shot, &kept.at, |_, _| {}) {
                page.covered.push(span);
                page.flat.push(kept.flat);
                page.add_line(&kept.line);
            }
        }
        page.finish()
    }

    /// Whether pictures of different places all show the same thing, as when Google shows a sign-in,
    /// consent or error page wherever its map is moved. Some matching pictures among others are
    /// parts of the map that look the same, such as open sea, and so are pictures of one colour.
    fn shows_one_thing(&self) -> bool {
        let Some(first) = self.seen.first() else {
            return false;
        };
        self.seen
            .iter()
            .all(|s| !s.flat && alike(&s.thumb, &first.thumb))
            && self
                .seen
                .iter()
                .any(|a| self.seen.iter().any(|b| apart(&a.at, &b.at)))
    }

    /// Puts the captured imagery under each page, with Google's credit over it. Refused when the
    /// pages are no longer the ones captured, a page is not wholly covered or has no map drawn, or
    /// every picture shows the same thing. The imagery stays in the session, so the same pages with
    /// another title can be made without new pictures. For a preview, so can a page a little way off.
    pub fn finish(&mut self, scenes: &mut [Scene], dpi: f64, max_side: u32) -> Result<(), String> {
        let pages = plans(scenes, dpi, max_side);
        if pages != self.plans && (self.kept.is_none() || pages.len() != self.plans.len()) {
            return Err(
                "The pages changed while Google's map was being captured. Make the pages again."
                    .into(),
            );
        }
        self.finish_current()?;
        if self.shows_one_thing() {
            return Err(
                "Google's map showed the same picture for every place, so it was not showing \
                 the map (perhaps a sign-in, consent or error page). Check Google's map in the \
                 window, then try again."
                    .into(),
            );
        }
        for (k, scene) in scenes.iter_mut().enumerate() {
            let done = self.done[k].as_ref().ok_or(
                "Google's map was not captured for every page. Make the pages again, and keep the \
                 map on screen until it is done.",
            )?;
            let (jpeg, lines, bare) = if pages[k] == self.plans[k] {
                done.clone()
            } else {
                self.moved(k, &pages[k])?
            };
            scene.map_credit = combine(&lines, bare)?;
            scene.backdrop = Some(jpeg);
        }
        Ok(())
    }
}

/// The part of a window picture that `rect` covers, in CSS pixels of a `viewport` of that size,
/// and the picture's pixels per CSS pixel.
pub fn crop(
    shot: &RgbImage,
    viewport: [f64; 2],
    rect: [f64; 4],
) -> Result<(RgbImage, f64), String> {
    let [vw, vh] = viewport;
    let [x, y, w, h] = rect;
    let usable = [vw, vh, x, y, w, h].iter().all(|v| v.is_finite())
        && vw >= 1.0
        && vh >= 1.0
        && x >= 0.0
        && y >= 0.0
        && w >= 1.0
        && h >= 1.0
        && x + w <= vw + 0.5
        && y + h <= vh + 0.5;
    if !usable {
        return Err("The map's place in the window was not usable.".into());
    }
    let sx = f64::from(shot.width()) / vw;
    let sy = f64::from(shot.height()) / vh;
    // A window picture is the window at one scale; a picture of another shape was taken after
    // the window changed.
    if (sx - sy).abs() > sx.max(sy) * 0.02 {
        return Err(FRAME_CHANGED.into());
    }
    let px = |v: f64, s: f64, max: u32| ((v * s).round().max(0.0) as u32).min(max);
    let (x0, y0) = (px(x, sx, shot.width()), px(y, sy, shot.height()));
    let (x1, y1) = (px(x + w, sx, shot.width()), px(y + h, sy, shot.height()));
    if x1 <= x0 || y1 <= y0 {
        return Err("The window picture was empty.".into());
    }
    let part = image::imageops::crop_imm(shot, x0, y0, x1 - x0, y1 - y0).to_image();
    Ok((part, sx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::{Extent, Page, Paper};

    fn scene(extent: Extent) -> Scene {
        Scene {
            title: String::new(),
            subtitle: String::new(),
            attribution: Vec::new(),
            page: Page {
                paper: Paper::Letter,
                landscape: true,
                margin_pt: 36.0,
            },
            extent,
            bearing: 0.0,
            photos: Vec::new(),
            drawings: Vec::new(),
            outlines: Vec::new(),
            backdrop: None,
            map_credit: None,
            items: Default::default(),
        }
    }

    fn town() -> Extent {
        Extent {
            west: -73.91,
            south: 40.69,
            east: -73.89,
            north: 40.71,
        }
    }

    /// A strip four times as wide as it is tall, on the equator, so two 2:1 views cover it.
    fn strip_area() -> Extent {
        Extent {
            west: 0.0,
            south: 0.0,
            east: 0.04,
            north: 0.01,
        }
    }

    /// The map 476 by 348 CSS pixels at the window's top left: its usable part is 400 by 200.
    fn frame() -> Frame {
        Frame {
            map: [0.0, 0.0, 476.0, 348.0],
            viewport: [800.0, 600.0],
        }
    }

    fn session(plans: Vec<PagePlan>) -> Session {
        Session::new(7, "google", 3, frame(), plans)
    }

    /// A 2:1 view centred at `lon`, `lat`, `w` degrees wide (near the equator).
    fn view(lon: f64, lat: f64, w: f64) -> Bounds {
        Bounds {
            west: lon - w / 2.0,
            east: lon + w / 2.0,
            south: lat - w / 4.0,
            north: lat + w / 4.0,
        }
    }

    /// The west and east halves of `strip_area`, each overhanging a little.
    fn halves() -> [Bounds; 2] {
        [view(0.01, 0.005, 0.022), view(0.03, 0.005, 0.022)]
    }

    fn solid(c: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(40, 20, image::Rgb(c))
    }

    /// One colour with a line across it, so it is not nearly one colour.
    fn lined(c: [u8; 3]) -> RgbImage {
        let mut shot = solid(c);
        for y in 0..20 {
            for x in 4..7 {
                shot.put_pixel(x, y, image::Rgb([c[0] / 2, c[1] / 2, c[2] / 2]));
            }
        }
        shot
    }

    /// A picture with detail in it, as real imagery has; `seed` makes it differ.
    fn textured(seed: u32) -> RgbImage {
        RgbImage::from_fn(80, 40, |x, y| {
            let v = ((x * 7 + y * 13 + seed * 31).wrapping_mul(2_654_435_761) >> 24) as u8;
            image::Rgb([v, v / 2, 255 - v])
        })
    }

    /// A credit line: white, with dark "text" blocks at `words` (x positions).
    fn credit(words: &[u32]) -> Credit {
        let mut strip = RgbImage::from_pixel(120, 10, image::Rgb(WHITE));
        for &x in words {
            for dx in 0..8 {
                for y in 3..7 {
                    strip.put_pixel(x + dx, y, image::Rgb([40, 40, 40]));
                }
            }
        }
        (strip, 1.0)
    }

    fn plain() -> Credit {
        (
            bar(&[(90, 2), (180, 3), (41, 1), (101, 4)], [50, 60, 40]),
            1.0,
        )
    }

    fn backdrop(scene: &Scene) -> RgbImage {
        image::load_from_memory(&scene.backdrop.as_ref().unwrap().bytes)
            .unwrap()
            .to_rgb8()
    }

    #[test]
    fn a_turned_page_is_pictured_over_the_upright_box_round_it() {
        let north_up = scene(town());
        let mut turned = scene(town());
        turned.bearing = 30.0;
        let (a, b) = (
            plans(&[north_up], 72.0, 4000)[0],
            plans(&[turned], 72.0, 4000)[0],
        );
        assert!(b.west < a.west && b.east > a.east);
        assert!(b.south < a.south && b.north > a.north);
        assert!(b.width > a.width && b.height > a.height);
        // Ground per pixel is as on the north-up page, so the picture is turned, not stretched.
        let across = |p: &PagePlan| (p.east - p.west) / f64::from(p.width);
        assert!((across(&a) / across(&b) - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_turn_that_reaches_past_the_end_of_the_map_is_refused() {
        let mut s = scene(Extent {
            west: -170.0,
            south: -84.0,
            east: 170.0,
            north: 84.0,
        });
        assert!(turn_fits(&s).is_ok());
        s.bearing = 45.0;
        assert!(turn_fits(&s).unwrap_err().contains("Zoom in"));
    }

    #[test]
    fn a_view_settles_only_when_two_looks_match_and_the_credit_shows() {
        let mut s = session(plans(&[scene(strip_area())], 72.0, 4000));
        let [west, east] = halves();
        let flat = (RgbImage::from_pixel(600, 14, image::Rgb(WHITE)), 1.0);
        // Drawn alike twice, but with no credit bar: Google's page has not drawn yet.
        assert!(!s.settled(0, &solid([229, 227, 223]), west, &flat).unwrap());
        assert!(!s.settled(0, &solid([229, 227, 223]), west, &flat).unwrap());
        // One tile still to come, then drawn, then the same again.
        let mut part = textured(1);
        for y in 0..10 {
            for x in 0..10 {
                part.put_pixel(x, y, image::Rgb([229, 227, 223]));
            }
        }
        let mut look = |shot: &RgbImage, at: Bounds| s.settled(0, shot, at, &plain()).unwrap();
        assert!(!look(&part, west));
        assert!(!look(&textured(1), west));
        assert!(look(&textured(1), west));
        // Another view never settles on the last look at this one.
        assert!(!look(&textured(1), west));
        assert!(!look(&textured(1), east));
    }

    #[test]
    fn a_view_that_never_settles_is_refused_in_the_end() {
        let mut s = session(plans(&[scene(strip_area())], 72.0, 4000));
        let at = halves()[0];
        for i in 1..MAX_LOOKS {
            assert_eq!(s.settled(0, &textured(i), at, &plain()), Ok(false));
        }
        let err = s.settled(0, &textured(MAX_LOOKS), at, &plain());
        assert!(err.unwrap_err().contains("did not finish drawing"));
        // Without the credit bar the picture itself is refused, as a map that did not load.
        let flat = (RgbImage::from_pixel(600, 14, image::Rgb(WHITE)), 1.0);
        while !s.settled(0, &textured(1), at, &flat).unwrap() {}
        assert!(s.add(0, &textured(1), at, flat).is_err());
    }

    #[test]
    fn a_picture_without_googles_credit_is_refused() {
        // With no network the map is an error page: nothing like Google's bar along its foot.
        let flat = || RgbImage::from_pixel(476, 14, image::Rgb([229, 227, 223]));
        let dark = image::Rgb([35, 36, 40]);
        // The dark window behind the map's rounded corners.
        let mut corners = flat();
        for k in 0..8 {
            for x in 0..8 - k {
                for x in [x, 475 - x] {
                    corners.put_pixel(x, 13 - k, dark);
                }
            }
        }
        // Placeholder artwork: one small dark patch, then one repeated along the foot.
        let patches = |lefts: &[u32]| {
            let mut strip = flat();
            for &left in lefts {
                for x in left..left + 4 {
                    for y in 8..12 {
                        strip.put_pixel(x, y, dark);
                    }
                }
            }
            strip
        };
        let one = patches(&[200]);
        let many = patches(&[40, 160, 280, 400]);
        // Patches so close that they read as one long item.
        let dense: Vec<u32> = (10..460).step_by(8).collect();
        for strip in [flat(), corners, one, many, patches(&dense)] {
            let mut scenes = vec![scene(strip_area())];
            let mut s = session(plans(&scenes, 50.0, 4000));
            let [west, _] = halves();
            let err = s.add(0, &textured(1), west, (strip, 1.0)).unwrap_err();
            assert!(err.contains("did not load"), "{err}");
            assert!(s.finish(&mut scenes, 50.0, 4000).is_err());
        }
    }

    #[test]
    fn a_page_is_sized_from_its_map_box_and_capped() {
        let p = plans(&[scene(town())], 200.0, 4000)[0];
        assert!(p.width > 900 && p.height > 1200, "{p:?}");
        let small = plans(&[scene(town())], 200.0, 500)[0];
        assert_eq!(small.width.max(small.height), 500);
    }

    #[test]
    fn open_water_keeps_the_typed_google_name() {
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        let [west, east] = halves();
        s.add(0, &solid([20, 60, 120]), west, plain()).unwrap();
        s.add(0, &solid([20, 60, 120]), east, plain()).unwrap();
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        assert_eq!(scenes[0].map_credit.as_ref().unwrap().name, "Google");
    }

    #[test]
    fn two_pictures_fill_their_halves_and_the_credit_goes_over_the_map_only() {
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        let [west, east] = halves();
        s.add(0, &lined([200, 0, 0]), west, plain()).unwrap();
        s.add(0, &lined([0, 0, 200]), east, plain()).unwrap();
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        // The same page under another title is made from the same pictures; another page is not.
        let mut again = vec![scene(strip_area())];
        again[0].title = "Another title".into();
        s.finish(&mut again, 50.0, 4000).unwrap();
        assert_eq!(
            again[0].backdrop.as_ref().unwrap().bytes,
            scenes[0].backdrop.as_ref().unwrap().bytes
        );
        let mut other = vec![scene(strip_area())];
        other[0].page.margin_pt = 72.0;
        assert!(s.finish(&mut other, 50.0, 4000).is_err());
        let img = backdrop(&scenes[0]);
        let (w, h) = img.dimensions();
        let left = img.get_pixel(w / 4, h / 2).0;
        let right = img.get_pixel(3 * w / 4, h / 2).0;
        assert!(left[0] > 150 && left[2] < 60, "{left:?}");
        assert!(right[2] > 150 && right[0] < 60, "{right:?}");
        // One credit, over the map: nothing similar in the footer, and the imagery is untouched
        // by it (the corner is still the east picture's colour).
        assert!(scenes[0].attribution.is_empty());
        let corner = img.get_pixel(w - 1, h - 1).0;
        assert!(corner[2] > 150 && corner[0] < 60, "{corner:?}");
        let credit = scenes[0].map_credit.as_ref().unwrap();
        // Over a drawn map the line's own "Google" is the credit; nothing is typed beside it.
        assert_eq!(credit.name, "");
        // The data credit cut out of the 14 pixel bar, at two thirds of its screen size.
        let wide = f64::from(data_credit(&plain().0).0.width());
        assert_eq!(credit.size, [wide * 0.5, 7.0]);
    }

    #[test]
    fn a_picture_across_the_antimeridian_lands_on_the_page() {
        let e = Extent {
            west: 179.98,
            south: -0.005,
            east: 180.02,
            north: 0.005,
        };
        let mut scenes = vec![scene(e)];
        let mut s = session(plans(&scenes, 30.0, 4000));
        // The window reports the same place a world to the west, in two views.
        s.add(0, &solid([0, 150, 0]), view(-180.01, 0.0, 0.022), plain())
            .unwrap();
        s.add(0, &solid([0, 150, 0]), view(-179.99, 0.0, 0.022), plain())
            .unwrap();
        s.finish(&mut scenes, 30.0, 4000).unwrap();
        let img = backdrop(&scenes[0]);
        let c = img.get_pixel(img.width() / 2, img.height() / 2).0;
        assert!(c[1] > 110 && c[0] < 60, "{c:?}");
    }

    #[test]
    fn a_page_not_wholly_covered_is_refused() {
        // G2: a view the map could not reach (or a resized window) leaves part of the page bare.
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        s.add(0, &textured(1), halves()[0], plain()).unwrap();
        let err = s.finish(&mut scenes, 50.0, 4000).unwrap_err();
        assert!(err.contains("did not cover all of page 1"), "{err}");
        assert!(scenes[0].backdrop.is_none());
    }

    #[test]
    fn a_picture_that_misses_the_page_is_refused() {
        // G2: a disjoint shot adds nothing and is refused, not left as white.
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        let err = s
            .add(0, &textured(1), view(10.0, 10.0, 0.022), plain())
            .unwrap_err();
        assert!(err.contains("outside page 1"), "{err}");
    }

    #[test]
    fn a_place_whose_shape_differs_from_the_window_part_kept_is_refused() {
        // G2 and G3: the place must have the shape of the part of the window native code keeps.
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        let mut tall = view(0.01, 0.005, 0.022);
        tall.north += 0.003;
        let err = s.add(0, &textured(1), tall, plain()).unwrap_err();
        assert!(err.contains("did not match"), "{err}");
    }

    #[test]
    fn coverage_counts_every_rectangle_and_finds_a_one_pixel_gap() {
        assert!(covers(&[[0, 0, 9, 4], [10, 0, 19, 4]], 20, 5));
        assert!(covers(&[[0, 0, 12, 4], [8, 0, 19, 4]], 20, 5));
        assert!(!covers(&[[0, 0, 8, 4], [10, 0, 19, 4]], 20, 5));
        assert!(!covers(&[[0, 0, 19, 3]], 20, 5));
        assert!(!covers(&[], 20, 5));
    }

    const SEA: [u8; 3] = [144, 218, 238];

    /// What `at` shows of a small world: from 0° east, sea, land, sea and land again, each 0.02°
    /// wide. With `shoals`, both seas have the same shallows, so neither is one colour.
    fn coast(at: Bounds, shoals: bool) -> RgbImage {
        RgbImage::from_fn(88, 44, |x, y| {
            let lon = at.west + (f64::from(x) + 0.5) / 88.0 * (at.east - at.west);
            let from_mid_sea = ((lon + 0.01).rem_euclid(0.04) - 0.02).abs();
            image::Rgb(if from_mid_sea >= 0.0115 {
                let v = (((lon * 4000.0).round() as u32 * 7 + y * 13).wrapping_mul(2_654_435_761)
                    >> 25) as u8;
                [100 + v, 90 + v, 60 + v / 2]
            } else if shoals && from_mid_sea < 0.002 {
                [170, 230, 240]
            } else {
                SEA
            })
        })
    }

    /// A page of that small world, and the four pictures that cover it: sea, land, sea, land.
    fn coast_page() -> (Vec<Scene>, [Bounds; 4]) {
        let mut area = strip_area();
        area.east = 0.08;
        (
            vec![scene(area)],
            [0.01, 0.03, 0.05, 0.07].map(|lon| view(lon, 0.005, 0.022)),
        )
    }

    /// Takes `shots` over the coast page and puts them under it.
    fn capture(shots: [(RgbImage, Credit); 4]) -> Result<(), String> {
        let (mut scenes, places) = coast_page();
        let mut s = session(plans(&scenes, 50.0, 4000));
        for ((shot, credit), at) in shots.into_iter().zip(places) {
            s.add(0, &shot, at, credit)?;
        }
        s.finish(&mut scenes, 50.0, 4000)
    }

    #[test]
    fn pictures_that_match_among_others_are_kept() {
        // Seen with a whole-world street map: two pictures of open ocean look the same.
        for shoals in [true, false] {
            let shots = coast_page().1.map(|at| coast(at, shoals));
            assert!(alike(&thumbnail(&shots[0]), &thumbnail(&shots[2])));
            assert!(!alike(&thumbnail(&shots[0]), &thumbnail(&shots[1])));
            assert_eq!(flat_colour(&shots[0]).is_none(), shoals);
            capture(shots.map(|shot| (shot, plain()))).unwrap();
        }
    }

    #[test]
    fn one_picture_that_did_not_draw_among_good_ones_is_refused() {
        let good = || coast_page().1.map(|at| (coast(at, false), plain()));
        capture(good()).unwrap();
        for k in 0..4 {
            // Google's credit shows but its map is still grey, white or black.
            for blank in [NOT_DRAWN, WHITE, [0, 0, 0]] {
                let mut shots = good();
                shots[k].0 = solid(blank);
                let err = capture(shots).unwrap_err();
                assert!(err.contains("did not finish drawing"), "{k}: {err}");
            }
            // An error page has no credit bar along its foot.
            let mut shots = good();
            let bare = RgbImage::from_pixel(600, 14, image::Rgb(WHITE));
            shots[k] = (textured(9), (bare, 1.0));
            let err = capture(shots).unwrap_err();
            assert!(err.contains("did not load"), "{k}: {err}");
        }
    }

    /// A preview of `area` from the four coast pictures, the first with a credit of its own, and
    /// what it makes of the page once the map shows `next`.
    fn preview_moved(area: Extent, next: Extent) -> Result<Scene, String> {
        let first = bar(&[(90, 2), (260, 9), (41, 1), (101, 4)], [50, 60, 40]);
        let mut scenes = vec![scene(area)];
        let mut s = session(plans(&scenes, 50.0, 4000)).for_preview();
        for (k, at) in coast_page().1.into_iter().enumerate() {
            let credit = if k == 0 {
                (first.clone(), 1.0)
            } else {
                plain()
            };
            s.add(0, &coast(at, true), at, credit)?;
        }
        s.finish(&mut scenes, 50.0, 4000)?;
        let mut moved = vec![scene(next)];
        s.finish(&mut moved, 50.0, 4000)?;
        Ok(moved.remove(0))
    }

    /// The middle of the small world, reached by all four pictures.
    fn middle() -> Extent {
        Extent {
            west: 0.0205,
            south: 0.0,
            east: 0.0595,
            north: 0.01,
        }
    }

    #[test]
    fn a_preview_moved_a_little_is_drawn_from_the_same_pictures() {
        let mut next = middle();
        next.west += 0.003;
        next.east += 0.003;
        let moved = preview_moved(middle(), next).unwrap();
        // The same page, from pictures taken for it.
        let mut fresh = vec![scene(next)];
        let mut s = session(plans(&fresh, 50.0, 4000));
        for at in &coast_page().1[1..] {
            s.add(0, &coast(*at, true), *at, plain()).unwrap();
        }
        s.finish(&mut fresh, 50.0, 4000).unwrap();
        let (a, b) = (backdrop(&moved), backdrop(&fresh[0]));
        assert_eq!(a.dimensions(), b.dimensions());
        let off: u64 = a
            .as_raw()
            .iter()
            .zip(b.as_raw())
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        assert!(off == 0, "{off}");
        // The first picture no longer reaches the page, so its credit is not on it.
        let credit = |s: &Scene| s.map_credit.as_ref().unwrap().size;
        assert_eq!(credit(&moved), credit(&fresh[0]));
        let still = preview_moved(middle(), middle()).unwrap();
        assert!(credit(&still)[0] > credit(&moved)[0]);
    }

    #[test]
    fn a_preview_moved_past_its_pictures_or_zoomed_in_needs_new_ones() {
        let grown = |by: f64| {
            let e = middle();
            Extent {
                west: e.west - by,
                east: e.east + by,
                ..e
            }
        };
        assert!(preview_moved(middle(), grown(0.01)).is_ok());
        assert!(preview_moved(middle(), grown(-0.003)).is_ok());
        let err = preview_moved(middle(), grown(-0.006)).err().unwrap();
        assert!(err.contains("zoomed in"), "{err}");
        for by in [0.03, -0.03] {
            let mut far = middle();
            far.west += by;
            far.east += by;
            let err = preview_moved(middle(), far).err().unwrap();
            assert!(err.contains("did not cover"), "{err}");
        }
    }

    #[test]
    fn a_file_to_save_is_never_drawn_from_pictures_of_another_view() {
        let mut scenes = vec![scene(middle())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        for at in coast_page().1 {
            s.add(0, &coast(at, true), at, plain()).unwrap();
        }
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        scenes[0].extent.west += 0.001;
        scenes[0].extent.east += 0.001;
        let err = s.finish(&mut scenes, 50.0, 4000).unwrap_err();
        assert!(err.contains("changed"), "{err}");
    }

    #[test]
    fn a_page_of_one_colour_is_kept_unless_it_is_googles_empty_grey() {
        let small = Extent {
            west: 0.0,
            south: 0.0,
            east: 0.02,
            north: 0.01,
        };
        let page = |area: Extent, places: &[Bounds], colour: [u8; 3]| {
            let mut scenes = vec![scene(area)];
            let mut s = session(plans(&scenes, 50.0, 4000));
            for at in places {
                s.add(0, &solid(colour), *at, plain())?;
            }
            s.finish(&mut scenes, 50.0, 4000)
        };
        let [west, _] = halves();
        for colour in [SEA, [248, 247, 247], [10, 25, 50]] {
            page(small, &[west], colour).unwrap();
            page(strip_area(), &halves(), colour).unwrap();
        }
        for result in [
            page(small, &[west], NOT_DRAWN),
            page(strip_area(), &halves(), NOT_DRAWN),
        ] {
            let err = result.unwrap_err();
            assert!(err.contains("plain grey"), "{err}");
        }
    }

    #[test]
    fn a_nearly_one_colour_picture_is_told_from_one_with_detail() {
        assert_eq!(flat_colour(&solid([0, 0, 0])), Some([0, 0, 0]));
        assert_eq!(flat_colour(&textured(9)), None);
        assert_eq!(flat_colour(&lined(SEA)), None);
    }

    #[test]
    fn pictures_one_world_apart_show_the_same_place() {
        let at = |west: f64| Bounds {
            west,
            south: -10.0,
            east: west + 100.0,
            north: 10.0,
        };
        assert!(!apart(&at(-200.0), &at(160.0)));
        assert!(apart(&at(-200.0), &at(-20.0)));
    }

    #[test]
    fn a_picture_reaching_past_the_end_of_the_map_keeps_its_shape() {
        let at = Bounds {
            west: -60.0,
            south: 60.0,
            east: 60.0,
            north: 87.0,
        };
        let [_, y0, _, _] = picture_edges(&at);
        assert!(y0 < 0.0);
        let [_, held, _, _] = edges(at.west, at.south, at.east, at.north);
        assert!(held.abs() < 1e-9);
    }

    #[test]
    fn one_picture_shown_for_every_place_is_refused() {
        // G1: a consent or error page looks the same wherever the map is moved.
        let err = capture([4; 4].map(|seed| (textured(seed), plain()))).unwrap_err();
        assert!(err.contains("same picture for every place"), "{err}");
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        for at in halves() {
            s.add(0, &textured(4), at, plain()).unwrap();
        }
        assert!(s.finish(&mut scenes, 50.0, 4000).is_err());
    }

    /// Pages whose maps are wide, to see lines fit beside each other.
    fn credit_of(lines: &[u32], scenes: &mut [Scene]) -> MapCredit {
        let item = |words: u32| (60 + 40 * words, words);
        let mut s = session(plans(scenes, 50.0, 4000));
        let [west, east] = halves();
        let views = [
            west,
            east,
            view(0.02, 0.005, 0.022),
            view(0.015, 0.005, 0.022),
            view(0.025, 0.005, 0.022),
        ];
        for (k, at) in views.into_iter().enumerate() {
            let words = lines[k.min(lines.len() - 1)];
            let b = bar(&[(90, 2), item(words), (41, 1), (101, 4)], [50, 60, 40]);
            s.add(0, &textured(k as u32), at, (b, 1.0)).unwrap();
        }
        s.finish(scenes, 50.0, 4000).unwrap();
        scenes[0].map_credit.clone().unwrap()
    }

    #[test]
    fn every_different_credit_line_shares_one_row_and_none_is_refused() {
        // G4: views can name other providers. The page prints each different line side by side
        // in one row as tall as a single line; a line shown again is printed once.
        let mut one = vec![scene(strip_area())];
        let single = credit_of(&[3], &mut one);
        let mut scenes = vec![scene(strip_area())];
        let credit = credit_of(&[3, 7, 5], &mut scenes);
        let printed = image::load_from_memory(&credit.strip.bytes)
            .unwrap()
            .to_rgb8();
        // Three cut lines (about 40 * words + 60 wide) and two separators, one line tall.
        let widths: u32 = [3, 7, 5].iter().map(|w| 60 + 40 * w).sum();
        assert!(printed.width() >= widths - 36, "{}", printed.width());
        assert!(printed.width() <= widths + 2 * LINE_SEPARATOR);
        assert_eq!(credit.size[1], single.size[1], "never taller than one line");
        // A repeated line adds nothing.
        let mut again = vec![scene(strip_area())];
        let repeated = credit_of(&[3, 7, 5, 7, 3], &mut again);
        assert_eq!(repeated.size, credit.size);
        assert!(scenes[0].attribution.is_empty());
    }

    #[test]
    fn the_same_line_seen_a_little_off_is_one_line_and_different_lines_stay() {
        let line = |c: Credit| Line::from(&c);
        let base = credit(&[10, 40, 70]);
        // The same text a pixel over, a pixel wider, on another shade, and smoothed.
        let mut moved = RgbImage::from_pixel(121, 10, image::Rgb([236, 238, 240]));
        image::imageops::replace(&mut moved, &base.0, 1, 0);
        let moved = image::imageops::blur(&moved, 0.6);
        let l = line((moved, 1.0));
        let b = line(base.clone());
        assert!(b.same_as(&l) && l.same_as(&b));
        // Another size by a few pixels is not the same line; nor is text elsewhere, or less text.
        assert!(!b.same_as(&line(credit(&[10, 40, 90]))));
        assert!(!b.same_as(&line(credit(&[10, 40]))));
        assert!(!b.same_as(&line(plain())));
        let wide = RgbImage::from_pixel(140, 10, image::Rgb(WHITE));
        assert!(!b.same_as(&line((wide, 1.0))));
        assert!(!b.same_as(&line((base.0.clone(), 2.0))));
    }

    /// A line of `letters`, each a fixed pseudo-random glyph of 4 by 5 blobs of 2 px, on white.
    fn lettered(letters: &[u32]) -> RgbImage {
        let mut img = RgbImage::from_pixel(letters.len() as u32 * 10 + 8, 16, image::Rgb(WHITE));
        for (k, &l) in letters.iter().enumerate() {
            let mut r = l.wrapping_mul(2654435761).wrapping_add(12345);
            for gy in 0..5u32 {
                for gx in 0..4u32 {
                    r = r.wrapping_mul(1664525).wrapping_add(1013904223);
                    if (r >> 24) % 2 == 0 {
                        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let (x, y) = (4 + k as u32 * 10 + gx * 2 + dx, 3 + gy * 2 + dy);
                            img.put_pixel(x, y, image::Rgb([30, 30, 30]));
                        }
                    }
                }
            }
        }
        img
    }

    #[test]
    fn a_line_differing_in_one_word_is_kept_though_pictures_of_one_line_collapse() {
        let wrap = |i: RgbImage| Line {
            image: i,
            per_css: 1.0,
            cut: true,
        };
        let text: Vec<u32> = (0..40).collect();
        let mut other = text.clone();
        // A different provider word amid a long shared line.
        for (k, l) in other.iter_mut().enumerate().skip(30).take(5) {
            *l = 100 + k as u32;
        }
        let base = wrap(lettered(&text));
        let varied = |img: &RgbImage| {
            let mut moved = RgbImage::from_pixel(img.width() + 1, 16, image::Rgb([236, 238, 240]));
            image::imageops::replace(&mut moved, img, 1, 0);
            wrap(image::imageops::blur(&moved, 0.6))
        };
        assert!(base.same_as(&varied(&lettered(&text))), "same line");
        assert!(
            !base.same_as(&varied(&lettered(&other))),
            "one word differs"
        );
        assert!(
            !base.same_as(&wrap(lettered(&other))),
            "one word differs, same capture"
        );
        let mut one = text.clone();
        one[20] = 999;
        assert!(
            !base.same_as(&varied(&lettered(&one))),
            "one letter differs"
        );
    }

    #[test]
    fn a_line_seen_slightly_differently_in_each_picture_is_printed_once() {
        // Every picture's bar is a pixel off and smoothed differently; still one line.
        let mut s = vec![scene(strip_area())];
        let mut sess = session(plans(&s, 50.0, 4000));
        let [west, east] = halves();
        let views = [
            west,
            east,
            view(0.02, 0.005, 0.022),
            view(0.015, 0.005, 0.022),
        ];
        for (k, at) in views.into_iter().enumerate() {
            let b = bar(
                &[(90, 2), (180, 3), (41, 1), (101, 4)],
                [50 + 9 * k as u8, 60, 40],
            );
            // Drawn at three pixels per CSS pixel, so that smoothing leaves the text readable.
            let b = image::imageops::resize(
                &b,
                b.width() * 3,
                b.height() * 3,
                image::imageops::FilterType::Nearest,
            );
            let mut off =
                RgbImage::from_pixel(b.width() + 1, b.height(), image::Rgb([240, 240, 242]));
            image::imageops::replace(&mut off, &b, i64::from(k as u32 % 2), 0);
            let off = image::imageops::blur(&off, 0.5 + 0.1 * k as f32);
            sess.add(0, &textured(k as u32), at, (off, 3.0)).unwrap();
        }
        assert_eq!(sess.current.as_ref().unwrap().lines.len(), 1);
        sess.finish(&mut s, 50.0, 4000).unwrap();
    }

    #[test]
    fn a_narrower_line_naming_another_provider_is_kept_beside_the_widest() {
        let mut one = vec![scene(strip_area())];
        let wide = credit_of(&[7], &mut one);
        let mut two = vec![scene(strip_area())];
        let both = credit_of(&[7, 2], &mut two);
        assert!(
            both.size[0] > wide.size[0],
            "{:?} {:?}",
            both.size,
            wide.size
        );
        assert_eq!(both.size[1], wide.size[1]);
    }

    #[test]
    fn no_line_is_left_off_however_many_there_are() {
        let lines: Vec<Line> = (0..8)
            .map(|k| Line {
                image: RgbImage::from_pixel(300 + 20 * k, 12, image::Rgb([40, 40, 40])),
                per_css: 1.0,
                cut: true,
            })
            .collect();
        let credit = combine(&lines, false).unwrap().unwrap();
        let printed = image::load_from_memory(&credit.strip.bytes).unwrap();
        // All eight, side by side with seven separators, still one line tall.
        let widths: u32 = (0..8).map(|k| 300 + 20 * k).sum();
        assert_eq!(printed.width(), widths + 7 * LINE_SEPARATOR);
        assert_eq!(printed.height(), 12);
        assert!(combine(&[], false).unwrap().is_none());
    }

    #[test]
    fn a_line_cut_out_of_the_bar_is_printed_before_a_whole_bar_with_links() {
        // A bar laid out unexpectedly is kept whole, links and all; it is wider, but a cut line
        // from another view is printed instead.
        let whole = bar(&[(90, 2), (101, 8), (41, 1), (151, 4)], [50, 60, 40]);
        let cut = bar(&[(90, 2), (201, 5), (41, 1), (101, 4)], [50, 60, 40]);
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        let [west, east] = halves();
        s.add(0, &textured(1), west, (cut, 1.0)).unwrap();
        s.add(0, &textured(2), east, (whole.clone(), 1.0)).unwrap();
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        let credit = scenes[0].map_credit.as_ref().unwrap();
        assert!(
            credit.size[0] < f64::from(whole.width()) * 0.5625,
            "{:?}",
            credit.size
        );
    }

    #[test]
    fn missing_or_changed_pages_and_bad_input_are_refused() {
        let mut scenes = vec![scene(strip_area()), scene(strip_area())];
        let plans2 = plans(&scenes, 50.0, 4000);
        let mut s = session(plans2.clone());
        let [west, east] = halves();
        assert!(s.add(2, &textured(1), west, plain()).is_err());
        let bad = Bounds {
            west: 1.0,
            east: 0.0,
            south: 0.0,
            north: 1.0,
        };
        assert!(s.add(0, &textured(1), bad, plain()).is_err());
        s.add(0, &textured(1), west, plain()).unwrap();
        s.add(0, &textured(2), east, plain()).unwrap();
        s.add(1, &textured(3), west, plain()).unwrap();
        // Page 0 was finished when page 1 began; it cannot be added to again.
        assert!(s.add(0, &textured(5), west, plain()).is_err());
        let mut one = session(plans2.clone());
        assert!(one.finish(&mut scenes, 50.0, 4000).is_err());
        let mut changed = session(plans2);
        scenes[1].extent.east += 0.01;
        let err = changed.finish(&mut scenes, 50.0, 4000).unwrap_err();
        assert!(err.contains("changed"), "{err}");
    }

    #[test]
    fn the_window_part_kept_is_fixed_and_a_changed_window_is_refused() {
        // G2 and G3: native code chooses the parts kept; the window only says where the map is,
        // and a map that moved or a window that changed size is refused.
        let f = frame();
        assert_eq!(f.usable(), [12.0, 100.0, 400.0, 200.0]);
        assert_eq!(f.credit(), [0.0, 334.0, 476.0, 14.0]);
        assert!(f.check().is_ok());
        let mut moved = f;
        moved.map[2] += 200.0;
        assert!(!f.same(&moved));
        let mut nudged = f;
        nudged.map[0] += 0.3;
        assert!(f.same(&nudged));
        let small = Frame {
            map: [0.0, 0.0, 300.0, 300.0],
            viewport: [800.0, 600.0],
        };
        assert!(small.check().unwrap_err().contains("too small"));
        let outside = Frame {
            map: [600.0, 0.0, 476.0, 348.0],
            viewport: [800.0, 600.0],
        };
        assert!(outside.check().is_err());
    }

    #[test]
    fn blank_rows_below_the_page_are_dropped_only_where_the_system_adds_them() {
        // macOS returns the whole web view: the 800 by 600 page at two picture pixels per CSS
        // pixel, then 32 CSS pixels more.
        let f = frame();
        let tall = RgbImage::new(1600, 1264);
        let (part, (strip, css)) = f.parts(&tall, true).unwrap();
        assert_eq!(part.dimensions(), (800, 400));
        assert_eq!((strip.height(), css), (28, 2.0));
        assert!(f.parts(&tall, false).is_err());
        // More than a title bar, or a picture shorter than the page, means the window changed.
        assert!(f.parts(&RgbImage::new(1600, 1500), true).is_err());
        assert!(f.parts(&RgbImage::new(1600, 1000), true).is_err());
    }

    #[test]
    fn the_credit_bar_is_kept_without_the_imagery_beside_it() {
        // Dark imagery, then Google's pale bar from x = 300, with a gap between two of its parts.
        let strip = RgbImage::from_fn(476, 14, |x, _| {
            let pale = x >= 300 && !(400..402).contains(&x);
            image::Rgb(if pale { [200, 200, 200] } else { [60, 80, 40] })
        });
        assert_eq!(credit_bar(&strip).dimensions(), (176, 14));
        // No bar found: nothing is cut away.
        let dark = RgbImage::from_pixel(476, 14, image::Rgb([60, 80, 40]));
        assert_eq!(credit_bar(&dark).dimensions(), (476, 14));
    }

    /// A credit bar 14 pixels tall: a pale box for each item, `(width, words)`, a gap of dark
    /// imagery between boxes, and each item's words parted by word spaces.
    fn bar(items: &[(u32, u32)], gap: [u8; 3]) -> RgbImage {
        let w = items.iter().map(|(w, _)| w + 1).sum::<u32>() - 1;
        let mut strip = RgbImage::from_pixel(w, 14, image::Rgb(gap));
        let mut left = 0;
        for &(width, words) in items {
            for x in left..left + width {
                for y in 0..14 {
                    strip.put_pixel(x, y, image::Rgb([200, 200, 200]));
                }
            }
            // Text fills the box but for 5 pixels of padding, with 3 pixel word spaces.
            let text = width - 10;
            for dx in 0..text {
                if words > 1 && dx % (text / words) < 3 && dx > 3 {
                    continue;
                }
                for y in 4..10 {
                    if dx % 2 == 0 {
                        strip.put_pixel(left + 5 + dx, y, image::Rgb([30, 30, 30]));
                    }
                }
            }
            left += width + 1;
        }
        strip
    }

    #[test]
    fn only_the_data_credit_is_kept_from_the_bar() {
        let items = [(90, 2), (301, 8), (41, 1), (101, 4)];
        // Gaps over dark imagery, over imagery as pale as the boxes, and over imagery that is
        // lighter at the top of the gap than below it, pale enough there to look like a box.
        for (top, gap) in [(50, 50), (200, 200), (148, 60), (200, 60)] {
            let mut whole = bar(&items, [gap; 3]);
            for x in [90, 392, 434] {
                for y in 0..4 {
                    whole.put_pixel(x, y, image::Rgb([top; 3]));
                }
            }
            let (kept, cut) = data_credit(&whole);
            assert!(cut);
            assert_eq!(
                kept,
                image::imageops::crop_imm(&whole, 91, 0, kept.width(), 14).to_image()
            );
            assert!((290..=301).contains(&kept.width()), "{}", kept.width());
        }
    }

    #[test]
    fn the_data_credit_is_kept_from_a_bar_with_no_report_link() {
        // Zoomed far out, the bar ends in "Terms". The credit may be shorter than the link
        // before it.
        for credit in [(301, 8), (71, 3)] {
            let whole = bar(&[(90, 2), credit, (41, 1)], [50, 60, 40]);
            let (kept, cut) = data_credit(&whole);
            assert!(cut, "{credit:?}");
            assert_eq!(
                kept,
                image::imageops::crop_imm(&whole, 91, 0, kept.width(), 14).to_image()
            );
            assert!((credit.0 - 11..=credit.0).contains(&kept.width()));
        }
    }

    #[test]
    fn a_bar_not_laid_out_as_expected_is_kept_whole() {
        // A link missing, or a link wider than the credit: never print a link in its place.
        for items in [
            &[(301, 8), (41, 1), (90, 2), (101, 4)][..],
            &[(90, 2), (101, 8), (41, 1), (151, 4)][..],
            &[(301, 8)][..],
        ] {
            let whole = bar(items, [50, 60, 40]);
            assert_eq!(data_credit(&whole), (whole.clone(), false), "{items:?}");
        }
    }

    #[test]
    fn a_crop_takes_the_map_part_at_the_window_scale() {
        let mut shot = RgbImage::from_pixel(200, 100, image::Rgb([255, 255, 255]));
        shot.put_pixel(40, 20, image::Rgb([1, 2, 3]));
        // A window 100 by 50 CSS pixels shown at two picture pixels per CSS pixel.
        let (part, css) = crop(&shot, [100.0, 50.0], [20.0, 10.0, 30.0, 20.0]).unwrap();
        assert_eq!(css, 2.0);
        assert_eq!(part.dimensions(), (60, 40));
        assert_eq!(part.get_pixel(0, 0).0, [1, 2, 3]);
        assert!(crop(&shot, [100.0, 50.0], [90.0, 10.0, 30.0, 20.0]).is_err());
        assert!(crop(&shot, [100.0, 50.0], [f64::NAN, 0.0, 1.0, 1.0]).is_err());
        // A picture of another shape than the window was taken after a resize.
        let wide = RgbImage::new(300, 100);
        let err = crop(&wide, [100.0, 50.0], [20.0, 10.0, 30.0, 20.0]).unwrap_err();
        assert!(err.contains("changed size"), "{err}");
    }
}
