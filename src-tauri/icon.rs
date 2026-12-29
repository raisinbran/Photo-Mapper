//! Draws the app icon from the SVG files in `icon-src/` and packs the Windows and Mac containers.
//! Only the SVG features those files use are read; any other element, attribute or `viewBox` stops
//! the build.

const MASTER: &str = include_str!("icon-src/icon.svg");
const SMALL: &str = include_str!("icon-src/icon-small.svg");
const TASKBAR: &str = include_str!("icon-src/icon-taskbar.svg");
const TINY: &str = include_str!("icon-src/icon-tiny.svg");
/// Width and height of the `viewBox` shared by the drawings.
const VIEW: f64 = 512.0;

type Point = (f64, f64);

/// A rectangle with rounded corners, the only clip shape the drawings use.
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
}

impl Rect {
    fn read(tag: &str) -> Rect {
        let number = |name| attr(tag, name).map_or(0.0, parse);
        let rect = Rect {
            x: number("x"),
            y: number("y"),
            w: number("width"),
            h: number("height"),
            r: number("rx"),
        };
        assert!(
            rect.w >= 0.0 && rect.h >= 0.0 && rect.r >= 0.0 && 2.0 * rect.r <= rect.w.min(rect.h),
            "icon rectangle size"
        );
        rect
    }

    /// The part of the horizontal line at `y` that is inside.
    fn span(&self, y: f64) -> Option<(f64, f64)> {
        if y < self.y || y > self.y + self.h {
            return None;
        }
        let into_corner = (self.y + self.r - y).max(y - (self.y + self.h - self.r));
        let inset = if into_corner > 0.0 {
            self.r - (self.r * self.r - into_corner * into_corner).sqrt()
        } else {
            0.0
        };
        Some((self.x + inset, self.x + self.w - inset))
    }

    fn outline(&self) -> Vec<Point> {
        let Rect { x, y, w, h, r } = *self;
        if r == 0.0 {
            return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        }
        let corners = [
            (x + w - r, y + r, -0.25),
            (x + w - r, y + h - r, 0.0),
            (x + r, y + h - r, 0.25),
            (x + r, y + r, 0.5),
        ];
        let mut points = Vec::new();
        for (cx, cy, turn) in corners {
            points.extend((0..=16).map(|i| {
                let a = std::f64::consts::TAU * (turn + 0.25 * f64::from(i) / 16.0);
                (cx + r * a.cos(), cy + r * a.sin())
            }));
        }
        points
    }
}

struct Shape {
    points: Vec<Point>,
    closed: bool,
    fill: Option<[u8; 3]>,
    stroke: Option<([u8; 3], f64)>,
    clips: Vec<Rect>,
}

/// The `name="value"` pairs of a tag. Anything else after the tag's name stops the build.
fn attributes(tag: &str) -> Vec<(&str, &str)> {
    let mut rest = tag.trim_end().trim_end_matches('/').trim_end();
    rest = rest.find(char::is_whitespace).map_or("", |at| &rest[at..]);
    let mut pairs = Vec::new();
    while !rest.trim_start().is_empty() {
        let (name, after) = rest.split_once("=\"").expect("icon attribute");
        let (value, after) = after.split_once('"').expect("icon attribute");
        pairs.push((name.trim(), value));
        rest = after;
    }
    pairs
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    attributes(tag).iter().find(|a| a.0 == name).map(|a| a.1)
}

/// Stops the build unless `tag` has every `required` attribute and no others but `optional`.
fn check(tag: &str, required: &[&str], optional: &[&str]) {
    let names: Vec<&str> = attributes(tag).iter().map(|a| a.0).collect();
    for name in &names {
        assert!(
            required.contains(name) || optional.contains(name),
            "icon.rs does not read the attribute {name} in <{tag}>"
        );
    }
    for (i, name) in names.iter().enumerate() {
        assert!(!names[..i].contains(name), "{name} is twice in <{tag}>");
    }
    for name in required {
        assert!(names.contains(name), "missing {name} in <{tag}>");
    }
}

