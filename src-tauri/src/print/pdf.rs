//! A minimal PDF 1.4 writer: vector paths, Helvetica text and JPEG images, nothing else. It
//! embeds no fonts, files, scripts, links or metadata, and its output depends only on its input.

/// A baseline JPEG in RGB, placed on a page as an image (the map imagery under a printed map).
#[derive(Debug, Clone, PartialEq)]
pub struct Jpeg {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Jpeg {
    /// The picture as a page holds it, or `None` when the bytes are not a colour JPEG.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Jpeg> {
        let decoder =
            image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(bytes.as_slice())).ok()?;
        if image::ImageDecoder::color_type(&decoder) != image::ColorType::Rgb8 {
            return None;
        }
        let (width, height) = image::ImageDecoder::dimensions(&decoder);
        Some(Jpeg {
            bytes,
            width,
            height,
        })
    }
}

/// Builds one page's content stream in PDF points (72 per inch, origin at the bottom left).
#[derive(Default, Clone)]
pub(crate) struct Canvas {
    ops: String,
    /// The page's images, named `/Im0`, `/Im1`... in this order.
    images: Vec<Jpeg>,
}

#[cfg(test)]
pub(crate) fn num_for_test(v: f64) -> String {
    num(v)
}

/// Formats a coordinate or width with at most two decimals and no negative zero.
fn num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        return "0".into();
    }
    let s = format!("{r:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// How solid a see-through fill is: a little clearer than the on-screen credit's 75% (owner
/// rule, 2026-12-25).
pub(crate) const SEE_THROUGH_ALPHA: f64 = 0.65;
pub(crate) const SEE_THROUGH_OP: &str = "/See gs";

impl Canvas {
    /// Size of the content stream so far, in bytes.
    pub(crate) fn byte_len(&self) -> usize {
        self.ops.len() + self.images.iter().map(|i| i.bytes.len()).sum::<usize>()
    }
    /// Draws `image` as `size` (width, height) points centred on `centre`, turned `degrees`
    /// counterclockwise.
    pub(crate) fn image_turned(
        &mut self,
        image: Jpeg,
        centre: [f64; 2],
        [w, h]: [f64; 2],
        degrees: f64,
    ) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (a, b, c, d) = (w * cos, w * sin, -h * sin, h * cos);
        self.place(
            image,
            [
                a,
                b,
                c,
                d,
                centre[0] - (a + c) / 2.0,
                centre[1] - (b + d) / 2.0,
            ],
        );
    }
    /// Draws `image` stretched over the box at `x`, `y` (bottom left), `w` by `h` points.
    pub(crate) fn image(&mut self, image: Jpeg, x: f64, y: f64, w: f64, h: f64) {
        self.place(image, [w, 0.0, 0.0, h, x, y]);
    }
    /// Draws `image` with its unit square taken to the page by `matrix`.
    fn place(&mut self, image: Jpeg, matrix: [f64; 6]) {
        let name = self.images.len();
        self.images.push(image);
        self.save();
        self.op(&format!("{} cm", matrix.map(num).join(" ")));
        self.op(&format!("/Im{name} Do"));
        self.restore();
    }
    #[cfg(test)]
    pub(crate) fn op_for_test(&mut self, s: &str) {
        self.op(s);
    }
    fn op(&mut self, s: &str) {
        self.ops.push_str(s);
        self.ops.push('\n');
    }
    pub(crate) fn save(&mut self) {
        self.op("q");
    }
    pub(crate) fn restore(&mut self) {
        self.op("Q");
    }
    pub(crate) fn stroke_rgb(&mut self, c: [u8; 3]) {
        let [r, g, b] = c.map(|v| num(f64::from(v) / 255.0));
        self.op(&format!("{r} {g} {b} RG"));
    }
    pub(crate) fn fill_rgb(&mut self, c: [u8; 3]) {
        let [r, g, b] = c.map(|v| num(f64::from(v) / 255.0));
        self.op(&format!("{r} {g} {b} rg"));
    }
    /// Fills after this let what is under them show through, until the state is restored.
    pub(crate) fn see_through(&mut self) {
        self.op(SEE_THROUGH_OP);
    }
    pub(crate) fn line_width(&mut self, w: f64) {
        self.op(&format!("{} w", num(w)));
    }
    /// Starts a new subpath; `close` joins its last point to its first.
    pub(crate) fn subpath(&mut self, pts: &[[f64; 2]], close: bool) {
        for (i, p) in pts.iter().enumerate() {
            let verb = if i == 0 { "m" } else { "l" };
            self.op(&format!("{} {} {verb}", num(p[0]), num(p[1])));
        }
        if close {
            self.op("h");
        }
    }
    pub(crate) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.op(&format!("{} {} {} {} re", num(x), num(y), num(w), num(h)));
    }
    /// A rectangle with its corners rounded to radius `r`.
    pub(crate) fn rounded(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        // How far a curve's handles stop short of the corner.
        let i = r * (1.0 - 0.552_284_75);
        let (right, top) = (x + w, y + h);
        self.subpath(&[[x + r, y], [right - r, y]], false);
        for (curve, line) in [
            (
                [[right - i, y], [right, y + i], [right, y + r]],
                [right, top - r],
            ),
            (
                [[right, top - i], [right - i, top], [right - r, top]],
                [x + r, top],
            ),
            ([[x + i, top], [x, top - i], [x, top - r]], [x, y + r]),
        ] {
            self.curve(curve);
            self.op(&format!("{} {} l", num(line[0]), num(line[1])));
        }
        self.curve([[x, y + i], [x + i, y], [x + r, y]]);
        self.op("h");
    }
    /// A Bézier arc from here: two handles and the end.
    fn curve(&mut self, [a, b, end]: [[f64; 2]; 3]) {
        let n = [a[0], a[1], b[0], b[1], end[0], end[1]].map(num);
        self.op(&format!("{} c", n.join(" ")));
    }
    /// A circle as four Bézier arcs.
    pub(crate) fn circle(&mut self, c: [f64; 2], r: f64) {
        let k = r * 0.552_284_75;
        let [x, y] = c;
        self.op(&format!("{} {} m", num(x + r), num(y)));
        for (p1, p2, p3) in [
            ([x + r, y + k], [x + k, y + r], [x, y + r]),
            ([x - k, y + r], [x - r, y + k], [x - r, y]),
            ([x - r, y - k], [x - k, y - r], [x, y - r]),
            ([x + k, y - r], [x + r, y - k], [x + r, y]),
        ] {
            self.op(&format!(
                "{} {} {} {} {} {} c",
                num(p1[0]),
                num(p1[1]),
                num(p2[0]),
                num(p2[1]),
                num(p3[0]),
                num(p3[1])
            ));
        }
        self.op("h");
    }
    pub(crate) fn stroke(&mut self) {
        self.op("S");
    }
    /// Fills with the even-odd rule, so holes in a filled area stay empty.
    pub(crate) fn fill_even_odd(&mut self) {
        self.op("f*");
    }
    /// Fills with the nonzero rule, so shapes that overlap stay filled, optionally stroking too.
    pub(crate) fn fill_nonzero(&mut self, and_stroke: bool) {
        self.op(if and_stroke { "B" } else { "f" });
    }
    /// Clips everything after this to the current path.
    pub(crate) fn clip(&mut self) {
        self.op("W n");
    }
    /// The letters' outlines alone, in the stroke colour and line width, with rounded joins.
    pub(crate) fn text_outline(&mut self, x: f64, y: f64, size: f64, s: &str) {
        self.op("q");
        self.op("1 j");
        self.op(&format!(
            "BT /F1 {} Tf 1 Tr {} {} Td ({}) Tj 0 Tr ET",
            num(size),
            num(x),
            num(y),
            escape(s)
        ));
        self.op("Q");
    }
    pub(crate) fn text(&mut self, x: f64, y: f64, size: f64, s: &str) {
        self.op(&format!(
            "BT /F1 {} Tf {} {} Td ({}) Tj ET",
            num(size),
            num(x),
            num(y),
            escape(s)
        ));
    }
}

