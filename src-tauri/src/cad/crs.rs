//! Known coordinate systems for drawings, projected to longitude and latitude with the pure-Rust
//! `proj4rs`. The catalog is a short list, each entry carrying the area of use the EPSG registry
//! gives for its code (bounding box only, not the real outline). A point outside that box is
//! counted, which catches a wrong system or wrong units. A point inside it is NOT proof the system
//! is right: a UTM easting and northing is valid in every zone, so the same numbers land in a
//! different place per zone and all of them can sit inside their own box. The person must confirm
//! the placement against a place they know (a region or control point) before relying on it.
//! Datum-grid shifts are not available: where that matters the entry says so.

use proj4rs::proj::Proj;
use serde::{Deserialize, Serialize};

use super::register::Control;
use super::{Feature, Pt, Units};

const WGS84_LONLAT: &str = "+proj=longlat +datum=WGS84 +no_defs";
const HARN_NOTE: &str = "NAD83(HARN) is treated as identical to WGS84. The real difference from WGS84 and from plain NAD83 depends on the realization and epoch, roughly a metre or less in Florida, and no datum grid is applied.";
const NAD83_2011_NOTE: &str = "NAD83(2011) is treated as identical to WGS84. The real difference from WGS84 and from plain NAD83 depends on the realization and epoch, roughly a metre or less in Florida, and no datum grid is applied.";
const NAD83_NOTE: &str = "NAD83 is treated as identical to WGS84. The two differ by about one to two metres in North America, and no datum grid is applied.";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrsDef {
    pub code: String,
    pub name: String,
    #[serde(skip)]
    proj: String,
    /// The unit its coordinates are written in.
    pub unit: Units,
    /// `[west, south, east, north]` in degrees: the bounding box of the EPSG area of use.
    pub area: [f64; 4],
    pub datum_note: Option<&'static str>,
    /// The name without its datum, in words a person would say: "Florida East, US survey feet".
    pub plain: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrsError {
    /// The drawing's unit is unknown, so its numbers cannot be turned into the system's unit.
    UnknownUnits,
    /// The projection library could not convert a point.
    Projection,
}

impl CrsError {
    pub fn message(self) -> &'static str {
        match self {
            CrsError::UnknownUnits => {
                "Say whether the drawing is in metres, feet or US survey feet."
            }
            CrsError::Projection => "A point could not be converted with that coordinate system.",
        }
    }
}

/// EPSG area-of-use boxes for NAD83 / UTM zones 1N to 23N (EPSG:26901 to 26923), from the EPSG
/// registry (as shipped with PROJ 9.8.1): `[west, south, east, north]`.
const NAD83_UTM_AREAS: [[f64; 4]; 23] = [
    [-180.0, 47.88, -173.99, 63.21],
    [-174.0, 48.66, -167.99, 73.05],
    [-168.0, 49.52, -161.99, 74.29],
    [-162.0, 15.57, -155.99, 74.71],
    [-156.0, 15.56, -149.99, 74.71],
    [-150.0, 54.05, -143.99, 74.13],
    [-144.0, 52.05, -137.99, 73.59],
    [-138.0, 48.06, -132.0, 79.42],
    [-132.0, 35.38, -126.0, 80.93],
    [-126.0, 30.54, -119.99, 81.8],
    [-120.0, 30.88, -114.0, 83.5],
    [-114.0, 31.33, -108.0, 84.0],
    [-108.0, 28.98, -102.0, 84.0],
    [-102.0, 25.83, -96.0, 84.0],
    [-96.0, 25.61, -90.0, 84.0],
    [-90.0, 23.97, -84.0, 84.0],
    [-84.0, 23.81, -78.0, 84.0],
    [-78.0, 28.28, -72.0, 84.0],
    [-72.0, 14.92, -66.0, 84.0],
    [-66.0, 15.63, -60.0, 84.0],
    [-60.0, 38.56, -54.0, 84.0],
    [-54.0, 39.5, -47.99, 57.65],
    [-48.0, 39.85, -42.0, 54.47],
];

fn utm(code: u32, zone: u32, north: bool, nad83: bool) -> CrsDef {
    let west = -180.0 + 6.0 * (zone as f64 - 1.0);
    let hemisphere = if north { "N" } else { "S" };
    let datum = if nad83 { "NAD83" } else { "WGS 84" };
    CrsDef {
        code: format!("EPSG:{code}"),
        name: format!("{datum} / UTM zone {zone}{hemisphere}"),
        proj: format!(
            "+proj=utm +zone={zone}{} +datum={} +units=m +no_defs",
            if north { "" } else { " +south" },
            if nad83 { "NAD83" } else { "WGS84" }
        ),
        unit: Units::Meters,
        area: if nad83 {
            NAD83_UTM_AREAS[zone as usize - 1]
        } else {
            [
                west,
                if north { 0.0 } else { -80.0 },
                west + 6.0,
                if north { 84.0 } else { 0.0 },
            ]
        },
        datum_note: nad83.then_some(NAD83_NOTE),
        plain: String::new(),
    }
}

