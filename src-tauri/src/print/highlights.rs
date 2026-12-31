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
    #[cfg(test)]
    fn hits(&self, r: &Rect) -> bool {
        self.cost(r) > 0
    }

    /// What the line joining a frame to its photo's spot covers: a large number for each item and
    /// one for each drawing line it crosses, touches or runs along, along its whole length. A line
    /// that passes within the clearance of the spot itself is left out, since a photo that lies on
    /// a drawn line is touched there whatever is done.
    fn connector_cost(&self, frame_end: [f64; 2], tip: [f64; 2]) -> usize {
        CROWDED
            * self
                .rects
                .iter()
                .filter(|r| segment_in_rect(frame_end, tip, r))
                .count()
            + self
                .segments
                .iter()
                .filter(|s| any_beyond_spot(s.0, s.1, tip, |a, b| crosses(frame_end, tip, a, b)))
                .count()
    }

    /// Whether that line touches nothing at all, stopping at the first thing it touches.
    fn connector_clear(&self, frame_end: [f64; 2], tip: [f64; 2]) -> bool {
        !self
            .rects
            .iter()
            .any(|r| segment_in_rect(frame_end, tip, r))
            && !self
                .segments
                .iter()
                .any(|s| any_beyond_spot(s.0, s.1, tip, |a, b| crosses(frame_end, tip, a, b)))
    }

    /// The same for a pin's pointer, which is painted as a filled triangle from the spot to a base
    /// as wide as the pointer is long: any item or line it touches, apart from lines at the spot.
    fn tail_cost(&self, tri: [[f64; 2]; 3], tip: [f64; 2]) -> usize {
        let edges = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
        let inside = |p: [f64; 2]| {
            let side = |a: [f64; 2], b: [f64; 2]| {
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            };
            let (d0, d1, d2) = (
                side(tri[0], tri[1]),
                side(tri[1], tri[2]),
                side(tri[2], tri[0]),
            );
            !((d0 < 0.0 || d1 < 0.0 || d2 < 0.0) && (d0 > 0.0 || d1 > 0.0 || d2 > 0.0))
        };
        CROWDED
            * self
                .rects
                .iter()
                .filter(|r| edges.iter().any(|e| segment_in_rect(e.0, e.1, r)))
                .count()
            + self
                .segments
                .iter()
                .filter(|s| {
                    any_beyond_spot(s.0, s.1, tip, |a, b| {
                        inside(a) || inside(b) || edges.iter().any(|e| crosses(e.0, e.1, a, b))
                    })
                })
                .count()
    }

    /// A large number for each item the frame covers and one for each line.
    fn cost(&self, r: &Rect) -> usize {
        CROWDED * self.rects.iter().filter(|o| o.overlaps(r)).count()
            + FRAME_LINE
                * self
                    .segments
                    .iter()
                    .filter(|s| segment_in_rect(s.0, s.1, r))
                    .count()
    }
}

/// How far from a photo's spot a drawn line that passes through the spot is left out of the
/// count: a photo that lies on a line touches it there whatever is done, but the rest of that line
/// still counts, and so does any line that does not pass through the spot.
const SPOT_EXEMPT: f64 = 4.0;

/// Whether `test` holds for the segment `a`-`b` or, when it passes through the spot `tip`, for
/// what is left of it outside the exempt disc around the spot.
fn any_beyond_spot(
    a: [f64; 2],
    b: [f64; 2],
    tip: [f64; 2],
    test: impl Fn([f64; 2], [f64; 2]) -> bool,
) -> bool {
    match spot_cut(a, b, tip) {
        None => test(a, b),
        Some((t0, t1)) => {
            let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            (t0 > 0.0 && test(a, at(t0.min(1.0)))) || (t1 < 1.0 && test(at(t1.max(0.0)), b))
        }
    }
}

