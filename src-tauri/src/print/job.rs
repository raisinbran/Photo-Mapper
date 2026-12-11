//! Print job (#103, step 2): what happens between a print request and a PDF on disk.
//!
//! The renderer sends a [`PrintRequest`]: page settings, the area, and the ids of the photos and
//! drawings it showed, each drawing with the revision it showed. It never sends a path, a URL or
//! markup. [`prepare`] reads those photos and drawings from the library, refuses the page if any
//! is gone or has changed since (the person refreshes rather than getting a page that mixes old
//! and new), and composes the PDF in memory. [`publish`] then writes those bytes into the folder
//! the person chose in the native save dialog: under an owned temporary name first, read back,
//! and only then given the chosen name, so the name never holds a partial file and nothing is
//! replaced that the person did not choose to replace.

use super::{render, Extent, Marker, Page, Paper, Path as ScenePath, Scene, Summary};
use crate::cad::{Feature, Fill};
use crate::db::Store;
use crate::export::{
    failure_message, hard_link, is_read_only, place_with, safe_name, stamp_of, Stamp, Temp,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Drawing colour on the page, the same orange the map uses for drawings.
const DRAWING_COLOUR: [u8; 3] = [0xd9, 0x48, 0x0f];

/// One drawing to print and the revision the person saw when they set up the page.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingRef {
    pub id: i64,
    pub revision: String,
}

/// What the renderer may ask for. Every field is typed; there is no path or free-form markup.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrintRequest {
    pub title: String,
    pub subtitle: String,
    pub paper: Paper,
    pub landscape: bool,
    pub margin_pt: f64,
    pub extent: Extent,
    pub photo_ids: Vec<i64>,
    pub drawings: Vec<DrawingRef>,
}

/// A composed page, ready to show and to save.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub pdf: Vec<u8>,
    pub summary: Summary,
    /// A file name to offer in the save dialog, made from the title.
    pub suggested_name: String,
}

/// Reads the requested photos and drawings from the library and composes the page.
pub fn prepare(store: &Store, request: &PrintRequest) -> Result<Prepared, String> {
    let scene = freeze(store, request)?;
    let (pdf, summary) = render(&scene).map_err(|e| e.to_string())?;
    Ok(Prepared {
        pdf,
        summary,
        suggested_name: suggested_name(&request.title),
    })
}

fn suggested_name(title: &str) -> String {
    let base = safe_name(title.trim());
    if base.is_empty() || base == "_" {
        "photo-map.pdf".into()
    } else {
        format!("{base}.pdf")
    }
}

/// Builds the scene from the library as it is now, refusing anything that no longer matches.
fn freeze(store: &Store, request: &PrintRequest) -> Result<Scene, String> {
    if request.photo_ids.len() > super::MAX_PHOTOS {
        return Err(format!(
            "A page can show at most {} photos.",
            super::MAX_PHOTOS
        ));
    }
    if request.drawings.len() > super::MAX_PATHS {
        return Err("Too many drawings were chosen for one page.".into());
    }
    let photos = freeze_photos(store, &request.photo_ids)?;
    let mut drawings = Vec::new();
    let listed = store.drawings().map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    for wanted in &request.drawings {
        if !seen.insert(wanted.id) {
            continue;
        }
        let info = listed.iter().find(|d| d.id == wanted.id);
        let current = match info {
            Some(d) if d.revision == wanted.revision && d.visible => d,
            _ => return Err(changed()),
        };
        let hidden: HashSet<&str> = current
            .layers
            .iter()
            .filter(|l| !l.visible)
            .map(|l| l.name.as_str())
            .collect();
        let features = store
            .drawing_map_geometry(current.id)
            .map_err(|e| e.to_string())?
            .ok_or_else(changed)?;
        drawings.extend(visible_paths(features, &hidden));
    }
    Ok(Scene {
        title: request.title.clone(),
        subtitle: request.subtitle.clone(),
        attribution: Vec::new(),
        page: Page {
            paper: request.paper,
            landscape: request.landscape,
            margin_pt: request.margin_pt,
        },
        extent: request.extent,
        photos,
        drawings,
    })
}