fn parse(text: &str) -> f64 {
    let number: f64 = text.parse().expect("icon number");
    assert!(number.is_finite(), "icon number {text}");
    number
}

fn color(text: &str) -> [u8; 3] {
    let digits = text
        .strip_prefix('#')
        .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_else(|| panic!("icon color {text} is not #rrggbb"));
    let value = u32::from_str_radix(digits, 16).expect("color");
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b]
}

fn shapes(svg: &str) -> Vec<Shape> {
    let mut clip_paths: Vec<(&str, Rect)> = Vec::new();
    let mut shapes = Vec::new();
    let mut groups: Vec<Option<Rect>> = Vec::new();
    // The open `clipPath`: its ID and how many rectangles it has had.
    let mut defining: Option<(&str, usize)> = None;
    let (mut in_defs, mut roots) = (false, 0);
    for tag in svg.split('<').filter_map(|part| part.split('>').next()) {
        let name = tag.split([' ', '/']).next().unwrap_or_default();
        let name = if name.is_empty() { tag } else { name };
        let clip =
            |groups: &[Option<Rect>]| -> Vec<Rect> { groups.iter().flatten().copied().collect() };
        let paint: &[&str] = &["stroke", "stroke-width", "id"];
        match name {
            "" => {}
            "/svg" => check(tag, &[], &[]),
            "defs" | "/defs" => {
                check(tag, &[], &[]);
                in_defs = name == "defs";
            }
            "svg" => {
                roots += 1;
                assert_eq!(roots, 1, "one <svg> to a drawing");
                check(tag, &["viewBox"], &["xmlns"]);
                assert_eq!(attr(tag, "viewBox"), Some("0 0 512 512"), "icon viewBox");
            }
            "clipPath" => {
                check(tag, &["id"], &[]);
                let id = attr(tag, "id").unwrap_or_default();
                assert!(defining.is_none(), "a clipPath inside a clipPath");
                assert!(
                    clip_paths.iter().all(|c| c.0 != id),
                    "clip id {id} is twice"
                );
                defining = Some((id, 0));
            }
            "/clipPath" => {
                let rects = defining.take().map(|d| d.1);
                assert_eq!(rects, Some(1), "a clipPath holds one rect");
            }
            "g" => {
                check(tag, &[], &["clip-path"]);
                assert!(!tag.ends_with('/'), "an empty <g />");
                assert!(defining.is_none() && !in_defs, "a group inside defs");
                groups.push(attr(tag, "clip-path").map(|url| {
                    let id = url
                        .strip_prefix("url(#")
                        .and_then(|u| u.strip_suffix(')'))
                        .expect("clip-path is url(#id)");
                    clip_paths.iter().find(|c| c.0 == id).expect("clip path").1
                }));
            }
            "/g" => {
                groups.pop().expect("an open group");
            }
            "rect" if defining.is_some() => {
                check(tag, &["x", "y", "width", "height"], &["rx"]);
                if let Some((id, rects)) = &mut defining {
                    *rects += 1;
                    clip_paths.push((*id, Rect::read(tag)));
                }
            }
            "rect" | "path" if defining.is_none() && !in_defs => {
                if name == "rect" {
                    check(tag, &["x", "y", "width", "height", "fill"], &["rx"]);
                } else {
                    check(tag, &["d", "fill"], paint);
                }
                let (points, closed) = if name == "rect" {
                    (Rect::read(tag).outline(), true)
                } else {
                    path(attr(tag, "d").expect("path data"))
                };
                // Caps and corners are drawn round, which matches SVG only on a closed curve.
                assert!(
                    attr(tag, "stroke").is_none()
                        || (closed
                            && attr(tag, "d")
                                .is_some_and(|d| !d.contains('L') && !d.contains('A'))),
                    "a stroke is only drawn on a closed curve"
                );
                shapes.push(Shape {
                    points,
                    closed,
                    fill: attr(tag, "fill").filter(|f| *f != "none").map(color),
                    stroke: attr(tag, "stroke")
                        .map(|s| (color(s), attr(tag, "stroke-width").map_or(1.0, parse))),
                    clips: clip(&groups),
                });
            }
            other => panic!("icon drawing uses <{other}>, which icon.rs does not read"),
        }
    }
    assert!(
        defining.is_none() && groups.is_empty(),
        "unclosed clipPath or group"
    );
    shapes
}