/// For a segment that passes through the spot, the two places along it (as shares of its length)
/// where it enters and leaves the exempt disc; `None` for a segment that does not pass through
/// the spot, and so is not cut at all.
fn spot_cut(a: [f64; 2], b: [f64; 2], tip: [f64; 2]) -> Option<(f64, f64)> {
    if point_to_segment(tip, a, b) > LINE_CLEARANCE {
        return None;
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (fx, fy) = (a[0] - tip[0], a[1] - tip[1]);
    let (qa, qb, qc) = (
        dx * dx + dy * dy,
        2.0 * (fx * dx + fy * dy),
        fx * fx + fy * fy - SPOT_EXEMPT * SPOT_EXEMPT,
    );
    let disc = qb * qb - 4.0 * qa * qc;
    if qa == 0.0 || disc <= 0.0 {
        // Wholly inside the disc: nothing of it is left to count.
        return Some((f64::INFINITY, f64::NEG_INFINITY));
    }
    Some((
        (-qb - disc.sqrt()) / (2.0 * qa),
        (-qb + disc.sqrt()) / (2.0 * qa),
    ))
}

/// The distance from point `p` to the segment `a`-`b`.
fn point_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

/// Whether the segment `a`-`b` crosses the segment `c`-`d`, touches it, runs along it or comes
/// within `LINE_CLEARANCE` of it: any of which paints one stroke over the other.
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        return true;
    }
    [
        point_to_segment(a, c, d),
        point_to_segment(b, c, d),
        point_to_segment(c, a, b),
        point_to_segment(d, a, b),
    ]
    .into_iter()
    .any(|d| d <= LINE_CLEARANCE)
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

/// What the person asked for one highlighted photo.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Want {
    pub id: i64,
    /// The photo's spot on the page.
    pub tip: [f64; 2],
    /// Big pin or card.
    pub style: HighlightStyle,
    /// Where the person dragged it to, as the centre of its frame on the page; it stays there.
    pub at: Option<[f64; 2]>,
}

/// Where one highlight goes.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Placed {
    pub id: i64,
    pub tip: [f64; 2],
    pub frame: Rect,
    /// A pin's pointer height, negative when it points up; zero where a line joins it instead.
    pub tail: f64,
    /// Whether it is drawn as a pin with a pointer, rather than a card with a line.
    pub pointer: bool,
    /// Whether the best place found still covers a line or other item. A highlight the person
    /// placed is never counted: where they put it is their choice.
    pub covers: bool,
}

/// A highlight's frame on the page, for the window to put a handle over it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Frame {
    pub id: i64,
    /// The frame's left, bottom, width and height in points, from the page's bottom left.
    pub rect: [f64; 4],
    /// Whether the person placed it by hand.
    pub by_hand: bool,
}

const CROWDED: usize = 1000;
/// A frame lying over a line weighs more than the thin line to a photo's spot crossing one.
const FRAME_LINE: usize = 8;

fn inside(map: [f64; 4], r: &Rect) -> bool {
    r.x >= map[0] && r.y >= map[1] && r.x + r.w <= map[0] + map[2] && r.y + r.h <= map[1] + map[3]
}

fn keep_inside(map: [f64; 4], r: Rect) -> Rect {
    Rect {
        x: r.x.min(map[0] + map[2] - r.w).max(map[0]),
        y: r.y.min(map[1] + map[3] - r.h).max(map[1]),
        ..r
    }
}

/// The pin's frame side for the window's pin size, limited to a share of the map.
fn pin_side(map: [f64; 4], base: f64) -> f64 {
    (base * PIN_GROWTH).min(map[2].min(map[3]) * 0.3).max(base)
}

/// How much of what must stay clear the frame covers: a large number for each item, one for each
/// line, and a large number for lying over another highlight.
fn cost(obstacles: &Obstacles, placed: &[Placed], r: &Rect) -> usize {
    obstacles.cost(r) + CROWDED * placed.iter().filter(|p| p.frame.overlaps(r)).count()
}

/// The corners of the pointer a pin is painted with, as `pins::shape` draws it.
fn pin_tail(r: &Rect, tip: [f64; 2], tail: f64) -> [[f64; 2]; 3] {
    let base = tip[1] + tail + tail.signum();
    let half = tail.abs() + 1.0;
    let middle = tip[0].clamp(r.x + half, (r.x + r.w - half).max(r.x + half));
    [tip, [middle - half, base], [middle + half, base]]
}

