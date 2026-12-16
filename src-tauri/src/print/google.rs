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
/// covers takes the picture's colour there (bilinear); the rest is left as it was.
fn paint(canvas: &mut RgbImage, page: &PagePlan, shot: &RgbImage, at: &Bounds) {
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
    if i1 < 0.0 || j1 < 0.0 {
        return;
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
}

/// Draws Google's credit line at the foot of the map, at the right, about as large as on screen
/// (smaller only when it would be wider than the map). `css` is picture pixels per CSS pixel.
fn paint_credit(canvas: &mut RgbImage, ppi: f64, strip: &RgbImage, css: f64) {
    let (w, h) = (f64::from(canvas.width()), f64::from(canvas.height()));
    let (sw, sh) = (f64::from(strip.width()), f64::from(strip.height()));
    let scale = (ppi / CSS_PPI / css).min(w / sw).min(h / sh);
    let (dw, dh) = ((sw * scale).round().max(1.0), (sh * scale).round().max(1.0));
    let resized = image::imageops::resize(
        strip,
        dw as u32,
        dh as u32,
        image::imageops::FilterType::Triangle,
    );
    image::imageops::replace(canvas, &resized, (w - dw) as i64, (h - dh) as i64);
}

/// Google's credit line from one picture, with that picture's pixels per CSS pixel.
pub type Credit = (RgbImage, f64);

/// The pages of one print and the pictures taken for them so far, page by page, in order.
pub struct Session {
    plans: Vec<PagePlan>,
    done: Vec<Option<Jpeg>>,
    /// The page being drawn, its imagery so far and its credit line, with its scale.
    current: Option<(usize, RgbImage, Option<Credit>)>,
    captures: usize,
}

impl Session {
    pub fn new(plans: Vec<PagePlan>) -> Session {
        Session {
            done: vec![None; plans.len()],
            plans,
            current: None,
            captures: 0,
        }
    }

    pub fn plans(&self) -> &[PagePlan] {
        &self.plans
    }

    /// Adds one picture of `page`, which shows `at`; `credit` is Google's credit line from the same
    /// picture with picture pixels per CSS pixel. A page's pictures come together: moving on to
    /// another page finishes the one before.
    pub fn add(
        &mut self,
        page: usize,
        shot: &RgbImage,
        at: Bounds,
        credit: Option<Credit>,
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
        if self.current.as_ref().is_some_and(|c| c.0 != page) {
            self.finish_current()?;
        }
        if self.done[page].is_some() {
            return Err("That page's map was already captured. Make the pages again.".into());
        }
        let current = self.current.get_or_insert_with(|| {
            (
                page,
                RgbImage::from_pixel(plan.width, plan.height, image::Rgb(WHITE)),
                None,
            )
        });
        paint(&mut current.1, &plan, shot, &at);
        if credit.is_some() {
            current.2 = credit;
        }
        self.captures += 1;
        Ok(())
    }

    fn finish_current(&mut self) -> Result<(), String> {
        if let Some((page, mut canvas, credit)) = self.current.take() {
            if let Some((strip, css)) = &credit {
                paint_credit(&mut canvas, self.plans[page].ppi, strip, *css);
            }
            self.done[page] = Some(super::imagery::encode(&canvas)?);
        }
        Ok(())
    }

    /// Puts the captured imagery under each page, with Google's credit. Refused when the pages
    /// are no longer the ones captured, or a page has no picture.
    pub fn finish(mut self, scenes: &mut [Scene], dpi: f64, max_side: u32) -> Result<(), String> {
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

    fn half(e: Extent, west: bool) -> Bounds {
        let mid = (e.west + e.east) / 2.0;
        Bounds {
            west: if west { e.west - 0.001 } else { mid },
            east: if west { mid } else { e.east + 0.001 },
            south: e.south - 0.001,
            north: e.north + 0.001,
        }
    }

    fn solid(c: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(40, 30, image::Rgb(c))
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
        let mut scenes = vec![scene(town())];
        let mut s = Session::new(plans(&scenes, 50.0, 4000));
        s.add(0, &solid([200, 0, 0]), half(town(), true), None)
            .unwrap();
        s.add(0, &solid([0, 0, 200]), half(town(), false), None)
            .unwrap();
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        let img = image::load_from_memory(&scenes[0].backdrop.as_ref().unwrap().bytes)
            .unwrap()
            .to_rgb8();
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
            west: 179.9,
            south: -17.1,
            east: 180.1,
            north: -16.9,
        };
        let mut scenes = vec![scene(e)];
        let mut s = Session::new(plans(&scenes, 30.0, 4000));
        // The window reports the same place a world to the west.
        let at = Bounds {
            west: -180.2,
            east: -179.8,
            south: -17.2,
            north: -16.8,
        };
        s.add(0, &solid([0, 150, 0]), at, None).unwrap();
        s.finish(&mut scenes, 30.0, 4000).unwrap();
        let img = image::load_from_memory(&scenes[0].backdrop.as_ref().unwrap().bytes)
            .unwrap()
            .to_rgb8();
        let c = img.get_pixel(img.width() / 2, img.height() / 2).0;
        assert!(c[1] > 110 && c[0] < 60, "{c:?}");
    }

    #[test]
    fn uncovered_parts_stay_white_and_the_credit_line_sits_at_the_foot() {
        let mut scenes = vec![scene(town())];
        let mut s = Session::new(plans(&scenes, 50.0, 4000));
        let strip = RgbImage::from_pixel(20, 4, image::Rgb([0, 0, 0]));
        s.add(
            0,
            &solid([90, 90, 90]),
            half(town(), true),
            Some((strip, 1.0)),
        )
        .unwrap();
        s.finish(&mut scenes, 50.0, 4000).unwrap();
        let img = image::load_from_memory(&scenes[0].backdrop.as_ref().unwrap().bytes)
            .unwrap()
            .to_rgb8();
        let (w, h) = img.dimensions();
        assert!(img.get_pixel(3 * w / 4, h / 2).0[0] > 240);
        // 20 by 4 CSS pixels at 50 pixels per inch: about 10 by 2 pixels in the bottom right.
        assert!(img.get_pixel(w - 3, h - 1).0[0] < 60);
        assert!(img.get_pixel(w - 30, h - 1).0[0] > 200);
    }

    #[test]
    fn missing_or_changed_pages_and_bad_input_are_refused() {
        let mut scenes = vec![scene(town()), scene(town())];
        let plans2 = plans(&scenes, 50.0, 4000);
        let mut s = Session::new(plans2.clone());
        assert!(s.add(2, &solid([0; 3]), half(town(), true), None).is_err());
        let bad = Bounds {
            west: 1.0,
            east: 0.0,
            south: 0.0,
            north: 1.0,
        };
        assert!(s.add(0, &solid([0; 3]), bad, None).is_err());
        s.add(0, &solid([0; 3]), half(town(), true), None).unwrap();
        s.add(1, &solid([0; 3]), half(town(), true), None).unwrap();
        // Page 0 was finished when page 1 began; it cannot be added to again.
        assert!(s.add(0, &solid([0; 3]), half(town(), true), None).is_err());
        let one = Session::new(plans2.clone());
        assert!(one.finish(&mut scenes, 50.0, 4000).is_err());
        let changed = Session::new(plans2);
        scenes[1].extent.east += 0.01;
        let err = changed.finish(&mut scenes, 50.0, 4000).unwrap_err();
        assert!(err.contains("changed"), "{err}");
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
    }
}
