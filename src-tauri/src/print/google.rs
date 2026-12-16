//! Google's map under a printed page. Google offers no tiles the app may fetch, so its imagery
//! comes from the app's own window: the window shows Google's embedded map over each page's area,
//! native code takes a picture of the window (`crate::snapshot`), and each picture is drawn into
//! the page's imagery at the place it shows. The window says where a picture lies; it never sends
//! an address. Google's own credit line, captured from the foot of its map, is drawn at the foot
//! of the page's map, as Google asks for screenshots, and its name is printed with the credits.

use super::{map_placement, Jpeg, Scene};
use image::RgbImage;
use serde::{Deserialize, Serialize};

/// Most pictures one file may take, so a print cannot keep the window busy for hours.
pub const MAX_CAPTURES: usize = 600;
/// The printed credit; the providers Google names are in the captured credit line under it.
pub const CREDIT: &str =
    "Map imagery \u{a9} Google and the providers credited at the foot of the map";
/// CSS pixels per inch, so the captured credit line prints about as large as it shows on screen.
const CSS_PPI: f64 = 96.0;
const WHITE: [u8; 3] = [255, 255, 255];
/// Edges of Google's map, in CSS pixels (top, right, bottom, left), that Google's own buttons,
/// boxes and credit may cover; they are never printed as imagery. Google's "View larger map" box
/// sits top left, its zoom buttons bottom right and its logo and credit along the foot.
pub const MARGIN: [f64; 4] = [100.0, 64.0, 48.0, 12.0];
/// Height of Google's credit line along the foot of its map, in CSS pixels.
pub const CREDIT_HEIGHT: f64 = 30.0;
/// Smallest usable part of the map, in CSS pixels; a smaller map is refused.
pub const MIN_USABLE: [f64; 2] = [240.0, 160.0];
/// Most different credit lines one page prints; Google can name other providers in each view.
pub const MAX_CREDITS: usize = 4;
/// Most of a page's map height its credit lines may take; a shorter map is refused rather than
/// printing the lines smaller or losing one.
const MAX_CREDIT_SHARE: f64 = 0.5;
/// Fewest dark-on-light text pixels a picture's credit strip must show. Google always writes its
/// credit along the foot of its map; a strip without it is not Google's map as drawn (still
/// loading, an error or consent page, or a part of the window that is not the map).
const MIN_CREDIT_TEXT: usize = 30;
/// Furthest latitude Google's embedded page is centred on (the window's `GOOGLE_MAX_LAT`).
pub const MAX_LAT: f64 = 85.0;
/// Said when a picture is placed nearer the poles than Google's page is centred.
pub const POLES: &str = "Google's map does not go nearer the poles than 85\u{b0} north or south. \
                         Print an area nearer the equator.";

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
    /// Imagery pixels per inch of paper.
    #[serde(skip)]
    ppi: f64,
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

/// The page's map box at `dpi`, no larger than `max_side` pixels on its long side.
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
            let e = scene.extent;
            PagePlan {
                west: e.west,
                south: e.south,
                east: e.east,
                north: e.north,
                width: size(px[0]),
                height: size(px[1]),
                ppi: px[0] / (map_box[2] / 72.0),
            }
        })
        .collect()
}