/// Florida State Plane zones. East and West are transverse Mercator, North is Lambert conic. The
/// three NAD83 realizations share one projection: this app applies no datum shift between them,
/// and says so in `datum_note`.
fn florida(v: &mut Vec<CrsDef>) {
    // (zone, projection, area-of-use box from the EPSG registry)
    let zones: [(&str, &str, [f64; 4]); 3] = [
        (
            "East",
            "+proj=tmerc +lat_0=24.3333333333333 +lon_0=-81 +k=0.999941177",
            [-82.33, 24.41, -79.97, 30.83],
        ),
        (
            "West",
            "+proj=tmerc +lat_0=24.3333333333333 +lon_0=-82 +k=0.999941177",
            [-83.34, 26.27, -81.13, 29.6],
        ),
        (
            "North",
            "+proj=lcc +lat_0=29 +lon_0=-84.5 +lat_1=30.75 +lat_2=29.5833333333333",
            [-87.63, 29.21, -82.04, 31.01],
        ),
    ];
    // (datum label, [east, west, north] metre codes, [east, west, north] US survey foot codes)
    let datums: [(&str, [u32; 3], [u32; 3], &'static str); 3] = [
        (
            "NAD83",
            [26958, 26959, 26960],
            [2236, 2237, 2238],
            NAD83_NOTE,
        ),
        (
            "NAD83(HARN)",
            [2777, 2778, 2779],
            [2881, 2882, 2883],
            HARN_NOTE,
        ),
        (
            "NAD83(2011)",
            [6437, 6442, 6440],
            [6438, 6443, 6441],
            NAD83_2011_NOTE,
        ),
    ];
    for (i, (zone, proj, area)) in zones.iter().enumerate() {
        // False easting is metres in the projection string: 200000 m (East, West) or 600000 m
        // (North). The US survey foot ones are 200000.0001016 m, which is 656166.667 US ft.
        let x0 = if *zone == "North" { "600000" } else { "200000" };
        for (datum, metres, feet, note) in datums {
            for (code, ft) in [(metres[i], false), (feet[i], true)] {
                let x0 = if ft && *zone != "North" {
                    "200000.0001016"
                } else {
                    x0
                };
                v.push(CrsDef {
                    code: format!("EPSG:{code}"),
                    name: format!(
                        "{datum} / Florida {zone} ({})",
                        if ft { "US survey feet" } else { "metres" }
                    ),
                    proj: format!(
                        "{proj} +x_0={x0} +y_0=0 +datum=NAD83 +units={} +no_defs",
                        if ft { "us-ft" } else { "m" }
                    ),
                    unit: if ft {
                        Units::UsSurveyFeet
                    } else {
                        Units::Meters
                    },
                    area: *area,
                    datum_note: Some(note),
                    plain: String::new(),
                });
            }
        }
    }
}

/// A projection string with the ellipsoid words of NAD83, GRS80 and WGS84 made alike: the app
/// treats those as one (they differ by 0.1 mm in flattening). Any other ellipsoid or a Helmert
/// shift stays in the comparison, so a catalog addition can never be equated with a different
/// transformation by accident.
fn grid_of(proj: &str) -> Vec<&str> {
    proj.split_whitespace()
        .map(|t| match t {
            "+datum=NAD83" | "+datum=WGS84" | "+ellps=GRS80" | "+ellps=WGS84" => "+ellps=GRS80",
            t => t,
        })
        .collect()
}

impl CrsDef {
    /// True when both use the same projection, unit and transformation to WGS84, so they put a
    /// point in the same place here.
    pub fn same_grid(&self, other: &CrsDef) -> bool {
        self.unit == other.unit && grid_of(&self.proj) == grid_of(&other.proj)
    }
}

/// Every system in the catalog.
pub fn all() -> Vec<CrsDef> {
    catalog().to_vec()
}

/// The systems written out in this file, before the generated ones are added.
fn hand_made() -> Vec<CrsDef> {
    let mut v = Vec::new();
    for zone in 1..=60 {
        v.push(utm(32600 + zone, zone, true, false));
    }
    for zone in 1..=60 {
        v.push(utm(32700 + zone, zone, false, false));
    }
    for zone in 1..=23 {
        v.push(utm(26900 + zone, zone, true, true));
    }
    v.push(CrsDef {
        code: "EPSG:2227".into(),
        name: "NAD83 / California zone 3 (US survey feet)".into(),
        proj: "+proj=lcc +lat_0=36.5 +lon_0=-120.5 +lat_1=38.4333333333333 +lat_2=37.0666666666667 +x_0=2000000.0001016 +y_0=500000.0001016 +datum=NAD83 +units=us-ft +no_defs".into(),
        unit: Units::UsSurveyFeet,
        area: [-123.02, 36.73, -117.83, 38.71],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:2226".into(),
        name: "NAD83 / California zone 2 (US survey feet)".into(),
        proj: "+proj=lcc +lat_0=37.6666666666667 +lon_0=-122 +lat_1=39.8333333333333 +lat_2=38.3333333333333 +x_0=2000000.0001016 +y_0=500000.0001016 +datum=NAD83 +units=us-ft +no_defs".into(),
        unit: Units::UsSurveyFeet,
        area: [-124.06, 38.02, -119.54, 40.16],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:26942".into(),
        name: "NAD83 / California zone 2 (metres)".into(),
        proj: "+proj=lcc +lat_0=37.6666666666667 +lon_0=-122 +lat_1=39.8333333333333 +lat_2=38.3333333333333 +x_0=2000000 +y_0=500000 +datum=NAD83 +units=m +no_defs".into(),
        unit: Units::Meters,
        area: [-124.06, 38.02, -119.54, 40.16],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:2228".into(),
        name: "NAD83 / California zone 4 (US survey feet)".into(),
        proj: "+proj=lcc +lat_0=35.3333333333333 +lon_0=-119 +lat_1=37.25 +lat_2=36 +x_0=2000000.0001016 +y_0=500000.0001016 +datum=NAD83 +units=us-ft +no_defs".into(),
        unit: Units::UsSurveyFeet,
        area: [-122.01, 35.78, -115.62, 37.58],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:26944".into(),
        name: "NAD83 / California zone 4 (metres)".into(),
        proj: "+proj=lcc +lat_0=35.3333333333333 +lon_0=-119 +lat_1=37.25 +lat_2=36 +x_0=2000000 +y_0=500000 +datum=NAD83 +units=m +no_defs".into(),
        unit: Units::Meters,
        area: [-122.01, 35.78, -115.62, 37.58],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:2229".into(),
        name: "NAD83 / California zone 5 (US survey feet)".into(),
        proj: "+proj=lcc +lat_0=33.5 +lon_0=-118 +lat_1=35.4666666666667 +lat_2=34.0333333333333 +x_0=2000000.0001016 +y_0=500000.0001016 +datum=NAD83 +units=us-ft +no_defs".into(),
        unit: Units::UsSurveyFeet,
        area: [-121.42, 32.76, -114.12, 35.81],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:26945".into(),
        name: "NAD83 / California zone 5 (metres)".into(),
        proj: "+proj=lcc +lat_0=33.5 +lon_0=-118 +lat_1=35.4666666666667 +lat_2=34.0333333333333 +x_0=2000000 +y_0=500000 +datum=NAD83 +units=m +no_defs".into(),
        unit: Units::Meters,
        area: [-121.42, 32.76, -114.12, 35.81],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:2230".into(),
        name: "NAD83 / California zone 6 (US survey feet)".into(),
        proj: "+proj=lcc +lat_0=32.1666666666667 +lon_0=-116.25 +lat_1=33.8833333333333 +lat_2=32.7833333333333 +x_0=2000000.0001016 +y_0=500000.0001016 +datum=NAD83 +units=us-ft +no_defs".into(),
        unit: Units::UsSurveyFeet,
        area: [-118.15, 32.53, -114.42, 34.08],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    v.push(CrsDef {
        code: "EPSG:26946".into(),
        name: "NAD83 / California zone 6 (metres)".into(),
        proj: "+proj=lcc +lat_0=32.1666666666667 +lon_0=-116.25 +lat_1=33.8833333333333 +lat_2=32.7833333333333 +x_0=2000000 +y_0=500000 +datum=NAD83 +units=m +no_defs".into(),
        unit: Units::Meters,
        area: [-118.15, 32.53, -114.42, 34.08],
        datum_note: Some(NAD83_NOTE),
        plain: String::new(),
    });
    florida(&mut v);
    v
}

const GENERIC_NOTE: &str = "Its datum is treated as identical to WGS84. The real difference depends on the datum realization and epoch and can be a metre or more, and no datum grid is applied.";
const HELMERT_NOTE: &str = "Its older datum is moved to WGS84 with one published Helmert shift, which can be several metres off. The accurate national grid shift is not available.";

/// One line of `crs_catalog.tsv`, made by `tools/gen_crs_catalog.py`.
struct Row<'a> {
    base: &'a str,
    unit: Units,
    area: [f64; 4],
    helmert: bool,
    /// `[easting, northing, longitude, latitude]` points from PROJ, read only by the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    checks: Vec<[f64; 4]>,
    proj: &'a str,
    /// Code, datum name, and the variant's own area when it differs from the line's.
    variants: Vec<(u32, &'a str, Option<[f64; 4]>)>,
}

fn parse_rows(text: &str) -> Vec<Row<'_>> {
    let nums = |s: &str| -> Vec<f64> { s.split(',').map(|v| v.parse().expect("number")).collect() };
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Row {
                base: f[0],
                unit: match f[1] {
                    "m" => Units::Meters,
                    "usft" => Units::UsSurveyFeet,
                    "ft" => Units::Feet,
                    other => panic!("unit {other}"),
                },
                area: [f[2], f[3], f[4], f[5]].map(|v| v.parse().expect("area")),
                helmert: f[6] == "helmert",
                checks: f[7]
                    .split(';')
                    .map(|p| {
                        let c = nums(p);
                        [c[0], c[1], c[2], c[3]]
                    })
                    .collect(),
                proj: f[8],
                variants: f[9]
                    .split(',')
                    .map(|v| {
                        let (head, area) = match v.split_once('@') {
                            Some((h, a)) => {
                                let a: Vec<f64> =
                                    a.split('/').map(|v| v.parse().expect("area")).collect();
                                (h, Some([a[0], a[1], a[2], a[3]]))
                            }
                            None => (v, None),
                        };
                        let (code, datum) = head.split_once(':').expect("code:datum");
                        (code.parse().expect("code"), datum, area)
                    })
                    .collect(),
            }
        })
        .collect()
}

