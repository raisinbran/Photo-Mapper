//! What a person can add to every page, each optional: how many photos it shows, the dates they
//! were taken, a print date, a last revised date, notes on the map, a caption under it and up to
//! three logos. The window sends [`PageItems`]; the composer draws [`Items`].

use super::logo::MAX_LOGOS;
use super::pdf::{text_width, wrap};
use super::Jpeg;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Longest notes box, in characters.
pub const MAX_NOTES_CHARS: usize = 500;
/// Most lines the notes take on a page; longer ones are refused, never cut.
const MAX_NOTES_LINES: usize = 12;
/// Longest caption under the map, in characters.
pub const MAX_CAPTION_CHARS: usize = 250;
/// The size of the notes and of the caption.
pub(super) const CAPTION_SIZE: f64 = 8.0;

/// A calendar day, checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

impl Day {
    fn new(year: u16, month: u8, day: u8) -> Option<Day> {
        let leap =
            (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28 + u8::from(leap),
            _ => return None,
        };
        (year > 0 && day >= 1 && day <= days).then_some(Day { year, month, day })
    }

    /// "2026-12-25" from a date field, or the start of a photo's "2026:12:25 10:00:00".
    pub fn parse(s: &str) -> Option<Day> {
        let b = s.as_bytes();
        if b.len() < 10 || !matches!(b[4], b'-' | b':') || b[4] != b[7] {
            return None;
        }
        let digits = |r: std::ops::Range<usize>| {
            let t = s.get(r)?;
            t.bytes().all(|c| c.is_ascii_digit()).then_some(t)
        };
        Day::new(
            digits(0..4)?.parse().ok()?,
            digits(5..7)?.parse().ok()?,
            digits(8..10)?.parse().ok()?,
        )
    }

    /// "Dec 25, 2026".
    pub fn label(self) -> String {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = MONTHS[usize::from(self.month) - 1];
        format!("{month} {}, {}", self.day, self.year)
    }
}

/// Where the notes box sits on the map. The bottom right is the credit's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
}

/// Which bottom corner of the sheet the logo takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Left,
    Right,
}

/// The window's ask for one of the kept logos. `version` only marks a new choice of file, so the
/// preview is made again; the app prints the logo it holds.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogoRef {
    pub slot: usize,
    pub side: Side,
    pub version: u64,
}

/// The most height a logo takes; it is shorter where the page has less room under the map.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogoSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl LogoSize {
    /// In points: a quarter inch, a third and a little under half.
    pub(super) fn height(self) -> f64 {
        match self {
            LogoSize::Small => 18.0,
            LogoSize::Medium => 24.0,
            LogoSize::Large => 32.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Notes {
    pub text: String,
    pub corner: Corner,
}

/// Where a detail stands: under the map, or above it beside the title.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Slot {
    #[default]
    Left,
    Centre,
    Right,
    TopCentre,
    TopRight,
}

/// The place of each detail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Places {
    pub count: Slot,
    pub date_range: Slot,
    pub printed: Slot,
    pub revised: Slot,
}

/// What the window asks for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PageItems {
    pub count: bool,
    pub date_range: bool,
    /// Today, as the window reads it, or `None` to leave it off.
    pub printed: Option<String>,
    pub revised: Option<String>,
    /// The box of notes on the map.
    pub notes: Option<Notes>,
    /// The line or two under the map.
    pub caption: Option<String>,
    pub logos: Vec<LogoRef>,
    pub logo_size: LogoSize,
    pub places: Places,
    /// Whether each photo's picture stands by its dot.
    pub pictures: bool,
}

impl Default for PageItems {
    fn default() -> Self {
        PageItems {
            count: true,
            date_range: false,
            printed: None,
            revised: None,
            notes: None,
            caption: None,
            logos: Vec::new(),
            logo_size: LogoSize::default(),
            places: Places::default(),
            pictures: true,
        }
    }
}

/// What the composer draws besides the title and the map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Items {
    pub hide_count: bool,
    pub date_range: bool,
    pub printed: Option<Day>,
    pub revised: Option<Day>,
    pub notes: Option<Notes>,
    pub caption: Option<String>,
    /// The logos' pictures and corners, put here by the command that reads them from the folder.
    pub logos: Vec<(Side, Jpeg)>,
    pub logo_size: LogoSize,
    pub places: Places,
    /// The photos' pictures and names, put here by the command that reads them. Without it the
    /// page has plain dots.
    pub pictures: Option<Arc<HashMap<i64, super::Picture>>>,
    /// The page that only shows where the sheets are, so its dots stay plain.
    pub plain_dots: bool,
    /// The day each photo was taken, for the photos that have one.
    pub days: Arc<HashMap<i64, Day>>,
}

impl Items {
    /// Checks what the window sent; `days` is read from the library.
    pub fn new(asked: &PageItems, days: HashMap<i64, Day>) -> Result<Items, String> {
        let day = |s: &Option<String>, what: &str| match s {
            None => Ok(None),
            Some(s) => (s.len() == 10)
                .then(|| Day::parse(s))
                .flatten()
                .map(Some)
                .ok_or_else(|| format!("The {what} date is not a date.")),
        };
        let notes = asked.notes.clone().filter(|n| !n.text.trim().is_empty());
        if notes
            .as_ref()
            .is_some_and(|n| n.text.chars().count() > MAX_NOTES_CHARS)
        {
            return Err(format!("The notes are over {MAX_NOTES_CHARS} characters."));
        }
        let caption = asked.caption.clone().filter(|c| !c.trim().is_empty());
        if caption
            .as_ref()
            .is_some_and(|c| c.chars().count() > MAX_CAPTION_CHARS)
        {
            return Err(format!(
                "The caption is over {MAX_CAPTION_CHARS} characters."
            ));
        }
        if asked.logos.len() > MAX_LOGOS {
            return Err(format!("A page takes at most {MAX_LOGOS} logos."));
        }
        Ok(Items {
            hide_count: !asked.count,
            date_range: asked.date_range,
            printed: day(&asked.printed, "print")?,
            revised: day(&asked.revised, "last revised")?,
            notes,
            caption,
            logos: Vec::new(),
            logo_size: asked.logo_size,
            places: asked.places,
            pictures: None,
            plain_dots: false,
            days: Arc::new(days),
        })
    }

