//! What sits on top of the printed map: the map credits (bottom left), the scale bar (bottom
//! right) and the north arrow (a corner clear of photos). Each keeps [`INSET`] from the map's
//! edges and stands on white, so it reads over dark imagery. All of it is laid out before anything
//! is drawn, so the pieces can keep out of each other's way.

use super::pdf::{text_width, wrap, Canvas};
use super::{invalid, MapCredit, PrintError, MAX_ATTRIBUTION_LINES};

/// Space between the map's edges and anything placed on it, in points.
pub(super) const INSET: f64 = 8.0;
const PAD: f64 = 3.0;

const LEGEND_SIZE: f64 = 8.0;
const NOTE_SIZE: f64 = 6.0;
const CREDIT_SIZE: f64 = 6.5;
/// Distance between the baselines of the credit lines, in points.
const CREDIT_LEADING: f64 = 7.5;
/// Size of the name typed beside a captured map credit.
pub(super) const MAP_CREDIT_NAME_PT: f64 = 7.0;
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
    fn overlaps_disc(&self, c: [f64; 2], r: f64) -> bool {
        let dx = c[0] - c[0].clamp(self.x, self.x + self.w);
        let dy = c[1] - c[1].clamp(self.y, self.y + self.h);
        dx * dx + dy * dy < r * r
    }
}

/// The scale bar as measured by the composer.
pub(super) struct Scale<'a> {
    pub bar_len: f64,
    pub label: &'a str,
    pub note: &'a str,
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
}