fn data_systems() -> Vec<CrsDef> {
    let mut v = Vec::new();
    for row in parse_rows(include_str!("crs_catalog.tsv")) {
        let units = match row.unit {
            Units::UsSurveyFeet => "+units=us-ft",
            Units::Feet => "+units=ft",
            _ => "+units=m",
        };
        for (code, datum, area) in &row.variants {
            v.push(CrsDef {
                code: format!("EPSG:{code}"),
                name: format!("{datum} / {}", row.base),
                proj: format!("{} {units} +no_defs", row.proj),
                unit: row.unit,
                area: area.unwrap_or(row.area),
                datum_note: Some(if row.helmert {
                    HELMERT_NOTE
                } else {
                    GENERIC_NOTE
                }),
                plain: String::new(),
            });
        }
    }
    v
}

/// Every system in the catalog, built once.
pub fn catalog() -> &'static [CrsDef] {
    static CATALOG: std::sync::OnceLock<Vec<CrsDef>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut v = hand_made();
        v.extend(data_systems());
        for d in &mut v {
            d.plain = plain_of_unit(&d.name, d.unit);
        }
        v
    })
}

/// "NAD83 / Texas South Central (ftUS)" is "Texas South Central, US survey feet"; a name with no
/// unit in it is given its unit.
fn plain_of_unit(name: &str, unit: Units) -> String {
    let rest = name.split_once(" / ").map_or(name, |(_, r)| r);
    let (head, tail) = match rest.split_once(" (") {
        Some((h, t)) => (h, Some(t.trim_end_matches(')'))),
        None => (rest, None),
    };
    let words = match tail {
        Some("ftUS") => "US survey feet",
        Some("ft") => "feet",
        Some(t) if t.contains("feet") || t.contains("metres") => t,
        _ => match unit {
            Units::UsSurveyFeet => "US survey feet",
            Units::Feet => "feet",
            _ => "metres",
        },
    };
    format!("{head}, {words}")
}

/// Looks a system up by its code, such as `EPSG:32618`. The prefix is not case sensitive.
pub fn lookup(code: &str) -> Option<CrsDef> {
    let code = code.trim();
    let (prefix, number) = code.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("epsg") {
        return None;
    }
    catalog().iter().find(|d| d.code[5..] == *number).cloned()
}