    /// The details for the photos shown on a page, each with its place. The photo
    /// count, when on, comes first.
    pub(super) fn footer_parts(&self, shown: &[i64]) -> Vec<(Slot, String)> {
        let mut parts = Vec::new();
        if !self.hide_count {
            let noun = if shown.len() == 1 { "photo" } else { "photos" };
            parts.push((self.places.count, format!("{} {noun}", shown.len())));
        }
        if self.date_range {
            let days = shown.iter().filter_map(|id| self.days.get(id));
            if let (Some(a), Some(b)) = (days.clone().min(), days.max()) {
                let text = if a == b {
                    format!("Photos taken {}", a.label())
                } else {
                    format!("Photos taken {} to {}", a.label(), b.label())
                };
                parts.push((self.places.date_range, text));
            }
        }
        if let Some(d) = self.printed {
            parts.push((self.places.printed, format!("Printed {}", d.label())));
        }
        if let Some(d) = self.revised {
            parts.push((self.places.revised, format!("Last revised {}", d.label())));
        }
        parts
    }

    /// The notes' lines within `width` points, keeping the person's own line breaks, or `None`
    /// when they do not fit.
    pub(super) fn notes_lines(&self, width: f64) -> Option<Option<Vec<String>>> {
        let Some(notes) = &self.notes else {
            return Some(None);
        };
        let lines = lines_of(&notes.text, width)?;
        (lines.len() <= MAX_NOTES_LINES).then_some(Some(lines))
    }
}

/// `text` wrapped to `width` at the caption's size, keeping its line breaks, or `None` when a
/// word is wider than that.
pub(super) fn lines_of(text: &str, width: f64) -> Option<Vec<String>> {
    let mut lines = Vec::new();
    for paragraph in text.trim().lines() {
        if paragraph.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        lines.extend(wrap(paragraph, CAPTION_SIZE, width)?);
    }
    debug_assert!(lines.iter().all(|l| text_width(l, CAPTION_SIZE) <= width));
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(parts: Vec<(Slot, String)>) -> Vec<String> {
        parts.into_iter().map(|p| p.1).collect()
    }

    #[test]
    fn days_are_checked_and_written_out() {
        assert_eq!(Day::parse("2026-12-25").unwrap().label(), "Dec 25, 2026");
        assert_eq!(
            Day::parse("2024:02:29 14:30:05").unwrap().label(),
            "Feb 29, 2024"
        );
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "2026-12:25",
            "0000:00:00",
            "é026-12-25",
        ] {
            assert_eq!(Day::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_footer_holds_only_what_was_asked_for_about_the_photos_shown() {
        let days = [(1, "2026-06-09"), (2, "2026-06-03"), (3, "2026-01-01")]
            .map(|(id, d)| (id, Day::parse(d).unwrap()));
        let mut asked = PageItems {
            date_range: true,
            printed: Some("2026-12-25".into()),
            revised: Some("2026-12-20".into()),
            ..PageItems::default()
        };
        let items = Items::new(&asked, days.into()).unwrap();
        assert_eq!(
            texts(items.footer_parts(&[1, 2, 4])),
            [
                "3 photos",
                "Photos taken Jun 3, 2026 to Jun 9, 2026",
                "Printed Dec 25, 2026",
                "Last revised Dec 20, 2026"
            ]
        );
        asked.count = false;
        asked.printed = None;
        asked.revised = None;
        let items = Items::new(&asked, days.into()).unwrap();
        assert_eq!(
            texts(items.footer_parts(&[1])),
            ["Photos taken Jun 9, 2026"]
        );
        assert!(items.footer_parts(&[4]).is_empty());
        asked.printed = Some("today".into());
        assert!(Items::new(&asked, HashMap::new()).is_err());
    }

    #[test]
    fn notes_keep_their_lines_and_are_never_cut() {
        let notes = |text: &str| Items {
            notes: Some(Notes {
                text: text.into(),
                corner: Corner::TopLeft,
            }),
            ..Items::default()
        };
        assert_eq!(
            notes("North lot\n\nPhase 2").notes_lines(200.0),
            Some(Some(vec!["North lot".into(), "".into(), "Phase 2".into()]))
        );
        assert_eq!(notes(&"word ".repeat(99)).notes_lines(40.0), None);
        assert_eq!(Items::default().notes_lines(40.0), Some(None));
    }

    #[test]
    fn a_caption_and_the_logos_have_their_limits() {
        let mut asked = PageItems {
            caption: Some("x".repeat(MAX_CAPTION_CHARS)),
            ..PageItems::default()
        };
        assert!(Items::new(&asked, HashMap::new()).is_ok());
        asked.caption = Some("x".repeat(MAX_CAPTION_CHARS + 1));
        assert!(Items::new(&asked, HashMap::new()).is_err());
        asked.caption = None;
        asked.logos = vec![
            LogoRef {
                slot: 0,
                side: Side::Left,
                version: 0
            };
            MAX_LOGOS + 1
        ];
        assert!(Items::new(&asked, HashMap::new()).is_err());
    }
}
