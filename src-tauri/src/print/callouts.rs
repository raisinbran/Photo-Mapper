//! Which photo is where on a printed map. The dot stays on the photo's exact spot; its picture
//! stands beside it with a line back to the dot, moved as far out as it takes to cover no other
//! picture or dot. When the pictures of a page cannot all be placed that way, the dots are
//! numbered instead and a key page lists which file each number is.

use super::furniture::Rect;
use super::{encodable, fit_text, text_width, Canvas, Jpeg, Summary};
use std::collections::HashMap;

/// A photo as a page can show it: its file name, and its picture when one could be read.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub jpeg: Option<Jpeg>,
    pub name: String,
}

/// The most pictures one map carries; a page with more photos is numbered.
pub const MAX_PICTURES: usize = 60;
/// A picture's longer printed side, in points: the second size is for a page the first will not
/// fit, before it is numbered instead.
const SIDES: [f64; 2] = [54.0, 40.0];
/// The white border round a picture.
const BORDER: f64 = 2.0;
/// The clear space kept between a picture and the map's edge, another picture and a dot.
const EDGE: f64 = 4.0;
const APART: f64 = 2.0;
const DOT_CLEAR: f64 = 5.0;
/// How far from its dot a picture's nearest side is tried, nearest first.
const REACHES: [f64; 9] = [9.0, 24.0, 44.0, 68.0, 96.0, 128.0, 164.0, 204.0, 248.0];
/// Directions tried at each distance, in degrees: above first, then round both sides.
const TURNS: [f64; 24] = [
    90.0, 45.0, 135.0, 0.0, 180.0, 315.0, 225.0, 270.0, 60.0, 120.0, 30.0, 150.0, 330.0, 210.0,
    300.0, 240.0, 75.0, 105.0, 15.0, 165.0, 345.0, 195.0, 285.0, 255.0,
];
/// How many times the order is changed before a page is numbered instead.
const RETRIES: usize = 24;
const NUMBER_SIZE: f64 = 7.0;
/// Dots this close share one number label.
const SAME_SPOT: f64 = 7.0;

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const INK: [u8; 3] = [60, 60, 60];
const EMPTY: [u8; 3] = [205, 205, 205];

/// One picture and where it goes. `number` is the photo's place on the page, from 1.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Callout {
    number: usize,
    dot: [f64; 2],
    frame: Rect,
    jpeg: Option<Jpeg>,
}

/// The text beside one dot, or several on the same spot.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Label {
    at: [f64; 2],
    numbers: Vec<usize>,
    frame: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Marks {
    Pictures(Vec<Callout>),
    /// Numbered dots, and the file names the key page lists, in number order.
    Numbers {
        labels: Vec<Label>,
        names: Vec<String>,
    },
}

/// Decides how one page shows its photos. `dots` are the photos' ids and exact places on the
/// page; `avoid` is everything already standing on the map.
pub(super) fn plan(
    map: [f64; 4],
    dots: &[(i64, [f64; 2])],
    pictures: &HashMap<i64, Picture>,
    avoid: &[Rect],
) -> Marks {
    if dots.len() <= MAX_PICTURES {
        if let Some(placed) = SIDES
            .iter()
            .find_map(|&side| place(map, dots, pictures, avoid, side))
        {
            return Marks::Pictures(placed);
        }
    }
    Marks::Numbers {
        labels: number(map, dots, avoid),
        names: dots
            .iter()
            .map(|(id, _)| {
                pictures
                    .get(id)
                    .map_or_else(|| "(name not read)".into(), |p| p.name.clone())
            })
            .collect(),
    }
}

fn frame_size(jpeg: Option<&Jpeg>, side: f64) -> (f64, f64) {
    let (w, h) = jpeg.map_or((4.0, 3.0), |j| {
        (f64::from(j.width.max(1)), f64::from(j.height.max(1)))
    });
    // A very long or tall picture still gets a box wide enough to see and to carry its number.
    let shape = (w / h).clamp(0.5, 2.0);
    let (w, h) = if shape >= 1.0 {
        (side, side / shape)
    } else {
        (side * shape, side)
    };
    (w + 2.0 * BORDER, h + 2.0 * BORDER)
}

