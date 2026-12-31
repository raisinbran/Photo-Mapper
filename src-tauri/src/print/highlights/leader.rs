//! Finding a clear place for a card by interval arithmetic instead of trying places one by one.
//!
//! Where a card's top edge may stand (`a`, along the side) is blocked by an interval for each
//! thing in the way: an item or a drawn line the card would cover, another highlight, and the
//! line from the photo's spot to the card, which sweeps across the map as the card slides. Each
//! interval is worked out once per obstacle, so the work grows with the number of obstacles and
//! not with their number times the number of places. Any `a` outside every interval is clear.

use super::{along_span, grown, spot_cut, Obstacles, Placed, GAP, LINE_CLEARANCE};
use crate::print::furniture::Rect;
use std::f64::consts::FRAC_PI_2;

/// What is needed to look for a clear place.
pub(super) struct Strip<'a> {
    pub obstacles: &'a Obstacles,
    pub placed: &'a [Placed],
    pub tip: [f64; 2],
    pub card: f64,
    /// Whether the strip runs along y (cards on the left or right).
    pub vertical: bool,
    /// The strip's across coordinate where the card begins, and the card's nearer edge to the spot.
    pub across: f64,
    pub near_edge: f64,
    pub lo: f64,
    pub hi: f64,
    pub wanted: f64,
}

type Span = (f64, f64);

impl Strip<'_> {
    /// The place nearest `wanted` that nothing blocks, if any.
    pub fn clear_place(&self) -> Option<f64> {
        let mut blocked = self.frame_blocks();
        blocked.extend(self.leader_blocks());
        blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<f64> = None;
        let mut offer = |g0: f64, g1: f64, closed0: bool, closed1: bool| {
            if g1 < g0 || (g1 == g0 && !(closed0 && closed1)) {
                return;
            }
            // Inside an open end by a hair, or by half the gap if it is narrower.
            let d = ((g1 - g0) / 2.0).min(1e-4);
            let a = if closed0 { g0 } else { g0 + d };
            let b = if closed1 { g1 } else { g1 - d };
            let p = self.wanted.clamp(a, b.max(a));
            if best.is_none_or(|q| (p - self.wanted).abs() < (q - self.wanted).abs()) {
                best = Some(p);
            }
        };
        // Everything from `reach` on is unblocked so far; `closed` says `reach` itself is too.
        let (mut reach, mut closed) = (self.lo, true);
        for (s, e) in blocked {
            if s > reach {
                let (end, end_closed) = if s > self.hi {
                    (self.hi, true)
                } else {
                    (s, false)
                };
                offer(reach, end, closed, end_closed);
            }
            if e >= reach {
                reach = e;
                closed = false;
            }
            if reach >= self.hi {
                return best;
            }
        }
        offer(reach, self.hi, closed, true);
        best
    }

    /// Where the frame would cover an item, a drawn line or another highlight.
    fn frame_blocks(&self) -> Vec<Span> {
        let (c, g) = (self.card, LINE_CLEARANCE);
        let across_lo = self.across;
        let band = (across_lo - g, across_lo + c + g);
        let mut out: Vec<Span> = Vec::new();
        let split = |r: &Rect| {
            if self.vertical {
                ((r.y, r.y + r.h), (r.x, r.x + r.w))
            } else {
                ((r.x, r.x + r.w), (r.y, r.y + r.h))
            }
        };
        for o in &self.obstacles.rects {
            let (al, ac) = split(o);
            if ac.0 < across_lo + c && across_lo < ac.1 {
                out.push((al.0 - c, al.1));
            }
        }
        for p in self.placed {
            let r = grown(&p.frame, GAP);
            let (al, ac) = split(&r);
            if ac.0 < across_lo + c && across_lo < ac.1 {
                out.push((al.0 - c, al.1));
            }
        }
        for s in &self.obstacles.segments {
            if let Some(m) = along_span(s.0, s.1, band, self.vertical) {
                out.push((m.0 - g - c, m.1 + g));
            }
        }
        out
    }

    /// Where the line from the spot to the card meets something, as places of the card.
    fn leader_blocks(&self) -> Vec<Span> {
        let (tip_ac, tip_al) = self.split_point(self.tip);
        let d = self.near_edge - tip_ac;
        if d.abs() < 1e-9 {
            // The spot lies across from the card: the line has no length.
            return Vec::new();
        }
        let reach = d.abs();
        // Directions from the spot, as angles from the way to the card, that something blocks.
        let mut shadows: Vec<Span> = Vec::new();
        let to_local = |p: [f64; 2]| {
            let (ac, al) = self.split_point(p);
            (d.signum() * (ac - tip_ac), al - tip_al)
        };
        for s in &self.obstacles.segments {
            let pieces = spot_pieces(s.0, s.1, self.tip);
            for (p, q) in pieces.into_iter().flatten() {
                match stadium_shadow(to_local(p), to_local(q), reach) {
                    Shadow::None => {}
                    Shadow::All => return vec![(f64::NEG_INFINITY, f64::INFINITY)],
                    Shadow::Span(a, b) => shadows.push((a, b)),
                }
            }
        }
        for o in &self.obstacles.rects {
            let g = LINE_CLEARANCE;
            let corners = [
                [o.x - g, o.y - g],
                [o.x + o.w + g, o.y - g],
                [o.x + o.w + g, o.y + o.h + g],
                [o.x - g, o.y + o.h + g],
            ];
            let local: Vec<(f64, f64)> = corners.iter().map(|c| to_local(*c)).collect();
            match polygon_shadow(&local, reach) {
                Shadow::None => {}
                Shadow::All => return vec![(f64::NEG_INFINITY, f64::INFINITY)],
                Shadow::Span(a, b) => shadows.push((a, b)),
            }
        }
        // A direction is a place along the near edge: tip_al + tan(angle) * reach.
        let place = |angle: f64| {
            if angle >= FRAC_PI_2 {
                f64::INFINITY
            } else if angle <= -FRAC_PI_2 {
                f64::NEG_INFINITY
            } else {
                tip_al + angle.tan() * reach
            }
        };
        let (c, mut out) = (self.card, Vec::new());
        for (a, b) in shadows {
            let (y0, y1) = (place(a), place(b));
            // Above the spot's level the line ends at the card's top edge, below at its bottom.
            if y1 > tip_al {
                out.push((y0.max(tip_al), y1));
            }
            if y0 < tip_al {
                out.push((y0 - c, y1.min(tip_al) - c));
            }
            // Level with the spot the line is square on to the strip and does not move.
            if y0 <= tip_al && tip_al <= y1 {
                out.push((tip_al - c, tip_al));
            }
        }
        out
    }

    fn split_point(&self, p: [f64; 2]) -> (f64, f64) {
        if self.vertical {
            (p[0], p[1])
        } else {
            (p[1], p[0])
        }
    }
}

