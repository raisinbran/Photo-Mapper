//! Numbered photo pages: an option that replaces the picture pins with small numbered markers and
//! adds pages after the maps holding each photo's picture under the number its marker shows.
//! Photos are numbered once for the whole file, oldest first, so a photo has one number on every
//! sheet it appears on. Markers that would hide each other are merged into one that names every
//! number it holds.

use super::furniture::Rect;
use super::items::DateFormat;
use super::pins::{self, Pin};
use super::{text_width, Canvas, Day, Jpeg, Page, Summary};
use std::collections::HashMap;

/// Most photos a file numbers, so the photo pages stay a part of the file's page limit.
pub(super) const MAX_NUMBERED: usize = 1_000;
/// A marker's height in points at pin size 1.
const UNIT: f64 = 14.0;
const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const EMPTY: [u8; 3] = [205, 205, 205];
/// Room for the page's heading, and under each picture for its date, in points.
const HEAD: f64 = 28.0;
const CAPTION: f64 = 14.0;
const GAP: f64 = 8.0;
/// The widest a picture's cell is meant to be; the grid takes whole cells across the page.
const CELL: f64 = 140.0;

/// Numbers `ids` from 1, oldest first by the time each was taken; photos with no time follow.
pub(super) fn number(ids: &[i64], taken: &HashMap<i64, String>) -> HashMap<i64, u32> {
    let mut ordered = ids.to_vec();
    ordered.sort_by(|a, b| {
        let (ta, tb) = (taken.get(a), taken.get(b));
        ta.is_none()
            .cmp(&tb.is_none())
            .then(ta.cmp(&tb))
            .then(a.cmp(b))
    });
    ordered.into_iter().zip(1u32..).collect()
}

/// What a marker says: its number, a range where the numbers run on, or the numbers it holds.
fn label(numbers: &[u32]) -> String {
    match numbers {
        [] => String::new(),
        [n] => n.to_string(),
        [a, .., b] if usize::try_from(b - a).is_ok_and(|d| d + 1 == numbers.len()) => {
            format!("{a}-{b}")
        }
        _ if numbers.len() <= 3 => numbers
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        _ => format!("{}, {}, {}...", numbers[0], numbers[1], numbers[2]),
    }
}

/// The marker height for the window's pin size setting.
pub(super) fn unit(pin_size: Option<f64>) -> f64 {
    UNIT * pins::side(pin_size) / pins::side(None)
}

/// Gives each photo of `dots` a marker, or a place in one.
pub(super) fn lay(dots: &[(i64, [f64; 2])], unit: f64) -> Vec<Pin> {
    pins::lay(dots, &HashMap::new(), unit * 1.3)
}

/// Draws the markers: a white label with a pointer to the photo's spot, above it unless the map
/// ends there, and slid sideways to stay whole.
pub(super) fn draw(
    c: &mut Canvas,
    map: [f64; 4],
    laid: &[Pin],
    numbers: &HashMap<i64, u32>,
    unit: f64,
) {
    let size = unit * 0.72;
    for pin in laid {
        let mut held: Vec<u32> = pin
            .members
            .iter()
            .filter_map(|id| numbers.get(id).copied())
            .collect();
        held.sort_unstable();
        let text = label(&held);
        if text.is_empty() {
            continue;
        }
        let w = (text_width(&text, size) + unit * 0.7).max(unit);
        let tail = unit * 0.3;
        let tip = pin.tip;
        let above = tip[1] + tail + unit <= map[1] + map[3] || tip[1] - tail - unit < map[1];
        let x = (tip[0] - w / 2.0).min(map[0] + map[2] - w).max(map[0]);
        let y = if above {
            tip[1] + tail
        } else {
            tip[1] - tail - unit
        };
        let r = Rect { x, y, w, h: unit };
        let tail = if above { tail } else { -tail };
        c.save();
        c.see_through();
        pins::shape(c, r, tip, tail, 1.0, BLACK);
        c.restore();
        pins::shape(c, r, tip, tail, 0.0, WHITE);
        c.fill_rgb(BLACK);
        c.text(
            x + (w - text_width(&text, size)) / 2.0,
            y + (unit - size * 0.72) / 2.0,
            size,
            &text,
        );
    }
}

/// One photo of the pages.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub number: u32,
    pub jpeg: Option<Jpeg>,
    pub day: Option<Day>,
}

/// The pages after the maps: every numbered photo, in number order, on the first map page's paper.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoPages {
    pub page: Page,
    pub entries: Vec<Entry>,
    pub date_format: DateFormat,
}

