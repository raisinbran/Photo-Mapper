//! What sits on top of the printed map: the map credits (bottom right corner), the scale bar above
//! them and the north arrow (a corner clear of photos). Each keeps [`INSET`] from the map's
//! edges. The scale has no box: its own lines and lettering are outlined in white, so it reads
//! over dark imagery. All of it is laid out before anything is drawn, so the pieces can keep out of each other's way.

use super::items::{Corner, CAPTION_SIZE};
use super::pdf::{text_width, wrap, Canvas};
use super::{invalid, MapCredit, PrintError, MAX_ATTRIBUTION_LINES};

/// Space between the map's edges and anything placed on it, in points.
pub(super) const INSET: f64 = 8.0;
const PAD: f64 = 3.0;

/// The scale's figures and the line under it.
const SCALE_SIZE: f64 = 7.0;
/// Height of each of the bar's two rows.
const BAR_ROW: f64 = 3.0;
/// How far the white outline reaches past the scale's lines and letters.
const HALO: f64 = 0.8;
/// Small enough to sit quietly on a Letter page, and no larger than Google's credit beside it
/// (owner rule, 2026-12-25).
const CREDIT_SIZE: f64 = 5.0;
/// Distance between the baselines of the credit lines, in points.
const CREDIT_LEADING: f64 = 6.0;
/// Size of the name typed beside a captured map credit.
pub(super) const MAP_CREDIT_NAME_PT: f64 = CREDIT_SIZE;
/// Space between that name and the credit line.
pub(super) const MAP_CREDIT_GAP: f64 = 3.0;

/// Radius of the north arrow's white disc.
pub(super) const NORTH_R: f64 = 12.0;
/// How far the arrow may move in from a corner to clear a photo, in steps of `NUDGE_STEP`.
const NUDGE_STEPS: u32 = 3;
const NUDGE_STEP: f64 = 12.0;
/// How near a photo marker's centre may come to the arrow's disc: the marker's radius and a bit.
const MARKER_CLEARANCE: f64 = 4.5;

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const GREY: [u8; 3] = [140, 140, 140];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub(super) fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    fn overlaps_disc(&self, c: [f64; 2], r: f64) -> bool {
        let dx = c[0] - c[0].clamp(self.x, self.x + self.w);
        let dy = c[1] - c[1].clamp(self.y, self.y + self.h);
        dx * dx + dy * dy < r * r
    }
}

/// The scale as measured by the composer.
pub(super) struct Scale<'a> {
    pub bar_len: f64,
    /// The bar's divisions from left to right: how far along, as a share of its length, and the
    /// figure there.
    pub ticks: &'a [(f64, String)],
    /// The line under the bar: the written scale, or where the bar holds.
    pub caption: &'a str,
}

/// Where the captured credit line and the name beside it go.
#[derive(Debug, PartialEq)]
pub(super) struct Captured {
    pub strip: Rect,
    pub name: [f64; 2],
}

#[derive(Debug, PartialEq)]
pub(super) struct Layout {
    /// The typed credit lines and the white box behind them.
    pub credits: Option<(Rect, Vec<String>)>,
    pub captured: Option<Captured>,
    pub scale: Rect,
    /// The person's caption and the white box behind it.
    pub caption: Option<(Rect, Vec<String>)>,
}

const CAPTION_LEADING: f64 = 10.0;

/// The widest a caption's text may be on this map.
pub(super) fn caption_width(map: [f64; 4]) -> f64 {
    (map[2] * 0.4).clamp(1.0, 240.0)
}