/// One subpath of absolute `M L C A Z`, as points. Arcs are clockwise quarter circles.
fn path(data: &str) -> (Vec<Point>, bool) {
    let mut words = data.split_whitespace();
    let mut points: Vec<Point> = Vec::new();
    let mut closed = false;
    while let Some(command) = words.next() {
        assert!(!closed, "one subpath per path");
        let mut n = || parse(words.next().expect("path number"));
        match command {
            "M" => {
                assert!(points.is_empty(), "one subpath per path");
                points.push((n(), n()));
            }
            "L" => points.push((n(), n())),
            "C" => {
                let a = *points.last().expect("start point");
                let (b, c, d) = ((n(), n()), (n(), n()), (n(), n()));
                points.extend((1..=32).map(|i| {
                    let t = f64::from(i) / 32.0;
                    let u = 1.0 - t;
                    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    (
                        w[0] * a.0 + w[1] * b.0 + w[2] * c.0 + w[3] * d.0,
                        w[0] * a.1 + w[1] * b.1 + w[2] * c.1 + w[3] * d.1,
                    )
                }));
            }
            "A" => {
                let from = *points.last().expect("start point");
                let (rx, ry, turn, large, sweep) = (n(), n(), n(), n(), n());
                let to = (n(), n());
                let quarter = rx == ry
                    && (to.0 - from.0).abs() == rx
                    && (to.1 - from.1).abs() == rx
                    && (turn, large, sweep) == (0.0, 0.0, 1.0);
                assert!(quarter, "only clockwise quarter circles");
                let center = if (to.0 - from.0) * (to.1 - from.1) > 0.0 {
                    (from.0, to.1)
                } else {
                    (to.0, from.1)
                };
                let start = (from.1 - center.1).atan2(from.0 - center.0);
                points.extend((1..=16).map(|i| {
                    let a = start + std::f64::consts::FRAC_PI_2 * f64::from(i) / 16.0;
                    (center.0 + rx * a.cos(), center.1 + rx * a.sin())
                }));
            }
            "Z" => closed = true,
            other => panic!("icon drawing uses path command {other}"),
        }
    }
    (points, closed)
}

/// A square grid of samples, `samples` to a side of each pixel; `None` is transparent.
struct Canvas {
    side: usize,
    cells: Vec<Option<[u8; 3]>>,
}