/// A page's grid: columns, rows and the cell's width and height.
fn grid(page: Page) -> (usize, usize, f64, f64) {
    let (w, h) = page.size();
    let m = page.margin_pt;
    let across = (w - 2.0 * m).max(CELL / 2.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cols = ((across / CELL).round() as usize).max(1);
    let cell_w = across / cols as f64;
    let cell_h = cell_w + CAPTION;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rows = (((h - 2.0 * m - HEAD) / cell_h).floor().max(1.0)) as usize;
    (cols, rows, cell_w, cell_h)
}

impl PhotoPages {
    /// How many pages `photos` photos take on `page`.
    pub fn pages_for(page: Page, photos: usize) -> usize {
        let (cols, rows, ..) = grid(page);
        photos.div_ceil(cols * rows)
    }

    /// Each page's size, drawing and summary.
    pub(super) fn compose(&self) -> Vec<((f64, f64), Canvas, Summary)> {
        let (cols, rows, cell_w, cell_h) = grid(self.page);
        let (w, h) = self.page.size();
        let m = self.page.margin_pt;
        let total = self.entries.len();
        self.entries
            .chunks(cols * rows)
            .enumerate()
            .map(|(n, chunk)| {
                let first = n * cols * rows;
                let mut c = Canvas::default();
                c.fill_rgb(BLACK);
                c.text(
                    m,
                    h - m - 14.0,
                    12.0,
                    &format!("Photos {}-{} of {total}", first + 1, first + chunk.len()),
                );
                let top = h - m - HEAD;
                for (i, e) in chunk.iter().enumerate() {
                    let (col, row) = (i % cols, i / cols);
                    let side = cell_w - GAP;
                    let x = m + col as f64 * cell_w + GAP / 2.0;
                    let y = top - (row + 1) as f64 * cell_h + CAPTION;
                    c.save();
                    c.rect(x, y, side, side);
                    c.clip();
                    match &e.jpeg {
                        Some(j) => {
                            let (iw, ih) = (f64::from(j.width.max(1)), f64::from(j.height.max(1)));
                            let k = (side / iw).max(side / ih);
                            let (iw, ih) = (iw * k, ih * k);
                            c.image(
                                j.clone(),
                                x + (side - iw) / 2.0,
                                y + (side - ih) / 2.0,
                                iw,
                                ih,
                            );
                        }
                        None => {
                            c.fill_rgb(EMPTY);
                            c.rect(x, y, side, side);
                            c.fill_nonzero(false);
                        }
                    }
                    c.restore();
                    // The number sits in the picture's top left, as the map's markers show it.
                    let text = e.number.to_string();
                    let size = UNIT * 0.72;
                    let bw = (text_width(&text, size) + UNIT * 0.7).max(UNIT);
                    let (bx, by) = (x + 3.0, y + side - UNIT - 3.0);
                    c.fill_rgb(WHITE);
                    c.stroke_rgb(BLACK);
                    c.line_width(0.6);
                    c.rounded(bx, by, bw, UNIT, bw.min(UNIT) * 0.13 * 3.0);
                    c.fill_nonzero(true);
                    c.fill_rgb(BLACK);
                    c.text(
                        bx + (bw - text_width(&text, size)) / 2.0,
                        by + (UNIT - size * 0.72) / 2.0,
                        size,
                        &text,
                    );
                    if let Some(day) = e.day {
                        c.text(x, y - 9.0, 7.0, &day.label(self.date_format));
                    }
                }
                let summary = Summary {
                    photos: chunk.len(),
                    paths: 0,
                    map_box: [m, m, w - 2.0 * m, h - 2.0 * m],
                    scale_bar_m: 0.0,
                    highlights_covering: 0,
                    highlight_frames: Vec::new(),
                };
                ((w, h), c, summary)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::Paper;

    fn page(paper: Paper) -> Page {
        Page {
            paper,
            landscape: false,
            margin_pt: 36.0,
        }
    }

    #[test]
    fn photos_are_numbered_oldest_first_with_undated_ones_last() {
        let taken: HashMap<i64, String> = [
            (7, "2026:12:02 10:00:00".to_string()),
            (3, "2026:12:01 10:00:00".to_string()),
        ]
        .into();
        let n = number(&[9, 7, 3, 5], &taken);
        assert_eq!((n[&3], n[&7], n[&5], n[&9]), (1, 2, 3, 4));
    }

    #[test]
    fn a_marker_names_its_numbers() {
        assert_eq!(label(&[4]), "4");
        assert_eq!(label(&[4, 5, 6]), "4-6");
        assert_eq!(label(&[4, 6]), "4, 6");
        assert_eq!(label(&[1, 3, 5, 9]), "1, 3, 5...");
    }

    #[test]
    fn the_pages_hold_every_photo_once_in_number_order() {
        let entries: Vec<Entry> = (1..=60)
            .map(|number| Entry {
                number,
                jpeg: None,
                day: None,
            })
            .collect();
        let pages = PhotoPages {
            page: page(Paper::Letter),
            entries,
            date_format: DateFormat::default(),
        };
        let made = pages.compose();
        assert_eq!(made.len(), PhotoPages::pages_for(pages.page, 60));
        assert_eq!(made.iter().map(|p| p.2.photos).sum::<usize>(), 60);
        assert!(made.len() >= 2);
    }
}