fn changed() -> String {
    "A drawing on this page changed, was hidden or was removed since the page was set up. \
     Refresh the page and try again."
        .into()
}

/// Each requested photo's position. A photo that is gone or no longer has a position refuses
/// the page: printing without it would quietly differ from what the person saw.
fn freeze_photos(store: &Store, ids: &[i64]) -> Result<Vec<Marker>, String> {
    let wanted: HashSet<i64> = ids.iter().copied().collect();
    let mut found = Vec::with_capacity(wanted.len());
    for p in store.all_photos().map_err(|e| e.to_string())? {
        if !wanted.contains(&p.id) {
            continue;
        }
        if let (Some(lat), Some(lon)) = (p.lat, p.lon) {
            found.push(Marker { id: p.id, lon, lat });
        }
    }
    let missing = wanted.len() - found.len();
    if missing > 0 {
        let noun = if missing == 1 {
            "photo is"
        } else {
            "photos are"
        };
        return Err(format!(
            "{missing} {noun} no longer in the library or no longer have a location. \
             Refresh the page and try again."
        ));
    }
    Ok(found)
}

/// The drawing's features on visible layers, as scene paths. A filled area is kept or dropped
/// whole, by its outer ring's layer, so hiding a layer never leaves a hole without its area.
fn visible_paths(features: Vec<Feature>, hidden: &HashSet<&str>) -> Vec<ScenePath> {
    let mut out = Vec::new();
    let mut keep_group = true;
    for f in features {
        let keep = match f.fill {
            Fill::Hole => keep_group,
            _ => {
                keep_group = !hidden.contains(f.layer.as_str());
                keep_group
            }
        };
        if keep {
            out.push(ScenePath {
                points: f.points,
                closed: f.closed,
                fill: f.fill,
                colour: DRAWING_COLOUR,
            });
        }
    }
    out
}

/// Where the PDF goes: the folder and name from the save dialog, and whether the person chose to
/// replace a file that was already there.
#[derive(Debug)]
pub struct Destination {
    folder: PathBuf,
    name: String,
    /// The file the dialog's name held when the dialog closed. Only that exact file is replaced.
    replace: Option<Stamp>,
}

impl Destination {
    /// Reads the path the save dialog returned. Call it as soon as the dialog closes: an existing
    /// file at that name is recorded then, and is replaced later only if it is still that file.
    /// A name without ".pdf" gets it added; a file at the longer name was not shown to the person
    /// in the dialog, so it is never replaced.
    pub fn chosen(path: &Path) -> Result<Destination, String> {
        let folder = path
            .parent()
            .filter(|p| p.is_dir())
            .ok_or("The folder for the PDF does not exist.")?
            .to_path_buf();
        let given = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.trim().is_empty())
            .ok_or("That file name cannot be used.")?;
        let has_extension = given.to_ascii_lowercase().ends_with(".pdf");
        let name = if has_extension {
            given.to_string()
        } else {
            format!("{given}.pdf")
        };
        let target = folder.join(&name);
        let replace = match target.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(_) => return Err(format!("{name} cannot be checked, so it was not replaced.")),
            Ok(_) if !has_extension => {
                return Err(format!(
                    "A file named {name} is already in that folder. Choose another name."
                ))
            }
            Ok(_) => Some(stamp_of(&target).ok_or_else(|| {
                format!("{name} is not an ordinary file that can be replaced. Choose another name.")
            })?),
        };
        Ok(Destination {
            folder,
            name,
            replace,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

/// What was saved. Only the file name crosses to the renderer, never the folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub file_name: String,
    pub bytes: u64,
    pub replaced: bool,
    /// A temporary file that could not be removed after saving; it holds the same page.
    pub temp_left: Option<String>,
}

/// The file system steps, replaceable in tests to show what a failure leaves behind.
pub(crate) struct Steps<'a> {
    pub write: &'a dyn Fn(&mut Temp, &[u8]) -> std::io::Result<()>,
    pub link: &'a dyn Fn(&Path, &Path) -> std::io::Result<()>,
    pub rename: &'a dyn Fn(&Path, &Path) -> std::io::Result<()>,
    pub remove: &'a dyn Fn(&Path) -> std::io::Result<()>,
}

