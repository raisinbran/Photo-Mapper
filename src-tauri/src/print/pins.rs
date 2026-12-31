//! The photo pins on a printed map, the same as the Map page's: a picture in a white frame with a
//! pointer down to the photo's spot. Photos whose pins would be mostly hidden share one, which
//! carries their count. Every photo's dot is on its exact spot, under the pins.

use super::furniture::Rect;
use super::{text_width, Canvas, Jpeg};
use std::collections::HashMap;

/// What a pin needs to know of a photo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picture {
    pub jpeg: Option<Jpeg>,
    /// The camera's local date and time, which decides the photo a shared pin shows.
    pub taken: Option<String>,
}

/// A pin's side in points at size 1, and the sizes the window's slider allows.
const SIDE: f64 = 40.0;
const SIZES: (f64, f64) = (0.6, 1.8);
/// No pin is more than this share hidden by the pins in front of it, as on the Map page.
const MAX_HIDDEN: f64 = 0.5;
/// Most pins one file takes. Each carries its own copy of a picture, and pictures are read one by
/// one, so a file past this is refused before any is read.
pub(super) const MAX_PINS: usize = 5_000;
/// The Map page's proportions, as shares of the side.
const TAIL: f64 = 0.18;
const RADIUS: f64 = 0.13;
const FRAME: f64 = 0.054;
const COUNT: f64 = 0.23;

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const EMPTY: [u8; 3] = [205, 205, 205];

/// A pin on a page: the spot it points to, which is the pictured photo's, and how many it holds.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pin {
    pub id: i64,
    pub tip: [f64; 2],
    pub members: Vec<i64>,
}

/// The side of a pin for the window's size setting.
pub(super) fn side(size: Option<f64>) -> f64 {
    let size = size.filter(|s| s.is_finite()).unwrap_or(1.0);
    SIDE * size.clamp(SIZES.0, SIZES.1)
}

/// Gives each photo of `dots` a pin or a place in one. The newest photos come first, so the same
/// photo leads a shared pin as on the Map page. A photo joins the pin it overlaps most when a pin
/// of its own would leave it, or one behind it, more than half hidden. The pins come back to front:
/// the one lower on the page is drawn later.
pub(super) fn lay(
    dots: &[(i64, [f64; 2])],
    pictures: &HashMap<i64, Picture>,
    side: f64,
) -> Vec<Pin> {
    let taken = |id: i64| pictures.get(&id).and_then(|p| p.taken.as_deref());
    let mut ordered = dots.to_vec();
    ordered.sort_by(|a, b| taken(b.0).cmp(&taken(a.0)).then(a.0.cmp(&b.0)));
    let mut pins: Vec<(Pin, f64)> = Vec::new();
    // Pins by the square of side `side` their tip is in: only those in the nine around a photo can
    // overlap its pin, so a large library is not compared pin against pin.
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    #[allow(clippy::cast_possible_truncation)]
    let cell = |p: [f64; 2]| ((p[0] / side).floor() as i64, (p[1] / side).floor() as i64);
    for (id, at) in ordered {
        let mut hidden = 0.0;
        let mut most = (0.0, None);
        let mut buries = false;
        let mut covered: Vec<(usize, f64)> = Vec::new();
        let (x, y) = cell(at);
        let near = (-1..=1)
            .flat_map(|i| (-1..=1).map(move |j| (x + i, y + j)))
            .filter_map(|k| grid.get(&k))
            .flatten();
        for &i in near {
            let (other, under) = &pins[i];
            let across = (at[0] - other.tip[0]).abs();
            // Page points count upwards, so the lower pin, which is in front, has the smaller y.
            let lower = other.tip[1] - at[1];
            let share = (side - across).max(0.0) * (side - lower.abs()).max(0.0) / (side * side);
            if share == 0.0 {
                continue;
            }
            if share > most.0 {
                most = (share, Some(i));
            }
            if lower > 0.0 {
                covered.push((i, share));
                buries |= under + share > MAX_HIDDEN;
            } else {
                hidden += share;
            }
        }
        match most.1 {
            Some(host) if buries || hidden > MAX_HIDDEN => pins[host].0.members.push(id),
            _ => {
                for (i, share) in covered {
                    pins[i].1 += share;
                }
                let pin = Pin {
                    id,
                    tip: at,
                    members: vec![id],
                };
                grid.entry((x, y)).or_default().push(pins.len());
                pins.push((pin, hidden));
            }
        }
    }
    let mut pins: Vec<Pin> = pins.into_iter().map(|p| p.0).collect();
    // Level pins keep the earlier one in front.
    pins.reverse();
    pins.sort_by(|a, b| b.tip[1].total_cmp(&a.tip[1]));
    pins
}

