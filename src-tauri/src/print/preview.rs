//! The on-screen preview of a composed page (#103, step 3), drawn from the PDF bytes that will be
//! saved and nothing else. The page's content stream is read back and each of its drawing
//! operations is written as the matching SVG element, so the preview cannot show anything the
//! file does not hold. Only the operations the composer writes are understood; any other content
//! is refused rather than guessed at.

use super::pdf::{SEE_THROUGH_ALPHA, SEE_THROUGH_OP};
use std::fmt::Write as _;

/// A page preview: an SVG document with the page's size in PDF points.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub svg: String,
    pub width_pt: f64,
    pub height_pt: f64,
}

/// The graphics state the composer changes: colours and line width.
#[derive(Clone)]
struct Style {
    fill: String,
    stroke: String,
    width: f64,
    see_through: bool,
}

struct Level {
    style: Style,
    /// Clip groups opened at this level, closed when it ends.
    clips: usize,
}

fn refuse(what: &str) -> String {
    format!("The page preview could not be drawn ({what}).")
}

/// Draws the preview of the first page of `pdf`, which must be a file the composer wrote.
pub fn preview(pdf: &[u8]) -> Result<Preview, String> {
    preview_page(pdf, 0)
}

/// Draws the preview of page `index` (from 0) of a file the composer wrote. The composer writes
/// each page's object just before its content, so the pages are read in order.
pub fn preview_page(pdf: &[u8], index: usize) -> Result<Preview, String> {
    let mut from = 0;
    let mut page = None;
    for _ in 0..=index {
        let (size, at) = media_box(pdf, from)?;
        let (content, next) = content_stream(pdf, at)?;
        page = Some((size, at, content));
        from = next;
    }
    let ((width_pt, height_pt), at, content) = page.ok_or_else(|| refuse("no page"))?;
    let images = page_images(pdf, at)?;
    let mut placed: Option<[f64; 6]> = None;
    let mut body = String::new();
    let mut defs = 0usize;
    let mut path = String::new();
    let mut level = Level {
        style: Style {
            fill: "rgb(0,0,0)".into(),
            stroke: "rgb(0,0,0)".into(),
            width: 1.0,
            see_through: false,
        },
        clips: 0,
    };
    let mut saved: Vec<Level> = Vec::new();
    for line in content.lines() {
        if let Some(text) = line.strip_prefix("BT ") {
            draw_text(&mut body, text, &level.style)?;
            continue;
        }
        if let Some(name) = line.strip_suffix(" Do") {
            // The composer writes an image as "q", its box as "cm", the image, then "Q".
            let m = placed
                .take()
                .ok_or_else(|| refuse("an image with no box"))?;
            let data = images
                .get(name)
                .ok_or_else(|| refuse("an image the page does not hold"))?;
            let _ = write!(
                body,
                r#"<image transform="matrix({} {} {} {} {} {})" width="1" height="1" preserveAspectRatio="none" href="data:image/jpeg;base64,{}"/>"#,
                // The picture's first row is at the top: SVG runs down it, the PDF box up.
                fmt(m[0]),
                fmt(m[1]),
                fmt(-m[2]),
                fmt(-m[3]),
                fmt(m[4] + m[2]),
                fmt(m[5] + m[3]),
                base64(data)
            );
            continue;
        }
        if line == SEE_THROUGH_OP {
            level.style.see_through = true;
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        let (op, args) = words.split_last().ok_or_else(|| refuse("an empty line"))?;
        let n = numbers(args)?;
        match (*op, n.len()) {
            // Each saved state keeps its own clip groups: the inner scope starts with none, and
            // restoring closes only the groups opened inside it.
            ("q", 0) => saved.push(Level {
                style: level.style.clone(),
                clips: std::mem::take(&mut level.clips),
            }),
            ("Q", 0) => {
                for _ in 0..level.clips {
                    body.push_str("</g>");
                }
                level = saved.pop().ok_or_else(|| refuse("an unmatched restore"))?;
            }
            ("RG", 3) => level.style.stroke = colour(&n),
            ("rg", 3) => level.style.fill = colour(&n),
            ("w", 1) => level.style.width = n[0],
            // Round joins, written only around outlined text, which is drawn with them.
            ("j", 1) if n[0] == 1.0 => {}
            // An image's box: scaled, moved and perhaps turned, never mirrored or flattened.
            ("cm", 6) if n[0] * n[3] - n[1] * n[2] > 0.0 => {
                placed = Some([n[0], n[1], n[2], n[3], n[4], n[5]]);
            }
            ("m", 2) => {
                let _ = write!(path, "M{} {}", fmt(n[0]), fmt(n[1]));
            }
            ("l", 2) => {
                let _ = write!(path, "L{} {}", fmt(n[0]), fmt(n[1]));
            }
            ("c", 6) => {
                let _ = write!(
                    path,
                    "C{} {} {} {} {} {}",
                    fmt(n[0]),
                    fmt(n[1]),
                    fmt(n[2]),
                    fmt(n[3]),
                    fmt(n[4]),
                    fmt(n[5])
                );
            }
            ("re", 4) => {
                let _ = write!(
                    path,
                    "M{} {}h{}v{}h{}Z",
                    fmt(n[0]),
                    fmt(n[1]),
                    fmt(n[2]),
                    fmt(n[3]),
                    fmt(-n[2])
                );
            }
            ("h", 0) => path.push('Z'),
            ("S", 0) => {
                let _ = write!(
                    body,
                    r#"<path d="{path}" fill="none" stroke="{}" stroke-width="{}"/>"#,
                    level.style.stroke,
                    fmt(level.style.width)
                );
                path.clear();
            }
            ("f*", 0) | ("f", 0) | ("B", 0) => {
                let rule = if *op == "f*" { "evenodd" } else { "nonzero" };
                let _ = write!(
                    body,
                    r#"<path d="{path}" fill="{}" fill-rule="{rule}""#,
                    level.style.fill
                );
                if level.style.see_through {
                    let _ = write!(body, r#" fill-opacity="{}""#, fmt(SEE_THROUGH_ALPHA));
                }
                if *op == "B" {
                    let _ = write!(
                        body,
                        r#" stroke="{}" stroke-width="{}""#,
                        level.style.stroke,
                        fmt(level.style.width)
                    );
                }
                body.push_str("/>");
                path.clear();
            }
            ("n", 0) if words.len() == 2 && words[0] == "W" => {
                defs += 1;
                let _ = write!(
                    body,
                    r#"<clipPath id="c{defs}"><path d="{path}"/></clipPath><g clip-path="url(#c{defs})">"#
                );
                level.clips += 1;
                path.clear();
            }
            _ => return Err(refuse("an unexpected drawing operation")),
        }
    }
    if !saved.is_empty() || !path.is_empty() {
        return Err(refuse("an unfinished drawing"));
    }
    for _ in 0..level.clips {
        body.push_str("</g>");
    }
    let (w, h) = (fmt(width_pt), fmt(height_pt));
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="rgb(255,255,255)"/><g transform="matrix(1 0 0 -1 0 {h})" stroke-miterlimit="10">{body}</g></svg>"#
    );
    Ok(Preview {
        svg,
        width_pt,
        height_pt,
    })
}

fn numbers(words: &[&str]) -> Result<Vec<f64>, String> {
    // "W n" is the one operation whose first word is not a number.
    if words == ["W"] {
        return Ok(Vec::new());
    }
    words
        .iter()
        .map(|w| {
            w.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| refuse("a number that cannot be read"))
        })
        .collect()
}