/// Writes `pdf` to `dest`.
pub fn publish(pdf: &[u8], dest: &Destination) -> Result<Saved, String> {
    publish_with(
        pdf,
        dest,
        &Steps {
            write: &|t, b| t.write_synced(b),
            link: &|a, b| hard_link(a, b),
            rename: &|a, b| std::fs::rename(a, b),
            remove: &|p| std::fs::remove_file(p),
        },
    )
}

pub(crate) fn publish_with(
    pdf: &[u8],
    dest: &Destination,
    steps: &Steps<'_>,
) -> Result<Saved, String> {
    let mut temp =
        Temp::create(&dest.folder).map_err(|e| format!("Could not write to that folder: {e}"))?;
    match write_and_place(pdf, dest, &mut temp, steps) {
        Ok(saved) => Ok(saved),
        Err(message) => Err(failure_message(&mut temp, steps.remove, message)),
    }
}

fn write_and_place(
    pdf: &[u8],
    dest: &Destination,
    temp: &mut Temp,
    steps: &Steps<'_>,
) -> Result<Saved, String> {
    (steps.write)(temp, pdf).map_err(|e| format!("The PDF could not be written: {e}"))?;
    // Windows cannot rename or link a file that is still open.
    temp.release();
    match std::fs::read(&temp.path) {
        Ok(back) if back == pdf => {}
        _ => return Err("The PDF could not be read back as written, so it was not saved.".into()),
    }
    let target = dest.folder.join(&dest.name);
    let saved = |replaced, temp_left| Saved {
        file_name: dest.name.clone(),
        bytes: pdf.len() as u64,
        replaced,
        temp_left,
    };
    match &dest.replace {
        None => match place_with(&temp.path, &target, steps.link, steps.remove) {
            Ok(removed) => {
                temp.armed = false;
                Ok(saved(false, (!removed).then(|| temp.name())))
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(format!(
                "A file named {} appeared in the folder while saving. Nothing was replaced; \
                 choose the name again.",
                dest.name
            )),
            Err(_) => Err(
                "That folder's file system cannot save the PDF safely (it needs hard links, \
                 which many removable drives lack). Choose a folder on this computer's drive."
                    .into(),
            ),
        },
        Some(stamp) => {
            if stamp_of(&target).as_ref() != Some(stamp) {
                return Err(format!(
                    "{} changed after you chose to replace it, so it was left as it is.",
                    dest.name
                ));
            }
            // Rename ignores a read-only flag on Unix but fails on Windows; refuse everywhere.
            if is_read_only(&target) {
                return Err(format!(
                    "{} is read-only, so it was not replaced.",
                    dest.name
                ));
            }
            (steps.rename)(&temp.path, &target)
                .map_err(|e| format!("{} could not be replaced: {e}", dest.name))?;
            temp.armed = false;
            Ok(saved(true, None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::register::Control;
    use crate::cad::{Drawing, Layer, Units};
    use crate::catalog::{Gps, NewPhoto};
    use crate::drawing_store::{DrawingFormat, NewDrawing};
    use crate::test_support::Scratch;

    fn store(dir: &Scratch) -> Store {
        Store::open(&dir.path().join("library.sqlite3")).unwrap()
    }

    fn photo(rel: &str, hash: &str, gps: Gps) -> NewPhoto {
        NewPhoto {
            rel_path: rel.into(),
            size_bytes: 100,
            content_hash: hash.into(),
            gps,
            captured: None,
            make: None,
            model: None,
            orientation: None,
            width: None,
            height: None,
            stamp: None,
        }
    }

    fn feature(layer: &str, x: f64, fill: Fill) -> Feature {
        let r = if fill == Fill::Hole { 20.0 } else { 100.0 };
        Feature {
            layer: layer.into(),
            points: vec![[x - r, -r], [x + r, -r], [x + r, r], [x - r, r]],
            closed: true,
            fill,
        }
    }

    /// A library with three located photos, one without a location, and one registered drawing
    /// with a filled area (outer and hole) on SITE and a line on NOTES, which is hidden.
    fn library(dir: &Scratch) -> (Store, Vec<i64>, i64) {
        let mut s = store(dir);
        let root = s.add_root("Site", "/fabricated/site").unwrap();
        let located = |lat, lon| Gps::Located { lat, lon };
        s.import_batch(
            root,
            &[
                photo("a.jpg", "h1", located(40.7, -73.9)),
                photo("b.jpg", "h2", located(40.701, -73.899)),
                photo("c.jpg", "h3", located(40.702, -73.898)),
                photo("d.jpg", "h4", Gps::Absent),
            ],
        )
        .unwrap();
        let ids: Vec<i64> = s.all_photos().unwrap().iter().map(|p| p.id).collect();
        let mut line = feature("NOTES", 0.0, Fill::None);
        line.closed = false;
        let drawing = Drawing {
            units: Units::Meters,
            layers: vec![
                Layer {
                    name: "SITE".into(),
                    visible: true,
                },
                Layer {
                    name: "NOTES".into(),
                    visible: false,
                },
            ],
            features: vec![
                feature("SITE", 0.0, Fill::Outer),
                feature("SITE", 0.0, Fill::Hole),
                line,
            ],
            warnings: vec![],
            bounds: Some([-100.0, -100.0, 100.0, 100.0]),
        };
        let added = s
            .add_drawing(&NewDrawing {
                root_id: root,
                rel_path: "site.dxf",
                size_bytes: 1,
                content_hash: "d1",
                format: DrawingFormat::Dxf,
                drawing: &drawing,
                crs_hint: None,
            })
            .unwrap();
        let revision = revision(&s, added.id);
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: -73.9,
                lat: 40.7,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: -73.9 + 0.0118,
                lat: 40.7,
            },
        ];
        s.set_drawing_registration(added.id, &controls, &revision)
            .unwrap();
        (s, ids, added.id)
    }

    fn revision(s: &Store, id: i64) -> String {
        s.drawings()
            .unwrap()
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
            .revision
    }

    fn request(s: &Store, photos: &[i64], drawing: i64) -> PrintRequest {
        PrintRequest {
            title: "Site walk".into(),
            subtitle: String::new(),
            paper: Paper::Letter,
            landscape: true,
            margin_pt: 36.0,
            extent: Extent {
                west: -73.91,
                south: 40.69,
                east: -73.89,
                north: 40.71,
            },
            photo_ids: photos.to_vec(),
            drawings: vec![DrawingRef {
                id: drawing,
                revision: revision(s, drawing),
            }],
        }
    }

    #[test]
    fn the_request_is_typed_and_refuses_extra_fields() {
        let json = r#"{"title":"T","subtitle":"","paper":"tabloid","landscape":true,
            "marginPt":36,"extent":{"west":0,"south":0,"east":1,"north":1},
            "photoIds":[1,2],"drawings":[{"id":3,"revision":"r"}]}"#;
        let r: PrintRequest = serde_json::from_str(json).unwrap();
        assert_eq!(r.paper, Paper::Tabloid);
        assert_eq!(
            r.drawings,
            vec![DrawingRef {
                id: 3,
                revision: "r".into()
            }]
        );
        let with_path = json.replace(r#""title":"T""#, r#""title":"T","path":"/tmp/x.pdf""#);
        assert!(serde_json::from_str::<PrintRequest>(&with_path).is_err());
    }

    #[test]
    fn a_page_is_built_from_the_library_as_it_is_now() {
        let dir = Scratch::new("print-freeze");
        let (s, ids, drawing) = library(&dir);
        let prepared = prepare(&s, &request(&s, &ids[..3], drawing)).unwrap();
        assert!(prepared.pdf.starts_with(b"%PDF-1.4"));
        assert_eq!(prepared.summary.photos, 3);
        // The filled area's two rings show; the line on the hidden layer does not.
        assert_eq!(prepared.summary.paths, 2);
        assert_eq!(prepared.suggested_name, "Site walk.pdf");
    }

    #[test]
    fn a_photo_without_a_location_or_gone_refuses_the_page() {
        let dir = Scratch::new("print-missing");
        let (s, ids, drawing) = library(&dir);
        let err = prepare(&s, &request(&s, &ids, drawing)).unwrap_err();
        assert!(err.starts_with("1 photo is no longer"), "{err}");
        let err = prepare(&s, &request(&s, &[ids[0], 9999, 9998], drawing)).unwrap_err();
        assert!(err.starts_with("2 photos are no longer"), "{err}");
    }

    #[test]
    fn a_drawing_that_changed_or_was_hidden_refuses_the_page() {
        let dir = Scratch::new("print-changed");
        let (s, ids, drawing) = library(&dir);
        let mut r = request(&s, &ids[..1], drawing);
        r.drawings[0].revision = "an older revision".into();
        assert!(prepare(&s, &r).unwrap_err().contains("changed"));
        let r = request(&s, &ids[..1], drawing);
        s.set_drawing_visible(drawing, false).unwrap();
        assert!(prepare(&s, &r).unwrap_err().contains("hidden"));
        let mut r = request(&s, &ids[..1], drawing);
        r.drawings[0].id = 4242;
        assert!(prepare(&s, &r).unwrap_err().contains("removed"));
    }

    #[test]
    fn hiding_a_layer_drops_a_filled_area_whole() {
        let mut outer = feature("A", 0.0, Fill::Outer);
        outer.layer = "HIDDEN".into();
        let hole = feature("OTHER", 0.0, Fill::Hole);
        let after = feature("SHOWN", 5.0, Fill::None);
        let hidden: HashSet<&str> = ["HIDDEN"].into();
        let kept = visible_paths(vec![outer, hole, after], &hidden);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].fill, Fill::None);
    }

    #[test]
    fn suggested_names_are_safe_and_end_in_pdf() {
        assert_eq!(suggested_name("Site walk"), "Site walk.pdf");
        assert_eq!(suggested_name("   "), "photo-map.pdf");
        assert!(!suggested_name("a/b\\c:d").contains(['/', '\\', ':']));
    }

    const PAGE: &[u8] = b"%PDF-1.4 synthetic page";

    fn listing(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_file_is_saved_whole_under_the_chosen_name() {
        let dir = Scratch::new("print-save-new");
        let dest = Destination::chosen(&dir.path().join("Site walk.pdf")).unwrap();
        let saved = publish(PAGE, &dest).unwrap();
        assert_eq!(saved.file_name, "Site walk.pdf");
        assert!(!saved.replaced && saved.temp_left.is_none());
        assert_eq!(
            std::fs::read(dir.path().join("Site walk.pdf")).unwrap(),
            PAGE
        );
        assert_eq!(listing(dir.path()), ["Site walk.pdf"]);
    }

    #[test]
    fn a_name_without_the_extension_gets_it_and_never_replaces() {
        let dir = Scratch::new("print-save-ext");
        let dest = Destination::chosen(&dir.path().join("plan")).unwrap();
        assert_eq!(dest.name(), "plan.pdf");
        publish(PAGE, &dest).unwrap();
        // The dialog asked about "plan", not "plan.pdf", so an existing "plan.pdf" is not replaced.
        let err = Destination::chosen(&dir.path().join("plan")).unwrap_err();
        assert!(err.contains("already in that folder"), "{err}");
    }

    #[test]
    fn a_file_that_appears_while_saving_is_never_replaced() {
        let dir = Scratch::new("print-save-race");
        let dest = Destination::chosen(&dir.path().join("map.pdf")).unwrap();
        std::fs::write(dir.path().join("map.pdf"), b"someone else's file").unwrap();
        let err = publish(PAGE, &dest).unwrap_err();
        assert!(err.contains("appeared in the folder"), "{err}");
        assert_eq!(
            std::fs::read(dir.path().join("map.pdf")).unwrap(),
            b"someone else's file"
        );
        assert_eq!(listing(dir.path()), ["map.pdf"]);
    }

    #[test]
    fn a_file_chosen_for_replacing_is_replaced_only_while_unchanged() {
        let dir = Scratch::new("print-save-replace");
        let target = dir.path().join("map.pdf");
        std::fs::write(&target, b"old page").unwrap();
        let dest = Destination::chosen(&target).unwrap();
        let saved = publish(PAGE, &dest).unwrap();
        assert!(saved.replaced);
        assert_eq!(std::fs::read(&target).unwrap(), PAGE);
        assert_eq!(listing(dir.path()), ["map.pdf"]);

        std::fs::write(&target, b"old page").unwrap();
        let dest = Destination::chosen(&target).unwrap();
        std::fs::write(&target, b"edited since").unwrap();
        let err = publish(PAGE, &dest).unwrap_err();
        assert!(err.contains("changed after you chose"), "{err}");
        assert_eq!(std::fs::read(&target).unwrap(), b"edited since");
        assert_eq!(listing(dir.path()), ["map.pdf"]);
    }

    #[test]
    fn a_folder_or_missing_parent_is_refused() {
        let dir = Scratch::new("print-save-odd");
        std::fs::create_dir(dir.path().join("taken.pdf")).unwrap();
        assert!(Destination::chosen(&dir.path().join("taken.pdf"))
            .unwrap_err()
            .contains("not an ordinary file"));
        assert!(Destination::chosen(&dir.path().join("nope").join("a.pdf"))
            .unwrap_err()
            .contains("does not exist"));
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        // Stands in for a full disk: the write fails after the temporary file exists.
        let dir = Scratch::new("print-save-full");
        let dest = Destination::chosen(&dir.path().join("map.pdf")).unwrap();
        let steps = Steps {
            write: &|_, _| Err(std::io::Error::other("no space left on device")),
            link: &|a, b| hard_link(a, b),
            rename: &|a, b| std::fs::rename(a, b),
            remove: &|p| std::fs::remove_file(p),
        };
        let err = publish_with(PAGE, &dest, &steps).unwrap_err();
        assert!(err.contains("no space left"), "{err}");
        assert!(listing(dir.path()).is_empty());
    }

    #[test]
    fn a_temporary_file_that_cannot_be_removed_is_named() {
        let dir = Scratch::new("print-save-left");
        let dest = Destination::chosen(&dir.path().join("map.pdf")).unwrap();
        let steps = Steps {
            write: &|t, b| t.write_synced(b),
            link: &|a, b| hard_link(a, b),
            rename: &|a, b| std::fs::rename(a, b),
            remove: &|_| Err(std::io::Error::other("busy")),
        };
        let saved = publish_with(PAGE, &dest, &steps).unwrap();
        let left = saved
            .temp_left
            .expect("the leftover temporary file is reported");
        assert_eq!(listing(dir.path()), [left, "map.pdf".to_string()]);
    }

    #[test]
    fn a_folder_without_hard_links_is_refused_rather_than_risk_a_replace() {
        let dir = Scratch::new("print-save-nolink");
        let dest = Destination::chosen(&dir.path().join("map.pdf")).unwrap();
        let steps = Steps {
            write: &|t, b| t.write_synced(b),
            link: &|_, _| Err(ErrorKind::Unsupported.into()),
            rename: &|a, b| std::fs::rename(a, b),
            remove: &|p| std::fs::remove_file(p),
        };
        let err = publish_with(PAGE, &dest, &steps).unwrap_err();
        assert!(err.contains("hard links"), "{err}");
        assert!(listing(dir.path()).is_empty());
    }
}