/// Where a pin's frame stands: above its spot, unless the map ends there, and slid sideways to
/// stay whole. The second value is the height of its pointer, negative when it points up.
fn frame(map: [f64; 4], tip: [f64; 2], side: f64) -> (Rect, f64) {
    let tail = side * TAIL;
    let above = tip[1] + tail + side <= map[1] + map[3] || tip[1] - tail - side < map[1];
    let x = (tip[0] - side / 2.0)
        .min(map[0] + map[2] - side)
        .max(map[0]);
    let y = if above {
        tip[1] + tail
    } else {
        tip[1] - tail - side
    };
    let square = Rect {
        x,
        y,
        w: side,
        h: side,
    };
    (square, if above { tail } else { -tail })
}

/// The pins' spots that a dot of `radius` can mark without lying on any pin's picture.
pub(super) fn clear_tips(map: [f64; 4], pins: &[Pin], side: f64, radius: f64) -> Vec<[f64; 2]> {
    let frames: Vec<Rect> = pins.iter().map(|p| frame(map, p.tip, side).0).collect();
    pins.iter()
        .map(|p| p.tip)
        .filter(|&[x, y]| {
            !frames.iter().any(|r| {
                x + radius > r.x
                    && x - radius < r.x + r.w
                    && y + radius > r.y
                    && y - radius < r.y + r.h
            })
        })
        .collect()
}

/// The frame and its pointer as one filled shape, moved by `drop` points down the page.
pub(super) fn shape(c: &mut Canvas, r: Rect, tip: [f64; 2], tail: f64, drop: f64, colour: [u8; 3]) {
    c.fill_rgb(colour);
    c.rounded(r.x, r.y - drop, r.w, r.h, r.w * RADIUS);
    c.fill_nonzero(false);
    // Its base lies a little inside the frame, so no seam shows between the two.
    let base = tip[1] + tail + tail.signum() * 1.0 - drop;
    let half = tail.abs() + 1.0;
    let middle = tip[0].clamp(r.x + half, (r.x + r.w - half).max(r.x + half));
    c.subpath(
        &[
            [tip[0], tip[1] - drop],
            [middle - half, base],
            [middle + half, base],
        ],
        true,
    );
    c.fill_nonzero(false);
}