fn inside(map: [f64; 4], r: &Rect) -> bool {
    r.x >= map[0] + EDGE
        && r.y >= map[1] + EDGE
        && r.x + r.w <= map[0] + map[2] - EDGE
        && r.y + r.h <= map[1] + map[3] - EDGE
}

fn grown(r: &Rect, by: f64) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2.0 * by,
        h: r.h + 2.0 * by,
    }
}

fn holds(r: &Rect, p: [f64; 2]) -> bool {
    p[0] >= r.x && p[0] <= r.x + r.w && p[1] >= r.y && p[1] <= r.y + r.h
}

fn centre(r: &Rect) -> [f64; 2] {
    [r.x + r.w / 2.0, r.y + r.h / 2.0]
}

/// Whether the straight segment from `a` to `b` cross each other. Segments leaving one shared
/// point do not count.
fn cross(a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    side(a.0, a.1, b.0) * side(a.0, a.1, b.1) < 0.0
        && side(b.0, b.1, a.0) * side(b.0, b.1, a.1) < 0.0
}

/// Whether the segment passes through the rectangle.
fn passes(line: ([f64; 2], [f64; 2]), r: &Rect) -> bool {
    let (a, b) = line;
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [
        (a[0], b[0] - a[0], r.x, r.x + r.w),
        (a[1], b[1] - a[1], r.y, r.y + r.h),
    ] {
        if step.abs() < 1e-9 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (p, q) = ((low - start) / step, (high - start) / step);
            from = from.max(p.min(q));
            to = to.min(p.max(q));
        }
    }
    from < to
}

fn place(
    map: [f64; 4],
    dots: &[(i64, [f64; 2])],
    pictures: &HashMap<i64, Picture>,
    avoid: &[Rect],
    side: f64,
) -> Option<Vec<Callout>> {
    // Lone photos first: they take the short lines, and the crowded ones reach round them.
    let crowd: Vec<usize> = dots
        .iter()
        .map(|(_, a)| {
            dots.iter()
                .filter(|(_, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < side * 1.5)
                .count()
        })
        .collect();
    let mut order: Vec<usize> = (0..dots.len()).collect();
    order.sort_by_key(|&i| (crowd[i], i));
    // A photo that finds no room goes again before the others, which then stand round it.
    for _ in 0..RETRIES {
        match arrange(map, dots, pictures, avoid, side, &order) {
            Ok(mut placed) => {
                placed.sort_by_key(|c| c.number);
                return Some(placed);
            }
            Err(stuck) => {
                if order.first() == Some(&stuck) {
                    break;
                }
                order.retain(|&i| i != stuck);
                order.insert(0, stuck);
            }
        }
    }
    None
}

/// Places the pictures one at a time in `order`, or says which found no room.
fn arrange(
    map: [f64; 4],
    dots: &[(i64, [f64; 2])],
    pictures: &HashMap<i64, Picture>,
    avoid: &[Rect],
    side: f64,
    order: &[usize],
) -> Result<Vec<Callout>, usize> {
    let mut placed: Vec<Callout> = Vec::with_capacity(dots.len());
    for &i in order {
        let (id, dot) = dots[i];
        let jpeg = pictures.get(&id).and_then(|p| p.jpeg.clone());
        let (w, h) = frame_size(jpeg.as_ref(), side);
        let frame = REACHES
            .iter()
            .flat_map(|reach| TURNS.iter().map(move |turn| (*reach, *turn)))
            .map(|(reach, turn)| {
                let (sin, cos) = turn.to_radians().sin_cos();
                // From the box's middle to its side along this direction.
                let half = (w / 2.0 / cos.abs().max(1e-9)).min(h / 2.0 / sin.abs().max(1e-9));
                Rect {
                    x: dot[0] + cos * (reach + half) - w / 2.0,
                    y: dot[1] + sin * (reach + half) - h / 2.0,
                    w,
                    h,
                }
            })
            .find(|r| {
                let line = (dot, centre(r));
                let wide = grown(r, APART);
                inside(map, r)
                    && !avoid.iter().any(|a| a.overlaps(&wide))
                    && !dots.iter().any(|(_, d)| holds(&grown(r, DOT_CLEAR), *d))
                    && placed.iter().all(|c| {
                        let other = (c.dot, centre(&c.frame));
                        !c.frame.overlaps(&wide)
                            && !passes(line, &c.frame)
                            && !passes(other, r)
                            && !cross(line, other)
                    })
            })
            .ok_or(i)?;
        placed.push(Callout {
            number: i + 1,
            dot,
            frame,
            jpeg,
        });
    }
    Ok(placed)
}

/// "1", "1, 2" or "3-7, 9": the numbers in order, runs of three or more shortened.
fn ranges(numbers: &[usize]) -> String {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i;
        while j + 1 < sorted.len() && sorted[j + 1] == sorted[j] + 1 {
            j += 1;
        }
        if j - i >= 2 {
            out.push(format!("{}-{}", sorted[i], sorted[j]));
            i = j + 1;
        } else {
            out.push(sorted[i].to_string());
            i += 1;
        }
    }
    out.join(", ")
}

