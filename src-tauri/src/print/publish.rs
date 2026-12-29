//! Publishing a print set (#103): every included area of one set as a sheet of one PDF, in the
//! set's order, with an optional key page first that outlines and numbers each sheet's area.
//!
//! The window sends the set, the areas it showed with their revisions, and the photos and
//! drawings it showed, as for a single page. [`prepare_publish`] reads the set and the content in
//! one read transaction and refuses the file if the set's included areas, their order or any of
//! their settings differ from what the window showed. The prepared file stays bound to those
//! areas and revisions: saving checks them again ([`still_current`]) and refuses a file whose
//! set changed after it was previewed. Saving otherwise uses the same path as a single page
//! (`job::publish`).
//!
//! Every page uses the sheet margin [`SHEET_MARGIN_PT`], the one a fixed-scale area is sized
//! with when it is saved, so the stored box is the printed box.

use super::imagery::ImageryChoice;
use super::items::Items;
use super::job::freeze_items;
use super::job::{
    freeze_content, suggested_name, Draft, DrawingRef, PhotoRef, Prepared, PAGE_BUDGET,
};
use super::pdf::{fit_text, text_width};
use super::PageItems;
use super::{
    filled_extent, subtitle_room, turned_extent, Extent, Margin, Marker, Outline, Page, Paper,
    Path as ScenePath, Scene, MAX_LAT, SUBTITLE_PT,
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

/// Paper, orientation and margin for the key page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageChoice {
    pub paper: Paper,
    pub landscape: bool,
    pub margin: Margin,
}

/// The set and the included areas, in order and at their revisions, that a prepared file was
/// made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub set_id: i64,
    pub areas: Vec<AreaRef>,
}

/// What the window may ask for when publishing a set. Every field is typed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublishRequest {
    pub set_id: i64,
    pub title: String,
    /// The key page's paper, or `None` for no key page.
    pub key_page: Option<PageChoice>,
    /// The set's included areas in sheet order, as shown.
    pub areas: Vec<AreaRef>,
    pub photos: Vec<PhotoRef>,
    pub drawings: Vec<DrawingRef>,
    /// The online map to print under every page, or `None` for pages on white.
    #[serde(default)]
    pub imagery: Option<ImageryChoice>,
    /// The same extras on every page.
    #[serde(default)]
    pub items: PageItems,
}

fn areas_changed() -> String {
    "The sheet set's areas changed since it was shown. Refresh and try again.".into()
}

/// The set's included areas, in order, at their current revisions.
fn included_now(store: &Store, set_id: i64) -> Result<(Vec<PrintArea>, String), String> {
    let set = store.print_set(set_id).map_err(|e| match e {
        StoreError::UnknownId(_) => {
            "This sheet set was removed. Refresh and try again.".to_string()
        }
        other => other.to_string(),
    })?;
    let included = set.areas.into_iter().filter(|a| a.included).collect();
    Ok((included, set.name))
}

fn refs(areas: &[PrintArea]) -> Vec<AreaRef> {
    areas
        .iter()
        .map(|a| AreaRef {
            id: a.id,
            revision: a.revision,
        })
        .collect()
}

/// Refuses a prepared file whose set changed after it was made: an included area edited,
/// left out, added, removed or moved, or the set deleted. Other sets do not matter.
pub fn still_current(store: &Store, binding: &Binding) -> Result<(), String> {
    let stale = || {
        "The sheet set changed after this preview was made. Prepare the pages again, then save."
            .to_string()
    };
    let (included, _) = included_now(store, binding.set_id).map_err(|_| stale())?;
    if refs(&included) == binding.areas {
        Ok(())
    } else {
        Err(stale())
    }
}

