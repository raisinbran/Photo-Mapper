//! Suggests catalog coordinate systems for a drawing from where the person's photos are. Each
//! candidate system is applied to the drawing's own numbers, and kept only if the drawing's centre
//! and corners land inside the system's area of use and the centre lands near a photo that has a
//! location. This ranks plausible systems; it never proves one. The same numbers can be valid in
//! several zones or datums, so the person must still confirm the placement with a region or places
//! they know, exactly as for a hand-picked system.

use serde::Serialize;

use super::crs::{self, CrsDef};
use super::{Pt, Units};

/// Farthest the drawing's centre may be from the nearest located photo to be worth mentioning.
const MAX_KM: f64 = 50.0;
/// Within this a system is called a close fit. A site, its photos and GPS error fit well inside it.
const CLOSE_KM: f64 = 5.0;
const MAX_SUGGESTIONS: usize = 8;
/// The most photo cells compared. Beyond it the answer comes from part of the library and says so.
pub const MAX_PHOTO_CELLS: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlsoNamed {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// The catalog code to place with.
    pub code: String,
    /// "Florida East, US survey feet".
    pub plain: String,
    /// The full catalog name of `code`, with its datum.
    pub name: String,
    /// The same grid under other datum names. Their numbers are the same here; real surveys
    /// differ by up to a metre or two, which this app does not correct.
    pub also: Vec<AlsoNamed>,
    /// How the drawing's numbers were read to get this answer.
    pub read_as: Units,
    /// True when the drawing's own unit was unknown and this reading is a guess.
    pub units_guessed: bool,
    /// Distance from the drawing's centre to the nearest located photo, in kilometres.
    pub distance_km: f64,
    pub close: bool,
    /// One plain sentence on why this system is suggested.
    pub why: String,
    pub datum_note: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestions {
    pub items: Vec<Suggestion>,
    /// Why there is nothing, or what to keep in mind. Shown as it is.
    pub note: Option<String>,
}

fn haversine_km(a: Pt, b: Pt) -> f64 {
    let (p1, p2) = (a[1].to_radians(), b[1].to_radians());
    let dl = (b[0] - a[0]).to_radians();
    let dp = p2 - p1;
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    6371.0088 * 2.0 * h.sqrt().min(1.0).asin()
}

fn unit_words(u: Units) -> &'static str {
    match u {
        Units::Meters => "metres",
        Units::UsSurveyFeet => "US survey feet",
        Units::Feet => "feet",
        _ => "its unit",
    }
}

/// `photos` are `[longitude, latitude]` cells of photos that have a location (about 100 m each,
/// so distances are approximate). `partial` is true when the library held more cells than were
/// given, which every outcome then says.
pub fn suggest(
    photos: &[Pt],
    partial: bool,
    bounds: Option<[f64; 4]>,
    units: Units,
) -> Suggestions {
    let mut s = rank(photos, bounds, units);
    if partial && !photos.is_empty() {
        let n = format!(
            "Only {} places where photos were taken were compared, so a closer photo may exist that was not used.",
            photos.len()
        );
        s.note = Some(match s.note {
            Some(old) => format!("{old} {n}"),
            None => n,
        });
    }
    s
}