fn label_frame(at: [f64; 2], text: &str, side: usize) -> Rect {
    let w = text_width(text, NUMBER_SIZE) + 2.0;
    let h = NUMBER_SIZE + 1.0;
    let gap = 4.0;
    // Right, left, above, below, then the corners.
    let (dx, dy) = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
    ][side];
    Rect {
        x: at[0] + dx * (gap + w / 2.0) - w / 2.0,
        y: at[1] + dy * (gap + h / 2.0) - h / 2.0,
        w,
        h,
    }
}

fn number(map: [f64; 4], dots: &[(i64, [f64; 2])], avoid: &[Rect]) -> Vec<Label> {
    // Dots on one spot share a label. A grid keeps this quick with thousands of photos.
    let mut spots: Vec<([f64; 2], Vec<usize>)> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    #[allow(clippy::cast_possible_truncation)]
    let cell =
        |p: [f64; 2], size: f64| ((p[0] / size).floor() as i64, (p[1] / size).floor() as i64);
    let near =
        |(x, y): (i64, i64)| (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x + i, y + j)));
    for (i, (_, dot)) in dots.iter().enumerate() {
        let found = near(cell(*dot, SAME_SPOT))
            .filter_map(|k| grid.get(&k))
            .flatten()
            .copied()
            .find(|&s| (spots[s].0[0] - dot[0]).hypot(spots[s].0[1] - dot[1]) < SAME_SPOT);
        match found {
            Some(s) => spots[s].1.push(i + 1),
            None => {
                grid.entry(cell(*dot, SAME_SPOT))
                    .or_default()
                    .push(spots.len());
                spots.push((*dot, vec![i + 1]));
            }
        }
    }
    let mut labels: Vec<Label> = Vec::new();
    // Where labels stand, by a coarse grid wide enough for the widest of them.
    let mut taken: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    const COARSE: f64 = 120.0;
    for (at, numbers) in spots {
        let text = ranges(&numbers);
        let free = (0..8).map(|side| label_frame(at, &text, side)).find(|r| {
            r.x >= map[0]
                && r.y >= map[1]
                && r.x + r.w <= map[0] + map[2]
                && r.y + r.h <= map[1] + map[3]
                && !avoid.iter().any(|a| a.overlaps(r))
                && !near(cell(centre(r), COARSE))
                    .filter_map(|k| taken.get(&k))
                    .flatten()
                    .any(|&l| labels[l].frame.overlaps(r))
        });
        // With no room for its own label, the spot's numbers join the nearest label.
        let nearest = || {
            near(cell(at, COARSE))
                .filter_map(|k| taken.get(&k))
                .flatten()
                .copied()
                .min_by(|&a, &b| {
                    let d = |l: usize| (labels[l].at[0] - at[0]).hypot(labels[l].at[1] - at[1]);
                    d(a).total_cmp(&d(b))
                })
        };
        match free {
            Some(frame) => {
                taken
                    .entry(cell(centre(&frame), COARSE))
                    .or_default()
                    .push(labels.len());
                labels.push(Label { at, numbers, frame });
            }
            None => match nearest() {
                Some(l) => {
                    labels[l].numbers.extend(numbers);
                    let text = ranges(&labels[l].numbers);
                    labels[l].frame.w = text_width(&text, NUMBER_SIZE) + 2.0;
                    // A longer label moves left rather than run off the map and be cut.
                    let frame = &mut labels[l].frame;
                    frame.x = frame.x.min(map[0] + map[2] - frame.w).max(map[0]);
                }
                None => {
                    let frame = label_frame(at, &text, 0);
                    taken
                        .entry(cell(centre(&frame), COARSE))
                        .or_default()
                        .push(labels.len());
                    labels.push(Label { at, numbers, frame });
                }
            },
        }
    }
    labels
}

