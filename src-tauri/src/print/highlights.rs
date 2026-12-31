//! Highlighted photos on the map page: the photos the person picked are shown larger than the rest,
//! either as big pins or as cards along one side of the map joined to their spots. A highlight is
//! put where it covers no drawing line, scale bar, credit, caption or north arrow, and not another
//! highlight. When it fits nowhere it is not forced: it is left to the ordinary marker and the page
//! says so, so the file is always made.

use super::furniture::Rect;
use super::pins;
use super::{text_width, Canvas, Jpeg};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Most photos a page highlights.
pub const MAX_HIGHLIGHTS: usize = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HighlightStyle {
    #[default]
    Off,
    Pins,
    Cards,
}

/// The side of the map the cards stand along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MapSide {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const EMPTY: [u8; 3] = [205, 205, 205];
/// A highlighted pin's side against an ordinary pin's.
const PIN_GROWTH: f64 = 2.4;
const TAIL: f64 = 0.12;
/// How far from the map's edge a card stands, and the gap between neighbouring cards.
const EDGE: f64 = 8.0;
const GAP: f64 = 4.0;
/// Room kept around a line, in points, so a highlight does not touch it.
const LINE_CLEARANCE: f64 = 1.5;

/// What a highlight must keep clear of.
#[derive(Debug, Default)]
pub(super) struct Obstacles {
    pub rects: Vec<Rect>,
    pub segments: Vec<([f64; 2], [f64; 2])>,
}

impl Obstacles {
    fn hits(&self, r: &Rect) -> bool {
        self.rects.iter().any(|o| o.overlaps(r))
            || self.segments.iter().any(|s| segment_in_rect(s.0, s.1, r))
    }
}

/// Whether the segment touches the rectangle grown by the line clearance.
fn segment_in_rect(a: [f64; 2], b: [f64; 2], r: &Rect) -> bool {
    let (x0, y0, x1, y1) = (
        r.x - LINE_CLEARANCE,
        r.y - LINE_CLEARANCE,
        r.x + r.w + LINE_CLEARANCE,
        r.y + r.h + LINE_CLEARANCE,
    );
    if a[0].max(b[0]) < x0 || a[0].min(b[0]) > x1 || a[1].max(b[1]) < y0 || a[1].min(b[1]) > y1 {
        return false;
    }
    // Liang-Barsky clipping of the segment to the box.
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a[0] - x0),
        (dx, x1 - a[0]),
        (-dy, a[1] - y0),
        (dy, y1 - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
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
    t0 <= t1
}

/// Where one highlight goes.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Placed {
    pub id: i64,
    pub tip: [f64; 2],
    pub frame: Rect,
    /// A pin's pointer height, negative when it points up; zero for a card.
    pub tail: f64,
}

fn inside(map: [f64; 4], r: &Rect) -> bool {
    r.x >= map[0] && r.y >= map[1] && r.x + r.w <= map[0] + map[2] && r.y + r.h <= map[1] + map[3]
}

/// The pin's frame side for the window's pin size, limited to a share of the map.
fn pin_side(map: [f64; 4], base: f64) -> f64 {
    (base * PIN_GROWTH).min(map[2].min(map[3]) * 0.3).max(base)
}

/// Puts a large pin for each spot: above it or below, slid sideways and on a longer pointer if
/// need be, at the first place that is clear. Spots that fit nowhere come back as unplaced.
fn place_pins(
    map: [f64; 4],
    spots: &[(i64, [f64; 2])],
    base: f64,
    obstacles: &Obstacles,
) -> (Vec<Placed>, Vec<i64>) {
    let side = pin_side(map, base);
    let tail = side * TAIL;
    let mut placed: Vec<Placed> = Vec::new();
    let mut unplaced = Vec::new();
    for &(id, tip) in spots {
        let mut found = None;
        'search: for reach in [1.0, 2.5, 4.5] {
            for above in [true, false] {
                for shift in [0.0, -0.3, 0.3, -0.6, 0.6] {
                    let t = tail * reach;
                    let x = tip[0] - side / 2.0 + shift * side;
                    let y = if above { tip[1] + t } else { tip[1] - t - side };
                    let frame = Rect {
                        x,
                        y,
                        w: side,
                        h: side,
                    };
                    // The pointer, as the box from the spot to the frame's near edge. It is thin, so it may
                    // cross a line (a spot inside an outline must), but not a scale bar or a credit.
                    let (py0, py1) = if above {
                        (tip[1], y)
                    } else {
                        (y + side, tip[1])
                    };
                    let pointer = Rect {
                        x: tip[0].min(x + side / 2.0) - 1.0,
                        y: py0,
                        w: (tip[0] - (x + side / 2.0)).abs() + 2.0,
                        h: (py1 - py0).max(0.0),
                    };
                    let ok = inside(map, &frame)
                        && !obstacles.hits(&frame)
                        && !obstacles.rects.iter().any(|o| o.overlaps(&pointer))
                        && !placed.iter().any(|p| p.frame.overlaps(&frame));
                    if ok {
                        found = Some(Placed {
                            id,
                            tip,
                            frame,
                            tail: if above { t } else { -t },
                        });
                        break 'search;
                    }
                }
            }
        }
        match found {
            Some(p) => placed.push(p),
            None => unplaced.push(id),
        }
    }
    (placed, unplaced)
}