impl Layout {
    /// Puts the caption in its corner, or refuses when it would cover the scale bar or a credit.
    pub(super) fn place_caption(
        &mut self,
        map: [f64; 4],
        corner: Corner,
        lines: Vec<String>,
    ) -> Result<(), PrintError> {
        let [bx, by, bw, bh] = map;
        let w = lines
            .iter()
            .map(|l| text_width(l, CAPTION_SIZE))
            .fold(0.0, f64::max)
            + 4.0 * PAD;
        let h = CAPTION_LEADING * lines.len() as f64 + 2.0 * PAD;
        let x = match corner {
            Corner::TopRight => bx + bw - INSET - w,
            Corner::TopLeft | Corner::BottomLeft => bx + INSET,
        };
        let y = match corner {
            Corner::BottomLeft => by + INSET,
            Corner::TopLeft | Corner::TopRight => by + bh - INSET - h,
        };
        let r = Rect { x, y, w, h };
        let fits = w + 2.0 * INSET <= bw && h + 2.0 * INSET <= bh;
        if !fits || self.taken().iter().any(|t| t.overlaps(&r)) {
            return Err(invalid(
                "the caption does not fit in that corner of this page; shorten it or move it",
            ));
        }
        self.caption = Some((r, lines));
        Ok(())
    }