/// A place as a fraction of the Web Mercator world: x east from 180° W, y south from the top.
fn world(lon: f64, lat: f64) -> [f64; 2] {
    let lat = lat.clamp(-85.051_128_78, 85.051_128_78).to_radians();
    [
        (lon + 180.0) / 360.0,
        (1.0 - (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln() / std::f64::consts::PI) / 2.0,
    ]
}

/// Edges as world fractions: west, north, east, south.
fn edges(west: f64, south: f64, east: f64, north: f64) -> [f64; 4] {
    let [x0, y0] = world(west, north);
    let [x1, y1] = world(east, south);
    [x0, y0, x1, y1]
}

/// Draws `shot`, which shows `at`, into `canvas`, which shows `page`. Each page pixel the picture
/// covers takes the picture's colour there (bilinear); the rest is left as it was. Returns the
/// page pixels covered (first and last column, first and last row), or `None` when the picture
/// misses the page.
fn paint(canvas: &mut RgbImage, page: &PagePlan, shot: &RgbImage, at: &Bounds) -> Option<[u32; 4]> {
    let [px0, py0, px1, py1] = edges(page.west, page.south, page.east, page.north);
    let [mut cx0, cy0, mut cx1, cy1] = edges(at.west, at.south, at.east, at.north);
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
    Some([i0, j0, i1 as u32, j1 as u32])
}

/// Whether `rects` (first and last column, first and last row, as `paint` returns) together
/// cover every pixel of a `w` by `h` picture.
fn covers(rects: &[[u32; 4]], w: u32, h: u32) -> bool {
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

/// Whether a picture is nearly one colour, as Google's map is when it has not drawn (or shows an
/// error or a blank page), and as open water or empty land can also be. Such pages are flagged for
/// the person to check, not refused.
fn looks_blank(shot: &RgbImage) -> bool {
    let (w, h) = shot.dimensions();
    if w == 0 || h == 0 {
        return true;
    }
    let step = |n: u32| (n / 64).max(1);
    let samples: Vec<[u8; 3]> = (0..h)
        .step_by(step(h) as usize)
        .flat_map(|y| (0..w).step_by(step(w) as usize).map(move |x| (x, y)))
        .map(|(x, y)| shot.get_pixel(x, y).0)
        .collect();
    let median = |k: usize| {
        let mut v: Vec<u8> = samples.iter().map(|p| p[k]).collect();
        v.sort_unstable();
        v[v.len() / 2]
    };
    let m = [median(0), median(1), median(2)];
    let near = samples
        .iter()
        .filter(|p| (0..3).all(|k| p[k].abs_diff(m[k]) <= 10))
        .count();
    near * 100 >= samples.len() * 97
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
    let [ax0, ay0, ax1, ay1] = edges(a.west, a.south, a.east, a.north);
    let [bx0, by0, bx1, by1] = edges(b.west, b.south, b.east, b.north);
    let dx = ((ax0 + ax1) - (bx0 + bx1)).abs() / 2.0;
    let dy = ((ay0 + ay1) - (by0 + by1)).abs() / 2.0;
    dx > (ax1 - ax0) / 4.0 || dy > (ay1 - ay0) / 4.0
}

/// The dark, sharp-edged pixels of a credit line: its text. Imagery shows through Google's credit
/// box, so the box's own shade varies from picture to picture; text is found by its contrast.
fn text_mask(strip: &RgbImage) -> Vec<bool> {
    let (w, h) = strip.dimensions();
    let lum = |x: u32, y: u32| {
        let [r, g, b] = strip.get_pixel(x, y).0.map(u32::from);
        (r * 299 + g * 587 + b * 114) / 1000
    };
    let mut mask = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let l = lum(x, y);
            let lightest = (y.saturating_sub(1)..(y + 2).min(h))
                .flat_map(|ny| (x.saturating_sub(1)..(x + 2).min(w)).map(move |nx| (nx, ny)))
                .map(|(nx, ny)| lum(nx, ny))
                .max()
                .unwrap_or(l);
            mask.push(l < 128 && lightest >= l + 70);
        }
    }
    mask
}

/// How many pixels of a credit strip are dark text on a light box, as Google writes its credit.
/// Imagery seen through or around the box can have sharp edges too, but rarely beside near-white.
fn credit_text(strip: &RgbImage) -> usize {
    let (w, h) = strip.dimensions();
    let lum = |x: u32, y: u32| {
        let [r, g, b] = strip.get_pixel(x, y).0.map(u32::from);
        (r * 299 + g * 587 + b * 114) / 1000
    };
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let l = lum(x, y);
            let lightest = (y.saturating_sub(1)..(y + 2).min(h))
                .flat_map(|ny| (x.saturating_sub(1)..(x + 2).min(w)).map(move |nx| (nx, ny)))
                .map(|(nx, ny)| lum(nx, ny))
                .max()
                .unwrap_or(l);
            l < 128 && lightest >= (l + 70).max(190)
        })
        .count()
}

/// Whether two credit lines say the same thing: their text is in the same places, give or take a
/// few pixels of imagery seen through the box. Lines that differ more are both printed.
fn same_credit(a: &(RgbImage, Vec<bool>), b: &(RgbImage, Vec<bool>)) -> bool {
    if a.0.dimensions() != b.0.dimensions() {
        return false;
    }
    let differ = a.1.iter().zip(&b.1).filter(|(x, y)| x != y).count();
    let text = a.1.iter().zip(&b.1).filter(|(x, y)| **x || **y).count();
    differ <= (text / 100).max(3)
}