/// Puts a card for each spot along `side` of the map, as near the spot's own level as is clear.
fn place_cards(
    map: [f64; 4],
    side: MapSide,
    spots: &[(i64, [f64; 2])],
    base: f64,
    obstacles: &Obstacles,
) -> (Vec<Placed>, Vec<i64>) {
    let card = (map[2].min(map[3]) * 0.22).clamp(70.0, 140.0).max(base);
    let vertical = matches!(side, MapSide::Left | MapSide::Right);
    let (along_lo, along_hi) = if vertical {
        (map[1] + EDGE, map[1] + map[3] - EDGE - card)
    } else {
        (map[0] + EDGE, map[0] + map[2] - EDGE - card)
    };
    let across = match side {
        MapSide::Left => map[0] + EDGE,
        MapSide::Right => map[0] + map[2] - EDGE - card,
        MapSide::Bottom => map[1] + EDGE,
        MapSide::Top => map[1] + map[3] - EDGE - card,
    };
    let rect = |along: f64| {
        if vertical {
            Rect {
                x: across,
                y: along,
                w: card,
                h: card,
            }
        } else {
            Rect {
                x: along,
                y: across,
                w: card,
                h: card,
            }
        }
    };
    let mut placed: Vec<Placed> = Vec::new();
    let mut unplaced = Vec::new();
    for &(id, tip) in spots {
        let want = if vertical { tip[1] } else { tip[0] } - card / 2.0;
        let mut best: Option<(f64, f64)> = None;
        let mut a = along_lo;
        while a <= along_hi + 0.01 {
            let r = rect(a);
            let apart = placed.iter().all(|p| !grown(&p.frame, GAP).overlaps(&r));
            if apart && !obstacles.hits(&r) {
                let miss = (a - want).abs();
                if best.is_none_or(|b| miss < b.0) {
                    best = Some((miss, a));
                }
            }
            a += 6.0;
        }
        match best {
            Some((_, a)) => placed.push(Placed {
                id,
                tip,
                frame: rect(a),
                tail: 0.0,
            }),
            None => unplaced.push(id),
        }
    }
    (placed, unplaced)
}

fn grown(r: &Rect, by: f64) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2.0 * by,
        h: r.h + 2.0 * by,
    }
}

/// Places every highlight the style asks for: those that fit, and the ids of those that do not.
pub(super) fn place(
    style: HighlightStyle,
    side: MapSide,
    map: [f64; 4],
    spots: &[(i64, [f64; 2])],
    base: f64,
    obstacles: &Obstacles,
) -> (Vec<Placed>, Vec<i64>) {
    match style {
        HighlightStyle::Off => (Vec::new(), Vec::new()),
        HighlightStyle::Pins => place_pins(map, spots, base, obstacles),
        HighlightStyle::Cards => place_cards(map, side, spots, base, obstacles),
    }
}

fn picture(c: &mut Canvas, jpeg: Option<&Jpeg>, r: Rect, radius: f64) {
    c.save();
    c.rounded(r.x, r.y, r.w, r.h, radius);
    c.clip();
    match jpeg {
        Some(j) => {
            let (w, h) = (f64::from(j.width.max(1)), f64::from(j.height.max(1)));
            let k = (r.w / w).max(r.h / h);
            let (w, h) = (w * k, h * k);
            c.image(
                j.clone(),
                r.x + (r.w - w) / 2.0,
                r.y + (r.h - h) / 2.0,
                w,
                h,
            );
        }
        None => {
            c.fill_rgb(EMPTY);
            c.rect(r.x, r.y, r.w, r.h);
            c.fill_nonzero(false);
        }
    }
    c.restore();
}

/// The photo's number in a small white label in the picture's top left, when the file has them.
fn badge(c: &mut Canvas, r: Rect, number: u32) {
    let text = number.to_string();
    let (size, h) = (8.0, 11.0);
    let w = (text_width(&text, size) + 6.0).max(h);
    let (x, y) = (r.x + 3.0, r.y + r.h - h - 3.0);
    c.fill_rgb(WHITE);
    c.stroke_rgb(BLACK);
    c.line_width(0.5);
    c.rounded(x, y, w, h, 2.5);
    c.fill_nonzero(true);
    c.fill_rgb(BLACK);
    c.text(
        x + (w - text_width(&text, size)) / 2.0,
        y + 2.6,
        size,
        &text,
    );
}