/// A number written back from its parsed value, so nothing but digits, a sign and a point ever
/// reaches the SVG.
fn fmt(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        return "0".into();
    }
    let s = format!("{r:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn colour(n: &[f64]) -> String {
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("rgb({},{},{})", c(n[0]), c(n[1]), c(n[2]))
}

/// One text line, written by the composer as `BT /F1 <size> Tf <x> <y> Td (<text>) Tj ET`, or
/// as its outline alone with `1 Tr` before the place and `0 Tr` after the text.
fn draw_text(body: &mut String, rest: &str, style: &Style) -> Result<(), String> {
    let bad = || refuse("text that cannot be read");
    let rest = rest.strip_prefix("/F1 ").ok_or_else(bad)?;
    let (rest, outline) = match rest.strip_suffix(") Tj 0 Tr ET") {
        Some(rest) => (rest, true),
        None => (rest.strip_suffix(") Tj ET").ok_or_else(bad)?, false),
    };
    let (head, literal) = rest.split_once(" Td (").ok_or_else(bad)?;
    let words: Vec<&str> = head.split(' ').collect();
    let (size, x, y) = match words[..] {
        [size, "Tf", x, y] if !outline => (size, x, y),
        [size, "Tf", "1", "Tr", x, y] if outline => (size, x, y),
        _ => return Err(bad()),
    };
    let paint = if outline {
        format!(
            r#"fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round""#,
            style.stroke,
            fmt(style.width)
        )
    } else {
        format!(r#"fill="{}""#, style.fill)
    };
    let n = numbers(&[size, x, y])?;
    let text = unescape(literal).ok_or_else(bad)?;
    let _ = write!(
        body,
        r#"<text transform="matrix(1 0 0 -1 {} {})" font-family="Helvetica, Arial, sans-serif" font-size="{}" {paint} xml:space="preserve">{}</text>"#,
        fmt(n[1]),
        fmt(n[2]),
        fmt(n[0]),
        xml_escape(&text)
    );
    Ok(())
}

/// The characters of a PDF literal string body as the composer writes it: printable ASCII,
/// backslash-escaped delimiters, and octal escapes for WinAnsi bytes, which are Latin-1 here.
fn unescape(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                d @ ('(' | ')' | '\\') => out.push(d),
                d @ '0'..='7' => {
                    let mut v = d.to_digit(8)?;
                    for _ in 0..2 {
                        v = v * 8 + chars.next()?.to_digit(8)?;
                    }
                    out.push(char::from(u8::try_from(v).ok()?));
                }
                _ => return None,
            },
            '(' | ')' => return None,
            ' '..='~' => out.push(c),
            _ => return None,
        }
    }
    Some(out)
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            // Control characters cannot appear in XML text.
            c if (c as u32) < 0x20 => out.push('?'),
            c => out.push(c),
        }
    }
    out
}