/// Systems whose area overlaps `region` (`[west, south, east, north]`), for suggesting candidates.
/// A suggestion is not a confirmation; the person still compares and confirms.
pub fn candidates(region: [f64; 4]) -> Vec<CrsDef> {
    catalog()
        .iter()
        .filter(|d| {
            d.area[0] < region[2]
                && region[0] < d.area[2]
                && d.area[1] < region[3]
                && region[1] < d.area[3]
        })
        .cloned()
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Projected {
    /// `[longitude, latitude]`, one per input point.
    pub points: Vec<Pt>,
    /// How many of them fall outside the system's area. A projection returns numbers for any
    /// input, so the wrong zone gives a confident-looking answer; this count is the warning.
    pub outside_area: usize,
}

/// Converts drawing coordinates, written in `drawing_unit`, to longitude and latitude.
pub fn to_lonlat(def: &CrsDef, drawing_unit: Units, pts: &[Pt]) -> Result<Projected, CrsError> {
    let from = drawing_unit
        .meters_per_unit()
        .ok_or(CrsError::UnknownUnits)?;
    let to = def.unit.meters_per_unit().ok_or(CrsError::UnknownUnits)?;
    let factor = from / to;
    let src = Proj::from_proj_string(&def.proj).map_err(|_| CrsError::Projection)?;
    let dst = Proj::from_proj_string(WGS84_LONLAT).map_err(|_| CrsError::Projection)?;
    let mut work: Vec<(f64, f64)> = pts.iter().map(|p| (p[0] * factor, p[1] * factor)).collect();
    proj4rs::transform::transform(&src, &dst, work.as_mut_slice())
        .map_err(|_| CrsError::Projection)?;
    let mut outside = 0;
    let mut points = Vec::with_capacity(work.len());
    for (lon, lat) in work {
        let (lon, lat) = (lon.to_degrees(), lat.to_degrees());
        if !(lon.is_finite()
            && lat.is_finite()
            && (-180.0..=180.0).contains(&lon)
            && (-90.0..=90.0).contains(&lat))
        {
            return Err(CrsError::Projection);
        }
        let a = def.area;
        if lon < a[0] || lon > a[2] || lat < a[1] || lat > a[3] {
            outside += 1;
        }
        points.push([lon, lat]);
    }
    Ok(Projected {
        points,
        outside_area: outside,
    })
}

/// What the person told us to back the choice of system. A system alone is never enough: the same
/// UTM numbers are valid in every zone, so the choice must be checked against a known place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Confirmation {
    /// "This drawing is somewhere in this box" (`[west, south, east, north]`, at most
    /// `MAX_REGION_DEG` on a side). The size limit is a disambiguation aid: it keeps a box from
    /// matching the same numbers in neighbouring zones, but a box that straddles a zone boundary
    /// can still match two, so this is not proof of the zone.
    Region { region: [f64; 4] },
    /// Places the person knows, each given as a drawing point and where it is on Earth.
    Controls { controls: Vec<Control> },
}

/// A confirmed placement by catalog code. Stored as JSON on the drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownPlacement {
    pub code: String,
    pub confirmation: Confirmation,
    /// Farthest a stated control lies from where the system puts it, in metres. `None` for a region.
    pub max_error_m: Option<f64>,
}

pub const MAX_REGION_DEG: f64 = 2.0;
pub const MAX_CONFIRM_CONTROLS: usize = 20;
/// A control further than this from the system's answer means the system, zone or unit is wrong.
pub const MAX_CONTROL_ERROR_M: f64 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmError {
    UnknownSystem,
    NoBounds,
    BadRegion,
    BadControls,
    /// A corner or the centre of the drawing falls outside the system's area of use.
    OutsideArea,
    /// The drawing's centre is not inside the region the person gave.
    NotInRegion,
    /// A control is too far from where the system puts it.
    ControlMismatch,
    Crs(CrsError),
}

impl ConfirmError {
    pub fn message(self) -> &'static str {
        match self {
            ConfirmError::UnknownSystem => "That coordinate system is not in the list.",
            ConfirmError::NoBounds => "The drawing is empty, so there is nothing to place.",
            ConfirmError::BadRegion => {
                "Give a region of at most 2 degrees on each side, west to east and south to north."
            }
            ConfirmError::BadControls => "Give between one and twenty places you know.",
            ConfirmError::OutsideArea => {
                "The drawing falls outside the area this system covers. Check the system and the drawing's units."
            }
            ConfirmError::NotInRegion => {
                "With that system the drawing lands outside the region you gave. The zone or the system is probably wrong."
            }
            ConfirmError::ControlMismatch => {
                "A place you gave is more than 50 metres from where this system puts it. The zone, the system or the units is probably wrong."
            }
            ConfirmError::Crs(e) => e.message(),
        }
    }
}