pub(super) fn draw(
    c: &mut Canvas,
    style: HighlightStyle,
    placed: &[Placed],
    pictures: &HashMap<i64, Jpeg>,
    numbers: Option<&HashMap<i64, u32>>,
) {
    for p in placed {
        let pad = 2.5;
        let inner = Rect {
            x: p.frame.x + pad,
            y: p.frame.y + pad,
            w: p.frame.w - 2.0 * pad,
            h: p.frame.h - 2.0 * pad,
        };
        match style {
            HighlightStyle::Pins => {
                c.save();
                c.see_through();
                pins::shape(c, p.frame, p.tip, p.tail, 1.2, BLACK);
                c.restore();
                pins::shape(c, p.frame, p.tip, p.tail, 0.0, WHITE);
            }
            _ => {
                // A hairline from the card to the spot, with white under it so it reads on any map.
                let from = [
                    p.tip[0].clamp(p.frame.x, p.frame.x + p.frame.w),
                    p.tip[1].clamp(p.frame.y, p.frame.y + p.frame.h),
                ];
                c.stroke_rgb(WHITE);
                c.line_width(2.4);
                c.subpath(&[from, p.tip], false);
                c.stroke();
                c.stroke_rgb(BLACK);
                c.line_width(0.7);
                c.subpath(&[from, p.tip], false);
                c.stroke();
                c.fill_rgb(WHITE);
                c.stroke_rgb(BLACK);
                c.line_width(0.7);
                c.rect(p.frame.x, p.frame.y, p.frame.w, p.frame.h);
                c.fill_nonzero(true);
            }
        }
        picture(c, pictures.get(&p.id), inner, 3.0);
        if let Some(n) = numbers.and_then(|m| m.get(&p.id)) {
            badge(c, inner, *n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: [f64; 4] = [0.0, 0.0, 600.0, 400.0];

    #[test]
    fn a_pin_goes_above_its_spot_unless_a_line_is_there_and_then_below() {
        let spot = [(1, [300.0, 200.0])];
        let (placed, none) = place(
            HighlightStyle::Pins,
            MapSide::Right,
            MAP,
            &spot,
            40.0,
            &Obstacles::default(),
        );
        assert!(none.is_empty());
        assert!(placed[0].tail > 0.0, "above");
        let line = Obstacles {
            rects: Vec::new(),
            segments: vec![([250.0, 230.0], [350.0, 230.0])],
        };
        let (placed, none) = place(
            HighlightStyle::Pins,
            MapSide::Right,
            MAP,
            &spot,
            40.0,
            &line,
        );
        assert!(none.is_empty());
        assert!(
            placed[0].tail < 0.0
                || placed[0].frame.x + placed[0].frame.w < 250.0
                || placed[0].frame.x > 350.0
                || placed[0].frame.y > 230.0 + LINE_CLEARANCE
        );
        assert!(!line.hits(&placed[0].frame));
    }

    #[test]
    fn a_highlight_that_fits_nowhere_is_returned_not_forced() {
        // Lines every few points all over the map leave no clear place.
        let segments = (0..200)
            .map(|i| ([0.0, f64::from(i) * 2.0], [600.0, f64::from(i) * 2.0]))
            .collect();
        let all = Obstacles {
            rects: Vec::new(),
            segments,
        };
        let (placed, none) = place(
            HighlightStyle::Pins,
            MapSide::Right,
            MAP,
            &[(7, [300.0, 200.0])],
            40.0,
            &all,
        );
        assert!(placed.is_empty());
        assert_eq!(none, [7]);
    }

    #[test]
    fn cards_stand_along_the_chosen_side_clear_of_each_other_and_of_lines() {
        let spots = [
            (1, [100.0, 100.0]),
            (2, [120.0, 110.0]),
            (3, [300.0, 300.0]),
        ];
        let line = Obstacles {
            rects: Vec::new(),
            segments: vec![([0.0, 150.0], [600.0, 150.0])],
        };
        for side in [MapSide::Left, MapSide::Right, MapSide::Top, MapSide::Bottom] {
            let (placed, _) = place(HighlightStyle::Cards, side, MAP, &spots, 40.0, &line);
            assert!(!placed.is_empty(), "{side:?}");
            for (i, a) in placed.iter().enumerate() {
                assert!(inside(MAP, &a.frame));
                assert!(!line.hits(&a.frame), "{side:?} covers the line");
                for b in &placed[i + 1..] {
                    assert!(!a.frame.overlaps(&b.frame));
                }
            }
        }
    }
}