/// Text as WinAnsi bytes. Latin-1 letters keep their code; anything else becomes '?', because the
/// standard Helvetica font has no other glyphs.
fn win_ansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match u32::from(c) {
            0x20..=0x7e | 0xa0..=0xff => u8::try_from(u32::from(c)).unwrap_or(b'?'),
            _ => b'?',
        })
        .collect()
}

/// A PDF literal string body: WinAnsi bytes, with the delimiters and anything outside printable
/// ASCII written as octal escapes so the file stays plain ASCII.
fn escape(s: &str) -> String {
    let mut out = String::new();
    for b in win_ansi(s) {
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(char::from(b));
            }
            0x20..=0x7e => out.push(char::from(b)),
            _ => out.push_str(&format!("\\{b:03o}")),
        }
    }
    out
}

/// Helvetica advance widths (thousandths of an em) for printable ASCII, from its standard metrics.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // ' '../
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, // 0..?
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, // @..O
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, // P.._
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, // `..o
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, // p..~
];

/// Width of `s` in points at `size`. Characters outside ASCII count as a full em, wider than any
/// Helvetica Latin-1 glyph, so a measured line never overflows the space it was given.
pub(crate) fn text_width(s: &str, size: f64) -> f64 {
    let units: u32 = win_ansi(s)
        .iter()
        .map(|&b| match b {
            0x20..=0x7e => u32::from(HELVETICA[usize::from(b - 0x20)]),
            _ => 1000,
        })
        .sum();
    f64::from(units) * size / 1000.0
}

