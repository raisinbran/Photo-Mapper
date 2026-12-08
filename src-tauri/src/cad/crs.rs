//! Known coordinate systems for drawings, projected to longitude and latitude with the pure-Rust
//! `proj4rs`. The catalog is a short list, each entry carrying the area of use the EPSG registry
//! gives for its code (bounding box only, not the real outline). A point outside that box is
//! counted, which catches a wrong system or wrong units. A point inside it is NOT proof the system
//! is right: a UTM easting and northing is valid in every zone, so the same numbers land in a
//! different place per zone and all of them can sit inside their own box. The person must confirm
//! the placement against a place they know (a region or control point) before relying on it.
//! Datum-grid shifts are not available: where that matters the entry says so.

use proj4rs::proj::Proj;
use serde::Serialize;

use super::{Pt, Units};

const WGS84_LONLAT: &str = "+proj=longlat +datum=WGS84 +no_defs";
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
    }
}

/// Every system in the catalog.
pub fn all() -> Vec<CrsDef> {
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
    });
    v
}

/// Looks a system up by its code, such as `EPSG:32618`. The prefix is not case sensitive.
pub fn lookup(code: &str) -> Option<CrsDef> {
    let code = code.trim();
    let (prefix, number) = code.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("epsg") {
        return None;
    }
    all().into_iter().find(|d| d.code[5..] == *number)
}

/// Systems whose area overlaps `region` (`[west, south, east, north]`), for suggesting candidates.
/// A suggestion is not a confirmation; the person still compares and confirms.
pub fn candidates(region: [f64; 4]) -> Vec<CrsDef> {
    all()
        .into_iter()
        .filter(|d| {
            d.area[0] < region[2]
                && region[0] < d.area[2]
                && d.area[1] < region[3]
                && region[1] < d.area[3]
        })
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
        assert_eq!(all.len(), 60 + 60 + 23 + 1);
        let mut seen: Vec<_> = all.iter().map(|d| d.code.clone()).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), all.len());
        assert!(lookup("EPSG:26918").unwrap().datum_note.is_some());
        assert!(lookup("EPSG:32618").unwrap().datum_note.is_none());
    }
}
