//! Publishing a print set (#103): every included area of one set as a sheet of one PDF, in the
//! set's order, with an optional key page first that outlines and numbers each sheet's area.
//!
//! The window sends the set, the areas it showed with their revisions, and the photos and
//! drawings it showed, as for a single page. [`prepare_publish`] reads the set and the content in
//! one read transaction and refuses the file if the set's included areas, their order or any of
//! their settings differ from what the window showed. Saving then uses the same path as a single
//! page (`job::publish`).

use super::job::{freeze_content, suggested_name, DrawingRef, PhotoRef, Prepared, PAGE_BUDGET};
use super::{
    centre, fixed_extent, render_pages, Extent, Marker, Outline, Page, Paper, Path as ScenePath,
    Scene, MAX_LAT,
};
use crate::cad::Fill;
use crate::db::{Store, StoreError};
use crate::print::areas::PrintArea;
use serde::Deserialize;

/// Most sheets one file holds, not counting the key page.
pub const MAX_SHEETS: usize = 50;
/// Share of the sheets' combined area added on each side of the key page's map.
const KEY_PAD: f64 = 0.05;

/// One area the window showed and the revision it showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AreaRef {
    pub id: i64,
    pub revision: i64,
}

/// Paper and orientation for the key page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageChoice {
    pub paper: Paper,
    pub landscape: bool,
}

/// What the window may ask for when publishing a set. Every field is typed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublishRequest {
    pub set_id: i64,
    pub title: String,
    pub margin_pt: f64,
    /// The key page's paper, or `None` for no key page.
    pub key_page: Option<PageChoice>,
    /// The set's included areas in sheet order, as shown.
    pub areas: Vec<AreaRef>,
    pub photos: Vec<PhotoRef>,
    pub drawings: Vec<DrawingRef>,
}

fn areas_changed() -> String {
    "The print set's areas changed since it was shown. Refresh and try again.".into()
}

/// "1\" = 20' (1:240)" for the feet scales, "1:500" and "1:1,000" for the metric ones.
pub fn scale_label(scale: u32) -> String {
    match scale {
        240 => "1\" = 20' (1:240)".into(),
        480 => "1\" = 40' (1:480)".into(),
        600 => "1\" = 50' (1:600)".into(),
        1200 => "1\" = 100' (1:1,200)".into(),
        1000 => "1:1,000".into(),
        other => format!("1:{other}"),
    }
}

/// The extent a sheet prints: its stored box when fitted, or the box that fills this page at
/// its scale around the stored centre (the margin may differ from the one it was saved with).
fn sheet_extent(area: &PrintArea, page: Page) -> Result<Extent, String> {
    match area.scale {
        None => Ok(area.extent),
        Some(scale) => {
            let (lon, lat) = centre(area.extent);
            fixed_extent(lon, lat, page, scale).map_err(|e| format!("{}: {e}", area.name))
        }
    }
}

/// One box around every sheet, with a little room on each side. Longitudes are taken on the
/// copy of the world nearest the first sheet, so sheets either side of the date line stay
/// together.
fn key_extent(sheets: &[Extent]) -> Extent {
    let base = (sheets[0].west + sheets[0].east) / 2.0;
    let (mut west, mut east) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut south, mut north) = (f64::INFINITY, f64::NEG_INFINITY);
    for e in sheets {
        let shift = ((base - (e.west + e.east) / 2.0) / 360.0).round() * 360.0;
        west = west.min(e.west + shift);
        east = east.max(e.east + shift);
        south = south.min(e.south);
        north = north.max(e.north);
    }
    let (pad_x, pad_y) = ((east - west) * KEY_PAD, (north - south) * KEY_PAD);
    let (mut west, mut east) = (west - pad_x, east + pad_x);
    if east - west > 360.0 {
        let middle = (west + east) / 2.0;
        (west, east) = (middle - 180.0, middle + 180.0);
    }
    Extent {
        west,
        east,
        south: (south - pad_y).max(-MAX_LAT),
        north: (north + pad_y).min(MAX_LAT),
    }
}

/// Whether a longitude range overlaps another on any copy of the world.
fn overlaps_lon(lo: f64, hi: f64, e: &Extent) -> bool {
    (-3..=3).any(|k| {
        let shift = f64::from(k) * 360.0;
        lo + shift <= e.east && hi + shift >= e.west
    })
}