/// "Sheet 2 of 5: name, scale", with the name shortened, if it must be, so the scale is never
/// cut off.
fn sheet_subtitle(number: usize, count: usize, name: &str, how: &str, page: Page) -> String {
    let prefix = format!("Sheet {number} of {count}: ");
    let suffix = format!(", {how}");
    let room =
        subtitle_room(page) - text_width(&prefix, SUBTITLE_PT) - text_width(&suffix, SUBTITLE_PT);
    format!(
        "{prefix}{}{suffix}",
        fit_text(name, SUBTITLE_PT, room.max(0.0))
    )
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

/// The shortest run of longitude that covers every sheet, as west and east with west in
/// [-180, 180): the circle minus its widest gap between sheets. With no gap, the whole world,
/// centred on the first sheet.
fn covering_arc(sheets: &[Extent]) -> (f64, f64) {
    let whole = || {
        let c = (sheets[0].west + sheets[0].east) / 2.0;
        (c - 180.0, c + 180.0)
    };
    // Each sheet on the circle [0, 360), a sheet that passes 360 split in two at that seam, so
    // no run reaches past the seam and none can hide another across it.
    let mut runs: Vec<(f64, f64)> = Vec::new();
    for e in sheets {
        let width = e.east - e.west;
        if width >= 360.0 {
            return whole();
        }
        let w = e.west.rem_euclid(360.0);
        if w + width > 360.0 {
            runs.push((w, 360.0));
            runs.push((0.0, w + width - 360.0));
        } else {
            runs.push((w, w + width));
        }
    }
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (w, e) in runs {
        match merged.last_mut() {
            Some(last) if w <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((w, e)),
        }
    }
    // The widest gap, the one after the last run reaching round to the first.
    let n = merged.len();
    let (mut gap, mut after) = (f64::NEG_INFINITY, 0);
    for i in 0..n {
        let next = if i + 1 < n {
            merged[i + 1].0
        } else {
            merged[0].0 + 360.0
        };
        if next - merged[i].1 > gap {
            gap = next - merged[i].1;
            after = i;
        }
    }
    if gap <= 0.0 {
        return whole();
    }
    let (west, east) = if after + 1 < n {
        (merged[after + 1].0, merged[after].1 + 360.0)
    } else {
        (merged[0].0, merged[n - 1].1)
    };
    let turns = ((west + 180.0) / 360.0).floor() * 360.0;
    (west - turns, east - turns)
}

/// One box around every sheet, with a little room on each side, never more than once around
/// the world. The composer draws each sheet's outline on the copy of the world nearest the
/// middle of this box, which is the copy inside it.
fn key_extent(sheets: &[Extent]) -> Extent {
    let (west, east) = covering_arc(sheets);
    let south = sheets.iter().map(|e| e.south).fold(f64::INFINITY, f64::min);
    let north = sheets
        .iter()
        .map(|e| e.north)
        .fold(f64::NEG_INFINITY, f64::max);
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

/// A latitude as the map draws it: beyond the map's limit is drawn at the limit.
fn drawn_lat(lat: f64) -> f64 {
    lat.clamp(-MAX_LAT, MAX_LAT)
}

/// The photos that could fall on a page with this extent. Latitudes are compared as the
/// composer draws them, so a photo beyond the map's limit stays on a sheet that reaches it.
fn photos_in(photos: &[Marker], e: &Extent) -> Vec<Marker> {
    let (south, north) = (drawn_lat(e.south), drawn_lat(e.north));
    photos
        .iter()
        .filter(|p| {
            let lat = drawn_lat(p.lat);
            lat >= south && lat <= north && overlaps_lon(p.lon, p.lon, e)
        })
        .copied()
        .collect()
}

/// The drawing paths that could put anything on a page with this extent. A filled area is kept
/// or dropped whole with its holes. The composer clips each page to its map, so keeping a path
/// that turns out not to show changes nothing on the page; this only saves copying every path
/// onto every sheet. Latitudes are compared as the composer draws them, as for photos.
fn paths_in(paths: &[ScenePath], e: &Extent) -> Vec<ScenePath> {
    let (lat_lo, lat_hi) = (drawn_lat(e.south), drawn_lat(e.north));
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
            south = south.min(drawn_lat(p[1]));
            north = north.max(drawn_lat(p[1]));
        }
        if south <= lat_hi && north >= lat_lo && overlaps_lon(lo, hi, e) {
            out.extend_from_slice(members);
        }
        i += group;
    }
    out
}

/// The photos and drawings of a published set, read once and shared by every page: each page
/// takes the ones it may show only while it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    photos: Vec<Marker>,
    drawings: Vec<ScenePath>,
}

impl Content {
    /// The photos that could show within `extent`.
    pub(super) fn near(&self, extent: &Extent) -> Vec<Marker> {
        photos_in(&self.photos, extent)
    }

    /// Puts on `scene` the photos and paths that could show within its extent.
    pub(super) fn fill(&self, scene: &mut Scene) {
        let shown = turned_extent(scene.extent, scene.bearing);
        scene.photos = photos_in(&self.photos, &shown);
        scene.drawings = paths_in(&self.drawings, &shown);
    }
}

/// Reads the set and the shown content, and composes one file: the key page if asked for, then
/// a sheet per included area in the set's order. No map imagery.
pub fn prepare_publish(store: &Store, request: &PublishRequest) -> Result<Prepared, String> {
    draft_publish(store, request)?.render()
}