/// A JPEG as a data address, for the window to show.
pub fn jpeg_address(jpeg: &super::Jpeg) -> String {
    format!("data:image/jpeg;base64,{}", base64(&jpeg.bytes))
}

/// Standard base64, for an image written into the SVG as a data address.
fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The JPEG images a page names in its resources (`/XObject << /Im0 6 0 R ... >>`), read from
/// their objects by their stated length. `at` is inside the page's own dictionary.
fn page_images(pdf: &[u8], at: usize) -> Result<std::collections::HashMap<String, &[u8]>, String> {
    let bad = || refuse("an image that cannot be read");
    let mut out = std::collections::HashMap::new();
    let dict_end = find(pdf, b"<< /Length ", at).ok_or_else(bad)?;
    let dict = std::str::from_utf8(&pdf[at..dict_end]).map_err(|_| bad())?;
    let Some(list) = dict.split_once("/XObject << ").map(|(_, rest)| rest) else {
        return Ok(out);
    };
    let list = list.split_once(" >>").ok_or_else(bad)?.0;
    let words: Vec<&str> = list.split(' ').collect();
    for entry in words.chunks(4) {
        let [name, id, "0", "R"] = entry else {
            return Err(bad());
        };
        if !name.starts_with("/Im") {
            return Err(bad());
        }
        let id: usize = id.parse().map_err(|_| bad())?;
        let head = format!("\n{id} 0 obj\n<< /Type /XObject /Subtype /Image ");
        let start = find(pdf, head.as_bytes(), 0).ok_or_else(bad)? + head.len();
        let len_at = find(pdf, b"/Length ", start).ok_or_else(bad)? + 8;
        let len_end = find(pdf, b" >>\nstream\n", len_at).ok_or_else(bad)?;
        let len: usize = std::str::from_utf8(&pdf[len_at..len_end])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)?;
        let data_at = len_end + 11;
        let data = pdf.get(data_at..data_at + len).ok_or_else(bad)?;
        if !data.starts_with(&[0xff, 0xd8]) {
            return Err(bad());
        }
        out.insert((*name).to_string(), data);
    }
    Ok(out)
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| i + from)
}

/// The size of the next page from `from`, and where its box ends.
fn media_box(pdf: &[u8], from: usize) -> Result<((f64, f64), usize), String> {
    let bad = || refuse("no page size");
    let start = find(pdf, b"/MediaBox [0 0 ", from).ok_or_else(bad)? + 15;
    let end = find(pdf, b"]", start).ok_or_else(bad)?;
    let text = std::str::from_utf8(&pdf[start..end]).map_err(|_| bad())?;
    let n = numbers(&text.split(' ').collect::<Vec<_>>())?;
    match n[..] {
        [w, h] if w > 0.0 && h > 0.0 => Ok(((w, h), end)),
        _ => Err(bad()),
    }
}