/// `s` cut with "..." so it fits `max` points at `size`.
pub(crate) fn fit_text(s: &str, size: f64, max: f64) -> String {
    if text_width(s, size) <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().collect();
    while !out.is_empty() && text_width(&format!("{out}..."), size) > max {
        out.pop();
    }
    format!("{}...", out.trim_end())
}

/// True when every character of `s` prints as itself in the standard Helvetica font.
pub(crate) fn encodable(s: &str) -> bool {
    s.chars()
        .all(|c| matches!(u32::from(c), 0x20..=0x7e | 0xa0..=0xff))
}

/// `s` broken at spaces into lines no wider than `max` points at `size`, or `None` when a single
/// word is wider than that. Nothing is dropped: the lines joined by spaces give back the words.
pub(crate) fn wrap(s: &str, size: f64, max: f64) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        if text_width(word, size) > max {
            return None;
        }
        match lines.last_mut() {
            Some(line) if text_width(&format!("{line} {word}"), size) <= max => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    Some(lines)
}

/// The finished one-page file.
#[cfg(test)]
pub(crate) fn document(width: f64, height: f64, canvas: &Canvas) -> Vec<u8> {
    document_pages(&[((width, height), canvas.clone())])
}

/// The finished file: catalog, page tree, the Helvetica resource, then each page followed by its
/// content and its images, in order. Pages keep their own sizes.
pub(crate) fn document_pages(pages: &[((f64, f64), Canvas)]) -> Vec<u8> {
    // Objects: 1 catalog, 2 page tree, 3 font, then for each page the page, its content and its
    // images. Page ids are worked out first, for the page tree.
    let mut page_ids = Vec::with_capacity(pages.len());
    let mut next = 4;
    for (_, canvas) in pages {
        page_ids.push(next);
        next += 2 + canvas.images.len();
    }
    let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];
    for (((width, height), canvas), id) in pages.iter().zip(&page_ids) {
        let content = canvas.ops.as_bytes();
        let xobjects: Vec<String> = (0..canvas.images.len())
            .map(|i| format!("/Im{i} {} 0 R", id + 2 + i))
            .collect();
        let xobjects = if xobjects.is_empty() {
            String::new()
        } else {
            format!(" /XObject << {} >>", xobjects.join(" "))
        };
        let states = if canvas.ops.lines().any(|l| l == SEE_THROUGH_OP) {
            format!(" /ExtGState << /See << /Type /ExtGState /ca {SEE_THROUGH_ALPHA} >> >>")
        } else {
            String::new()
        };
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
                 /Resources << /Font << /F1 3 0 R >>{xobjects}{states} >> /Contents {} 0 R >>",
                num(*width),
                num(*height),
                id + 1
            )
            .into_bytes(),
        );
        objects.push(
            [
                format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(),
                content,
                b"endstream",
            ]
            .concat(),
        );
        for image in &canvas.images {
            objects.push(
                [
                    format!(
                        "<< /Type /XObject /Subtype /Image /Width {} /Height {} \
                         /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode \
                         /Length {} >>\nstream\n",
                        image.width,
                        image.height,
                        image.bytes.len()
                    )
                    .as_bytes(),
                    &image.bytes,
                    b"\nendstream",
                ]
                .concat(),
            );
        }
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_two_decimals_and_no_negative_zero() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(1.256), "1.26");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(-2.5), "-2.5");
    }

    #[test]
    fn text_is_escaped_and_limited_to_win_ansi() {
        assert_eq!(escape(r"a(b)\c"), r"a\(b\)\\c");
        assert_eq!(escape("Café"), r"Caf\351");
        assert_eq!(escape("東京 ✓"), "?? ?");
    }

    #[test]
    fn widths_follow_helvetica_and_long_text_is_cut() {
        assert_eq!(text_width("Hi", 10.0), (722.0 + 222.0) * 10.0 / 1000.0);
        let cut = fit_text("A long drawing title that will not fit", 12.0, 100.0);
        assert!(cut.ends_with("..."));
        assert!(text_width(&cut, 12.0) <= 100.0);
        assert_eq!(fit_text("Short", 12.0, 100.0), "Short");
    }

    #[test]
    fn wrapping_keeps_every_word_and_fits_the_width() {
        let s = "Map data from a synthetic survey, licensed for this test only";
        let lines = wrap(s, 7.0, 80.0).unwrap();
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| text_width(l, 7.0) <= 80.0));
        assert_eq!(lines.join(" "), s);
        assert_eq!(wrap("Unbreakablewordthatistoowide", 7.0, 20.0), None);
        assert!(encodable("© Café"));
        assert!(!encodable("東京"));
        assert!(!encodable("a\tb"));
    }

    #[test]
    fn the_cross_reference_table_points_at_each_object() {
        let mut c = Canvas::default();
        c.text(10.0, 10.0, 12.0, "Hello");
        let pdf = document(612.0, 792.0, &c);
        // One character per byte, so offsets into the text are offsets into the file.
        let text: String = pdf
            .iter()
            .map(|&b| if b.is_ascii() { char::from(b) } else { '?' })
            .collect();
        let start: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(text[start..].starts_with("xref\n0 6\n"));
        let entries: Vec<usize> = text[start..]
            .lines()
            .skip(3)
            .take(5)
            .map(|l| l[..10].parse().unwrap())
            .collect();
        for (i, at) in entries.iter().enumerate() {
            assert!(text[*at..].starts_with(&format!("{} 0 obj\n", i + 1)));
        }
        assert!(text.contains("/MediaBox [0 0 612 792]"));
        assert!(!text.contains("/Info"));
        assert!(pdf[pdf.len() - 6..].starts_with(b"%%EOF"));
    }

    #[test]
    fn several_pages_share_the_font_and_keep_their_own_sizes() {
        let mut a = Canvas::default();
        a.text(1.0, 1.0, 10.0, "A");
        let mut b = Canvas::default();
        b.text(1.0, 1.0, 10.0, "B");
        let pdf = document_pages(&[((612.0, 792.0), a), ((842.0, 595.0), b)]);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Kids [4 0 R 6 0 R] /Count 2"));
        assert_eq!(text.matches("/BaseFont /Helvetica").count(), 1);
        assert!(text.find("[0 0 612 792]").unwrap() < text.find("[0 0 842 595]").unwrap());
        assert!(text.contains("xref\n0 8\n"));
    }

    #[test]
    fn images_follow_their_page_and_are_named_in_its_resources() {
        let jpeg = |b: u8| Jpeg {
            bytes: vec![0xff, 0xd8, b, 0xff, 0xd9],
            width: 3,
            height: 2,
        };
        let mut a = Canvas::default();
        a.image(jpeg(1), 10.0, 20.0, 300.0, 200.0);
        a.image(jpeg(2), 0.0, 0.0, 1.0, 1.0);
        let mut b = Canvas::default();
        b.text(1.0, 1.0, 10.0, "B");
        assert_eq!(a.byte_len(), a.ops.len() + 10);
        let pdf = document_pages(&[((612.0, 792.0), a), ((612.0, 792.0), b)]);
        let text = String::from_utf8_lossy(&pdf);
        // Page 4, content 5, images 6 and 7, then page 8 and its content 9.
        assert!(text.contains("/Kids [4 0 R 8 0 R] /Count 2"));
        assert!(text.contains("/XObject << /Im0 6 0 R /Im1 7 0 R >>"));
        assert!(text.contains("q\n300 0 0 200 10 20 cm\n/Im0 Do\nQ\n"));
        assert!(text.contains(
            "6 0 obj\n<< /Type /XObject /Subtype /Image /Width 3 /Height 2 /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Filter /DCTDecode /Length 5 >>\nstream\n"
        ));
        assert!(text.contains("/Contents 9 0 R"));
        assert_eq!(text.matches("/XObject <<").count(), 1);
        assert!(text.contains("xref\n0 10\n"));
    }
}