/// Reads the set and the shown content into the pages to draw, as `prepare_publish` composes them.
pub fn draft_publish(store: &Store, request: &PublishRequest) -> Result<Draft, String> {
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
    let (included, set_name) = included_now(store, request.set_id)?;
    if refs(&included) != request.areas {
        return Err(areas_changed());
    }
    let google = request
        .imagery
        .as_ref()
        .is_some_and(|c| c.source.starts_with("google"));
    if google && included.iter().any(|a| a.bearing != 0.0) {
        return Err(
            "Google's map can't be turned. Turn the areas north up, or pick another map.".into(),
        );
    }
    let (photos, drawings) =
        freeze_content(store, &request.photos, &request.drawings, PAGE_BUDGET)?;

    let items = freeze_items(store, &request.items, &photos)?;
    let pages: Vec<Page> = included.iter().map(PrintArea::page).collect();
    let extents: Vec<Extent> = included.iter().map(|a| a.extent).collect();
    let shown: Vec<Extent> = included
        .iter()
        .map(|a| turned_extent(a.extent, a.bearing))
        .collect();
    let count = included.len();
    let sheet = |i: usize| {
        let a = &included[i];
        let how = a
            .scale
            .map_or_else(|| "fit to page".to_string(), scale_label);
        // A fitted area gets more map around it to fill the page's map box, with its own frame
        // drawn so the sheet still shows which area it is. A fixed-scale area already has the
        // box's shape and fills it.
        let extent = filled_extent(extents[i], pages[i]);
        let outlines = if extent == extents[i] {
            Vec::new()
        } else {
            vec![Outline {
                number: i + 1,
                name: a.name.clone(),
                extent: extents[i],
                bearing: a.bearing,
            }]
        };
        Scene {
            title: request.title.clone(),
            subtitle: sheet_subtitle(i + 1, count, &a.name, &how, pages[i]),
            attribution: Vec::new(),
            page: pages[i],
            extent,
            bearing: a.bearing,
            photos: Vec::new(),
            drawings: Vec::new(),
            backdrop: None,
            map_credit: None,
            outlines,
            items: items.clone(),
        }
    };
    let key = request.key_page.map(|choice| {
        let page = Page {
            paper: choice.paper,
            landscape: choice.landscape,
            margin_pt: choice.margin.pt(),
        };
        Scene {
            title: request.title.clone(),
            subtitle: format!(
                "Key to {count} {}",
                if count == 1 { "sheet" } else { "sheets" }
            ),
            attribution: Vec::new(),
            page,
            extent: filled_extent(key_extent(&shown), page),
            bearing: 0.0,
            photos: Vec::new(),
            drawings: Vec::new(),
            backdrop: None,
            map_credit: None,
            outlines: included
                .iter()
                .zip(&extents)
                .enumerate()
                .map(|(i, (a, e))| Outline {
                    number: i + 1,
                    name: a.name.clone(),
                    extent: *e,
                    bearing: a.bearing,
                })
                .collect(),
            items: Items {
                plain_dots: true,
                ..items.clone()
            },
        }
    });
    let scenes = key.into_iter().chain((0..count).map(sheet)).collect();
    let title = if request.title.trim().is_empty() {
        &set_name
    } else {
        &request.title
    };
    Ok(Draft {
        scenes,
        content: Some(Content { photos, drawings }),
        suggested_name: suggested_name(title),
        binding: Some(Binding {
            set_id: request.set_id,
            areas: request.areas.clone(),
        }),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::print::areas::{AreaInput, DEFAULT_MARGIN};
    use crate::print::ids_on_page;
    use crate::print::job::tests::{library, request};
    use crate::print::preview::preview_page;
    use crate::print::render;
    use crate::test_support::Scratch;

    fn input(name: &str, scale: Option<u32>, included: bool) -> AreaInput {
        AreaInput {
            bearing: 0.0,
            name: name.into(),
            extent: Extent {
                west: -73.91,
                south: 40.69,
                east: -73.89,
                north: 40.71,
            },
            paper: Paper::Letter,
            landscape: true,
            margin: DEFAULT_MARGIN,
            scale,
            included,
        }
    }

    /// A set with a fitted sheet, a left-out area and a sheet at 1" = 20', and the request
    /// that shows it.
    pub(crate) fn set_up(dir: &Scratch) -> (Store, PublishRequest) {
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
            key_page: Some(PageChoice {
                paper: Paper::Tabloid,
                landscape: true,
                margin: DEFAULT_MARGIN,
            }),
            areas,
            photos: single.photos,
            imagery: None,
            drawings: single.drawings,
            items: Default::default(),
        };
        (s, r)
    }

    #[test]
    fn overlapping_sheets_share_one_copy_of_the_drawings_until_each_is_drawn() {
        let dir = Scratch::new("publish-shared");
        let (mut s, mut r) = set_up(&dir);
        // Fill the set to the sheet limit with areas over the same ground as the first.
        while r.areas.len() < MAX_SHEETS {
            let a = s
                .add_print_area(
                    r.set_id,
                    &input(&format!("North {}", r.areas.len()), None, true),
                )
                .unwrap();
            r.areas.push(AreaRef {
                id: a.id,
                revision: a.revision,
            });
        }
        let draft = draft_publish(&s, &r).unwrap();
        assert_eq!(
            draft.scenes.len(),
            MAX_SHEETS + 1,
            "key page and every sheet"
        );
        // Nothing is copied onto a page before it is drawn: the frozen content is held once.
        assert!(draft
            .scenes
            .iter()
            .all(|sc| sc.drawings.is_empty() && sc.photos.is_empty()));
        let content = draft.content.clone().unwrap();
        assert!(!content.drawings.is_empty());
        let mut first = draft.scenes[1].clone();
        content.fill(&mut first);
        assert!(
            !first.drawings.is_empty(),
            "the sheet takes its paths when drawn"
        );
        let p = draft.render().unwrap();
        assert_eq!(p.summaries.len(), MAX_SHEETS + 1);
        // The overlapping sheets show the same paths as the first one.
        let north = p.summaries[1].paths;
        assert!(north > 0);
        assert!(p.summaries[3..].iter().all(|sum| sum.paths == north));
    }

    #[test]
    fn the_request_is_typed_and_refuses_extra_fields() {
        let json = r#"{"setId":1,"title":"T","keyPage":null,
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
    fn progress_counts_each_page_and_leaves_the_last_step_to_the_answer() {
        use crate::print::progress::{tests::watched, Stage, LAST, PAGE};
        let dir = Scratch::new("publish-progress");
        let (s, r) = set_up(&dir);
        let draft = draft_publish(&s, &r).unwrap();
        let work = draft.scenes.len() * PAGE;
        let seen = watched(|m| {
            m.expect(work + LAST);
            draft.render_with(m).unwrap();
            // Whatever was held back as too soon after another report.
            m.begin(Stage::Pages);
        });
        assert_eq!((seen[0].stage, seen[0].fraction), (Stage::Pages, 0.0));
        let done = work as f64 / (work + LAST) as f64;
        assert_eq!(seen.last().unwrap().fraction, done);
        assert!(done < 1.0);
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
        // 1:240 fills the letter page's map box exactly: inside half-inch margins, a 30 point
        // title band and a 44 point footer, rounded down to eighths of an inch (10 x 6.375).
        assert!(
            (detail.map_box[2] - (792.0 - 72.0)).abs() < 1e-6,
            "{detail:?}"
        );
        assert!((detail.map_box[3] - 459.0).abs() < 1e-6, "{detail:?}");
    }

    #[test]
    fn each_sheet_and_the_key_page_use_their_own_margin() {
        let dir = Scratch::new("publish-margin");
        let (s, mut r) = set_up(&dir);
        let set = s.print_set(r.set_id).unwrap();
        // The fitted sheet gets a quarter inch, the 1:240 sheet 25 mm, the key page an inch.
        for a in set.areas.iter().filter(|a| a.included) {
            let mut changed = input(&a.name, a.scale, a.included);
            changed.margin = if a.scale.is_some() {
                Margin::Mm25
            } else {
                Margin::In025
            };
            s.update_print_area(a.id, &changed).unwrap();
        }
        r.areas = s
            .print_set(r.set_id)
            .unwrap()
            .areas
            .iter()
            .filter(|a| a.included)
            .map(|a| AreaRef {
                id: a.id,
                revision: a.revision,
            })
            .collect();
        r.key_page = Some(PageChoice {
            paper: Paper::Letter,
            landscape: true,
            margin: Margin::In100,
        });
        let p = prepare_publish(&s, &r).unwrap();
        // Each map box is the width inside its page's margin in whole eighths of an inch, centred.
        for (summary, m) in p.summaries.iter().zip([72.0, 18.0, 25.0 * 72.0 / 25.4]) {
            let room = 792.0 - 2.0 * m;
            let wide = f64::floor(room / 9.0 + 1e-6) * 9.0;
            assert!((summary.map_box[2] - wide).abs() < 1e-6, "{summary:?}");
            let left = m + (room - wide) / 2.0;
            assert!((summary.map_box[0] - left).abs() < 1e-6, "{summary:?}");
        }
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

    fn lon(west: f64, east: f64) -> Extent {
        Extent {
            west,
            south: 0.0,
            east,
            north: 1.0,
        }
    }

    /// Whether each sheet, on the copy of the world nearest the key's middle (the copy the
    /// composer draws), lies inside the key's box.
    fn all_inside(key: &Extent, sheets: &[Extent]) -> bool {
        let middle = (key.west + key.east) / 2.0;
        sheets.iter().all(|e| {
            let shift = ((middle - (e.west + e.east) / 2.0) / 360.0).round() * 360.0;
            e.west + shift >= key.west - 1e-9 && e.east + shift <= key.east + 1e-9
        })
    }

    #[test]
    fn the_key_page_covers_its_sheets_on_the_shortest_run_of_longitude() {
        // Either side of the date line: the two degrees they span, not the whole world.
        let pair = [lon(179.0, 179.5), lon(-179.5, -179.0)];
        let k = key_extent(&pair);
        assert!(k.east - k.west < 2.5 && all_inside(&k, &pair), "{k:?}");
        assert!(k.south < 0.0 && k.north > 1.0);
        // Three sheets that fit in 187 degrees, whichever sheet comes first.
        let three = [lon(-1.0, 1.0), lon(174.0, 184.0), lon(176.0, 186.0)];
        for first in 0..3 {
            let mut order = three.to_vec();
            order.rotate_left(first);
            let k = key_extent(&order);
            assert!(k.east - k.west < 187.0 * 1.11, "{k:?}");
            assert!(all_inside(&k, &order), "{k:?}");
            assert!(k.west >= -180.0 && k.west < 180.0);
        }
        // Sheets all around the world: the whole world, no wider.
        let world = [lon(-180.0, -60.0), lon(-70.0, 60.0), lon(50.0, 190.0)];
        let k = key_extent(&world);
        assert!((k.east - k.west - 360.0).abs() < 1e-9, "{k:?}");
        // A sheet holding another, the outer one crossing 0 degrees (350 to 400 once moved onto
        // the circle), and two overlapping sheets across the date line, in both orders.
        for (a, b, span) in [
            (lon(-10.0, 40.0), lon(10.0, 30.0), 50.0),
            (lon(170.0, 200.0), lon(-175.0, -150.0), 40.0),
            (lon(-200.0, -170.0), lon(150.0, 185.0), 40.0),
        ] {
            for pair in [[a, b], [b, a]] {
                assert_eq!(
                    covering_arc(&pair).1 - covering_arc(&pair).0,
                    span,
                    "{pair:?}"
                );
                let k = key_extent(&pair);
                assert!(all_inside(&k, &pair), "{pair:?} {k:?}");
            }
        }
    }

    /// The shortest covering run found by trying each sheet's west edge as the start: from
    /// there, each sheet is taken on its first copy at or past the start.
    fn shortest_by_trying(sheets: &[Extent]) -> f64 {
        sheets
            .iter()
            .map(|s| {
                sheets
                    .iter()
                    .map(|e| s.west + (e.west - s.west).rem_euclid(360.0) + (e.east - e.west))
                    .fold(f64::NEG_INFINITY, f64::max)
                    - s.west
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn the_covering_run_is_the_shortest_that_holds_every_sheet() {
        // A fixed, repeatable spread of sheets: wide and narrow, crossing the date line and 0
        // degrees, some holding others.
        let mut seed: u64 = 0x5eed;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..500 {
            let count = 1 + (next() * 5.0) as usize;
            let sheets: Vec<Extent> = (0..count)
                .map(|_| {
                    let west = -180.0 + next() * 360.0;
                    let width = 0.01 + next().powi(3) * 200.0;
                    lon(west, west + width)
                })
                .collect();
            let (west, east) = covering_arc(&sheets);
            assert!((-180.0..180.0).contains(&west), "{sheets:?}");
            let key = Extent {
                west,
                south: 0.0,
                east,
                north: 1.0,
            };
            let shortest = shortest_by_trying(&sheets);
            if shortest < 360.0 {
                // Every sheet whole inside the run (when they cover the world, one is always
                // cut at its edge, and the key page draws it on both sides instead).
                assert!(all_inside(&key, &sheets), "{sheets:?} {key:?}");
                assert!(
                    (east - west - shortest).abs() < 1e-9,
                    "{sheets:?}: {} vs {shortest}",
                    east - west
                );
            } else {
                assert!((east - west - 360.0).abs() < 1e-9, "{sheets:?}");
            }
        }
    }

    /// The key page's outline rectangles and labels, read back from its content: rectangles
    /// drawn at the outline width, and text at the outline size.
    /// A label's x, y and text.
    type Label = (f64, f64, String);

    fn key_marks(pdf: &[u8]) -> (Vec<[f64; 4]>, Vec<Label>) {
        let text = String::from_utf8_lossy(pdf);
        let start = text.find("stream\n").unwrap();
        let end = text[start..].find("endstream").unwrap() + start;
        let mut rects = Vec::new();
        let mut labels = Vec::new();
        let mut outlining = false;
        let mut lines = text[start..end].lines().peekable();
        while let Some(line) = lines.next() {
            if line == "1.25 w" {
                outlining = true;
            } else if outlining && line.ends_with(" re") && lines.peek() == Some(&"S") {
                let n: Vec<f64> = line
                    .split(' ')
                    .take(4)
                    .map(|v| v.parse().unwrap())
                    .collect();
                rects.push([n[0], n[1], n[2], n[3]]);
            } else if line.ends_with(" w") {
                outlining = false;
            }
            if let Some(rest) = line.strip_prefix("BT /F1 9 Tf ") {
                let parts: Vec<&str> = rest.splitn(4, ' ').collect();
                let label = parts[3].trim_end_matches(" Tj ET");
                labels.push((
                    parts[0].parse().unwrap(),
                    parts[1].parse().unwrap(),
                    label.trim_matches(|c| c == '(' || c == ')').to_string(),
                ));
            }
        }
        (rects, labels)
    }

    fn key_page_for(sheets: &[Extent]) -> (Vec<u8>, [f64; 4]) {
        let dir = Scratch::new("publish-key");
        let (mut s, _, _) = library(&dir);
        let set = s.create_print_set("Key test").unwrap().id;
        for (i, e) in sheets.iter().enumerate() {
            let mut a = input(&format!("Area {}", i + 1), None, true);
            a.extent = *e;
            s.add_print_area(set, &a).unwrap();
        }
        let areas = s
            .print_set(set)
            .unwrap()
            .areas
            .iter()
            .map(|a| AreaRef {
                id: a.id,
                revision: a.revision,
            })
            .collect();
        let r = PublishRequest {
            set_id: set,
            title: "Key".into(),
            key_page: Some(PageChoice {
                paper: Paper::Tabloid,
                landscape: true,
                margin: DEFAULT_MARGIN,
            }),
            areas,
            photos: vec![],
            imagery: None,
            drawings: vec![],
            items: Default::default(),
        };
        let p = prepare_publish(&s, &r).unwrap();
        (p.pdf, p.summaries[0].map_box)
    }

    #[test]
    fn key_page_outlines_and_labels_have_a_white_casing_under_them() {
        // #192: thin blue frames and labels were hard to read over dark imagery.
        let three = [lon(-1.0, 1.0), lon(174.0, 184.0), lon(176.0, 186.0)];
        let (pdf, _) = key_page_for(&three);
        let (blue, labels) = key_marks(&pdf);
        let text = String::from_utf8_lossy(&pdf);
        let start = text.find("stream\n").unwrap();
        let end = text[start..].find("endstream").unwrap() + start;
        let lines: Vec<&str> = text[start..end].lines().collect();
        let (mut width, mut white_fill) = ("", false);
        let (mut casing, mut frames, mut boxes) = (Vec::new(), Vec::new(), Vec::new());
        let mut first_text = None;
        for (i, w) in lines.windows(2).enumerate() {
            let (line, next) = (w[0], w[1]);
            if let Some(v) = line.strip_suffix(" w") {
                width = v;
            }
            if line.ends_with(" rg") {
                white_fill = line == "1 1 1 rg";
            }
            if line.starts_with("BT ") && first_text.is_none() {
                first_text = Some(i);
            }
            if let Some(r) = line.strip_suffix(" re") {
                let n: Vec<f64> = r.split(' ').map(|v| v.parse().unwrap()).collect();
                let r = [n[0], n[1], n[2], n[3]];
                if width == "3.25" && next == "S" {
                    casing.push((r, i));
                } else if width == "1.25" && next == "S" {
                    frames.push((r, i));
                } else if white_fill && next == "f" && first_text.is_none() {
                    // Boxes after the first text belong to the scale bar and north arrow.
                    boxes.push((r, i));
                }
            }
        }
        let first_frame = frames.iter().map(|(_, i)| *i).min().unwrap();
        let last_frame = frames.iter().map(|(_, i)| *i).max().unwrap();
        let first_text = first_text.unwrap();
        // Every blue frame has a white one of the same size drawn before it.
        assert_eq!(casing.len(), blue.len(), "{casing:?} {blue:?}");
        for b in &blue {
            assert!(casing.iter().any(|(c, _)| c == b), "{b:?} has no casing");
        }
        assert!(casing.iter().all(|(_, i)| *i < first_frame));
        // Every label sits on a white box drawn after all the blue frames and before the text, so a
        // frame of an overlapping sheet never crosses a label (review PRINT-198-1).
        assert_eq!(boxes.len(), labels.len(), "{boxes:?} {labels:?}");
        assert!(boxes
            .iter()
            .all(|(_, i)| last_frame < *i && *i < first_text));
        for (x, y, _) in &labels {
            assert!(
                boxes.iter().any(|([bx, by, bw, bh], _)| *bx < *x
                    && *by < *y
                    && *x < bx + bw
                    && *y + 6.0 < by + bh),
                "label at {x},{y} has no box"
            );
        }
        // The overlapping sheets really do put a frame edge through another sheet's label box.
        let crosses = |[fx, fy, fw, fh]: [f64; 4], [bx, by, bw, bh]: [f64; 4]| {
            let across = |v: f64, lo: f64, len: f64| lo < v && v < lo + len;
            let overlaps = |a: f64, al: f64, b: f64, bl: f64| a < b + bl && b < a + al;
            ((across(fx, bx, bw) || across(fx + fw, bx, bw)) && overlaps(fy, fh, by, bh))
                || ((across(fy, by, bh) || across(fy + fh, by, bh)) && overlaps(fx, fw, bx, bw))
        };
        assert!(
            frames
                .iter()
                .any(|(f, _)| boxes.iter().any(|(b, _)| crosses(*f, *b))),
            "{frames:?} {boxes:?}"
        );
    }

    #[test]
    fn every_outline_and_label_on_the_key_page_is_inside_its_map() {
        let three = [lon(-1.0, 1.0), lon(174.0, 184.0), lon(176.0, 186.0)];
        let (pdf, [bx, by, bw, bh]) = key_page_for(&three);
        let (rects, labels) = key_marks(&pdf);
        // Each sheet drawn whole inside the map, none cut at its edge.
        let whole: Vec<&[f64; 4]> = rects
            .iter()
            .filter(|r| r[0] >= bx - 0.01 && r[0] + r[2] <= bx + bw + 0.01)
            .collect();
        assert_eq!(whole.len(), 3, "{rects:?}");
        assert!(whole.iter().all(|r| r[2] > 5.0), "{whole:?}");
        let numbers: Vec<String> = labels
            .iter()
            .map(|l| l.2.split(' ').next().unwrap().to_string())
            .collect();
        assert_eq!(numbers, ["1", "2", "3"]);
        for (x, y, _) in &labels {
            assert!(
                *x >= bx && *x < bx + bw && *y >= by && *y < by + bh,
                "{labels:?}"
            );
        }

        // All around the world: the sheet across the map's edge shows on both sides, and every
        // label stays inside the map.
        let world = [lon(-180.0, -60.0), lon(-70.0, 60.0), lon(50.0, 190.0)];
        let (pdf, [bx, by, bw, bh]) = key_page_for(&world);
        let (rects, labels) = key_marks(&pdf);
        assert!(rects.len() > 3, "{rects:?}");
        assert_eq!(labels.len(), 3);
        for (x, y, _) in &labels {
            assert!(
                *x >= bx && *x < bx + bw && *y >= by && *y < by + bh,
                "{labels:?}"
            );
        }

        // A sheet holding another across 0 degrees: both whole inside the map.
        let held = [lon(-10.0, 40.0), lon(10.0, 30.0)];
        for order in [held, [held[1], held[0]]] {
            let (pdf, [bx, by, bw, bh]) = key_page_for(&order);
            let (rects, labels) = key_marks(&pdf);
            let whole = rects
                .iter()
                .filter(|r| r[0] >= bx - 0.01 && r[0] + r[2] <= bx + bw + 0.01)
                .count();
            assert_eq!(whole, 2, "{rects:?}");
            assert_eq!(labels.len(), 2);
            for (x, y, _) in &labels {
                assert!(*x >= bx && *x < bx + bw && *y >= by && *y < by + bh);
            }
        }

        // The pair across the date line stays a small, whole pair.
        let pair = [lon(179.0, 179.5), lon(-179.5, -179.0)];
        let (pdf, [bx, _, bw, _]) = key_page_for(&pair);
        let (rects, labels) = key_marks(&pdf);
        assert_eq!(rects.len(), 2, "{rects:?}");
        assert!(rects
            .iter()
            .all(|r| r[0] >= bx - 0.01 && r[0] + r[2] <= bx + bw + 0.01 && r[2] > 100.0));
        assert_eq!(labels.len(), 2);
    }

    #[test]
    fn a_sheet_shows_what_the_one_page_print_shows_at_the_latitude_limits() {
        let photo = |id: i64, lat: f64| Marker { id, lon: 0.5, lat };
        let photos = [
            photo(1, 86.0),
            photo(2, 84.5),
            photo(3, -86.0),
            photo(4, -84.5),
            photo(5, 0.0),
        ];
        let line = |lat: f64| ScenePath {
            points: vec![[0.2, lat], [0.8, lat + 0.5]],
            closed: false,
            fill: Fill::None,
            colour: [0, 0, 0],
        };
        let paths = [line(86.0), line(-87.0), line(10.0)];
        for (south, north) in [(84.0, MAX_LAT), (-MAX_LAT, -84.0)] {
            let extent = Extent {
                west: 0.0,
                south,
                east: 1.0,
                north,
            };
            let scene = |photos: Vec<Marker>, drawings: Vec<ScenePath>| Scene {
                title: "Edge".into(),
                subtitle: String::new(),
                attribution: vec![],
                page: Page {
                    paper: Paper::Letter,
                    landscape: true,
                    margin_pt: DEFAULT_MARGIN.pt(),
                },
                extent,
                bearing: 0.0,
                photos,
                drawings,
                backdrop: None,
                map_credit: None,
                outlines: vec![],
                items: Default::default(),
            };
            let whole = render(&scene(photos.to_vec(), paths.to_vec())).unwrap();
            let pruned = render(&scene(
                photos_in(&photos, &extent),
                paths_in(&paths, &extent),
            ))
            .unwrap();
            assert_eq!(whole.0, pruned.0, "{south} {north}");
            // The photo and the line beyond the limit are on the sheet, at its edge.
            assert_eq!(pruned.1.photos, 2, "{south} {north}");
            assert_eq!(pruned.1.paths, 1, "{south} {north}");
        }
    }

    #[test]
    fn a_long_area_name_is_shortened_so_the_scale_always_prints() {
        let page = Page {
            paper: Paper::Letter,
            landscape: false,
            margin_pt: DEFAULT_MARGIN.pt(),
        };
        let name = "N".repeat(crate::organize::MAX_NAME_CHARS);
        let label = scale_label(1200);
        let subtitle = sheet_subtitle(50, 50, &name, &label, page);
        assert!(subtitle.starts_with("Sheet 50 of 50: NNN"));
        assert!(subtitle.ends_with(&format!("..., {label}")), "{subtitle}");
        assert!(text_width(&subtitle, SUBTITLE_PT) <= subtitle_room(page));
        // A name that fits is kept whole.
        assert_eq!(
            sheet_subtitle(1, 2, "North", "fit to page", page),
            "Sheet 1 of 2: North, fit to page"
        );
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

    #[test]
    fn a_turned_sheet_is_refused_over_googles_map() {
        let dir = Scratch::new("publish-turned-google");
        let (s, mut r) = set_up(&dir);
        let id = r.areas[0].id;
        let set = s.print_set(r.set_id).unwrap();
        let a = set.areas.iter().find(|a| a.id == id).unwrap();
        let turned = AreaInput {
            name: a.name.clone(),
            extent: a.extent,
            paper: a.paper,
            landscape: a.landscape,
            margin: a.margin,
            scale: a.scale,
            included: a.included,
            bearing: 40.0,
        };
        r.areas[0].revision = s.update_print_area(id, &turned).unwrap().revision;
        r.imagery = Some(
            serde_json::from_value(serde_json::json!({ "source": "google-map", "capture": null }))
                .unwrap(),
        );
        let refused = draft_publish(&s, &r).map(|_| ()).unwrap_err();
        assert!(refused.contains("can't be turned"), "{refused}");
    }

    #[test]
    fn a_turned_sheet_is_drawn_turned_and_keeps_what_its_corners_reach() {
        let dir = Scratch::new("publish-turned");
        let (s, mut r) = set_up(&dir);
        let first = r.areas[0].id;
        let set = s.print_set(r.set_id).unwrap();
        let a = set.areas.iter().find(|a| a.id == first).unwrap();
        let turned = AreaInput {
            name: a.name.clone(),
            extent: a.extent,
            paper: a.paper,
            landscape: a.landscape,
            margin: a.margin,
            scale: a.scale,
            included: a.included,
            bearing: 40.0,
        };
        r.areas[0].revision = s.update_print_area(first, &turned).unwrap().revision;
        let d = draft_publish(&s, &r).unwrap();
        assert_eq!(d.scenes[0].bearing, 0.0, "the key page stays north up");
        assert_eq!(d.scenes[0].outlines[0].bearing, 40.0);
        assert_eq!(d.scenes[1].bearing, 40.0);
        let e = d.scenes[1].extent;
        let wider = turned_extent(e, 40.0);
        assert!(wider.west < e.west && wider.north > e.north);
        // Just inside a corner of the upright box: within reach of the turned sheet's own
        // north-up box, but off the sheet. It must not count, or be read for a picture.
        let off = Marker {
            id: 9999,
            lon: e.west + (e.east - e.west) * 0.02,
            lat: e.north - (e.north - e.south) * 0.02,
        };
        let mut one = d.scenes[1].clone();
        one.photos = vec![off];
        assert!(ids_on_page(&one, &one.photos).is_empty());
        assert_eq!(photos_in(&one.photos, &wider).len(), 1);
        assert_eq!(crate::print::render(&one).unwrap().1.photos, 0);
        one.bearing = 0.0;
        assert_eq!(ids_on_page(&one, &one.photos), [9999]);
        assert!(d.render().is_ok());
    }
}