/// The large pin for one spot: above it or below, slid sideways and on a longer pointer if need
/// be, at the first place that is clear, else where least is covered.
fn pin_for(
    map: [f64; 4],
    want: &Want,
    side: f64,
    obstacles: &Obstacles,
    placed: &[Placed],
) -> Placed {
    let tip = want.tip;
    let tail = side * TAIL;
    let mut best: Option<(usize, Placed)> = None;
    for reach in [1.0, 2.5, 4.5] {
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
                if !inside(map, &frame) {
                    continue;
                }
                // The pointer runs from the spot to the frame's near edge middle. It is thin, so it
                // may cross a line (a spot inside an outline must), but that counts against the
                // place, and a place where it does is reported as covering.
                let signed = if above { t } else { -t };
                let c = cost(obstacles, placed, &frame)
                    + obstacles.tail_cost(pin_tail(&frame, tip, signed), tip);
                let here = Placed {
                    id: want.id,
                    tip,
                    frame,
                    tail: if above { t } else { -t },
                    pointer: true,
                    covers: c > 0,
                };
                if c == 0 {
                    return here;
                }
                if best.as_ref().is_none_or(|b| c < b.0) {
                    best = Some((c, here));
                }
            }
        }
    }
    best.map(|b| b.1).unwrap_or_else(|| {
        let frame = keep_inside(
            map,
            Rect {
                x: tip[0] - side / 2.0,
                y: tip[1] + tail,
                w: side,
                h: side,
            },
        );
        Placed {
            id: want.id,
            tip,
            frame,
            tail: 0.0,
            pointer: false,
            covers: cost(obstacles, placed, &frame) > 0,
        }
    })
}