    /// What already stands on the map.
    pub(super) fn taken(&self) -> Vec<Rect> {
        [
            Some(self.scale),
            self.credits.as_ref().map(|c| c.0),
            self.captured.as_ref().map(|c| c.strip),
            self.caption.as_ref().map(|c| c.0),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// The line under the bar, on more than one line where the map is narrower than it.
fn caption_lines(s: &Scale, map_w: f64) -> Vec<String> {
    if s.caption.is_empty() {
        return Vec::new();
    }
    wrap(s.caption, SCALE_SIZE, (map_w - 2.0 * HALO).max(0.0))
        .unwrap_or_else(|| vec![s.caption.to_string()])
}

/// Half the width of the first figure and of the last, which stand out past the bar's ends.
fn overhang(s: &Scale) -> (f64, f64) {
    let half = |t: Option<&(f64, String)>| t.map_or(0.0, |t| text_width(&t.1, SCALE_SIZE) / 2.0);
    (half(s.ticks.first()), half(s.ticks.last()))
}

fn scale_size(s: &Scale, map_w: f64) -> (f64, f64) {
    let lines = caption_lines(s, map_w);
    let (before, after) = overhang(s);
    let w = lines
        .iter()
        .map(|l| text_width(l, SCALE_SIZE))
        .fold(before + s.bar_len + after, f64::max)
        + 2.0 * HALO;
    // The lines under the bar, the bar, and the figures over it.
    let h = SCALE_SIZE * lines.len() as f64
        + 3.0
        + 2.0 * BAR_ROW
        + 2.0
        + 0.75 * SCALE_SIZE
        + 2.0 * HALO;
    (w, h)
}

/// `lines`, each wrapped to `width`, or `None` when a word or the line count does not fit.
fn wrapped(lines: &[String], width: f64) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for line in lines {
        out.extend(wrap(line, CREDIT_SIZE, width)?);
    }
    (out.len() <= MAX_ATTRIBUTION_LINES).then_some(out)
}

/// Places the credits in the map's bottom right corner and the scale bar above them, both against
/// the right side (owner rule, 2026-12-25). Credits are never cut or dropped.
pub(super) fn layout(
    map: [f64; 4],
    attribution: &[String],
    captured: Option<&MapCredit>,
    scale: &Scale,
) -> Result<Layout, PrintError> {
    let [bx, by, bw, bh] = map;
    let (scale_w, scale_h) = scale_size(scale, bw);
    let full = (bw - 2.0 * INSET).max(1.0);
    let right = bx + bw - INSET.min(bw / 4.0);
    // Where the next thing up the right side starts.
    let mut next = by + INSET.min(bh / 4.0);

    let captured = captured.map(|c| {
        let [w, h] = c.size;
        let named = !c.name.is_empty();
        let name_w = text_width(&c.name, MAP_CREDIT_NAME_PT);
        let gap = if named { MAP_CREDIT_GAP } else { 0.0 };
        let beside = name_w + gap + w <= full && h <= bh;
        // Made smaller only as far as the map asks, with the name above it.
        let fit = if beside {
            1.0
        } else {
            (full / w).min(bh / h).min(1.0)
        };
        let strip = Rect {
            x: bx + bw - INSET.min((bw - w * fit).max(0.0) / 2.0) - w * fit,
            y: next,
            w: w * fit,
            h: h * fit,
        };
        let name = if !named {
            [strip.x, strip.y]
        } else if beside {
            [
                strip.x - MAP_CREDIT_GAP - name_w,
                next + (h - MAP_CREDIT_NAME_PT * 0.7) / 2.0,
            ]
        } else {
            [right - name_w, next + strip.h + MAP_CREDIT_GAP]
        };
        next = (strip.y + strip.h).max(name[1] + MAP_CREDIT_NAME_PT * 0.8) + MAP_CREDIT_GAP;
        Captured { strip, name }
    });

    let credits = if attribution.is_empty() {
        None
    } else {
        let lines = wrapped(attribution, full - 2.0 * PAD).ok_or_else(|| {
            invalid(format!(
                "the map's credit does not fit on this page in {MAX_ATTRIBUTION_LINES} lines"
            ))
        })?;
        let w = lines
            .iter()
            .map(|l| text_width(l, CREDIT_SIZE))
            .fold(0.0, f64::max)
            + 2.0 * PAD;
        let h = CREDIT_LEADING * lines.len() as f64 + PAD;
        let rect = Rect {
            x: right - w,
            y: next,
            w,
            h,
        };
        next += h + MAP_CREDIT_GAP;
        Some((rect, lines))
    };

    let scale = Rect {
        x: (right - scale_w).max(bx),
        y: next,
        w: scale_w,
        h: scale_h,
    };
    // A very wide or shallow area leaves a map too small for them; nothing may spill off it.
    let inside = |r: &Rect| {
        r.x >= bx - 1e-6
            && r.y >= by - 1e-6
            && r.x + r.w <= bx + bw + 1e-6
            && r.y + r.h <= by + bh + 1e-6
    };
    let fits = inside(&scale)
        && credits.as_ref().is_none_or(|c| inside(&c.0))
        && captured.as_ref().is_none_or(|c| {
            inside(&c.strip)
                && c.name[0] >= bx - 1e-6
                && c.name[1] + MAP_CREDIT_NAME_PT * 0.8 <= by + bh + 1e-6
        });
    if !fits {
        return Err(invalid(
            "the map on this page is too small for its credit and scale bar; use a larger paper, \
             smaller margins or a less wide area",
        ));
    }
    Ok(Layout {
        credits,
        captured,
        scale,
        caption: None,
    })
}

/// The room the north arrow at `c` takes.
pub(super) fn north_box(c: [f64; 2]) -> Rect {
    Rect {
        x: c[0] - NORTH_R,
        y: c[1] - NORTH_R,
        w: 2.0 * NORTH_R,
        h: 2.0 * NORTH_R,
    }
}

/// The centre of the north arrow: the top right corner if no photo is under it, else the top left,
/// else the bottom left, else the same corners moved in a little. With no clear spot, the one
/// covering the fewest photos.
pub(super) fn north_spot(map: [f64; 4], taken: &Layout, photos: &[[f64; 2]]) -> [f64; 2] {
    let [bx, by, bw, bh] = map;
    let edge = INSET + NORTH_R;
    let left = bx + edge.min(bw / 2.0);
    let right = bx + bw - edge.min(bw / 2.0);
    let top = by + bh - edge.min(bh / 2.0);
    let low = (by + edge.min(bh / 2.0)).min(top);
    let corners = [
        (right, top, -1.0, -1.0),
        (left, top, 1.0, -1.0),
        (left, low, 1.0, 1.0),
    ];
    let furniture = taken.taken();
    let covered = |c: [f64; 2]| {
        let reach = NORTH_R + MARKER_CLEARANCE;
        let hidden = photos
            .iter()
            .filter(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < reach)
            .count();
        // Never over the scale bar, a credit or the caption, however clear of photos it is.
        if furniture.iter().any(|r| r.overlaps_disc(c, NORTH_R)) {
            hidden + photos.len() + 1
        } else {
            hidden
        }
    };
    let mut best = [right, top];
    let mut least = usize::MAX;
    for step in 0..=NUDGE_STEPS {
        let by_pt = f64::from(step) * NUDGE_STEP;
        for &(x, y, dx, dy) in &corners {
            // Along each edge, then diagonally in; at step 0 all three are the corner itself.
            for (mx, my) in [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let c = [
                    (x + dx * mx * by_pt).clamp(left.min(right), left.max(right)),
                    (y + dy * my * by_pt).clamp(low, top),
                ];
                let n = covered(c);
                if n == 0 {
                    return c;
                }
                if n < least {
                    (best, least) = (c, n);
                }
            }
        }
    }
    best
}

fn white_box(c: &mut Canvas, r: Rect) {
    c.fill_rgb(WHITE);
    c.rect(r.x, r.y, r.w, r.h);
    c.fill_nonzero(false);
}

/// Black lettering with a white outline behind it.
fn outlined(c: &mut Canvas, x: f64, y: f64, s: &str) {
    c.stroke_rgb(WHITE);
    c.line_width(2.0 * HALO);
    c.text_outline(x, y, SCALE_SIZE, s);
    c.fill_rgb(BLACK);
    c.text(x, y, SCALE_SIZE, s);
}

/// A survey drawing's graphic scale: a bar of two checkered rows, a figure over each division and
/// the written scale under it.
fn draw_scale(c: &mut Canvas, r: Rect, s: &Scale) {
    // The box was sized from the map's width; its own width wraps the caption the same way.
    let lines = caption_lines(s, r.w);
    let (before, after) = overhang(s);
    let len = s.bar_len;
    let x = r.x + (r.w - (before + len + after)) / 2.0 + before;
    let y = r.y + HALO + SCALE_SIZE * lines.len() as f64 + 3.0;

    c.stroke_rgb(WHITE);
    c.line_width(2.0 * HALO);
    c.rect(x, y, len, 2.0 * BAR_ROW);
    c.stroke();
    c.fill_rgb(WHITE);
    c.rect(x, y, len, 2.0 * BAR_ROW);
    c.fill_nonzero(false);
    c.fill_rgb(BLACK);
    for (i, pair) in s.ticks.windows(2).enumerate() {
        let (from, to) = (pair[0].0 * len, pair[1].0 * len);
        let row = if i % 2 == 0 { BAR_ROW } else { 0.0 };
        c.rect(x + from, y + row, to - from, BAR_ROW);
        c.fill_nonzero(false);
    }
    c.stroke_rgb(BLACK);
    c.line_width(0.5);
    c.rect(x, y, len, 2.0 * BAR_ROW);
    c.stroke();

    // The two end figures always print; one in between only where it has room.
    let at = |t: &(f64, String)| {
        let w = text_width(&t.1, SCALE_SIZE);
        (x + t.0 * len - w / 2.0, w)
    };
    let end = s.ticks.last().map_or(0.0, |t| at(t).0);
    let mut clear = f64::NEG_INFINITY;
    for (i, tick) in s.ticks.iter().enumerate() {
        let (left, w) = at(tick);
        let last = i + 1 == s.ticks.len();
        if i == 0 || last || (left >= clear && left + w + 2.0 <= end) {
            outlined(c, left, y + 2.0 * BAR_ROW + 2.0, &tick.1);
            clear = left + w + 2.0;
        }
    }
    for (i, line) in lines.iter().rev().enumerate() {
        let left = r.x + (r.w - text_width(line, SCALE_SIZE)) / 2.0;
        outlined(c, left, r.y + HALO + SCALE_SIZE * i as f64 + 1.0, line);
    }
}

fn draw_captured(c: &mut Canvas, at: &Captured, credit: &MapCredit) {
    let s = at.strip;
    c.image(credit.strip.clone(), s.x, s.y, s.w, s.h);
    if credit.name.is_empty() {
        return;
    }
    let [x, y] = at.name;
    // A dark copy just behind, so the white name reads over pale imagery as well as dark.
    c.fill_rgb([40, 40, 40]);
    c.text(x + 0.4, y - 0.4, MAP_CREDIT_NAME_PT, &credit.name);
    c.fill_rgb(WHITE);
    c.text(x, y, MAP_CREDIT_NAME_PT, &credit.name);
}

/// The arrow points to the map's north, which is up unless the map is turned.
fn draw_north(c: &mut Canvas, [x, y]: [f64; 2], bearing: f64) {
    let (sin, cos) = bearing.to_radians().sin_cos();
    let at = |dx: f64, dy: f64| [x + dx * cos - dy * sin, y + dx * sin + dy * cos];
    c.fill_rgb(WHITE);
    c.stroke_rgb(GREY);
    c.line_width(0.5);
    c.circle([x, y], NORTH_R);
    c.fill_nonzero(true);
    c.fill_rgb(BLACK);
    c.subpath(
        &[at(0.0, 9.5), at(4.0, -2.0), at(0.0, 0.5), at(-4.0, -2.0)],
        true,
    );
    c.fill_nonzero(false);
    // The letter stays upright, carried round with the arrow's tail.
    let [nx, ny] = at(0.0, -6.5);
    c.text(nx - text_width("N", 7.0) / 2.0, ny - 2.5, 7.0, "N");
}

pub(super) fn draw(
    c: &mut Canvas,
    at: &Layout,
    scale: &Scale,
    captured: Option<&MapCredit>,
    north: [f64; 2],
    bearing: f64,
) {
    if let Some((r, lines)) = &at.credits {
        // Only the box lets the map through; the words stay solid.
        c.save();
        c.see_through();
        white_box(c, *r);
        c.restore();
        c.fill_rgb(BLACK);
        for (i, line) in lines.iter().enumerate() {
            let y = r.y + PAD + CREDIT_LEADING * (lines.len() - 1 - i) as f64;
            c.text(
                r.x + r.w - PAD - text_width(line, CREDIT_SIZE),
                y,
                CREDIT_SIZE,
                line,
            );
        }
    }
    if let Some((r, lines)) = &at.caption {
        white_box(c, *r);
        c.stroke_rgb(GREY);
        c.line_width(0.5);
        c.rect(r.x, r.y, r.w, r.h);
        c.stroke();
        c.fill_rgb(BLACK);
        for (i, line) in lines.iter().enumerate() {
            let y = r.y + r.h - PAD - CAPTION_LEADING * (i as f64 + 1.0) + 2.0;
            c.text(r.x + 2.0 * PAD, y, CAPTION_SIZE, line);
        }
    }
    if let (Some(at), Some(credit)) = (&at.captured, captured) {
        draw_captured(c, at, credit);
    }
    draw_scale(c, at.scale, scale);
    draw_north(c, north, bearing);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: [f64; 4] = [36.0, 62.0, 720.0, 488.0];

    fn scale() -> Scale<'static> {
        Scale {
            bar_len: 100.0,
            ticks: &[],
            caption: "Scale true at latitude 29.7 N",
        }
    }

    fn plain() -> Layout {
        layout(MAP, &[], None, &scale()).unwrap()
    }

    #[test]
    fn credits_take_the_bottom_right_corner_and_the_scale_bar_sits_above_them() {
        let at = layout(MAP, &["(c) Someone".into()], None, &scale()).unwrap();
        let (r, lines) = at.credits.unwrap();
        assert_eq!(lines, ["(c) Someone"]);
        let right = MAP[0] + MAP[2] - INSET;
        assert!((r.x + r.w - right).abs() < 1e-9);
        assert_eq!(r.y, MAP[1] + INSET);
        assert!((at.scale.x + at.scale.w - right).abs() < 1e-9);
        assert!(at.scale.y >= r.y + r.h);
    }

    #[test]
    fn a_long_credit_wraps_inside_the_map() {
        let long = "word ".repeat(30);
        let narrow = [36.0, 62.0, 260.0, 488.0];
        let at = layout(narrow, &[long], None, &scale()).unwrap();
        let (r, lines) = at.credits.unwrap();
        assert!(lines.len() > 1);
        assert!(at.scale.y >= r.y + r.h);
        assert!(r.x >= narrow[0] + INSET - 1e-9);
    }

    #[test]
    fn the_north_arrow_takes_the_first_corner_clear_of_photos() {
        let at = plain();
        let top = MAP[1] + MAP[3] - INSET - NORTH_R;
        let right = MAP[0] + MAP[2] - INSET - NORTH_R;
        let left = MAP[0] + INSET + NORTH_R;
        assert_eq!(north_spot(MAP, &at, &[]), [right, top]);
        assert_eq!(north_spot(MAP, &at, &[[right, top]]), [left, top]);
        // The bottom left corner is free: the credits and scale bar are on the right.
        assert_eq!(
            north_spot(MAP, &at, &[[right, top], [left, top]]),
            [left, MAP[1] + INSET + NORTH_R]
        );
    }

    #[test]
    fn with_no_clear_corner_the_arrow_moves_in_a_little() {
        let at = plain();
        let top = MAP[1] + MAP[3] - INSET - NORTH_R;
        let right = MAP[0] + MAP[2] - INSET - NORTH_R;
        let left = MAP[0] + INSET + NORTH_R;
        let low = MAP[1] + INSET + NORTH_R;
        let photos = [[right, top], [left, top], [left, low]];
        let spot = north_spot(MAP, &at, &photos);
        for p in photos {
            assert!((p[0] - spot[0]).hypot(p[1] - spot[1]) >= NORTH_R + MARKER_CLEARANCE);
        }
        let moved = (right - spot[0]).abs().min((spot[0] - left).abs());
        assert!(moved <= f64::from(NUDGE_STEPS) * NUDGE_STEP);
    }

    #[test]
    fn a_crowded_map_still_gets_an_arrow_inside_it() {
        let photos: Vec<[f64; 2]> = (0..=72)
            .flat_map(|i| {
                (0..=48).map(move |j| [36.0 + 10.0 * f64::from(i), 62.0 + 10.0 * f64::from(j)])
            })
            .collect();
        let [x, y] = north_spot(MAP, &plain(), &photos);
        assert!(
            x - NORTH_R >= MAP[0] + INSET - 1e-9 && x + NORTH_R <= MAP[0] + MAP[2] - INSET + 1e-9
        );
        assert!(
            y - NORTH_R >= MAP[1] + INSET - 1e-9 && y + NORTH_R <= MAP[1] + MAP[3] - INSET + 1e-9
        );
    }

    #[test]
    fn a_map_too_shallow_or_narrow_for_its_credit_and_scale_bar_is_refused() {
        let credit = vec!["Credit".to_string()];
        assert!(layout([0.0, 0.0, 300.0, 200.0], &credit, None, &scale()).is_ok());
        for map in [[0.0, 0.0, 300.0, 30.0], [0.0, 0.0, 40.0, 200.0]] {
            let err = layout(map, &credit, None, &scale())
                .unwrap_err()
                .to_string();
            assert!(err.contains("too small"), "{err}");
        }
    }

    #[test]
    fn photos_never_push_the_north_arrow_off_a_shallow_map() {
        let s = Scale {
            bar_len: 1.0,
            ticks: &[],
            caption: "Scale true at latitude 0.0",
        };
        let inside = |map: [f64; 4], [x, y]: [f64; 2]| {
            x - NORTH_R >= 0.0
                && x + NORTH_R <= map[2]
                && y - NORTH_R >= 0.0
                && y + NORTH_R <= map[3]
        };
        let shallow = [0.0, 0.0, 120.0, 36.0];
        let at = layout(shallow, &[], None, &s).expect("the scale fits");
        assert!(inside(shallow, north_spot(shallow, &at, &[[20.0, 36.0]])));
        // Every accepted map up to 100 pt, with photos in none, some and all of the arrow's spots.
        for w in 1..=100 {
            for h in 1..=100 {
                let (w, h) = (f64::from(w), f64::from(h));
                let map = [0.0, 0.0, w, h];
                let Ok(at) = layout(map, &[], None, &s) else {
                    continue;
                };
                let grid: Vec<[f64; 2]> = (0..=4)
                    .flat_map(|i| (0..=4).map(move |j| (f64::from(i), f64::from(j))))
                    .map(|(i, j)| [w * i / 4.0, h * j / 4.0])
                    .collect();
                for n in 0..=grid.len() {
                    let spot = north_spot(map, &at, &grid[..n]);
                    assert!(inside(map, spot), "{w}x{h}, {n} photos: {spot:?}");
                }
                for photo in &grid {
                    let spot = north_spot(map, &at, std::slice::from_ref(photo));
                    assert!(inside(map, spot), "{w}x{h}, photo {photo:?}: {spot:?}");
                }
            }
        }
    }
}