/// The size a credit line is printed at on a map `width` pixels wide: about as large as on
/// screen, smaller only when it would be wider than the map. `css` is picture pixels per CSS pixel.
fn credit_size(width: f64, ppi: f64, strip: &RgbImage, css: f64) -> (f64, f64) {
    let (sw, sh) = (f64::from(strip.width()), f64::from(strip.height()));
    let scale = (ppi / CSS_PPI / css).min(width / sw);
    ((sw * scale).round().max(1.0), (sh * scale).round().max(1.0))
}

/// Draws Google's credit line at the right of the map, `above` pixels up from its foot, at
/// `credit_size`. Returns the height drawn.
fn paint_credit(canvas: &mut RgbImage, ppi: f64, strip: &RgbImage, css: f64, above: f64) -> f64 {
    let (w, h) = (f64::from(canvas.width()), f64::from(canvas.height()));
    let (dw, dh) = credit_size(w, ppi, strip, css);
    let resized = image::imageops::resize(
        strip,
        dw as u32,
        dh as u32,
        image::imageops::FilterType::Triangle,
    );
    image::imageops::replace(canvas, &resized, (w - dw) as i64, (h - dh - above) as i64);
    dh
}

/// Google's credit line from one picture, with that picture's pixels per CSS pixel.
pub type Credit = (RgbImage, f64);