fn scale_size(s: &Scale) -> (f64, f64) {
    let bar_row = s.bar_len + 4.0 + text_width(s.label, LEGEND_SIZE);
    let w = bar_row.max(text_width(s.note, NOTE_SIZE)) + 2.0 * PAD;
    let h = NOTE_SIZE + 3.0 + LEGEND_SIZE + 2.0 * PAD;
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

/// Places the credits and the scale bar along the foot of the map. The scale bar shares the
/// bottom row with the credits where both fit, and otherwise sits just above them: credits are
/// never cut or dropped.
pub(super) fn layout(
    map: [f64; 4],
    attribution: &[String],
    captured: Option<&MapCredit>,
    scale: &Scale,
) -> Result<Layout, PrintError> {
    let [bx, by, bw, bh] = map;
    let (scale_w, scale_h) = scale_size(scale);
    let full = (bw - 2.0 * INSET).max(1.0);
    let beside = full - scale_w - INSET;
    let scale_x = (bx + bw - INSET - scale_w).max(bx);
    let bottom = by + INSET.min(bh / 4.0);
    // The top of what already stands at the bottom left, and whether it reaches under the bar.
    let mut top = bottom;
    let mut under_scale = false;

    let captured = captured.map(|c| {
        let [w, h] = c.size;
        let name_w = text_width(&c.name, MAP_CREDIT_NAME_PT);
        let row = name_w + MAP_CREDIT_GAP + w;
        let (strip, name) = if row <= full && h <= bh {
            let strip = Rect {
                x: bx + INSET + name_w + MAP_CREDIT_GAP,
                y: bottom,
                w,
                h,
            };
            let name = [bx + INSET, bottom + (h - MAP_CREDIT_NAME_PT * 0.7) / 2.0];
            (strip, name)
        } else {
            // Made smaller only as far as the map's width asks, with the name above it.
            let fit = (full / w).min(bh / h).min(1.0);
            let strip = Rect {
                x: bx + INSET.min((bw - w * fit).max(0.0) / 2.0),
                y: bottom,
                w: w * fit,
                h: h * fit,
            };
            (strip, [bx + INSET, bottom + h * fit + MAP_CREDIT_GAP])
        };
        let right = strip.x + strip.w;
        under_scale |= right + INSET > scale_x;
        top = if name[1] > strip.y + strip.h {
            name[1] + MAP_CREDIT_NAME_PT
        } else {
            strip.y + strip.h
        };
        Captured { strip, name }
    });

    let credits = if attribution.is_empty() {
        None
    } else {
        let free = captured.is_none();
        let beside_lines = (free && beside > 0.0)
            .then(|| wrapped(attribution, beside - 2.0 * PAD))
            .flatten();
        let lines = match beside_lines {
            Some(lines) => lines,
            None => {
                under_scale = true;
                wrapped(attribution, full - 2.0 * PAD).ok_or_else(|| {
                    invalid(format!(
                        "the map's credit does not fit on this page in {MAX_ATTRIBUTION_LINES} lines"
                    ))
                })?
            }
        };
        let w = lines
            .iter()
            .map(|l| text_width(l, CREDIT_SIZE))
            .fold(0.0, f64::max)
            + 2.0 * PAD;
        let h = CREDIT_LEADING * lines.len() as f64 + PAD;
        let y = if free { bottom } else { top + MAP_CREDIT_GAP };
        let rect = Rect {
            x: bx + INSET.min(bw / 4.0),
            y,
            w,
            h,
        };
        top = y + h;
        Some((rect, lines))
    };

    let scale = Rect {
        x: scale_x,
        y: if under_scale {
            top + MAP_CREDIT_GAP
        } else {
            bottom
        },
        w: scale_w,
        h: scale_h,
    };
    Ok(Layout {
        credits,
        captured,
        scale,
    })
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
    // The bottom left corner starts above the credits.
    let mut floor = by + edge.min(bh / 2.0);
    if let Some((r, _)) = &taken.credits {
        floor = floor.max(r.y + r.h + NORTH_R + PAD);
    }
    if let Some(c) = &taken.captured {
        let above = (c.strip.y + c.strip.h).max(c.name[1] + MAP_CREDIT_NAME_PT);
        floor = floor.max(above + NORTH_R + PAD);
    }
    let floor = floor.min(top);
    let corners = [
        (right, top, -1.0, -1.0),
        (left, top, 1.0, -1.0),
        (left, floor, 1.0, 1.0),
    ];
    let covered = |c: [f64; 2]| {
        let reach = NORTH_R + MARKER_CLEARANCE;
        let hidden = photos
            .iter()
            .filter(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < reach)
            .count();
        // Never over the scale bar, however clear of photos it is.
        if taken.scale.overlaps_disc(c, NORTH_R) {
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
                    (y + dy * my * by_pt).clamp(floor.min(top), top),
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

fn draw_scale(c: &mut Canvas, r: Rect, s: &Scale) {
    white_box(c, r);
    let x = r.x + PAD;
    let y = r.y + PAD + NOTE_SIZE + 2.0;
    let len = s.bar_len;
    c.stroke_rgb(BLACK);
    c.line_width(1.0);
    c.subpath(
        &[[x, y + 4.0], [x, y], [x + len, y], [x + len, y + 4.0]],
        false,
    );
    c.subpath(&[[x + len / 2.0, y], [x + len / 2.0, y + 3.0]], false);
    c.stroke();
    c.fill_rgb(BLACK);
    c.text(x + len + 4.0, y, LEGEND_SIZE, s.label);
    c.text(x, r.y + PAD, NOTE_SIZE, s.note);
}

fn draw_captured(c: &mut Canvas, at: &Captured, credit: &MapCredit) {
    let s = at.strip;
    c.image(credit.strip.clone(), s.x, s.y, s.w, s.h);
    let [x, y] = at.name;
    // A dark copy just behind, so the white name reads over pale imagery as well as dark.
    c.fill_rgb([40, 40, 40]);
    c.text(x + 0.4, y - 0.4, MAP_CREDIT_NAME_PT, &credit.name);
    c.fill_rgb(WHITE);
    c.text(x, y, MAP_CREDIT_NAME_PT, &credit.name);
}

/// The map is always drawn north-up.
fn draw_north(c: &mut Canvas, [x, y]: [f64; 2]) {
    c.fill_rgb(WHITE);
    c.stroke_rgb(GREY);
    c.line_width(0.5);
    c.circle([x, y], NORTH_R);
    c.fill_nonzero(true);
    c.fill_rgb(BLACK);
    c.subpath(
        &[
            [x, y + 9.5],
            [x + 4.0, y - 2.0],
            [x, y + 0.5],
            [x - 4.0, y - 2.0],
        ],
        true,
    );
    c.fill_nonzero(false);
    c.text(x - text_width("N", 7.0) / 2.0, y - 9.0, 7.0, "N");
}

pub(super) fn draw(
    c: &mut Canvas,
    at: &Layout,
    scale: &Scale,
    captured: Option<&MapCredit>,
    north: [f64; 2],
) {
    if let Some((r, lines)) = &at.credits {
        white_box(c, *r);
        c.fill_rgb(BLACK);
        for (i, line) in lines.iter().enumerate() {
            let y = r.y + PAD + CREDIT_LEADING * (lines.len() - 1 - i) as f64;
            c.text(r.x + PAD, y, CREDIT_SIZE, line);
        }
    }
    if let (Some(at), Some(credit)) = (&at.captured, captured) {
        draw_captured(c, at, credit);
    }
    draw_scale(c, at.scale, scale);
    draw_north(c, north);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: [f64; 4] = [36.0, 62.0, 720.0, 488.0];

    fn scale() -> Scale<'static> {
        Scale {
            bar_len: 100.0,
            label: "500 m",
            note: "Scale true at latitude 29.7 N",
        }
    }

    fn plain() -> Layout {
        layout(MAP, &[], None, &scale()).unwrap()
    }

    #[test]
    fn credits_take_the_bottom_left_and_the_scale_bar_the_bottom_right() {
        let at = layout(MAP, &["(c) Someone".into()], None, &scale()).unwrap();
        let (r, lines) = at.credits.unwrap();
        assert_eq!(lines, ["(c) Someone"]);
        assert_eq!((r.x, r.y), (MAP[0] + INSET, MAP[1] + INSET));
        assert_eq!(at.scale.y, r.y);
        assert!((at.scale.x + at.scale.w - (MAP[0] + MAP[2] - INSET)).abs() < 1e-9);
        assert!(r.x + r.w < at.scale.x);
    }

    #[test]
    fn a_credit_too_long_to_share_the_row_goes_under_the_scale_bar() {
        let long = "word ".repeat(30);
        let narrow = [36.0, 62.0, 260.0, 488.0];
        let at = layout(narrow, &[long], None, &scale()).unwrap();
        let (r, _) = at.credits.unwrap();
        assert!(at.scale.y >= r.y + r.h);
        assert!(r.x + r.w <= narrow[0] + narrow[2] - INSET + 1e-9);
    }

    #[test]
    fn the_north_arrow_takes_the_first_corner_clear_of_photos() {
        let at = plain();
        let top = MAP[1] + MAP[3] - INSET - NORTH_R;
        let right = MAP[0] + MAP[2] - INSET - NORTH_R;
        let left = MAP[0] + INSET + NORTH_R;
        assert_eq!(north_spot(MAP, &at, &[]), [right, top]);
        assert_eq!(north_spot(MAP, &at, &[[right, top]]), [left, top]);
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
}