impl Canvas {
    /// Paints every sample inside `polygon` (non-zero winding, in drawing units) and every clip.
    fn fill(&mut self, polygon: &[Point], color: [u8; 3], clips: &[Rect]) {
        let unit = VIEW / self.side as f64;
        // First sample whose centre is at or past `v`.
        let first = |v: f64| ((v / unit - 0.5).ceil().max(0.0) as usize).min(self.side);
        let ys = polygon.iter().map(|p| p.1);
        let top = first(ys.clone().fold(f64::MAX, f64::min));
        let bottom = first(ys.fold(f64::MIN, f64::max));
        let mut crossings: Vec<(f64, i32)> = Vec::new();
        for row in top..bottom {
            let y = (row as f64 + 0.5) * unit;
            let (mut left, mut right) = (0.0_f64, VIEW);
            for clip in clips {
                let (a, b) = clip.span(y).unwrap_or((VIEW, 0.0));
                (left, right) = (left.max(a), right.min(b));
            }
            crossings.clear();
            for (i, &a) in polygon.iter().enumerate() {
                let b = polygon[(i + 1) % polygon.len()];
                if (a.1 <= y) != (b.1 <= y) {
                    let x = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                    crossings.push((x, if b.1 > a.1 { 1 } else { -1 }));
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for pair in crossings.windows(2) {
                winding += pair[0].1;
                let (from, to) = (pair[0].0.max(left), pair[1].0.min(right));
                if winding != 0 && from < to {
                    let start = row * self.side;
                    self.cells[start + first(from)..start + first(to)].fill(Some(color));
                }
            }
        }
    }

    /// A stroke is a quad along each segment and a disc at each point, giving round joins.
    fn stroke(&mut self, shape: &Shape, color: [u8; 3], width: f64) {
        let half = width / 2.0;
        let points = &shape.points;
        let segments = points.len() - usize::from(!shape.closed);
        for i in 0..segments {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let length = (b.0 - a.0).hypot(b.1 - a.1);
            if length > 0.0 {
                let (dx, dy) = ((a.1 - b.1) / length * half, (b.0 - a.0) / length * half);
                let quad = [
                    (a.0 + dx, a.1 + dy),
                    (b.0 + dx, b.1 + dy),
                    (b.0 - dx, b.1 - dy),
                    (a.0 - dx, a.1 - dy),
                ];
                self.fill(&quad, color, &shape.clips);
            }
        }
        for &(x, y) in points {
            let disc: Vec<Point> = (0..24)
                .map(|i| {
                    let a = std::f64::consts::TAU * f64::from(i) / 24.0;
                    (x + half * a.cos(), y + half * a.sin())
                })
                .collect();
            self.fill(&disc, color, &shape.clips);
        }
    }
}

fn drawing(size: u32) -> &'static str {
    match size {
        0..=16 => TINY,
        17..=24 => TASKBAR,
        25..=32 => SMALL,
        _ => MASTER,
    }
}

/// The icon at `size` real pixels, as straight (not premultiplied) RGBA rows.
pub fn pixels(size: u32) -> Vec<u8> {
    draw(drawing(size), size)
}

fn draw(drawing: &str, size: u32) -> Vec<u8> {
    let samples = if size <= 256 { 8 } else { 4 };
    let side = size as usize * samples;
    let mut canvas = Canvas {
        side,
        cells: vec![None; side * side],
    };
    for shape in shapes(drawing) {
        if let Some(color) = shape.fill {
            canvas.fill(&shape.points, color, &shape.clips);
        }
        if let Some((color, width)) = shape.stroke {
            canvas.stroke(&shape, color, width);
        }
    }
    let size = size as usize;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut covered) = ([0u32; 3], 0u32);
            for row in y * samples..(y + 1) * samples {
                let start = row * side + x * samples;
                for cell in canvas.cells[start..start + samples].iter().flatten() {
                    for (total, value) in sum.iter_mut().zip(cell) {
                        *total += u32::from(*value);
                    }
                    covered += 1;
                }
            }
            let rounded = |total: u32, count: u32| ((total + count / 2) / count.max(1)) as u8;
            out.extend(sum.map(|total| rounded(total, covered)));
            out.push(rounded(covered * 255, (samples * samples) as u32));
        }
    }
    out
}