enum Shadow {
    None,
    All,
    Span(f64, f64),
}

/// The pieces of a drawn line that count against a leader: all of it, or what is left outside the
/// exempt disc if it passes through the spot.
fn spot_pieces(a: [f64; 2], b: [f64; 2], tip: [f64; 2]) -> [Option<([f64; 2], [f64; 2])>; 2] {
    let Some((t0, t1)) = spot_cut(a, b, tip) else {
        return [Some((a, b)), None];
    };
    let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
    [
        (t0 > 0.0).then(|| (a, at(t0.min(1.0)))),
        (t1 < 1.0).then(|| (at(t1.max(0.0)), b)),
    ]
}

/// The directions, as angles from the way to the card, in which a ray from the spot, as long as
/// `reach` across, passes within the line clearance of the segment `p`-`q` (points as
/// `(across towards the card, along)` from the spot).
fn stadium_shadow(p: (f64, f64), q: (f64, f64), reach: f64) -> Shadow {
    let Some((p, q)) = clip_to_reach(p, q, reach) else {
        return Shadow::None;
    };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for e in [p, q] {
        let dist = e.0.hypot(e.1);
        if dist <= LINE_CLEARANCE {
            return Shadow::All;
        }
        let (centre, half) = (e.1.atan2(e.0), (LINE_CLEARANCE / dist).asin());
        lo = lo.min(centre - half);
        hi = hi.max(centre + half);
    }
    Shadow::Span(lo, hi)
}

/// The same for a convex polygon grown by the clearance already, clipped to the reach.
fn polygon_shadow(poly: &[(f64, f64)], reach: f64) -> Shadow {
    let mut p = poly.to_vec();
    for (keep, bound) in [(true, 0.0), (false, reach)] {
        let mut out = Vec::new();
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let (ina, inb) = (
                if keep { a.0 >= bound } else { a.0 <= bound },
                if keep { b.0 >= bound } else { b.0 <= bound },
            );
            if ina {
                out.push(a);
            }
            if ina != inb {
                let t = (bound - a.0) / (b.0 - a.0);
                out.push((bound, a.1 + t * (b.1 - a.1)));
            }
        }
        p = out;
        if p.is_empty() {
            return Shadow::None;
        }
    }
    // The spot inside the polygon blocks every direction.
    let inside = (0..p.len()).all(|i| {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        (b.0 - a.0) * (0.0 - a.1) - (b.1 - a.1) * (0.0 - a.0) >= 0.0
    }) || (0..p.len()).all(|i| {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        (b.0 - a.0) * (0.0 - a.1) - (b.1 - a.1) * (0.0 - a.0) <= 0.0
    });
    if inside {
        return Shadow::All;
    }
    let angles = p.iter().map(|v| v.1.atan2(v.0));
    let lo = angles.clone().fold(f64::INFINITY, f64::min);
    let hi = angles.fold(f64::NEG_INFINITY, f64::max);
    Shadow::Span(lo, hi)
}

/// The part of a segment whose `across` is between 0 and `reach`, if any.
fn clip_to_reach(p: (f64, f64), q: (f64, f64), reach: f64) -> Option<((f64, f64), (f64, f64))> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = q.0 - p.0;
    if d == 0.0 {
        if p.0 < 0.0 || p.0 > reach {
            return None;
        }
    } else {
        let (u, v) = ((0.0 - p.0) / d, (reach - p.0) / d);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
        if t0 > t1 {
            return None;
        }
    }
    let at = |t: f64| (p.0 + t * d, p.1 + t * (q.1 - p.1));
    Some((at(t0), at(t1)))
}
