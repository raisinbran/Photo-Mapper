//! Paper sizes: the standard construction and engineering series used in North America and
//! worldwide, and a custom size. Sizes are portrait; orientation turns them.
//! `src/lib/paper.ts` holds the same table for the window, and its test reads this file.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

/// The smallest and largest side of a custom size, in inches. 200 in (14,400 pt) is the largest
/// page a PDF viewer is asked to handle.
pub const CUSTOM_MIN_IN: f64 = 4.0;
pub const CUSTOM_MAX_IN: f64 = 200.0;

/// A size the person typed, kept in their unit to the hundredth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomSize {
    width: u32,
    height: u32,
    mm: bool,
}

impl CustomSize {
    fn points(self, hundredths: u32) -> f64 {
        let v = f64::from(hundredths) / 100.0;
        if self.mm {
            v * 72.0 / 25.4
        } else {
            v * 72.0
        }
    }

    /// Reads "24x36in" or "600x900mm".
    fn parse(s: &str) -> Option<CustomSize> {
        let (sides, mm) = match s.strip_suffix("mm") {
            Some(rest) => (rest, true),
            None => (s.strip_suffix("in")?, false),
        };
        let (w, h) = sides.split_once('x')?;
        let per_inch = if mm { 25.4 } else { 1.0 };
        let side = |t: &str| {
            let digits = t.len() <= 8 && t.chars().all(|c| c.is_ascii_digit() || c == '.');
            let v: f64 = digits.then(|| t.parse().ok()).flatten()?;
            let inches = v / per_inch;
            (CUSTOM_MIN_IN - 1e-9..=CUSTOM_MAX_IN + 1e-9)
                .contains(&inches)
                .then(|| (v * 100.0).round() as u32)
        };
        Some(CustomSize {
            width: side(w)?,
            height: side(h)?,
            mm,
        })
    }

    fn name(self) -> String {
        let side = |v: u32| {
            let s = format!("{:.2}", f64::from(v) / 100.0);
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        let unit = if self.mm { "mm" } else { "in" };
        format!("custom:{}x{}{unit}", side(self.width), side(self.height))
    }
}

macro_rules! papers {
    ($($variant:ident $name:literal $unit:ident $w:literal $h:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Paper {
            $($variant,)*
            Custom(CustomSize),
        }

        impl Paper {
            /// Every standard size.
            pub const STANDARD: &'static [Paper] = &[$(Paper::$variant),*];

            /// The name stored in the library and sent by the window.
            pub fn name(self) -> String {
                match self {
                    $(Paper::$variant => $name.into(),)*
                    Paper::Custom(c) => c.name(),
                }
            }

            /// Whether the size is given in millimetres, so its map window is in whole ones.
            pub fn metric(self) -> bool {
                match self {
                    $(Paper::$variant => stringify!($unit) != "inch",)*
                    Paper::Custom(c) => c.name().ends_with("mm"),
                }
            }

            /// Portrait width and height in points.
            pub fn size(self) -> (f64, f64) {
                match self {
                    $(Paper::$variant => ($unit($w), $unit($h)),)*
                    Paper::Custom(c) => {
                        let (w, h) = (c.points(c.width), c.points(c.height));
                        (w.min(h), w.max(h))
                    }
                }
            }
        }
    };
}

fn inch(v: f64) -> f64 {
    v * 72.0
}

fn mm(v: f64) -> f64 {
    v * 72.0 / 25.4
}

/// Points, for the ISO sizes the app has always drawn at two decimals.
fn pt(v: f64) -> f64 {
    v
}

papers! {
    Letter "letter" inch 8.5 11.0;
    Legal "legal" inch 8.5 14.0;
    Tabloid "tabloid" inch 11.0 17.0;
    AnsiC "ansi_c" inch 17.0 22.0;
    AnsiD "ansi_d" inch 22.0 34.0;
    AnsiE "ansi_e" inch 34.0 44.0;
    ArchA "arch_a" inch 9.0 12.0;
    ArchB "arch_b" inch 12.0 18.0;
    ArchC "arch_c" inch 18.0 24.0;
    ArchD "arch_d" inch 24.0 36.0;
    ArchE1 "arch_e1" inch 30.0 42.0;
    ArchE "arch_e" inch 36.0 48.0;
    A0 "a0" mm 841.0 1189.0;
    A1 "a1" mm 594.0 841.0;
    A2 "a2" mm 420.0 594.0;
    A3 "a3" pt 841.89 1190.55;
    A4 "a4" pt 595.28 841.89;
    A5 "a5" mm 148.0 210.0;
    IsoB0 "iso_b0" mm 1000.0 1414.0;
    IsoB1 "iso_b1" mm 707.0 1000.0;
    IsoB2 "iso_b2" mm 500.0 707.0;
    IsoB3 "iso_b3" mm 353.0 500.0;
    IsoB4 "iso_b4" mm 250.0 353.0;
    IsoB5 "iso_b5" mm 176.0 250.0;
    JisB0 "jis_b0" mm 1030.0 1456.0;
    JisB1 "jis_b1" mm 728.0 1030.0;
    JisB2 "jis_b2" mm 515.0 728.0;
    JisB3 "jis_b3" mm 364.0 515.0;
    JisB4 "jis_b4" mm 257.0 364.0;
    JisB5 "jis_b5" mm 182.0 257.0;
}

impl Paper {
    pub fn parse(s: &str) -> Option<Paper> {
        if let Some(size) = s.strip_prefix("custom:") {
            return CustomSize::parse(size).map(Paper::Custom);
        }
        Paper::STANDARD.iter().copied().find(|p| p.name() == s)
    }
}

impl Serialize for Paper {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.name())
    }
}

impl<'de> Deserialize<'de> for Paper {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        Paper::parse(&name).ok_or_else(|| de::Error::custom("not a paper size the app offers"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_standard_size_is_portrait_and_reads_back_from_its_name() {
        for &p in Paper::STANDARD {
            let (w, h) = p.size();
            assert!(w < h, "{p:?}");
            assert!(w >= inch(CUSTOM_MIN_IN) && h <= inch(CUSTOM_MAX_IN));
            assert_eq!(Paper::parse(&p.name()), Some(p));
        }
        assert_eq!(Paper::parse("poster"), None);
    }

    #[test]
    fn a_custom_size_keeps_its_unit_and_is_limited() {
        let p = Paper::parse("custom:36x24in").unwrap();
        assert_eq!(p.name(), "custom:36x24in");
        assert_eq!(p.size(), (inch(24.0), inch(36.0)));
        let p = Paper::parse("custom:600.5x900mm").unwrap();
        assert_eq!(p.name(), "custom:600.5x900mm");
        assert_eq!(p.size(), (mm(600.5), mm(900.0)));
        assert!(Paper::parse("custom:4x200in").is_some());
        for bad in [
            "custom:3.99x10in",
            "custom:10x201in",
            "custom:100x6000mm",
            "custom:-8x10in",
            "custom:1e2x10in",
            "custom:10x10",
            "custom:10in",
        ] {
            assert_eq!(Paper::parse(bad), None, "{bad}");
        }
    }
}