pub fn png(size: u32) -> Vec<u8> {
    let rgba = pixels(size);
    let mut raw = Vec::with_capacity(rgba.len() + size as usize);
    for row in rgba.chunks(size as usize * 4) {
        raw.push(0); // PNG filter type: none
        raw.extend_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(
        &mut out,
        b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9),
    );
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Windows icon holding PNG images; 32 leads, as Tauri's icon guide asks. 24, 30, 36, 42 and 48 are
/// the taskbar's sizes from 100% to 200% scaling.
pub fn ico() -> Vec<u8> {
    let images = [32, 16, 24, 30, 36, 42, 48, 64, 256].map(|size| (size, png(size)));
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in &images {
        // A side of 256 is stored as 0.
        out.extend_from_slice(&[*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &images {
        out.extend_from_slice(png);
    }
    out
}

/// The `ARGB` form of the 16 and 32 px Mac entries: each channel in turn, as uncompressed runs.
fn argb(size: u32) -> Vec<u8> {
    let rgba = pixels(size);
    let mut out = b"ARGB".to_vec();
    for channel in [3, 0, 1, 2] {
        let values: Vec<u8> = rgba.chunks(4).map(|pixel| pixel[channel]).collect();
        for run in values.chunks(128) {
            out.push((run.len() - 1) as u8);
            out.extend_from_slice(run);
        }
    }
    out
}

/// Mac icon: 16 to 512 points, each at 1x and 2x.
pub fn icns() -> Vec<u8> {
    let [p32, p64, p128, p256, p512, p1024] = [32, 64, 128, 256, 512, 1024].map(png);
    let entries: [(&[u8; 4], &[u8]); 10] = [
        (b"ic04", &argb(16)),
        (b"ic11", &p32),
        (b"ic05", &argb(32)),
        (b"ic12", &p64),
        (b"ic07", &p128),
        (b"ic13", &p256),
        (b"ic08", &p256),
        (b"ic14", &p512),
        (b"ic09", &p512),
        (b"ic10", &p1024),
    ];
    let total: usize = entries.iter().map(|(_, data)| 8 + data.len()).sum();
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(8 + total as u32).to_be_bytes());
    for (kind, data) in entries {
        out.extend_from_slice(kind);
        out.extend_from_slice(&(8 + data.len() as u32).to_be_bytes());
        out.extend_from_slice(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        rgba[at..at + 4].try_into().unwrap()
    }

    /// The corners are clear, the top edge is opaque and the pin below the photo is white.
    #[test]
    fn every_drawing_renders() {
        for size in [16, 24, 32, 48, 128] {
            let rgba = pixels(size);
            assert_eq!(rgba.len(), (size * size * 4) as usize);
            assert_eq!(pixel(&rgba, size, 0, 0)[3], 0, "{size}");
            let edge = pixel(&rgba, size, size / 2, 0);
            assert_eq!(edge[3], 255, "{size}");
            let tip = pixel(&rgba, size, size / 2, size * 3 / 4);
            assert_eq!(tip, [255, 255, 255, 255], "{size}");
        }
    }

    /// White between the outside of the pin and the photo's frame, in pixels, along a line of red
    /// values that starts outside the pin. Red is 30 in the blue tile, 255 in the pin and 10 in the
    /// frame, so a pixel on an edge counts for the part of it that is white.
    fn gap(line: impl Iterator<Item = u8>) -> f64 {
        let (mut white, mut before) = (0.0, 0);
        for red in line {
            if red < before {
                return white + (f64::from(red) - 10.0) / 245.0;
            }
            white += (f64::from(red) - 30.0).max(0.0) / 225.0;
            before = red;
        }
        panic!("no photo frame");
    }

    /// The gaps above and beside the photo match, and little of the pin is left under it.
    #[test]
    fn the_photo_sits_evenly_in_the_pin() {
        for size in [16, 24, 30, 32, 36, 42, 48, 64, 256] {
            // Without the map, all that is behind the pin is the blue tile.
            let (tile, rest) = drawing(size)
                .split_once(r#"<g clip-path="url(#tile)">"#)
                .expect("the map");
            let pin = rest.split_once("</g>").expect("its end").1;
            let rgba = draw(&format!("{tile}{pin}"), size);
            let red = |x: u32, y: u32| pixel(&rgba, size, x, y)[0];
            let (middle, row) = (size / 2, size / 5);
            let top = gap((0..middle).map(|y| red(middle, y)));
            let left = gap((size / 8..middle).map(|x| red(x, row)));
            let right = gap((middle..size - size / 8).rev().map(|x| red(x, row)));
            assert!(
                (top - left).abs() < 0.2 && (top - right).abs() < 0.2,
                "{size}: {top} {left} {right}"
            );
            let under = (middle..size).filter(|&y| red(middle, y) >= 128).count();
            assert!(under as f64 <= 0.3 * f64::from(size), "{size}: {under}");
        }
    }

    fn read(body: &str) -> usize {
        shapes(&format!(r##"<svg viewBox="0 0 512 512">{body}</svg>"##)).len()
    }

    #[test]
    fn a_plain_shape_is_read() {
        assert_eq!(
            read(r##"<path d="M 0 0 L 1 0 L 1 1 Z" fill="#000000" />"##),
            1
        );
    }

    #[test]
    #[should_panic(expected = "attribute transform")]
    fn a_transform_stops_the_build() {
        read(r##"<path d="M 0 0 L 1 1 Z" fill="#000000" transform="scale(2)" />"##);
    }

    #[test]
    #[should_panic(expected = "attribute opacity")]
    fn an_opacity_stops_the_build() {
        read(r##"<g opacity="0.5"></g>"##);
    }

    #[test]
    #[should_panic(expected = "missing fill")]
    fn a_shape_without_a_fill_stops_the_build() {
        read(r##"<path d="M 0 0 L 1 1 Z" />"##);
    }

    #[test]
    #[should_panic(expected = "icon viewBox")]
    fn another_view_box_stops_the_build() {
        shapes(r##"<svg viewBox="0 0 256 256"></svg>"##);
    }

    #[test]
    fn other_color_forms_stop_the_build() {
        for form in [
            "#fff",
            "#ffffff80",
            "#+fffff",
            "white",
            "rgb(0,0,0)",
            "url(#a)",
        ] {
            let shape = format!(r##"<path d="M 0 0 L 1 1 Z" fill="{form}" />"##);
            assert!(std::panic::catch_unwind(|| read(&shape)).is_err(), "{form}");
        }
    }

    #[test]
    fn markup_that_would_draw_differently_stops_the_build() {
        const CLIP: &str = r##"<rect x="0" y="0" width="9" height="9" />"##;
        const LINE: &str = r##"<path d="M 0 0 L 1 0 L 1 1 Z" fill="#000000" />"##;
        let bodies = [
            format!(r##"<clipPath id="a">{CLIP}{CLIP}</clipPath>"##),
            r##"<clipPath id="a"></clipPath>"##.to_string(),
            format!(r##"<clipPath id="a">{CLIP}</clipPath><clipPath id="a">{CLIP}</clipPath>"##),
            format!(r##"<defs>{LINE}</defs>"##),
            format!(r##"<g />{LINE}"##),
            "<g>".to_string(),
            "</g>".to_string(),
            r##"<path d="M 0 0 L 1 0 Z" fill="none" stroke="#000000" />"##.to_string(),
            r##"<path d="M 0 0 C 1 0 1 1 0 1" fill="none" stroke="#000000" />"##.to_string(),
            r##"<path d="M 0 0 Z" fill="#000000" fill="#ffffff" />"##.to_string(),
            r##"<rect x="0" y="0" width="4" height="4" rx="3" fill="#000000" />"##.to_string(),
        ];
        for body in bodies {
            assert!(std::panic::catch_unwind(|| read(&body)).is_err(), "{body}");
        }
    }

    #[test]
    fn windows_icon_lists_32_first() {
        let file = ico();
        let sizes: Vec<u8> = (0..usize::from(file[4]))
            .map(|i| file[6 + 16 * i])
            .collect();
        assert_eq!(sizes, [32, 16, 24, 30, 36, 42, 48, 64, 0]);
    }

    #[test]
    fn mac_icon_has_every_size() {
        let file = icns();
        let length = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(length(4), file.len());
        let (mut at, mut kinds) = (8, Vec::new());
        while at < file.len() {
            kinds.push(std::str::from_utf8(&file[at..at + 4]).unwrap().to_string());
            at += length(at + 4);
        }
        assert_eq!(
            kinds.join(" "),
            "ic04 ic11 ic05 ic12 ic07 ic13 ic08 ic14 ic09 ic10"
        );
    }
}