/// The next content stream from `from`, found by its stated length, and where it ends.
fn content_stream(pdf: &[u8], from: usize) -> Result<(&str, usize), String> {
    let bad = || refuse("no page content");
    let at = find(pdf, b"<< /Length ", from).ok_or_else(bad)? + 11;
    let end = find(pdf, b" >>\nstream\n", at).ok_or_else(bad)?;
    let len: usize = std::str::from_utf8(&pdf[at..end])
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or_else(bad)?;
    let start = end + 11;
    let body = pdf.get(start..start + len).ok_or_else(bad)?;
    if pdf.get(start + len..start + len + 9) != Some(b"endstream") {
        return Err(bad());
    }
    let text = std::str::from_utf8(body).map_err(|_| bad())?;
    Ok((text, start + len + 9))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::pdf::{document, Canvas};

    fn page(draw: impl FnOnce(&mut Canvas)) -> Vec<u8> {
        let mut c = Canvas::default();
        draw(&mut c);
        document(612.0, 792.0, &c)
    }

    #[test]
    fn each_operation_becomes_its_svg_element() {
        let pdf = page(|c| {
            c.save();
            c.rect(10.0, 10.0, 100.0, 50.0);
            c.clip();
            c.stroke_rgb([255, 0, 0]);
            c.line_width(2.0);
            c.subpath(&[[0.0, 0.0], [10.0, 5.0]], false);
            c.stroke();
            c.fill_rgb([0, 0, 255]);
            c.subpath(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], true);
            c.fill_even_odd();
            c.circle([5.0, 5.0], 2.0);
            c.fill_nonzero(true);
            c.restore();
            c.text(20.0, 30.0, 12.0, "Site <A&B> é");
        });
        let p = preview(&pdf).unwrap();
        assert_eq!((p.width_pt, p.height_pt), (612.0, 792.0));
        let svg = &p.svg;
        assert!(svg.contains(r#"<clipPath id="c1"><path d="M10 10h100v50h-100Z"/></clipPath>"#));
        assert!(svg.contains(
            r#"<path d="M0 0L10 5" fill="none" stroke="rgb(255,0,0)" stroke-width="2"/>"#
        ));
        assert!(
            svg.contains(r#"<path d="M0 0L10 0L10 10Z" fill="rgb(0,0,255)" fill-rule="evenodd"/>"#)
        );
        assert!(svg.contains(r#"fill-rule="nonzero" stroke="rgb(255,0,0)" stroke-width="2"/>"#));
        // Text keeps its place and size, is escaped, and takes the colour in force: the fill
        // colour was set inside the saved state, so after the restore it is black again.
        assert!(svg.contains(r#"matrix(1 0 0 -1 20 30)"#));
        assert!(
            svg.contains(r#"fill="rgb(0,0,0)" xml:space="preserve">Site &lt;A&amp;B&gt; é</text>"#)
        );
        assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count());
    }

    #[test]
    fn nested_saved_states_close_only_their_own_clips() {
        // An outer clip, then a saved state with its own clip; restoring it must leave the outer
        // clip open for what follows, and the outer clip closes at the end of the page.
        let pdf = page(|c| {
            c.rect(0.0, 0.0, 100.0, 100.0);
            c.clip();
            c.save();
            c.rect(10.0, 10.0, 20.0, 20.0);
            c.clip();
            c.subpath(&[[0.0, 0.0], [1.0, 1.0]], false);
            c.stroke();
            c.restore();
            c.subpath(&[[2.0, 2.0], [3.0, 3.0]], false);
            c.stroke();
        });
        let svg = preview(&pdf).unwrap().svg;
        let inner = svg.find(r#"<path d="M0 0L1 1""#).unwrap();
        let after = svg.find(r#"<path d="M2 2L3 3""#).unwrap();
        // One group closes between the two lines (the inner clip), and the outer one is still
        // open around the second line.
        assert_eq!(svg[inner..after].matches("</g>").count(), 1);
        let tail = &svg[after..];
        assert_eq!(
            tail.matches("</g>").count(),
            2,
            "outer clip and the page's flip group"
        );
        assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count());
    }

    #[test]
    fn a_composed_page_is_previewed_whole() {
        use crate::cad::Fill;
        use crate::print::{render, Extent, Marker, Page, Paper, Path, Scene};
        let scene = Scene {
            title: "Site walk".into(),
            subtitle: "North field".into(),
            attribution: vec![],
            page: Page {
                paper: Paper::Tabloid,
                landscape: true,
                margin_pt: 36.0,
            },
            bearing: 0.0,
            extent: Extent {
                west: -73.91,
                south: 40.69,
                east: -73.89,
                north: 40.71,
            },
            photos: vec![Marker {
                id: 1,
                lon: -73.9,
                lat: 40.7,
            }],
            drawings: vec![Path {
                points: vec![[-73.905, 40.695], [-73.895, 40.695], [-73.9, 40.705]],
                closed: true,
                fill: Fill::Outer,
                colour: [0xd9, 0x48, 0x0f],
            }],
            backdrop: None,
            map_credit: None,
            outlines: vec![],
            items: Default::default(),
        };
        let (pdf, _) = render(&scene).unwrap();
        let p = preview(&pdf).unwrap();
        assert_eq!((p.width_pt, p.height_pt), (1224.0, 792.0));
        assert!(p.svg.contains(">Site walk</text>"));
        assert!(p.svg.contains(">North field</text>"));
        // The drawing orange as the file stores it: each channel to two decimals.
        assert!(p.svg.contains("rgb(217,71,15)"));
        assert_eq!(p.svg.matches("<g").count(), p.svg.matches("</g>").count());
    }

    #[test]
    fn an_image_is_shown_in_its_box_from_the_bytes_the_file_holds() {
        let jpeg = crate::print::Jpeg {
            bytes: vec![0xff, 0xd8, 1, 2, 0xff, 0xd9],
            width: 2,
            height: 1,
        };
        let pdf = page(|c| {
            c.save();
            c.rect(10.0, 20.0, 300.0, 200.0);
            c.clip();
            c.image(jpeg.clone(), 10.0, 20.0, 300.0, 200.0);
            c.restore();
        });
        let svg = preview(&pdf).unwrap().svg;
        assert!(
            svg.contains(r#"<image transform="matrix(300 0 0 -200 10 220)" width="1" height="1" preserveAspectRatio="none" href="data:image/jpeg;base64,/9gBAv/Z"/>"#),
            "{svg}"
        );
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
        // An image with no box, or one the page does not name, is refused.
        let mut c = Canvas::default();
        c.op_for_test("/Im0 Do");
        assert!(preview(&document(612.0, 792.0, &c)).is_err());
    }

    #[test]
    fn anything_the_composer_does_not_write_is_refused() {
        let mut pdf = page(|c| c.text(1.0, 1.0, 10.0, "x"));
        let at = find(&pdf, b"BT", 0).unwrap();
        pdf[at..at + 2].copy_from_slice(b"Do");
        assert!(preview(&pdf).is_err());
        assert!(preview(b"%PDF-1.4 not a page").is_err());
        // A stream that is cut short does not end where its length says.
        let mut short = page(|c| c.rect(0.0, 0.0, 1.0, 1.0));
        let at = find(&short, b"endstream", 0).unwrap();
        short.insert(at, b'\n');
        assert!(preview(&short).is_err());
        // A path that is never painted, or a restore without a save.
        assert!(preview(&page(|c| c.rect(0.0, 0.0, 1.0, 1.0))).is_err());
        assert!(preview(&page(|c| c.restore())).is_err());
    }

    #[test]
    fn literal_strings_are_read_back_exactly() {
        assert_eq!(unescape(r"a\(b\)\\c").unwrap(), r"a(b)\c");
        assert_eq!(unescape(r"caf\351").unwrap(), "café");
        assert!(unescape("unbalanced (").is_none());
        assert!(unescape(r"\x").is_none());
    }

    #[test]
    fn a_see_through_box_shows_so_and_what_follows_is_solid() {
        let mut c = crate::print::pdf::Canvas::default();
        c.save();
        c.see_through();
        c.rect(1.0, 1.0, 5.0, 5.0);
        c.fill_nonzero(false);
        c.restore();
        c.rect(9.0, 9.0, 5.0, 5.0);
        c.fill_nonzero(false);
        let pdf = crate::print::pdf::document(100.0, 100.0, &c);
        assert!(String::from_utf8_lossy(&pdf).contains("/See << /Type /ExtGState /ca 0.65 >>"));
        let svg = preview(&pdf).unwrap().svg;
        assert_eq!(svg.matches(r#"fill-opacity="0.65""#).count(), 1);
    }
}