/// The photos that could fall on a page with this extent.
fn photos_in(photos: &[Marker], e: &Extent) -> Vec<Marker> {
    photos
        .iter()
        .filter(|p| p.lat >= e.south && p.lat <= e.north && overlaps_lon(p.lon, p.lon, e))
        .copied()
        .collect()
}

/// The drawing paths that could put anything on a page with this extent. A filled area is kept
/// or dropped whole with its holes. The composer clips each page to its map, so keeping a path
/// that turns out not to show changes nothing on the page; this only saves copying every path
/// onto every sheet.
fn paths_in(paths: &[ScenePath], e: &Extent) -> Vec<ScenePath> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < paths.len() {
        let group = 1 + if paths[i].fill == Fill::Outer {
            paths[i + 1..]
                .iter()
                .take_while(|h| h.fill == Fill::Hole)
                .count()
        } else {
            0
        };
        let members = &paths[i..i + group];
        let (mut lo, mut hi, mut south, mut north) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for p in members.iter().flat_map(|m| &m.points) {
            lo = lo.min(p[0]);
            hi = hi.max(p[0]);
            south = south.min(p[1]);
            north = north.max(p[1]);
        }
        if south <= e.north && north >= e.south && overlaps_lon(lo, hi, e) {
            out.extend_from_slice(members);
        }
        i += group;
    }
    out
}