pub(super) fn draw(
    c: &mut Canvas,
    map: [f64; 4],
    pins: &[Pin],
    pictures: &HashMap<i64, Picture>,
    side: f64,
) {
    for pin in pins {
        let (r, tail) = frame(map, pin.tip, side);
        c.save();
        c.see_through();
        shape(c, r, pin.tip, tail, 1.2, BLACK);
        c.restore();
        shape(c, r, pin.tip, tail, 0.0, WHITE);

        let pad = side * FRAME;
        let inner = Rect {
            x: r.x + pad,
            y: r.y + pad,
            w: r.w - 2.0 * pad,
            h: r.h - 2.0 * pad,
        };
        c.save();
        c.rounded(inner.x, inner.y, inner.w, inner.h, side * RADIUS - pad);
        c.clip();
        match pictures.get(&pin.id).and_then(|p| p.jpeg.as_ref()) {
            // The picture fills its square; what runs over is cut off.
            Some(j) => {
                let (w, h) = (f64::from(j.width.max(1)), f64::from(j.height.max(1)));
                let scale = (inner.w / w).max(inner.h / h);
                let (w, h) = (w * scale, h * scale);
                c.image(
                    j.clone(),
                    inner.x + (inner.w - w) / 2.0,
                    inner.y + (inner.h - h) / 2.0,
                    w,
                    h,
                );
            }
            None => {
                c.fill_rgb(EMPTY);
                c.rect(inner.x, inner.y, inner.w, inner.h);
                c.fill_nonzero(false);
            }
        }
        if pin.members.len() > 1 {
            let text = pin.members.len().to_string();
            let size = side * COUNT;
            let (x, y) = (inner.x + size * 0.35, inner.y + size * 0.35);
            debug_assert!(text_width(&text, size) < inner.w);
            c.stroke_rgb(BLACK);
            c.line_width(size * 0.3);
            c.text_outline(x, y, size, &text);
            c.fill_rgb(WHITE);
            c.text(x, y, size, &text);
        }
        c.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: [f64; 4] = [0.0, 0.0, 540.0, 600.0];

    fn taken(ids: &[(i64, &str)]) -> HashMap<i64, Picture> {
        ids.iter()
            .map(|(id, t)| {
                let picture = Picture {
                    jpeg: None,
                    taken: Some((*t).to_string()),
                };
                (*id, picture)
            })
            .collect()
    }

    #[test]
    fn photos_close_together_share_the_newest_ones_pin_and_others_keep_their_own() {
        let dots = [
            (1, [100.0, 100.0]),
            (2, [104.0, 101.0]),
            (3, [300.0, 100.0]),
        ];
        let pins = lay(
            &dots,
            &taken(&[(1, "2026:01:01 10:00:00"), (2, "2026:01:02 10:00:00")]),
            40.0,
        );
        assert_eq!(pins.len(), 2);
        let shared = pins.iter().find(|p| p.members.len() == 2).unwrap();
        assert_eq!((shared.id, shared.tip), (2, [104.0, 101.0]));
        assert_eq!(shared.members, [2, 1]);
    }

    #[test]
    fn pins_up_to_half_over_each_other_stay_apart_and_the_lower_one_is_drawn_last() {
        let dots = [(1, [100.0, 100.0]), (2, [100.0, 125.0])];
        let pins = lay(&dots, &HashMap::new(), 40.0);
        assert_eq!(pins.iter().map(|p| p.id).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn every_photo_is_in_exactly_one_pin_however_crowded() {
        let dots: Vec<(i64, [f64; 2])> = (0..300)
            .map(|i| {
                (
                    i,
                    [200.0 + (i % 20) as f64 * 6.0, 200.0 + (i / 20) as f64 * 9.0],
                )
            })
            .collect();
        let pins = lay(&dots, &HashMap::new(), 40.0);
        let mut all: Vec<i64> = pins.iter().flat_map(|p| p.members.clone()).collect();
        all.sort_unstable();
        assert_eq!(all, (0..300).collect::<Vec<_>>());
        assert!(pins.len() < 100);
    }

    #[test]
    fn a_full_library_is_laid_out_in_practical_time() {
        // As many photos as a page takes, over the largest sheet, where most pins stand apart.
        let dots: Vec<(i64, [f64; 2])> = (0..200_000)
            .map(|i| (i, [(i % 500) as f64 * 9.0, (i / 500) as f64 * 9.0]))
            .collect();
        let started = std::time::Instant::now();
        let pins = lay(&dots, &HashMap::new(), side(Some(0.6)));
        let held: usize = pins.iter().map(|p| p.members.len()).sum();
        assert_eq!(held, 200_000);
        println!("{} pins in {:?}", pins.len(), started.elapsed());
        assert!(started.elapsed().as_secs() < 20);
    }

    #[test]
    fn a_pin_at_the_maps_edge_stays_whole_and_keeps_its_tip_on_the_spot() {
        let (r, tail) = frame(MAP, [2.0, 595.0], 40.0);
        assert!(tail < 0.0, "no room above, so it points up");
        assert_eq!((r.x, r.y + r.h), (0.0, 595.0 + tail));
        let (r, tail) = frame(MAP, [538.0, 100.0], 40.0);
        assert_eq!((r.x + r.w, r.y - tail), (540.0, 100.0));
    }

    #[test]
    fn a_spot_under_another_pins_picture_gets_no_dot_over_it() {
        // The second pin's spot is inside the picture of the first, which stands above its own.
        let pin = |id, tip| Pin {
            id,
            tip,
            members: vec![id],
        };
        let pins = [pin(1, [100.0, 100.0]), pin(2, [100.0, 125.0])];
        assert_eq!(clear_tips(MAP, &pins, 40.0, 3.0), [[100.0, 100.0]]);
    }

    #[test]
    fn the_slider_sizes_the_pin_within_its_limits() {
        assert_eq!(side(None), 40.0);
        assert_eq!(side(Some(f64::NAN)), 40.0);
        assert_eq!(side(Some(0.1)), 24.0);
        assert_eq!(side(Some(9.0)), 72.0);
    }
}