fn filled(c: &mut Canvas, r: Rect, colour: [u8; 3]) {
    c.fill_rgb(colour);
    c.rect(r.x, r.y, r.w, r.h);
    c.fill_nonzero(false);
}

/// Draws the lines and pictures, or the numbers. The dots go on after, on top.
pub(super) fn draw(c: &mut Canvas, marks: &Marks) {
    match marks {
        Marks::Pictures(all) => {
            // White under black, so a line reads over dark and light imagery alike.
            for (colour, width) in [(WHITE, 2.2), (BLACK, 0.8)] {
                for p in all {
                    let [x, y] = centre(&p.frame);
                    c.stroke_rgb(colour);
                    c.line_width(width);
                    c.subpath(&[p.dot, [x, y]], false);
                    c.stroke();
                }
            }
            for p in all {
                let inner = grown(&p.frame, -BORDER);
                filled(c, p.frame, WHITE);
                c.stroke_rgb(INK);
                c.line_width(0.5);
                c.rect(p.frame.x, p.frame.y, p.frame.w, p.frame.h);
                c.stroke();
                match &p.jpeg {
                    Some(j) => {
                        let scale = (inner.w / f64::from(j.width.max(1)))
                            .min(inner.h / f64::from(j.height.max(1)));
                        let (w, h) = (f64::from(j.width) * scale, f64::from(j.height) * scale);
                        let [x, y] = centre(&inner);
                        c.image(j.clone(), x - w / 2.0, y - h / 2.0, w, h);
                    }
                    None => filled(c, inner, EMPTY),
                }
                let text = p.number.to_string();
                let tag = Rect {
                    x: inner.x,
                    y: inner.y + inner.h - NUMBER_SIZE - 2.0,
                    w: text_width(&text, NUMBER_SIZE) + 3.0,
                    h: NUMBER_SIZE + 2.0,
                };
                filled(c, tag, WHITE);
                c.fill_rgb(BLACK);
                c.text(tag.x + 1.5, tag.y + 2.0, NUMBER_SIZE, &text);
            }
        }
        Marks::Numbers { labels, .. } => {
            for label in labels {
                filled(c, label.frame, WHITE);
                c.fill_rgb(BLACK);
                c.text(
                    label.frame.x + 1.0,
                    label.frame.y + 1.8,
                    NUMBER_SIZE,
                    &ranges(&label.numbers),
                );
            }
        }
    }
}

/// A page of the file: its size, what is drawn on it and its summary.
pub(super) type Sheet = ((f64, f64), Canvas, Summary);

const KEY_ROW: f64 = 11.0;
const KEY_SIZE: f64 = 8.0;
const KEY_COLUMN: f64 = 180.0;

/// The pages that say which file each number on one numbered map is, down columns.
pub(super) fn key_pages(
    size: (f64, f64),
    margin: f64,
    heading: &str,
    names: &[String],
) -> Vec<Sheet> {
    let (w, h) = size;
    let room = w - 2.0 * margin;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let columns = ((room / KEY_COLUMN) as usize).max(1);
    let column = room / columns as f64;
    let top = h - margin - 36.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rows = (((top - margin) / KEY_ROW) as usize).max(1);
    names
        .chunks(rows * columns)
        .enumerate()
        .map(|(page, chunk)| {
            let mut c = Canvas::default();
            c.fill_rgb(BLACK);
            c.text(margin, h - margin - 14.0, 16.0, "Photo key");
            c.text(
                margin,
                h - margin - 26.0,
                KEY_SIZE,
                &fit_text(heading, KEY_SIZE, room),
            );
            for (i, name) in chunk.iter().enumerate() {
                let number = page * rows * columns + i + 1;
                let line = format!("{number}  {}", printable(name));
                c.text(
                    margin + (i / rows) as f64 * column,
                    top - (i % rows + 1) as f64 * KEY_ROW,
                    KEY_SIZE,
                    &fit_text(&line, KEY_SIZE, column - 8.0),
                );
            }
            let summary = Summary {
                photos: 0,
                paths: 0,
                map_box: [0.0; 4],
                scale_bar_m: 0.0,
            };
            (size, c, summary)
        })
        .collect()
}