fn rank(photos: &[Pt], bounds: Option<[f64; 4]>, units: Units) -> Suggestions {
    let none = |note: &str| Suggestions {
        items: Vec::new(),
        note: Some(note.to_string()),
    };
    let Some(b) = bounds.filter(|b| b.iter().all(|v| v.is_finite())) else {
        return none("The drawing is empty, so there is nothing to place.");
    };
    let photos: Vec<Pt> = photos
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .copied()
        .collect();
    if photos.is_empty() {
        return none("No photo in the library has a location yet, so there is nothing to compare the drawing with. Use a region or places you know instead.");
    }
    if units.meters_per_unit().is_some()
        && !matches!(units, Units::Meters | Units::Feet | Units::UsSurveyFeet)
    {
        return none("Automatic suggestions support drawings in metres, feet or US survey feet only. This drawing uses another unit, so nothing was compared with your photos.");
    }
    let guessed = units.meters_per_unit().is_none();
    let readings: Vec<Units> = if guessed {
        vec![Units::Meters, Units::UsSurveyFeet]
    } else {
        vec![units]
    };
    let sample = [
        [b[0], b[1]],
        [b[2], b[1]],
        [b[2], b[3]],
        [b[0], b[3]],
        [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
    ];
    let catalog = crs::catalog();
    let mut groups: Vec<(Vec<&CrsDef>, Units, f64)> = Vec::new();
    for def in catalog {
        for &read in &readings {
            // A system's numbers are in its own unit, so a drawing in metres is not offered a feet
            // system (nor the reverse). Feet and US survey feet differ by 2 ppm and count alike.
            let ratio = read.meters_per_unit().zip(def.unit.meters_per_unit());
            if !ratio.is_some_and(|(a, b)| (a / b - 1.0).abs() < 1e-3) {
                continue;
            }
            let Ok(p) = crs::to_lonlat(def, read, &sample) else {
                continue;
            };
            if p.outside_area > 0 {
                continue;
            }
            // A photo more than half a degree of latitude away is beyond MAX_KM; skip the trigonometry.
            let c = p.points[4];
            let km = photos
                .iter()
                .filter(|ph| (ph[1] - c[1]).abs() <= 0.5)
                .map(|ph| haversine_km(c, *ph))
                .fold(f64::INFINITY, f64::min);
            if km > MAX_KM {
                continue;
            }
            match groups
                .iter_mut()
                .find(|(d, r, _)| *r == read && d[0].same_grid(def))
            {
                Some((d, _, _)) => d.push(def),
                None => groups.push((vec![def], read, km)),
            }
        }
    }
    groups.sort_by(|a, b| a.2.total_cmp(&b.2));
    groups.truncate(MAX_SUGGESTIONS);
    let items: Vec<Suggestion> = groups
        .into_iter()
        .map(|(defs, read, km)| {
            let first = defs[0];
            let close = km <= CLOSE_KM;
            let mut why = format!(
                "Read as {}, it puts the drawing about {} from the nearest place a photo was taken.",
                unit_words(read),
                if km < 0.1 {
                    "100 m".to_string()
                } else {
                    format!("{km:.1} km")
                }
            );
            if !guessed && read == Units::Feet && first.unit == Units::UsSurveyFeet {
                why.push_str(" The drawing says feet and this system uses US survey feet, which differ by 2 parts per million (about 1 ft in 100 miles); the file's unit is used as it says.");
            }
            Suggestion {
                code: first.code.clone(),
                plain: first.plain.clone(),
                name: first.name.clone(),
                also: defs[1..]
                    .iter()
                    .map(|d| AlsoNamed {
                        code: d.code.clone(),
                        name: d.name.clone(),
                    })
                    .collect(),
                read_as: read,
                units_guessed: guessed,
                distance_km: km,
                close,
                why,
                datum_note: first.datum_note,
            }
        })
        .collect();
    let note = if items.is_empty() {
        Some("No system in the list puts this drawing near your photos. The drawing may use a system that is not in the list, or its photos are elsewhere.".to_string())
    } else if guessed {
        Some("The drawing has no unit, so each system was tried with its numbers read as metres and as US survey feet. Placing needs the unit to be known.".to_string())
    } else if items.iter().filter(|s| s.close).count() > 1 {
        Some("More than one system fits. Confirm with a region or places you know to tell them apart.".to_string())
    } else {
        None
    };
    Suggestions { items, note }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggest(photos: &[Pt], bounds: Option<[f64; 4]>, units: Units) -> Suggestions {
        super::suggest(photos, false, bounds, units)
    }

    // Downtown Fort Lauderdale in Florida East, US survey feet (PROJ 9.8.1).
    const FLL_FT: Pt = [937132.935, 651102.341];
    const FLL: Pt = [-80.1437, 26.1224];

    fn around(c: Pt, half: f64) -> [f64; 4] {
        [c[0] - half, c[1] - half, c[0] + half, c[1] + half]
    }

    #[test]
    fn fort_lauderdale_drawing_in_us_feet_suggests_florida_east() {
        let s = suggest(
            &[[-80.15, 26.12], [-80.1, 26.2]],
            Some(around(FLL_FT, 500.0)),
            Units::UsSurveyFeet,
        );
        let top = &s.items[0];
        assert_eq!(top.plain, "Florida East, US survey feet");
        assert!(top.close && top.distance_km < 5.0, "{top:?}");
        // One grid under three datum names, listed once.
        let mut codes: Vec<_> = std::iter::once(top.code.clone())
            .chain(top.also.iter().map(|a| a.code.clone()))
            .collect();
        codes.sort();
        assert_eq!(codes, ["EPSG:2236", "EPSG:2881", "EPSG:6438"]);
        assert_eq!(s.items.iter().filter(|i| i.plain == top.plain).count(), 1);
        assert!(top.datum_note.is_some());
        assert!(top.why.contains("US survey feet"));
    }

    #[test]
    fn the_wrong_unit_is_not_suggested_for_the_same_numbers() {
        // The same numbers read as metres are a long way from Florida.
        let s = suggest(&[FLL], Some(around(FLL_FT, 500.0)), Units::Meters);
        assert!(s
            .items
            .iter()
            .all(|i| i.plain != "Florida East, US survey feet"));
        assert!(s.items.iter().all(|i| i.read_as == Units::Meters));
    }

    #[test]
    fn metres_suggest_the_metre_system() {
        let s = suggest(
            &[FLL],
            Some(around([285638.69, 198456.39], 200.0)),
            Units::Meters,
        );
        assert_eq!(s.items[0].plain, "Florida East, metres");
    }

    #[test]
    fn photos_far_away_give_nothing_and_say_so() {
        let s = suggest(
            &[[-122.4, 37.8]],
            Some(around(FLL_FT, 500.0)),
            Units::UsSurveyFeet,
        );
        assert!(s.items.is_empty());
        assert!(s.note.unwrap().contains("No system"));
    }

    #[test]
    fn no_located_photos_or_no_bounds_say_why() {
        let s = suggest(&[], Some(around(FLL_FT, 1.0)), Units::UsSurveyFeet);
        assert!(s.items.is_empty() && s.note.unwrap().contains("No photo"));
        let s = suggest(&[FLL], None, Units::UsSurveyFeet);
        assert!(s.items.is_empty() && s.note.is_some());
        let s = suggest(&[FLL], Some([f64::NAN, 0.0, 1.0, 1.0]), Units::Meters);
        assert!(s.items.is_empty());
    }

    #[test]
    fn a_drawing_without_a_unit_is_tried_both_ways_and_flagged() {
        let s = suggest(&[FLL], Some(around(FLL_FT, 500.0)), Units::Unitless);
        assert!(!s.items.is_empty());
        assert!(s.items.iter().all(|i| i.units_guessed));
        assert_eq!(s.items[0].read_as, Units::UsSurveyFeet);
        assert!(s.note.unwrap().contains("no unit"));
    }

    #[test]
    fn a_drawing_in_feet_notes_the_survey_foot_difference() {
        let s = suggest(&[FLL], Some(around(FLL_FT, 500.0)), Units::Feet);
        assert!(s.items[0].why.contains("2 parts per million"));
    }

    #[test]
    fn results_are_capped_and_within_range() {
        let s = suggest(
            &[FLL],
            Some(around([500000.0, 2890000.0], 100.0)),
            Units::Meters,
        );
        assert!(s.items.len() <= MAX_SUGGESTIONS);
        assert!(s.items.iter().all(|i| i.distance_km <= MAX_KM));
    }

    #[test]
    fn a_partial_library_is_disclosed_in_every_outcome() {
        let b = Some(around(FLL_FT, 500.0));
        let hit = super::suggest(&[FLL], true, b, Units::UsSurveyFeet);
        assert!(!hit.items.is_empty());
        assert!(hit.note.unwrap().contains("a closer photo may exist"));
        let miss = super::suggest(&[[-122.4, 37.8]], true, b, Units::UsSurveyFeet);
        let note = miss.note.unwrap();
        assert!(miss.items.is_empty() && note.contains("No system") && note.contains("may exist"));
        // A complete library adds nothing.
        assert!(super::suggest(&[FLL], false, b, Units::UsSurveyFeet)
            .note
            .is_none());
    }

    #[test]
    fn other_units_say_they_are_unsupported_instead_of_blaming_the_photos() {
        for u in [
            Units::Millimeters,
            Units::Inches,
            Units::Kilometers,
            Units::Yards,
        ] {
            let s = suggest(&[FLL], Some(around(FLL_FT, 500.0)), u);
            assert!(s.items.is_empty());
            assert!(
                s.note
                    .unwrap()
                    .contains("metres, feet or US survey feet only"),
                "{u:?}"
            );
        }
    }

    #[test]
    fn a_hundred_thousand_photo_cells_rank_in_reasonable_time() {
        // Fabricated grid of cells all within half a degree of the drawing, the worst case for the search.
        let mut cells: Vec<Pt> = (0..100_000)
            .map(|i| {
                [
                    -87.0 + (i % 400) as f64 * 0.01,
                    24.5 + (i / 400) as f64 * 0.04,
                ]
            })
            .collect();
        cells.push(FLL);
        let start = std::time::Instant::now();
        let s = super::suggest(
            &cells,
            false,
            Some(around(FLL_FT, 500.0)),
            Units::UsSurveyFeet,
        );
        let took = start.elapsed();
        assert_eq!(s.items[0].plain, "Florida East, US survey feet");
        assert!(took.as_secs() < 10, "{took:?}");
        eprintln!("100k cells ranked in {took:?} (debug build)");
    }

    fn top(photo: Pt, c: Pt, half: f64, units: Units) -> Suggestions {
        suggest(&[photo], Some(around(c, half)), units)
    }

    #[test]
    fn places_around_the_world_get_their_local_system() {
        let cases = [
            (
                [151.2093, -33.8688],
                [334368.6, 6250948.3],
                Units::Meters,
                "MGA zone 56, metres",
            ),
            (
                [-0.1278, 51.5074],
                [530028.7, 180380.1],
                Units::Meters,
                "British National Grid, metres",
            ),
            (
                [4.9, 52.37],
                [121819.4, 487013.8],
                Units::Meters,
                "RD New, metres",
            ),
            (
                [-95.37, 29.76],
                [3120040.2, 13841753.5],
                Units::UsSurveyFeet,
                "Texas South Central, US survey feet",
            ),
            (
                [174.76, -36.85],
                [1756911.9, 5920321.8],
                Units::Meters,
                "New Zealand Transverse Mercator 2000, metres",
            ),
        ];
        for (photo, c, units, plain) in cases {
            let s = top(photo, c, 200.0, units);
            assert!(
                // A grid known by several names (UTM 56S, MGA zone 56) is one suggestion that lists them.
                s.items.iter().any(|i| i.close
                    && (i.plain == plain
                        || i.also.iter().any(|a| a
                            .name
                            .ends_with(&format!("/ {}", &plain[..plain.rfind(',').unwrap()]))))),
                "{plain}: {:?}",
                s.items
                    .iter()
                    .map(|i| (&i.plain, i.distance_km))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn an_old_datum_carries_the_helmert_caveat_and_all_names_of_one_grid_are_listed() {
        let s = top(
            [-0.1278, 51.5074],
            [530028.7, 180380.1],
            200.0,
            Units::Meters,
        );
        let bng = s
            .items
            .iter()
            .find(|i| i.plain.starts_with("British"))
            .unwrap();
        assert!(bng.datum_note.unwrap().contains("Helmert"));
        let s = top(
            [-95.37, 29.76],
            [3120040.2, 13841753.5],
            200.0,
            Units::UsSurveyFeet,
        );
        let tx = s
            .items
            .iter()
            .find(|i| i.plain.starts_with("Texas South Central"))
            .unwrap();
        assert!(tx.also.len() >= 2, "{:?}", tx.also);
    }

    #[test]
    fn ranking_the_whole_catalog_is_quick() {
        let start = std::time::Instant::now();
        for _ in 0..5 {
            top(
                [-95.37, 29.76],
                [3120040.2, 13841753.5],
                200.0,
                Units::UsSurveyFeet,
            );
        }
        eprintln!(
            "whole catalog, 5 rankings: {:?} (debug build)",
            start.elapsed()
        );
        assert!(start.elapsed().as_secs() < 20);
    }

    #[test]
    fn a_grid_lists_only_the_codes_whose_own_area_holds_the_place() {
        // UTM 18N near Ottawa: the Canadian code qualifies, the Venezuelan and Greenland ones
        // share the projection but not the area, so they are not offered.
        let s = suggest(
            &[[-75.7, 45.4]],
            Some([445000.0, 5029900.0, 445100.0, 5030100.0]),
            Units::Meters,
        );
        let all: Vec<String> = s
            .items
            .iter()
            .flat_map(|i| {
                std::iter::once(i.code.clone()).chain(i.also.iter().map(|a| a.code.clone()))
            })
            .collect();
        assert!(all.contains(&"EPSG:2959".to_string()), "{all:?}");
        for wrong in ["EPSG:2201", "EPSG:3178"] {
            assert!(
                !all.contains(&wrong.to_string()),
                "{wrong} offered: {all:?}"
            );
        }
    }

    #[test]
    fn many_photo_cells_near_several_candidates_still_rank_quickly() {
        // 100,000 cells inside the half-degree prefilter of a Houston drawing, which several
        // Texas and UTM systems pass: the worst case for the nearest-photo search.
        let cells: Vec<Pt> = (0..100_000)
            .map(|i| {
                [
                    -95.6 + (i % 400) as f64 * 0.001,
                    29.6 + (i / 400) as f64 * 0.0008,
                ]
            })
            .collect();
        let start = std::time::Instant::now();
        let s = super::suggest(
            &cells,
            false,
            Some(around([3120040.2, 13841753.5], 200.0)),
            Units::UsSurveyFeet,
        );
        let took = start.elapsed();
        assert!(s
            .items
            .iter()
            .any(|i| i.plain.starts_with("Texas South Central")));
        eprintln!("100k dense cells over the whole catalog: {took:?} (debug build)");
        assert!(took.as_secs() < 20, "{took:?}");
    }
}