/// The page being drawn: its imagery so far, the parts pictures covered, and each different
/// credit line with its text.
struct Current {
    page: usize,
    canvas: RgbImage,
    covered: Vec<[u32; 4]>,
    credits: Vec<(Credit, Vec<bool>)>,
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
    done: Vec<Option<Jpeg>>,
    current: Option<Current>,
    captures: usize,
    /// Pages (from 0) with a picture that may not show Google's map.
    uncertain: Vec<usize>,
    /// Where each picture so far was taken, with a small grey copy of it.
    seen: Vec<(Bounds, Vec<u8>)>,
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
            uncertain: Vec::new(),
            seen: Vec::new(),
        }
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

    /// Adds one picture of `page`: `shot` is the map's usable part, which shows `at`, and
    /// `credit` Google's credit line from the same picture. A page's pictures come together:
    /// moving on to another page finishes the one before. Refused when the place does not match
    /// the part of the window kept, misses the page, or shows what another place already showed
    /// (Google's map was then showing something else, such as a consent or error page).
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
            .ok_or("That page is not part of this print.")?;
        if self.captures >= MAX_CAPTURES {
            return Err(format!(
                "Google's map took more than {MAX_CAPTURES} pictures for this file. Print fewer \
                 or smaller pages."
            ));
        }
        let [x0, y0, x1, y1] = edges(at.west, at.south, at.east, at.north);
        let [_, _, uw, uh] = self.frame.usable();
        let ratio = ((x1 - x0) / (y1 - y0)) / (uw / uh);
        if !(0.98..=1.02).contains(&ratio) {
            return Err(
                "The map's position did not match the part of the window captured. \
                        Keep the map facing north and flat, then try again."
                    .into(),
            );
        }
        // Where the map's centre lies, from the part kept: it can be no nearer the poles than the
        // centre Google's page is drawn around.
        let [_, my, _, mh] = self.frame.map;
        let [_, uy, _, _] = self.frame.usable();
        let centre = y0 + (my + mh / 2.0 - uy) / uh * (y1 - y0);
        let [_, limit] = world(0.0, MAX_LAT);
        let pixel = (y1 - y0) / uh;
        if centre < limit - pixel || centre > 1.0 - limit + pixel {
            return Err(POLES.into());
        }
        if credit_text(&credit.0) < MIN_CREDIT_TEXT {
            return Err(format!(
                "Google's credit was not showing at the foot of its map in a picture for page {}, \
                 so the picture may not show Google's map. Check that Google's map has finished \
                 drawing in the window, then try again.",
                page + 1
            ));
        }
        let blank = looks_blank(shot);
        let thumb = thumbnail(shot);
        if !blank
            && self
                .seen
                .iter()
                .any(|(b, t)| apart(b, &at) && alike(t, &thumb))
        {
            return Err(
                "Google's map showed the same picture for two different places, so it \
                        was not showing the map (perhaps a sign-in, consent or error page). \
                        Check Google's map in the window, then try again."
                    .into(),
            );
        }
        if self.current.as_ref().is_some_and(|c| c.page != page) {
            self.finish_current()?;
        }
        if self.done[page].is_some() {
            return Err("That page's map was already captured. Make the pages again.".into());
        }
        let current = self.current.get_or_insert_with(|| Current {
            page,
            canvas: RgbImage::from_pixel(plan.width, plan.height, image::Rgb(WHITE)),
            covered: Vec::new(),
            credits: Vec::new(),
        });
        let covered = paint(&mut current.canvas, &plan, shot, &at).ok_or_else(|| {
            format!(
                "A picture of Google's map was outside page {}. Make the pages again.",
                page + 1
            )
        })?;
        current.covered.push(covered);
        let line = (credit.0.clone(), text_mask(&credit.0));
        if !current
            .credits
            .iter()
            .any(|((strip, _), mask)| same_credit(&(strip.clone(), mask.clone()), &line))
        {
            if current.credits.len() >= MAX_CREDITS {
                return Err(format!(
                    "Google credits more than {MAX_CREDITS} different sets of providers on page \
                     {}, too many to print. Print a smaller area on each page.",
                    page + 1
                ));
            }
            current.credits.push((credit, line.1));
        }
        if blank && !self.uncertain.contains(&page) {
            self.uncertain.push(page);
        }
        self.seen.push((at, thumb));
        self.captures += 1;
        Ok(())
    }

    fn finish_current(&mut self) -> Result<(), String> {
        if let Some(Current {
            page,
            mut canvas,
            covered,
            credits,
        }) = self.current.take()
        {
            if !covers(&covered, canvas.width(), canvas.height()) {
                return Err(format!(
                    "Google's map did not cover all of page {}: the map could not be moved over \
                     part of it, or the window changed. Make the pages again.",
                    page + 1
                ));
            }
            let ppi = self.plans[page].ppi;
            let (w, h) = (f64::from(canvas.width()), f64::from(canvas.height()));
            let total: f64 = credits
                .iter()
                .map(|((strip, css), _)| credit_size(w, ppi, strip, *css).1)
                .sum();
            if total > h * MAX_CREDIT_SHARE {
                return Err(format!(
                    "Page {}'s map is too short to print Google's credit lines at a readable \
                     size. Print a taller area on each page, or a smaller one so Google names \
                     fewer providers.",
                    page + 1
                ));
            }
            let mut above = 0.0;
            for ((strip, css), _) in &credits {
                above += paint_credit(&mut canvas, ppi, strip, *css, above);
            }
            self.done[page] = Some(super::imagery::encode(&canvas)?);
        }
        Ok(())
    }

    /// Puts the captured imagery under each page, with Google's credit, and returns the pages
    /// (from 0) with a picture that may not show Google's map, for the person to check. Refused
    /// when the pages are no longer the ones captured, or a page is not wholly covered.
    pub fn finish(
        mut self,
        scenes: &mut [Scene],
        dpi: f64,
        max_side: u32,
    ) -> Result<Vec<usize>, String> {
        if plans(scenes, dpi, max_side) != self.plans {
            return Err(
                "The pages changed while Google's map was being captured. Make the pages again."
                    .into(),
            );
        }
        self.finish_current()?;
        for (scene, done) in scenes.iter_mut().zip(self.done) {
            let jpeg = done.ok_or(
                "Google's map was not captured for every page. Make the pages again, and keep the \
                 map on screen until it is done.",
            )?;
            scene.backdrop = Some(jpeg);
            scene.attribution.push(CREDIT.to_string());
        }
        let mut uncertain = self.uncertain;
        uncertain.sort_unstable();
        Ok(uncertain)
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
            photos: Vec::new(),
            drawings: Vec::new(),
            outlines: Vec::new(),
            backdrop: None,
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

    /// An ordinary credit line, with two words.
    fn plain() -> Credit {
        credit(&[20, 100])
    }

    fn backdrop(scene: &Scene) -> RgbImage {
        image::load_from_memory(&scene.backdrop.as_ref().unwrap().bytes)
            .unwrap()
            .to_rgb8()
    }

    #[test]
    fn a_page_is_sized_from_its_map_box_and_capped() {
        let p = plans(&[scene(town())], 200.0, 4000)[0];
        assert!(p.width > 900 && p.height > 1200, "{p:?}");
        assert!((p.ppi - 200.0).abs() < 1e-9);
        let small = plans(&[scene(town())], 200.0, 500)[0];
        assert_eq!(small.width.max(small.height), 500);
        assert!(small.ppi < 200.0);
    }

    #[test]
    fn two_pictures_fill_their_halves_and_the_credit_is_added() {
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        let [west, east] = halves();
        s.add(0, &solid([200, 0, 0]), west, plain()).unwrap();
        s.add(0, &solid([0, 0, 200]), east, plain()).unwrap();
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        let img = backdrop(&scenes[0]);
        let (w, h) = img.dimensions();
        let left = img.get_pixel(w / 4, h / 2).0;
        let right = img.get_pixel(3 * w / 4, h / 2).0;
        assert!(left[0] > 150 && left[2] < 60, "{left:?}");
        assert!(right[2] > 150 && right[0] < 60, "{right:?}");
        assert_eq!(scenes[0].attribution, vec![CREDIT.to_string()]);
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

    #[test]
    fn nearly_blank_pictures_are_flagged_for_checking_not_refused() {
        // G1: a page that may show an error, consent or empty page is named for the person to
        // check before saving; a picture with detail is not.
        let mut scenes = vec![scene(strip_area()), scene(strip_area())];
        let mut s = session(plans(&scenes, 50.0, 4000));
        let [west, east] = halves();
        s.add(0, &textured(1), west, plain()).unwrap();
        s.add(0, &textured(2), east, plain()).unwrap();
        s.add(1, &textured(3), west, plain()).unwrap();
        s.add(1, &solid([229, 227, 223]), east, plain()).unwrap();
        assert_eq!(s.finish(&mut scenes, 50.0, 4000).unwrap(), vec![1]);
        assert!(looks_blank(&solid([0, 0, 0])));
        assert!(!looks_blank(&textured(9)));
    }

    #[test]
    fn one_picture_shown_for_two_places_is_refused() {
        // G1: a consent or error page looks the same wherever the map is moved.
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        let [west, east] = halves();
        s.add(0, &textured(4), west, plain()).unwrap();
        let err = s.add(0, &textured(4), east, plain()).unwrap_err();
        assert!(
            err.contains("same picture for two different places"),
            "{err}"
        );
    }

    #[test]
    fn every_different_credit_line_is_printed_and_repeats_once() {
        // G4: a view that names other providers adds its credit line; the same line twice is
        // printed once.
        let mut scenes = vec![scene(strip_area())];
        let mut s = session(plans(&scenes, 96.0, 4000));
        let [west, east] = halves();
        s.add(0, &textured(1), west, credit(&[20, 100])).unwrap();
        s.add(0, &textured(2), east, credit(&[20, 100, 60]))
            .unwrap();
        s.add(
            0,
            &textured(3),
            view(0.02, 0.005, 0.022),
            credit(&[20, 100]),
        )
        .unwrap();
        assert_eq!(s.current.as_ref().unwrap().credits.len(), 2);
        s.finish(&mut scenes, 96.0, 4000).unwrap();
        let img = backdrop(&scenes[0]);
        let (w, h) = img.dimensions();
        // 120 by 10 CSS pixels at 96 pixels per inch: two lines, 10 pixels each, at the foot.
        // The newer line (with the word at 60) sits above the first.
        let dark = |x: u32, y: u32| img.get_pixel(x, y).0[0] < 100;
        assert!(dark(w - 120 + 104, h - 5), "first line's word");
        assert!(
            !dark(w - 120 + 64, h - 5),
            "the first line has no word at 60"
        );
        assert!(dark(w - 120 + 64, h - 15), "second line's extra word");
        assert!(dark(w - 120 + 104, h - 15), "second line's shared word");
    }

    #[test]
    fn a_picture_without_google_credit_is_refused() {
        // G1 and G4: Google always writes its credit at the foot of its map. A detailed picture
        // whose strip is blank, or shows only imagery, is not Google's map as drawn.
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        let [west, east] = halves();
        let err = s.add(0, &textured(1), west, credit(&[])).unwrap_err();
        assert!(err.contains("credit was not showing"), "{err}");
        let imagery = (textured(5), 1.0);
        let err = s.add(0, &textured(2), east, imagery).unwrap_err();
        assert!(err.contains("credit was not showing"), "{err}");
        assert_eq!(s.captures, 0);
        // A picture with Google's credit is taken.
        s.add(0, &textured(3), west, plain()).unwrap();
    }

    #[test]
    fn a_wrong_part_of_the_window_held_throughout_is_refused() {
        // G3: the window chose a part that is not the map and kept it: every picture shows the
        // same piece of the app, with no credit at its foot.
        let ui = solid([243, 243, 243]);
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        for at in halves() {
            let err = s
                .add(0, &ui, at, (solid([243, 243, 243]), 1.0))
                .unwrap_err();
            assert!(err.contains("credit was not showing"), "{err}");
        }
    }

    /// A view of the part kept whose map is centred at `lat`, in the frame's shape.
    fn polar(lat: f64) -> Bounds {
        let unworld = |y: f64| {
            (std::f64::consts::PI * (1.0 - 2.0 * y))
                .sinh()
                .atan()
                .to_degrees()
        };
        let wide = 0.0001;
        let tall = wide / 2.0;
        // The map's centre is 74 of the part kept's 200 CSS pixels down from its top.
        let top = world(0.0, lat)[1] - 0.37 * tall;
        Bounds {
            west: 10.0,
            east: 10.0 + wide * 360.0,
            north: unworld(top),
            south: unworld(top + tall),
        }
    }

    #[test]
    fn a_picture_nearer_the_poles_than_google_goes_is_refused() {
        // G6: Google's page is centred no nearer the poles than 85 degrees.
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        for lat in [85.03, -85.03] {
            let err = s.add(0, &textured(1), polar(lat), plain()).unwrap_err();
            assert_eq!(err, POLES);
        }
        // At the limit itself the place is accepted (it then misses this page near the equator).
        let err = s.add(0, &textured(1), polar(84.999), plain()).unwrap_err();
        assert!(err.contains("outside page 1"), "{err}");
    }

    #[test]
    fn credit_lines_stack_inside_a_short_map_or_the_page_is_refused() {
        // G4: two different lines on a wide, short map. Both print inside the map when it is
        // tall enough for them; a shorter map is refused rather than losing a line.
        let fits = Extent {
            west: 0.0,
            south: 0.0,
            east: 0.04,
            north: 0.004,
        };
        let mut scenes = vec![scene(fits)];
        let mut s = session(plans(&scenes, 96.0, 4000));
        s.add(
            0,
            &textured(1),
            view(0.01, 0.002, 0.022),
            credit(&[20, 100]),
        )
        .unwrap();
        s.add(
            0,
            &textured(2),
            view(0.03, 0.002, 0.022),
            credit(&[20, 100, 60]),
        )
        .unwrap();
        s.finish(&mut scenes, 96.0, 4000).unwrap();
        let img = backdrop(&scenes[0]);
        let (w, h) = img.dimensions();
        assert!(h < 120, "a short map: {h}");
        let dark = |x: u32, y: u32| img.get_pixel(x, y).0[0] < 100;
        assert!(dark(w - 120 + 104, h - 5), "first line");
        assert!(dark(w - 120 + 64, h - 15), "second line, above it");

        let short = Extent {
            north: 0.001,
            ..fits
        };
        let mut scenes = vec![scene(short)];
        let mut s = session(plans(&scenes, 96.0, 4000));
        s.add(
            0,
            &textured(1),
            view(0.01, 0.0005, 0.022),
            credit(&[20, 100]),
        )
        .unwrap();
        s.add(
            0,
            &textured(2),
            view(0.03, 0.0005, 0.022),
            credit(&[20, 100, 60]),
        )
        .unwrap();
        let err = s.finish(&mut scenes, 96.0, 4000).unwrap_err();
        assert!(
            err.contains("too short to print Google's credit lines"),
            "{err}"
        );
        assert!(scenes[0].backdrop.is_none());
    }

    #[test]
    fn too_many_different_credit_lines_are_refused() {
        let mut s = session(plans(&[scene(strip_area())], 50.0, 4000));
        for k in 0..MAX_CREDITS as u32 {
            s.add(0, &textured(k), halves()[0], credit(&[k * 12, 100]))
                .unwrap();
        }
        let err = s
            .add(0, &textured(99), halves()[1], credit(&[60, 100]))
            .unwrap_err();
        assert!(err.contains("too many to print"), "{err}");
    }

    #[test]
    fn imagery_seen_through_the_credit_box_does_not_make_a_new_line() {
        let (a, _) = credit(&[20, 60]);
        let mut b = a.clone();
        // The box's shade changes with the imagery under it; the text does not.
        for (x, _, p) in b.enumerate_pixels_mut() {
            if p.0[0] > 200 {
                p.0 = [200 - (x % 5) as u8, 210, 190];
            }
        }
        let ma = (a.clone(), text_mask(&a));
        let mb = (b.clone(), text_mask(&b));
        assert!(same_credit(&ma, &mb));
        let (c, _) = credit(&[20, 60, 90]);
        assert!(!same_credit(&ma, &(c.clone(), text_mask(&c))));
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
        let one = session(plans2.clone());
        assert!(one.finish(&mut scenes, 50.0, 4000).is_err());
        let changed = session(plans2);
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
        assert_eq!(f.credit(), [0.0, 318.0, 476.0, 30.0]);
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