/// A file name as the page's font can show it.
fn printable(name: &str) -> String {
    name.chars()
        .map(|c| if encodable(&c.to_string()) { c } else { '?' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: [f64; 4] = [0.0, 0.0, 540.0, 600.0];

    fn picture(name: &str) -> Picture {
        Picture {
            jpeg: Some(Jpeg {
                bytes: vec![0xff, 0xd8],
                width: 320,
                height: 240,
            }),
            name: name.into(),
        }
    }

    fn pictures(dots: &[(i64, [f64; 2])]) -> HashMap<i64, Picture> {
        dots.iter()
            .map(|(id, _)| (*id, picture(&format!("SYN_{id}.jpg"))))
            .collect()
    }

    fn dots(at: &[[f64; 2]]) -> Vec<(i64, [f64; 2])> {
        at.iter()
            .enumerate()
            .map(|(i, p)| (i as i64 + 1, *p))
            .collect()
    }

    #[test]
    fn pictures_stand_clear_of_each_other_the_dots_and_the_map_furniture() {
        // A crowd with two photos on one spot, a pair, lone ones, one in a corner.
        let dots = dots(&[
            [250.0, 300.0],
            [262.0, 304.0],
            [254.0, 292.0],
            [252.0, 284.0],
            [252.0, 284.0],
            [400.0, 500.0],
            [408.0, 494.0],
            [90.0, 90.0],
            [535.0, 595.0],
        ]);
        let avoid = [Rect {
            x: 420.0,
            y: 0.0,
            w: 120.0,
            h: 60.0,
        }];
        let Marks::Pictures(placed) = plan(MAP, &dots, &pictures(&dots), &avoid) else {
            panic!("there is room for every picture");
        };
        assert_eq!(placed.len(), dots.len());
        for (i, a) in placed.iter().enumerate() {
            assert_eq!((a.number, a.dot), (i + 1, dots[i].1), "the dot stays put");
            assert!(inside(MAP, &a.frame), "{:?}", a.frame);
            assert!(!a.frame.overlaps(&avoid[0]));
            assert!(dots.iter().all(|(_, d)| !holds(&a.frame, *d)));
            for b in &placed[i + 1..] {
                assert!(!a.frame.overlaps(&b.frame), "{a:?} {b:?}");
                assert!(!cross((a.dot, centre(&a.frame)), (b.dot, centre(&b.frame))));
            }
        }
    }

    #[test]
    fn a_crowded_page_is_numbered_with_every_photo_in_a_label_and_the_key() {
        let at: Vec<[f64; 2]> = (0..300)
            .map(|i| {
                [
                    200.0 + f64::from(i % 20) * 6.0,
                    200.0 + f64::from(i / 20) * 9.0,
                ]
            })
            .collect();
        let dots = dots(&at);
        let Marks::Numbers { labels, names } = plan(MAP, &dots, &pictures(&dots), &[]) else {
            panic!("three hundred pictures cannot fit");
        };
        let mut all: Vec<usize> = labels.iter().flat_map(|l| l.numbers.clone()).collect();
        all.sort_unstable();
        assert_eq!(all, (1..=300).collect::<Vec<_>>());
        assert_eq!(names.len(), 300);
        assert_eq!(names[41], "SYN_42.jpg");
    }

    #[test]
    fn the_key_lists_every_name_once_over_as_many_pages_as_it_takes() {
        let names: Vec<String> = (1..=400).map(|i| format!("SYN_{i:04}.jpg")).collect();
        let pages = key_pages((612.0, 792.0), 36.0, "Site walk", &names);
        assert!(pages.len() > 1);
        let drawn: String = pages
            .iter()
            .map(|p| {
                String::from_utf8_lossy(&super::super::pdf::document_pages(&[(p.0, p.1.clone())]))
                    .into_owned()
            })
            .collect();
        for i in [1, 2, 199, 400] {
            assert_eq!(
                drawn.matches(&format!("({i}  SYN_{i:04}.jpg)")).count(),
                1,
                "{i}"
            );
        }
    }

    #[test]
    fn numbers_on_one_spot_share_a_label() {
        assert_eq!(ranges(&[5, 4]), "4, 5");
        assert_eq!(ranges(&[9, 3, 4, 5]), "3-5, 9");
    }
}