/// The card for one spot along `side` of the map, as near the spot's own level as is clear, else
/// where least is covered.
fn card_for(
    map: [f64; 4],
    side: MapSide,
    want: &Want,
    base: f64,
    obstacles: &Obstacles,
    placed: &[Placed],
) -> Placed {
    let card = (map[2].min(map[3]) * 0.22)
        .clamp(70.0, 140.0)
        .max(base)
        .min(map[2].min(map[3]));
    let vertical = matches!(side, MapSide::Left | MapSide::Right);
    let (along_lo, along_hi) = if vertical {
        (map[1] + EDGE, (map[1] + map[3] - EDGE - card).max(map[1]))
    } else {
        (map[0] + EDGE, (map[0] + map[2] - EDGE - card).max(map[0]))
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
    let tip = want.tip;
    let wanted = if vertical { tip[1] } else { tip[0] } - card / 2.0;
    // Only what lies in the box from the spot to the whole strip the card may stand in can touch
    // the card or its line.
    let zone = {
        let (lo, hi) = (rect(along_lo), rect(along_hi));
        let (x0, y0) = (lo.x.min(hi.x).min(tip[0]), lo.y.min(hi.y).min(tip[1]));
        let (x1, y1) = (
            (lo.x + lo.w).max(hi.x + hi.w).max(tip[0]),
            (lo.y + lo.h).max(hi.y + hi.h).max(tip[1]),
        );
        Rect {
            x: x0 - LINE_CLEARANCE,
            y: y0 - LINE_CLEARANCE,
            w: x1 - x0 + 2.0 * LINE_CLEARANCE,
            h: y1 - y0 + 2.0 * LINE_CLEARANCE,
        }
    };
    let near = Obstacles {
        rects: obstacles.rects.clone(),
        segments: obstacles
            .segments
            .iter()
            .filter(|s| segment_in_rect(s.0, s.1, &zone))
            .copied()
            .collect(),
    };
    let obstacles = &near;
    // Every cost that depends on the card's own place changes only where the card begins or stops
    // touching something, so those places are tried as well as the steady steps: a clear gap that
    // is narrower than a step cannot be skipped.
    let mut stops: Vec<f64> = Vec::new();
    let mut a = along_lo;
    while a <= along_hi + 0.01 {
        stops.push(a);
        a += 6.0;
    }
    let band = {
        let r = rect(along_lo);
        if vertical {
            (r.x - LINE_CLEARANCE, r.x + r.w + LINE_CLEARANCE)
        } else {
            (r.y - LINE_CLEARANCE, r.y + r.h + LINE_CLEARANCE)
        }
    };
    let mut edges: Vec<(f64, f64)> = Vec::new();
    for o in &obstacles.rects {
        edges.push(if vertical {
            (o.y, o.y + o.h)
        } else {
            (o.x, o.x + o.w)
        });
    }
    for p in placed {
        edges.push(if vertical {
            (p.frame.y - GAP, p.frame.y + p.frame.h + GAP)
        } else {
            (p.frame.x - GAP, p.frame.x + p.frame.w + GAP)
        });
    }
    for s in &obstacles.segments {
        if let Some(span) = along_span(s.0, s.1, band, vertical) {
            edges.push((span.0 - LINE_CLEARANCE, span.1 + LINE_CLEARANCE));
        }
    }
    for (lo, hi) in edges {
        // The card touches this from `lo - card` to `hi`: just before and just after are tried.
        for e in [lo - card - 0.05, hi + 0.05] {
            if e >= along_lo && e <= along_hi {
                stops.push(e);
            }
        }
    }
    let try_at = |a: f64| {
        let r = rect(a);
        let crowd = placed
            .iter()
            .filter(|p| grown(&p.frame, GAP).overlaps(&r))
            .count();
        let joins = [tip[0].clamp(r.x, r.x + r.w), tip[1].clamp(r.y, r.y + r.h)];
        let c = obstacles.cost(&r) + CROWDED * crowd + obstacles.connector_cost(joins, tip);
        (c, (a - wanted).abs(), a)
    };
    let mut best: Option<(usize, f64, f64)> = None;
    let consider = |best: &mut Option<(usize, f64, f64)>, t: (usize, f64, f64)| {
        if best.is_none_or(|b| (t.0, t.1) < (b.0, b.1)) {
            *best = Some(t);
        }
    };
    for a in stops {
        consider(&mut best, try_at(a));
    }
    if best.is_none_or(|b| b.0 > 0) {
        // Nothing was clear yet. The line from the spot to the card changes what it touches only
        // where it passes just clear of an end of a drawn line or a corner of an item, so those
        // places are tried too, on both sides of each: a clear line is found if there is one.
        let near_edge = if vertical {
            tip[0].clamp(rect(along_lo).x, rect(along_lo).x + card)
        } else {
            tip[1].clamp(rect(along_lo).y, rect(along_lo).y + card)
        };
        // Where a drawn line is cut by the exempt disc, its ends there are corners too.
        let mut points: Vec<[f64; 2]> = Vec::new();
        for s in &obstacles.segments {
            points.extend([s.0, s.1]);
            if let Some((t0, t1)) = spot_cut(s.0, s.1, tip) {
                for t in [t0, t1] {
                    if (0.0..=1.0).contains(&t) {
                        points.push([
                            s.0[0] + t * (s.1[0] - s.0[0]),
                            s.0[1] + t * (s.1[1] - s.0[1]),
                        ]);
                    }
                }
            }
        }
        for o in &obstacles.rects {
            points.extend([
                [o.x, o.y],
                [o.x + o.w, o.y],
                [o.x, o.y + o.h],
                [o.x + o.w, o.y + o.h],
            ]);
        }
        let mut more: Vec<f64> = Vec::new();
        for e in points {
            let (dx, dy) = (e[0] - tip[0], e[1] - tip[1]);
            let len = dx.hypot(dy);
            if len == 0.0 {
                continue;
            }
            // A line from the spot passes at the clearance, plus a hair, from the corner when it
            // runs through a point that far to the side of the corner, scaled for the distance.
            let reach_clear = LINE_CLEARANCE + 1e-4;
            if len <= reach_clear {
                continue;
            }
            let side = reach_clear * len / (len * len - reach_clear * reach_clear).sqrt();
            for off in [-side, side] {
                let q = [e[0] - dy / len * off, e[1] + dx / len * off];
                let (qa, qc, ta) = if vertical {
                    (q[0] - tip[0], q[1] - tip[1], near_edge - tip[0])
                } else {
                    (q[1] - tip[1], q[0] - tip[0], near_edge - tip[1])
                };
                if qa == 0.0 || ta / qa <= 0.0 {
                    continue;
                }
                let reach = (if vertical { tip[1] } else { tip[0] }) + ta / qa * qc;
                more.extend([reach, reach - card]);
            }
        }
        more.retain(|a| *a >= along_lo && *a <= along_hi);
        // Nearest the spot's own level first. Only a place with nothing at all in the way helps
        // now, so each is checked until something is found in the way.
        more.sort_by(|a, b| (*a - wanted).abs().total_cmp(&(*b - wanted).abs()));
        if let Some(a) = more.into_iter().find(|a| {
            let r = rect(*a);
            !placed.iter().any(|p| grown(&p.frame, GAP).overlaps(&r))
                && !obstacles.rects.iter().any(|o| o.overlaps(&r))
                && !obstacles
                    .segments
                    .iter()
                    .any(|s| segment_in_rect(s.0, s.1, &r))
                && obstacles.connector_clear(
                    [tip[0].clamp(r.x, r.x + r.w), tip[1].clamp(r.y, r.y + r.h)],
                    tip,
                )
        }) {
            consider(&mut best, try_at(a));
        }
    }
    let (c, _, a) = best.unwrap_or((0, 0.0, along_lo));
    Placed {
        id: want.id,
        tip,
        frame: keep_inside(map, rect(a)),
        tail: 0.0,
        pointer: false,
        covers: c > 0,
    }
}

/// The least and greatest along-the-side coordinate of the part of a segment that lies within the
/// band `(lo, hi)` across the side, if any.
fn along_span(a: [f64; 2], b: [f64; 2], band: (f64, f64), vertical: bool) -> Option<(f64, f64)> {
    let (ac, bc, aa, ba) = if vertical {
        (a[0], b[0], a[1], b[1])
    } else {
        (a[1], b[1], a[0], b[0])
    };
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = bc - ac;
    if d == 0.0 {
        if ac < band.0 || ac > band.1 {
            return None;
        }
    } else {
        let (u, v) = ((band.0 - ac) / d, (band.1 - ac) / d);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
        if t0 > t1 {
            return None;
        }
    }
    let (p, q) = (aa + (ba - aa) * t0, aa + (ba - aa) * t1);
    Some((p.min(q), p.max(q)))
}

fn grown(r: &Rect, by: f64) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2.0 * by,
        h: r.h + 2.0 * by,
    }
}