fn haversine_m(a: Pt, b: Pt) -> f64 {
    let (p1, p2) = (a[1].to_radians(), b[1].to_radians());
    let dl = (b[0] - a[0]).to_radians();
    let h = ((p2 - p1) / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * 6_371_008.8 * h.clamp(0.0, 1.0).sqrt().asin()
}

fn finite_lonlat(lon: f64, lat: f64) -> bool {
    lon.is_finite()
        && lat.is_finite()
        && (-180.0..=180.0).contains(&lon)
        && (-90.0..=90.0).contains(&lat)
}

/// Checks `code` against `confirmation` for a drawing with `bounds` (`[min_x, min_y, max_x, max_y]`)
/// in `unit`. Returns what to store. The area-of-use box is checked on the corners and centre, but
/// passing it proves nothing about the zone: only the confirmation does.
pub fn confirm(
    code: &str,
    unit: Units,
    bounds: Option<[f64; 4]>,
    confirmation: Confirmation,
) -> Result<KnownPlacement, ConfirmError> {
    let def = lookup(code).ok_or(ConfirmError::UnknownSystem)?;
    let b = bounds.ok_or(ConfirmError::NoBounds)?;
    let sample = [
        [b[0], b[1]],
        [b[2], b[1]],
        [b[2], b[3]],
        [b[0], b[3]],
        [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
    ];
    let placed = to_lonlat(&def, unit, &sample).map_err(ConfirmError::Crs)?;
    if placed.outside_area > 0 {
        return Err(ConfirmError::OutsideArea);
    }
    let centre = placed.points[4];
    let mut max_error = None;
    match &confirmation {
        Confirmation::Region { region: r } => {
            let ok = r.iter().all(|v| v.is_finite())
                && finite_lonlat(r[0], r[1])
                && finite_lonlat(r[2], r[3])
                && r[0] < r[2]
                && r[1] < r[3]
                && r[2] - r[0] <= MAX_REGION_DEG
                && r[3] - r[1] <= MAX_REGION_DEG;
            if !ok {
                return Err(ConfirmError::BadRegion);
            }
            if centre[0] < r[0] || centre[0] > r[2] || centre[1] < r[1] || centre[1] > r[3] {
                return Err(ConfirmError::NotInRegion);
            }
        }
        Confirmation::Controls { controls } => {
            if controls.is_empty()
                || controls.len() > MAX_CONFIRM_CONTROLS
                || controls.iter().any(|c| {
                    !(c.drawing[0].is_finite() && c.drawing[1].is_finite())
                        || !finite_lonlat(c.lon, c.lat)
                })
            {
                return Err(ConfirmError::BadControls);
            }
            let pts: Vec<Pt> = controls.iter().map(|c| c.drawing).collect();
            let at = to_lonlat(&def, unit, &pts).map_err(ConfirmError::Crs)?;
            let misses: Vec<f64> = controls
                .iter()
                .zip(&at.points)
                .map(|(c, p)| haversine_m([c.lon, c.lat], *p))
                .collect();
            // `f64::max` skips NaN, so a non-finite miss must be refused before taking the maximum.
            if misses.iter().any(|m| !m.is_finite()) {
                return Err(ConfirmError::ControlMismatch);
            }
            let worst = misses.into_iter().fold(0.0, f64::max);
            if worst > MAX_CONTROL_ERROR_M {
                return Err(ConfirmError::ControlMismatch);
            }
            max_error = Some(worst);
        }
    }
    Ok(KnownPlacement {
        code: def.code,
        confirmation,
        max_error_m: max_error,
    })
}

/// Projects every feature with one projection setup. Fails as a whole if any point cannot convert.
pub fn project_features(
    def: &CrsDef,
    unit: Units,
    features: Vec<Feature>,
) -> Result<Vec<Feature>, CrsError> {
    let all: Vec<Pt> = features
        .iter()
        .flat_map(|f| f.points.iter().copied())
        .collect();
    let out = to_lonlat(def, unit, &all)?.points;
    let mut it = out.into_iter();
    Ok(features
        .into_iter()
        .map(|f| {
            let points = it.by_ref().take(f.points.len()).collect();
            Feature { points, ..f }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(code: &str, unit: Units, p: Pt) -> (Pt, usize) {
        let r = to_lonlat(&lookup(code).unwrap(), unit, &[p]).unwrap();
        (r.points[0], r.outside_area)
    }

    #[test]
    fn utm_false_origins_land_on_their_central_meridian() {
        let (p, out) = one("EPSG:32633", Units::Meters, [500_000.0, 0.0]);
        assert!((p[0] - 15.0).abs() < 1e-9 && p[1].abs() < 1e-9, "{p:?}");
        assert_eq!(out, 0);
        let (p, _) = one("EPSG:32733", Units::Meters, [500_000.0, 10_000_000.0]);
        assert!((p[0] - 15.0).abs() < 1e-9 && p[1].abs() < 1e-9, "{p:?}");
    }

    #[test]
    fn utm_away_from_the_central_meridian_matches_an_independent_series() {
        // Expected eastings and northings were computed separately with Karney's 2011 Kruger
        // series (order n^3, WGS84, k0 = 0.9996), good to about a millimetre, not with proj4rs.
        let cases = [
            (
                [585_650.836_909, 4_511_369.002_883],
                [-73.985_428, 40.748_817],
            ),
            ([657_630.640_729, 4_984_896.171_223], [-73.0, 45.0]),
            ([220_804.955_360, 3_344_503.394_540], [-77.9, 30.2]),
        ];
        for (en, lonlat) in cases {
            let (p, out) = one("EPSG:32618", Units::Meters, en);
            assert!(
                (p[0] - lonlat[0]).abs() < 2e-8 && (p[1] - lonlat[1]).abs() < 2e-8,
                "{p:?} vs {lonlat:?}"
            );
            assert_eq!(out, 0);
        }
    }

    #[test]
    fn state_plane_in_us_survey_feet_and_the_unit_mistake_it_catches() {
        // The false origin of California zone 3: 2,000,000.0001016 m = 6,561,666.667 US survey ft.
        let (p, _) = one(
            "EPSG:2227",
            Units::UsSurveyFeet,
            [6_561_666.667, 1_640_416.667],
        );
        assert!(
            (p[0] + 120.5).abs() < 1e-7 && (p[1] - 36.5).abs() < 1e-7,
            "{p:?}"
        );
        // The same numbers read as international feet are 2 ppm longer: about 13 m at this size.
        let (q, _) = one("EPSG:2227", Units::Feet, [6_561_666.667, 1_640_416.667]);
        assert!((q[0] - p[0]).abs() > 1e-5 || (q[1] - p[1]).abs() > 1e-5);
    }

    #[test]
    fn metres_in_a_foot_system_are_converted_not_assumed() {
        // 2,000,000.0001016 m in a drawing written in metres is the same false origin.
        let (p, _) = one(
            "EPSG:2227",
            Units::Meters,
            [2_000_000.0001016, 500_000.0001016],
        );
        assert!(
            (p[0] + 120.5).abs() < 1e-7 && (p[1] - 36.5).abs() < 1e-7,
            "{p:?}"
        );
    }

    #[test]
    fn the_wrong_zone_gives_numbers_but_is_flagged() {
        // Zone 33 coordinates 4,500,000 m east are mathematically valid but far outside the zone.
        let def = lookup("EPSG:32633").unwrap();
        let r = to_lonlat(
            &def,
            Units::Meters,
            &[[500_000.0, 1000.0], [1_500_000.0, 1000.0]],
        )
        .unwrap();
        assert_eq!(r.outside_area, 1);
    }

    #[test]
    fn a_point_valid_in_wgs84_utm_can_fall_outside_the_nad83_extent() {
        // Zone 18N at 10 degrees of latitude is inside the WGS 84 box (equator to 84 N) but south
        // of the NAD83 zone 18 area of use (28.28 N), so only the NAD83 entry flags it.
        let p = [[500_000.0, 1_105_000.0]];
        let w = to_lonlat(&lookup("EPSG:32618").unwrap(), Units::Meters, &p).unwrap();
        let n = to_lonlat(&lookup("EPSG:26918").unwrap(), Units::Meters, &p).unwrap();
        assert_eq!(w.outside_area, 0);
        assert_eq!(n.outside_area, 1);
        // Same place to well under a metre (GRS80 and WGS 84 differ by a hair).
        assert!((w.points[0][0] - n.points[0][0]).abs() < 1e-6);
        assert!((w.points[0][1] - n.points[0][1]).abs() < 1e-6);
    }

    #[test]
    fn the_same_numbers_land_in_every_zone_and_none_is_flagged() {
        // Passing the area check does not show the zone is right: it only shows the point is
        // somewhere the chosen zone could describe.
        let p = [[500_000.0, 4_500_000.0]];
        let mut lons = Vec::new();
        for code in ["EPSG:32617", "EPSG:32618", "EPSG:32619"] {
            let r = to_lonlat(&lookup(code).unwrap(), Units::Meters, &p).unwrap();
            assert_eq!(r.outside_area, 0, "{code}");
            lons.push(r.points[0][0]);
        }
        assert!(lons[1] - lons[0] > 5.9 && lons[2] - lons[1] > 5.9);
    }

    #[test]
    fn state_plane_area_is_the_epsg_box() {
        assert_eq!(
            lookup("EPSG:2227").unwrap().area,
            [-123.02, 36.73, -117.83, 38.71]
        );
        assert_eq!(lookup("EPSG:26918").unwrap().area[1], 28.28);
    }

    /// Projects `en` with `code` and returns the distance in metres to `lonlat`.
    fn state_plane_error_m(code: &str, unit: Units, en: Pt, lonlat: Pt) -> f64 {
        let def = lookup(code).unwrap();
        assert_eq!(def.unit, unit, "{code}");
        assert_eq!(def.datum_note, Some(NAD83_NOTE), "{code}");
        let result = to_lonlat(&def, unit, &[en]).unwrap();
        assert_eq!(result.outside_area, 0, "{code}");
        haversine_m(result.points[0], lonlat)
    }

    #[test]
    fn california_zone_6_matches_a_published_control() {
        // NGS PID DW1253, NAD83(2011) position and SPC CA 6 values, from the USGS Southwest
        // Arizona ground control report (datasheet printout). The published values are rounded
        // to 0.01 ft and 0.001 m, so 0.01 m allows rounding and nothing more.
        let lonlat = [-114.722_715_663_889, 33.609_574_652_778];
        let ft = state_plane_error_m(
            "EPSG:2230",
            Units::UsSurveyFeet,
            [7_026_659.65, 2_168_833.61],
            lonlat,
        );
        let m = state_plane_error_m(
            "EPSG:26946",
            Units::Meters,
            [2_141_730.146, 661_061.806],
            lonlat,
        );
        assert!(ft < 0.01 && m < 0.01, "{ft} m, {m} m");
    }

    #[test]
    fn california_zones_2_4_5_match_a_proj_cross_check() {
        // Not published controls. Each easting/northing is PROJ 9.8.1 (pyproj) projecting the
        // NAD83 latitude/longitude beside it, so this checks the catalog parameters and units
        // against an independent engine, not against survey data.
        let cases = [
            (
                "EPSG:2226",
                "EPSG:26942",
                [-122.2293, 39.1526],
                [6_496_643.836, 2_181_661.581],
                [1_980_181.002, 664_971.780],
            ),
            (
                "EPSG:2228",
                "EPSG:26944",
                [-121.4632, 36.9539],
                [5_842_008.057, 2_239_613.410],
                [1_780_647.617, 682_635.533],
            ),
            (
                "EPSG:2229",
                "EPSG:26945",
                [-118.0034, 34.1119],
                [6_560_637.500, 1_863_104.748],
                [1_999_686.309, 567_875.463],
            ),
        ];
        for (ft_code, m_code, lonlat, ft, m) in cases {
            let ft_err = state_plane_error_m(ft_code, Units::UsSurveyFeet, ft, lonlat);
            let m_err = state_plane_error_m(m_code, Units::Meters, m, lonlat);
            assert!(
                ft_err < 0.01 && m_err < 0.01,
                "{ft_code}: {ft_err} m, {m_err} m"
            );
        }
    }

    #[test]
    fn unknown_drawing_units_are_refused() {
        let def = lookup("EPSG:32633").unwrap();
        assert_eq!(
            to_lonlat(&def, Units::Unitless, &[[1.0, 1.0]]),
            Err(CrsError::UnknownUnits)
        );
        assert_eq!(
            to_lonlat(&def, Units::Other, &[[1.0, 1.0]]),
            Err(CrsError::UnknownUnits)
        );
    }

    #[test]
    fn non_finite_input_is_an_error_not_a_point() {
        let def = lookup("EPSG:32633").unwrap();
        assert!(to_lonlat(&def, Units::Meters, &[[f64::NAN, 1.0]]).is_err());
        assert!(to_lonlat(&def, Units::Meters, &[[f64::INFINITY, 1.0]]).is_err());
    }

    #[test]
    fn lookup_and_candidates() {
        assert!(lookup("epsg:32618").is_some());
        assert!(lookup(" EPSG:2227 ").is_some());
        for bad in ["EPSG:32661", "EPSG:0", "32618", "ESRI:32618", "EPSG:", ""] {
            assert!(lookup(bad).is_none(), "{bad}");
        }
        let codes: Vec<String> = candidates([-74.1, 40.6, -73.8, 40.9])
            .into_iter()
            .map(|d| d.code)
            .collect();
        assert!(
            codes.contains(&"EPSG:32618".to_string()) && codes.contains(&"EPSG:26918".to_string())
        );
        assert!(
            !codes.contains(&"EPSG:32633".to_string())
                && !codes.contains(&"EPSG:32718".to_string())
        );
        let all = all();
        assert_eq!(hand_made().len(), 60 + 60 + 23 + 9 + 18);
        assert_eq!(all.len(), hand_made().len() + data_systems().len());
        let mut seen: Vec<_> = all.iter().map(|d| d.code.clone()).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), all.len());
        assert!(lookup("EPSG:26918").unwrap().datum_note.is_some());
        assert!(lookup("EPSG:32618").unwrap().datum_note.is_none());
    }

    fn region(w: f64, s: f64, e: f64, n: f64) -> Confirmation {
        Confirmation::Region {
            region: [w, s, e, n],
        }
    }

    #[test]
    fn region_confirmation_separates_utm_zones() {
        let b = Some([585_000.0, 4_511_000.0, 586_000.0, 4_512_000.0]);
        // Zone 18N puts this in New York; zone 17N puts it 6 degrees west.
        let ny = region(-74.1, 40.6, -73.8, 40.9);
        assert!(confirm("EPSG:32618", Units::Meters, b, ny.clone()).is_ok());
        assert_eq!(
            confirm("EPSG:32617", Units::Meters, b, ny).unwrap_err(),
            ConfirmError::NotInRegion
        );
    }

    #[test]
    fn a_region_wider_than_two_degrees_or_backwards_is_refused() {
        let b = Some([585_000.0, 4_511_000.0, 586_000.0, 4_512_000.0]);
        for r in [
            region(-76.0, 40.0, -73.0, 41.0),
            region(-73.8, 40.6, -74.1, 40.9),
            region(f64::NAN, 40.6, -73.8, 40.9),
        ] {
            assert_eq!(
                confirm("EPSG:32618", Units::Meters, b, r).unwrap_err(),
                ConfirmError::BadRegion
            );
        }
    }

    #[test]
    fn control_confirmation_checks_distance_and_catches_the_wrong_zone() {
        let b = Some([585_000.0, 4_511_000.0, 586_000.0, 4_512_000.0]);
        let good = Confirmation::Controls {
            controls: vec![Control {
                drawing: [585_650.836_909, 4_511_369.002_883],
                lon: -73.985_428,
                lat: 40.748_817,
            }],
        };
        let k = confirm("EPSG:32618", Units::Meters, b, good.clone()).unwrap();
        assert!(k.max_error_m.unwrap() < 1.0);
        assert_eq!(
            confirm("EPSG:32617", Units::Meters, b, good).unwrap_err(),
            ConfirmError::ControlMismatch
        );
        let none = Confirmation::Controls { controls: vec![] };
        assert_eq!(
            confirm("EPSG:32618", Units::Meters, b, none).unwrap_err(),
            ConfirmError::BadControls
        );
    }

    #[test]
    fn confirm_refuses_unknown_system_no_bounds_unknown_units_and_out_of_area() {
        let r = region(-74.1, 40.6, -73.8, 40.9);
        let b = Some([585_000.0, 4_511_000.0, 586_000.0, 4_512_000.0]);
        assert_eq!(
            confirm("EPSG:1", Units::Meters, b, r.clone()).unwrap_err(),
            ConfirmError::UnknownSystem
        );
        assert_eq!(
            confirm("EPSG:32618", Units::Meters, None, r.clone()).unwrap_err(),
            ConfirmError::NoBounds
        );
        assert_eq!(
            confirm("EPSG:32618", Units::Unitless, b, r.clone()).unwrap_err(),
            ConfirmError::Crs(CrsError::UnknownUnits)
        );
        // Zone 33N numbers far east of the zone are outside its area of use.
        let far = Some([1_500_000.0, 1000.0, 1_501_000.0, 2000.0]);
        assert_eq!(
            confirm("EPSG:32633", Units::Meters, far, r).unwrap_err(),
            ConfirmError::OutsideArea
        );
    }

    #[test]
    fn project_features_keeps_shape_and_order() {
        let def = lookup("EPSG:32618").unwrap();
        let f = vec![
            Feature {
                layer: "A".into(),
                points: vec![[585_000.0, 4_511_000.0], [585_100.0, 4_511_000.0]],
                closed: false,
                fill: crate::cad::Fill::None,
            },
            Feature {
                layer: "B".into(),
                points: vec![[585_000.0, 4_511_100.0]],
                closed: true,
                fill: crate::cad::Fill::None,
            },
        ];
        let g = project_features(&def, Units::Meters, f).unwrap();
        assert_eq!(
            (g[0].points.len(), g[1].points.len(), g[1].closed),
            (2, 1, true)
        );
        assert_eq!(g[1].layer, "B");
        assert!(g[0].points[1][0] > g[0].points[0][0]);
    }

    #[test]
    fn a_non_finite_control_is_refused_not_skipped() {
        let b = Some([585_000.0, 4_511_000.0, 586_000.0, 4_512_000.0]);
        let c = Confirmation::Controls {
            controls: vec![Control {
                drawing: [f64::NAN, 1.0],
                lon: -74.0,
                lat: 40.7,
            }],
        };
        assert_eq!(
            confirm("EPSG:32618", Units::Meters, b, c).unwrap_err(),
            ConfirmError::BadControls
        );
    }

    #[test]
    fn florida_zones_match_an_independent_projection() {
        // Expected values from PROJ 9.8.1 for the same longitude and latitude. The three NAD83
        // realizations are projected alike here, so the HARN and 2011 codes are checked against
        // the plain NAD83 numbers, and the shift PROJ applies to HARN is the documented gap.
        let cases = [
            (
                "EPSG:2236",
                Units::UsSurveyFeet,
                [937132.935, 651102.341],
                [-80.1437, 26.1224],
            ),
            (
                "EPSG:26958",
                Units::Meters,
                [285638.690, 198456.390],
                [-80.1437, 26.1224],
            ),
            (
                "EPSG:2237",
                Units::UsSurveyFeet,
                [508564.728, 1315020.274],
                [-82.4572, 27.9506],
            ),
            (
                "EPSG:26959",
                Units::Meters,
                [155010.839, 400818.981],
                [-82.4572, 27.9506],
            ),
            (
                "EPSG:2238",
                Units::UsSurveyFeet,
                [2037610.674, 523139.866],
                [-84.2807, 30.4383],
            ),
            (
                "EPSG:26960",
                Units::Meters,
                [621064.976, 159453.350],
                [-84.2807, 30.4383],
            ),
            (
                "EPSG:6438",
                Units::UsSurveyFeet,
                [937132.935, 651102.341],
                [-80.1437, 26.1224],
            ),
        ];
        for (code, unit, en, lonlat) in cases {
            let (p, outside) = one(code, unit, en);
            assert_eq!(outside, 0, "{code}");
            assert!(haversine_m(p, lonlat) < 0.5, "{code}: {p:?}");
        }
        // HARN: PROJ shifts it by under a metre and a half; this app does not, and says so.
        let (p, _) = one("EPSG:2881", Units::UsSurveyFeet, [937133.790, 651100.620]);
        assert!(haversine_m(p, [-80.1437, 26.1224]) < 1.5);
        assert!(lookup("EPSG:2881")
            .unwrap()
            .datum_note
            .unwrap()
            .contains("no datum grid"));
    }

    #[test]
    fn florida_has_east_west_north_in_three_datums_and_two_units() {
        for zone in ["East", "West", "North"] {
            for datum in ["NAD83", "NAD83(HARN)", "NAD83(2011)"] {
                for unit in ["metres", "US survey feet"] {
                    let name = format!("{datum} / Florida {zone} ({unit})");
                    assert!(all().iter().any(|d| d.name == name), "{name}");
                }
            }
        }
        let d = lookup("epsg:2881").unwrap();
        assert_eq!(d.plain, "Florida East, US survey feet");
        assert_eq!(d.unit, Units::UsSurveyFeet);
        let codes: std::collections::HashSet<_> = all().into_iter().map(|d| d.code).collect();
        assert_eq!(codes.len(), all().len());
    }

    #[test]
    fn every_generated_system_agrees_with_proj_at_three_points() {
        // Each line carries three points made by PROJ from its own definition
        // (tools/gen_crs_catalog.py). Variants of a line share its projection only because the
        // generator groups exactly equal parameters and ellipsoid, so one check covers them all.
        let mut bad = Vec::new();
        let mut n = 0;
        for row in parse_rows(include_str!("crs_catalog.tsv")) {
            for (code, _, _) in &row.variants {
                let def = lookup(&format!("EPSG:{code}")).unwrap();
                for c in &row.checks {
                    n += 1;
                    let got = to_lonlat(&def, def.unit, &[[c[0], c[1]]]);
                    let miss = got.map(|p| haversine_m(p.points[0], [c[2], c[3]]));
                    let limit = if row.helmert { 1.0 } else { 0.1 };
                    if !matches!(miss, Ok(m) if m < limit) {
                        bad.push(format!("{code} {} {miss:?}", row.base));
                    }
                }
            }
        }
        assert!(n > 3000, "{n}");
        assert!(bad.is_empty(), "{} of {n}: {bad:#?}", bad.len());
    }

    #[test]
    fn each_code_keeps_its_own_area_so_the_wrong_code_is_refused() {
        // UTM zone 18N on three datums, with very different areas of use: Venezuela (REGVEN),
        // Canada (NAD83(CSRS)) and Greenland (GR96). The same numbers must be accepted only by
        // the code whose area holds the place.
        let region = |w, s, e, n| Confirmation::Region {
            region: [w, s, e, n],
        };
        // Near Ottawa: 18N easting 445000, northing 5030000 metres.
        let b = Some([445000.0, 5029900.0, 445100.0, 5030100.0]);
        let ottawa = region(-76.0, 45.0, -75.0, 46.0);
        assert!(confirm("EPSG:2959", Units::Meters, b, ottawa.clone()).is_ok());
        assert_eq!(
            confirm("EPSG:2201", Units::Meters, b, ottawa.clone()).unwrap_err(),
            ConfirmError::OutsideArea
        );
        assert_eq!(
            confirm("EPSG:3178", Units::Meters, b, ottawa).unwrap_err(),
            ConfirmError::OutsideArea
        );
        let (ven, can) = (lookup("EPSG:2201").unwrap(), lookup("EPSG:2959").unwrap());
        assert!(ven.area[3] < 15.0 && can.area[1] > 40.0);
    }

    #[test]
    fn grids_with_a_different_ellipsoid_or_shift_are_not_one_grid() {
        let base = lookup("EPSG:27700").unwrap();
        let mut other = base.clone();
        other.proj = base.proj.replace("+towgs84=446.448", "+towgs84=446.0");
        assert!(!base.same_grid(&other));
        let mut ellps = base.clone();
        ellps.proj = base.proj.replace("+ellps=airy", "+ellps=bessel");
        assert!(!base.same_grid(&ellps));
        // The modern NAD83, GRS80 and WGS84 words are treated alike.
        assert!(lookup("EPSG:2881")
            .unwrap()
            .same_grid(&lookup("EPSG:2236").unwrap()));
    }

    #[test]
    fn catalog_codes_are_unique_and_each_has_a_plain_name_with_its_unit() {
        let mut seen = std::collections::HashSet::new();
        for d in catalog() {
            assert!(seen.insert(d.code.clone()), "{}", d.code);
            assert!(
                d.plain.ends_with("metres")
                    || d.plain.ends_with("feet")
                    || d.plain.contains("metres")
                    || d.plain.contains("feet"),
                "{} {}",
                d.code,
                d.plain
            );
        }
        assert_eq!(
            lookup("EPSG:27700").unwrap().plain,
            "British National Grid, metres"
        );
        assert_eq!(
            lookup("EPSG:2278").unwrap().plain,
            "Texas South Central, US survey feet"
        );
        assert!(lookup("EPSG:27700")
            .unwrap()
            .datum_note
            .unwrap()
            .contains("Helmert"));
    }
}