/// Reads the set and the shown content, and composes one file: the key page if asked for, then
/// a sheet per included area in the set's order.
pub fn prepare_publish(store: &Store, request: &PublishRequest) -> Result<Prepared, String> {
    if request.areas.is_empty() {
        return Err("Include at least one area in the set to publish it.".into());
    }
    if request.areas.len() > MAX_SHEETS {
        return Err(format!(
            "A set can publish at most {MAX_SHEETS} areas at once. Leave some out and publish \
             the rest separately."
        ));
    }
    let _read = store
        .conn()
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;
    let set = store.print_set(request.set_id).map_err(|e| match e {
        StoreError::UnknownId(_) => {
            "This print set was removed. Refresh and try again.".to_string()
        }
        other => other.to_string(),
    })?;
    let included: Vec<&PrintArea> = set.areas.iter().filter(|a| a.included).collect();
    let shown: Vec<AreaRef> = included
        .iter()
        .map(|a| AreaRef {
            id: a.id,
            revision: a.revision,
        })
        .collect();
    if shown != request.areas {
        return Err(areas_changed());
    }
    let (photos, drawings) =
        freeze_content(store, &request.photos, &request.drawings, PAGE_BUDGET)?;

    let pages: Vec<Page> = included
        .iter()
        .map(|a| Page {
            paper: a.paper,
            landscape: a.landscape,
            margin_pt: request.margin_pt,
        })
        .collect();
    let extents = included
        .iter()
        .zip(&pages)
        .map(|(a, &page)| sheet_extent(a, page))
        .collect::<Result<Vec<_>, _>>()?;
    let count = included.len();
    let sheet = |i: usize| {
        let a = included[i];
        let how = a
            .scale
            .map_or_else(|| "fit to page".to_string(), scale_label);
        Scene {
            title: request.title.clone(),
            subtitle: format!("Sheet {} of {count}: {}, {how}", i + 1, a.name),
            attribution: Vec::new(),
            page: pages[i],
            extent: extents[i],
            photos: photos_in(&photos, &extents[i]),
            drawings: paths_in(&drawings, &extents[i]),
            outlines: Vec::new(),
        }
    };
    let key = request.key_page.map(|choice| {
        let extent = key_extent(&extents);
        Scene {
            title: request.title.clone(),
            subtitle: format!(
                "Key to {count} {}",
                if count == 1 { "sheet" } else { "sheets" }
            ),
            attribution: Vec::new(),
            page: Page {
                paper: choice.paper,
                landscape: choice.landscape,
                margin_pt: request.margin_pt,
            },
            extent,
            photos: photos_in(&photos, &extent),
            drawings: paths_in(&drawings, &extent),
            outlines: included
                .iter()
                .zip(&extents)
                .enumerate()
                .map(|(i, (a, e))| Outline {
                    number: i + 1,
                    name: a.name.clone(),
                    extent: *e,
                })
                .collect(),
        }
    });
    let scenes = key.into_iter().chain((0..count).map(sheet));
    let (pdf, summaries) = render_pages(scenes).map_err(|e| e.to_string())?;
    let title = if request.title.trim().is_empty() {
        &set.name
    } else {
        &request.title
    };
    Ok(Prepared {
        pdf,
        summaries,
        suggested_name: suggested_name(title),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::areas::AreaInput;
    use crate::print::job::tests::{library, request};
    use crate::print::preview::preview_page;
    use crate::test_support::Scratch;

    fn input(name: &str, scale: Option<u32>, included: bool) -> AreaInput {
        AreaInput {
            name: name.into(),
            extent: Extent {
                west: -73.91,
                south: 40.69,
                east: -73.89,
                north: 40.71,
            },
            paper: Paper::Letter,
            landscape: true,
            scale,
            included,
        }
    }

    /// A set with a fitted sheet, a left-out area and a sheet at 1" = 20', and the request
    /// that shows it.
    fn set_up(dir: &Scratch) -> (Store, PublishRequest) {
        let (mut s, ids, drawing) = library(dir);
        let set = s.create_print_set("Site sheets").unwrap().id;
        s.add_print_area(set, &input("North", None, true)).unwrap();
        s.add_print_area(set, &input("Skipped", None, false))
            .unwrap();
        s.add_print_area(set, &input("Detail", Some(240), true))
            .unwrap();
        let single = request(&s, &ids[..3], drawing);
        let areas = s
            .print_set(set)
            .unwrap()
            .areas
            .iter()
            .filter(|a| a.included)
            .map(|a| AreaRef {
                id: a.id,
                revision: a.revision,
            })
            .collect();
        let r = PublishRequest {
            set_id: set,
            title: "Site walk".into(),
            margin_pt: 36.0,
            key_page: Some(PageChoice {
                paper: Paper::Tabloid,
                landscape: true,
            }),
            areas,
            photos: single.photos,
            drawings: single.drawings,
        };
        (s, r)
    }

    #[test]
    fn the_request_is_typed_and_refuses_extra_fields() {
        let json = r#"{"setId":1,"title":"T","marginPt":36,"keyPage":null,
            "areas":[{"id":1,"revision":2}],"photos":[],"drawings":[]}"#;
        let r: PublishRequest = serde_json::from_str(json).unwrap();
        assert_eq!(r.areas, [AreaRef { id: 1, revision: 2 }]);
        let extra = json.replace("\"keyPage\":null", "\"keyPage\":null,\"path\":\"/x\"");
        assert!(serde_json::from_str::<PublishRequest>(&extra).is_err());
    }

    #[test]
    fn a_set_publishes_a_key_page_then_each_included_sheet_in_order() {
        let dir = Scratch::new("publish-ok");
        let (s, r) = set_up(&dir);
        let p = prepare_publish(&s, &r).unwrap();
        assert_eq!(p.summaries.len(), 3);
        assert_eq!(p.suggested_name, "Site walk.pdf");
        let text = String::from_utf8_lossy(&p.pdf);
        assert!(text.contains("/Count 3"));
        let key = text.find("(Key to 2 sheets)").unwrap();
        let first = text.find("(Sheet 1 of 2: North, fit to page)").unwrap();
        let second = text
            .find("(Sheet 2 of 2: Detail, 1\" = 20' \\(1:240\\))")
            .unwrap();
        assert!(key < first && first < second);
        assert!(!text.contains("Skipped"));
        // The key page outlines and numbers each sheet, naming it where the name fits.
        assert!(text.contains("(1 North)") && text.contains("(2)"));
        // The fitted sheet shows all three photos; the 1:240 sheet, about 60 m across, only
        // the one at its centre.
        assert_eq!(p.summaries[1].photos, 3);
        assert_eq!(p.summaries[2].photos, 1);
        let sizes: Vec<(f64, f64)> = (0..3)
            .map(|i| {
                let v = preview_page(&p.pdf, i).unwrap();
                (v.width_pt, v.height_pt)
            })
            .collect();
        assert_eq!(sizes, [(1224.0, 792.0), (792.0, 612.0), (792.0, 612.0)]);
        assert!(preview_page(&p.pdf, 3).is_err());
        // Without a key page, the sheets alone.
        let plain = PublishRequest {
            key_page: None,
            ..r
        };
        assert_eq!(prepare_publish(&s, &plain).unwrap().summaries.len(), 2);
    }

    #[test]
    fn a_fixed_scale_sheet_prints_at_its_scale() {
        let dir = Scratch::new("publish-scale");
        let (s, r) = set_up(&dir);
        let p = prepare_publish(
            &s,
            &PublishRequest {
                key_page: None,
                ..r
            },
        )
        .unwrap();
        let detail = &p.summaries[1];
        // 1:240 fills the letter page's map box exactly: 720 x 468 points.
        assert!((detail.map_box[2] - 720.0).abs() < 1e-6, "{detail:?}");
        assert!((detail.map_box[3] - (612.0 - 72.0 - 72.0)).abs() < 1e-6);
    }

    #[test]
    fn a_set_that_changed_since_it_was_shown_is_refused() {
        let dir = Scratch::new("publish-changed");
        let (s, r) = set_up(&dir);
        let set = s.print_set(r.set_id).unwrap();
        // An area edited since.
        let first = set.areas[0].clone();
        s.update_print_area(first.id, &input("North", None, true))
            .unwrap();
        assert!(prepare_publish(&s, &r).unwrap_err().contains("changed"));
        let mut fresh = r.clone();
        fresh.areas[0].revision += 1;
        assert!(prepare_publish(&s, &fresh).is_ok());
        // Another order, or a left-out area asked for.
        let mut swapped = fresh.clone();
        swapped.areas.reverse();
        assert!(prepare_publish(&s, &swapped)
            .unwrap_err()
            .contains("changed"));
        let mut extra = fresh.clone();
        extra.areas.insert(
            1,
            AreaRef {
                id: set.areas[1].id,
                revision: set.areas[1].revision,
            },
        );
        assert!(prepare_publish(&s, &extra).unwrap_err().contains("changed"));
        // Nothing to print, too many sheets, or a set that is gone.
        let none = PublishRequest {
            areas: vec![],
            ..fresh.clone()
        };
        assert!(prepare_publish(&s, &none).is_err());
        let many = PublishRequest {
            areas: vec![fresh.areas[0]; MAX_SHEETS + 1],
            ..fresh.clone()
        };
        assert!(prepare_publish(&s, &many).unwrap_err().contains("at most"));
        s.delete_print_set(fresh.set_id).unwrap();
        assert!(prepare_publish(&s, &fresh).unwrap_err().contains("removed"));
    }

    #[test]
    fn the_key_page_keeps_sheets_either_side_of_the_date_line_together() {
        let e = |west: f64, east: f64| Extent {
            west,
            south: 0.0,
            east,
            north: 1.0,
        };
        let k = key_extent(&[e(179.0, 179.5), e(-179.5, -179.0)]);
        assert!(k.west < 179.0 && k.west > 178.0, "{k:?}");
        assert!(k.east > 181.0 && k.east < 182.0, "{k:?}");
        assert!(k.south < 0.0 && k.north > 1.0);
        let world = key_extent(&[e(-179.0, 0.0), e(0.0, 179.0)]);
        assert!(world.east - world.west <= 360.0);
    }

    #[test]
    fn only_drawing_paths_near_a_sheet_are_copied_onto_it_and_areas_keep_their_holes() {
        let path = |lon: f64, fill: Fill| ScenePath {
            points: vec![[lon, 0.0], [lon + 0.1, 0.1], [lon, 0.1]],
            closed: true,
            fill,
            colour: [0, 0, 0],
        };
        let paths = [
            path(0.0, Fill::Outer),
            path(5.0, Fill::Hole),
            path(50.0, Fill::None),
            path(359.95, Fill::None),
        ];
        let sheet = Extent {
            west: -0.5,
            south: -0.5,
            east: 0.5,
            north: 0.5,
        };
        let kept = paths_in(&paths, &sheet);
        // The area and its hole together, the far line left off, the line a turn east kept.
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[1].fill, Fill::Hole);
        assert_eq!(kept[2].points[0][0], 359.95);
        let far = Marker {
            id: 1,
            lon: 50.0,
            lat: 0.0,
        };
        let near = Marker { id: 2, ..far };
        let near = Marker { lon: 0.1, ..near };
        assert_eq!(photos_in(&[far, near], &sheet), [near]);
    }

    #[test]
    fn scales_are_labelled_as_a_surveyor_writes_them() {
        assert_eq!(scale_label(240), "1\" = 20' (1:240)");
        assert_eq!(scale_label(1200), "1\" = 100' (1:1,200)");
        assert_eq!(scale_label(500), "1:500");
        assert_eq!(scale_label(1000), "1:1,000");
    }
}