/// Places every highlight. Those the person dragged keep exactly where they were put; the rest go
/// where they cover nothing that must stay clear, or where they cover least. Every highlight is
/// placed, and those that still cover something are marked so the window can say so.
pub(super) fn place(
    side: MapSide,
    map: [f64; 4],
    wants: &[Want],
    base: f64,
    obstacles: &Obstacles,
) -> Vec<Placed> {
    let pin_size = pin_side(map, base);
    let card_size = (map[2].min(map[3]) * 0.22).clamp(70.0, 140.0).max(base);
    let mut placed: Vec<Placed> = Vec::new();
    for w in wants.iter().filter(|w| w.at.is_some()) {
        let at = w.at.unwrap_or(w.tip);
        let size = if w.style == HighlightStyle::Cards {
            card_size
        } else {
            pin_size
        };
        let frame = keep_inside(
            map,
            Rect {
                x: at[0] - size / 2.0,
                y: at[1] - size / 2.0,
                w: size,
                h: size,
            },
        );
        placed.push(Placed {
            id: w.id,
            tip: w.tip,
            frame,
            tail: 0.0,
            pointer: false,
            covers: false,
        });
    }
    for w in wants.iter().filter(|w| w.at.is_none()) {
        let one = if w.style == HighlightStyle::Cards {
            card_for(map, side, w, base, obstacles, &placed)
        } else {
            pin_for(map, w, pin_size, obstacles, &placed)
        };
        placed.push(one);
    }
    placed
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
        match p.pointer {
            true => {
                c.save();
                c.see_through();
                pins::shape(c, p.frame, p.tip, p.tail, 1.2, BLACK);
                c.restore();
                pins::shape(c, p.frame, p.tip, p.tail, 0.0, WHITE);
            }
            false => {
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

    fn want(id: i64, tip: [f64; 2], style: HighlightStyle) -> Want {
        Want {
            id,
            tip,
            style,
            at: None,
        }
    }

    fn lines(ys: impl Iterator<Item = f64>) -> Obstacles {
        Obstacles {
            rects: Vec::new(),
            segments: ys.map(|y| ([0.0, y], [600.0, y])).collect(),
        }
    }

    #[test]
    fn a_pin_goes_above_its_spot_unless_a_line_is_there_and_then_clear_of_it() {
        let spot = [want(1, [300.0, 200.0], HighlightStyle::Pins)];
        let none = Obstacles::default();
        let placed = place(MapSide::Right, MAP, &spot, 40.0, &none);
        assert!(placed[0].tail > 0.0 && !placed[0].covers, "above");
        let line = lines([230.0].into_iter());
        let placed = place(MapSide::Right, MAP, &spot, 40.0, &line);
        assert!(!placed[0].covers && !line.hits(&placed[0].frame));
    }

    #[test]
    fn a_highlight_that_fits_nowhere_clear_is_still_placed_where_it_covers_least() {
        // Lines every two points leave no clear place; the frame still goes somewhere, marked.
        let all = lines((0..200).map(|i| f64::from(i) * 2.0));
        for style in [HighlightStyle::Pins, HighlightStyle::Cards] {
            let placed = place(
                MapSide::Right,
                MAP,
                &[want(7, [300.0, 200.0], style)],
                40.0,
                &all,
            );
            assert_eq!(placed.len(), 1, "{style:?}");
            assert!(
                placed[0].covers && inside(MAP, &placed[0].frame),
                "{style:?}"
            );
        }
    }

    #[test]
    fn a_connector_that_crosses_a_line_counts_even_when_the_frame_is_clear() {
        // A line from top to bottom between the spot and the cards on the right.
        let wall = Obstacles {
            rects: Vec::new(),
            segments: vec![([300.0, 0.0], [300.0, 400.0])],
        };
        let behind = want(1, [100.0, 200.0], HighlightStyle::Cards);
        let placed = place(MapSide::Right, MAP, &[behind], 40.0, &wall);
        assert!(!wall.hits(&placed[0].frame), "the card itself is clear");
        assert!(placed[0].covers, "its line to the spot crosses the wall");
        // On the cards' own side of the wall nothing is crossed.
        let near = want(2, [500.0, 200.0], HighlightStyle::Cards);
        assert!(!place(MapSide::Right, MAP, &[near], 40.0, &wall)[0].covers);
        // A pin whose spot has the wall right beside it picks a side of the wall it can reach.
        let pin = want(3, [296.0, 200.0], HighlightStyle::Pins);
        let p = place(MapSide::Right, MAP, &[pin], 40.0, &wall);
        assert!(!p[0].covers || !wall.hits(&p[0].frame));
    }

    #[test]
    fn a_connector_lying_along_or_touching_a_line_counts_too() {
        // A horizontal line at the spot's own level: the card's line to the spot runs along it.
        let along = Obstacles {
            rects: Vec::new(),
            segments: vec![([0.0, 200.0], [600.0, 200.0])],
        };
        let card = want(1, [100.0, 200.0], HighlightStyle::Cards);
        let placed = place(MapSide::Right, MAP, &[card], 40.0, &along);
        assert!(!along.hits(&placed[0].frame));
        let frame = placed[0].frame;
        // The frame only stays on that level if it is clear, and then its line is along the line.
        let on_level = frame.y <= 200.0 && 200.0 <= frame.y + frame.h;
        assert!(!on_level || placed[0].covers);
        // A line ending exactly on the spot, vertical, with a pin pointing up at it.
        let touching = Obstacles {
            rects: Vec::new(),
            segments: vec![([300.0, 200.0], [300.0, 380.0])],
        };
        let pin = want(2, [300.0, 200.0], HighlightStyle::Pins);
        let p = place(MapSide::Right, MAP, &[pin], 40.0, &touching);
        assert!(
            !p[0].covers && !touching.hits(&p[0].frame),
            "the pin moves clear of the line it would run along"
        );
        assert!(crosses(
            [300.0, 200.0],
            [300.0, 250.0],
            [300.0, 210.0],
            [300.0, 380.0]
        ));
        assert!(crosses([0.0, 0.0], [10.0, 0.0], [10.0, 0.0], [10.0, 9.0]));
        assert!(!crosses([0.0, 0.0], [10.0, 0.0], [0.0, 5.0], [10.0, 5.0]));
    }

    #[test]
    fn the_whole_leader_and_the_whole_painted_pointer_count() {
        // A short line crossing a card's leader 2.5 pt from the spot, which is past the clearance
        // at the spot itself, so it is no overlap the spot makes unavoidable.
        let near = Obstacles {
            rects: Vec::new(),
            segments: vec![([102.5, 190.0], [102.5, 210.0])],
        };
        assert!(near.connector_cost([500.0, 200.0], [100.0, 200.0]) > 0);
        // A line through the spot itself is left out.
        let at = Obstacles {
            rects: Vec::new(),
            segments: vec![([101.0, 190.0], [101.0, 210.0])],
        };
        assert_eq!(at.connector_cost([500.0, 200.0], [100.0, 200.0]), 0);
        // A short line inside a pin's pointer, well off its centreline and clear of its frame.
        let off = Obstacles {
            rects: Vec::new(),
            segments: vec![([303.0, 204.0], [303.0, 208.0])],
        };
        let tip = [300.0, 200.0];
        let frame = Rect {
            x: 252.0,
            y: 212.0,
            w: 96.0,
            h: 96.0,
        };
        assert!(!off.hits(&frame));
        assert!(off.tail_cost(pin_tail(&frame, tip, 11.5), tip) > 0);
        let p = place(
            MapSide::Right,
            MAP,
            &[want(2, tip, HighlightStyle::Pins)],
            40.0,
            &off,
        );
        assert!(
            p[0].covers || off.tail_cost(pin_tail(&p[0].frame, tip, p[0].tail), tip) == 0,
            "a pin whose pointer meets a line is moved or reported"
        );
    }

    #[test]
    fn a_card_finds_a_clear_slot_narrower_than_a_step() {
        // Two blocks leave a gap of one point for the card's top edge, between the 6 pt steps.
        let blocks = Obstacles {
            rects: vec![
                Rect {
                    x: 504.0,
                    y: 0.0,
                    w: 88.0,
                    h: 150.0,
                },
                Rect {
                    x: 504.0,
                    y: 239.5,
                    w: 88.0,
                    h: 100.0,
                },
            ],
            segments: Vec::new(),
        };
        let card = want(1, [100.0, 200.0], HighlightStyle::Cards);
        let p = place(MapSide::Right, MAP, &[card], 40.0, &blocks);
        assert!(!p[0].covers, "the clear slot was found");
        assert!(!blocks.hits(&p[0].frame));
    }

    #[test]
    fn a_line_that_starts_at_the_spot_and_runs_on_counts_beyond_the_spot() {
        let tip = [100.0, 200.0];
        let from_spot = Obstacles {
            rects: Vec::new(),
            segments: vec![([100.0, 200.0], [300.0, 200.0])],
        };
        // The card's leader runs along it for 200 pt.
        assert!(from_spot.connector_cost([500.0, 200.0], tip) > 0);
        // A pin's pointer, painted upwards from the spot along a line that starts at the spot.
        let up = Obstacles {
            rects: Vec::new(),
            segments: vec![([100.0, 200.0], [100.0, 215.0])],
        };
        let frame = Rect {
            x: 52.0,
            y: 212.0,
            w: 96.0,
            h: 96.0,
        };
        assert!(up.tail_cost(pin_tail(&frame, tip, 11.5), tip) > 0);
        // Only the exempt part: a short line ending inside the disc at the spot is no cost.
        let short = Obstacles {
            rects: Vec::new(),
            segments: vec![([100.0, 200.0], [102.0, 200.0])],
        };
        assert_eq!(short.connector_cost([500.0, 200.0], tip), 0);
    }

    #[test]
    fn a_card_finds_a_clear_leader_between_two_lines_that_never_reach_its_strip() {
        let blocks = Obstacles {
            rects: vec![
                Rect {
                    x: 504.0,
                    y: 0.0,
                    w: 88.0,
                    h: 200.1,
                },
                Rect {
                    x: 504.0,
                    y: 318.0,
                    w: 88.0,
                    h: 82.0,
                },
            ],
            segments: vec![
                ([300.0, 200.05], [300.0, 200.3]),
                ([300.0, 204.0], [300.0, 251.5]),
            ],
        };
        let card = want(1, [100.0, 200.0], HighlightStyle::Cards);
        let p = place(MapSide::Right, MAP, &[card], 40.0, &blocks);
        assert!(!p[0].covers, "the clear leader was found");
    }

    #[test]
    fn a_clear_leader_is_found_among_hundreds_of_places_to_try() {
        // As the test before, with 200 tiny lines near the leader's path that add many places
        // to try but leave the one clear route alone.
        let mut segments = vec![
            ([300.0, 200.05], [300.0, 200.3]),
            ([300.0, 204.0], [300.0, 251.5]),
        ];
        segments.extend((0..200).map(|i| {
            let y = 202.0 + f64::from(i) * 0.0085;
            ([150.0, y], [152.0, y])
        }));
        let blocks = Obstacles {
            rects: vec![
                Rect {
                    x: 504.0,
                    y: 0.0,
                    w: 88.0,
                    h: 200.1,
                },
                Rect {
                    x: 504.0,
                    y: 318.0,
                    w: 88.0,
                    h: 82.0,
                },
            ],
            segments,
        };
        let card = want(1, [100.0, 200.0], HighlightStyle::Cards);
        let p = place(MapSide::Right, MAP, &[card], 40.0, &blocks);
        assert!(!p[0].covers, "the clear leader was found");
    }

    #[test]
    fn a_card_finds_a_leader_that_just_clears_the_edge_of_the_spot_exemption() {
        // A line leaves the spot at a shallow angle. A leader is clear of it only from where it
        // clears the point where the exempt disc cuts the line, not the line's far end.
        let map = [0.0, 0.0, 600.0, 1000.0];
        let tip = [100.0, 500.0];
        let line = ([100.0, 500.0], [300.0, 508.0]);
        let clear_at = |a: f64| {
            Obstacles {
                rects: Vec::new(),
                segments: vec![line],
            }
            .connector_cost([460.0, a], tip)
                == 0
        };
        let (mut lo, mut hi) = (600.0, 800.0);
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if clear_at(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        // Frames may stand only within 0.04 pt of the first clear leader.
        let first = hi;
        let blocks = Obstacles {
            rects: vec![
                Rect {
                    x: 480.0,
                    y: 0.0,
                    w: 112.0,
                    h: first - 0.001,
                },
                Rect {
                    x: 480.0,
                    y: first + 0.04 + 132.0,
                    w: 112.0,
                    h: 100.0,
                },
            ],
            segments: vec![line],
        };
        let p = place(
            MapSide::Right,
            map,
            &[want(1, tip, HighlightStyle::Cards)],
            40.0,
            &blocks,
        );
        assert!(
            !p[0].covers,
            "the leader that clears the cut point was found"
        );
    }

    #[test]
    fn a_highlight_the_person_dragged_stays_exactly_there_over_anything() {
        let all = lines((0..200).map(|i| f64::from(i) * 2.0));
        let mut w = want(3, [300.0, 200.0], HighlightStyle::Pins);
        w.at = Some([100.0, 100.0]);
        let placed = place(MapSide::Right, MAP, &[w], 40.0, &all);
        let r = placed[0].frame;
        assert!(
            ((r.x + r.w / 2.0) - 100.0).abs() < 1e-9 && ((r.y + r.h / 2.0) - 100.0).abs() < 1e-9
        );
        assert!(!placed[0].pointer && !placed[0].covers);
    }

    #[test]
    fn cards_stand_along_the_chosen_side_clear_of_each_other_and_of_lines() {
        let wants = [
            want(1, [100.0, 100.0], HighlightStyle::Cards),
            want(2, [120.0, 110.0], HighlightStyle::Cards),
            want(3, [300.0, 300.0], HighlightStyle::Cards),
        ];
        let line = lines([150.0].into_iter());
        for side in [MapSide::Left, MapSide::Right, MapSide::Top, MapSide::Bottom] {
            let placed = place(side, MAP, &wants, 40.0, &line);
            assert_eq!(placed.len(), 3, "{side:?}");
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
