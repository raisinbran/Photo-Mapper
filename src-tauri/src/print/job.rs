//! Print job (#103, step 2): what happens between a print request and a PDF on disk.
//!
//! The renderer sends a [`PrintRequest`]: page settings, the area, each photo it showed with the
//! position it showed it at, and each drawing it showed with that drawing's display key. It never
//! sends a path, a URL or markup. [`prepare`] reads those photos and drawings from the library in
//! one read transaction, refuses the page if any is gone or now differs from what was shown (the
//! person refreshes rather than getting a page that mixes old and new), and composes the PDF in
//! memory. [`publish`] then writes those bytes into the folder the person chose in the native save
//! dialog: under an owned temporary name first, read back, and only then given the chosen name, so
//! the name never holds a partial file and nothing is replaced without the person's confirmation.

use super::imagery::ImageryChoice;
use super::progress::{self, Meter, Stage};
use super::{
    filled_extent, ids_on_page, photopages, pin_ids, render_pages_and, turned_extent, Extent,
    Margin, Marker, Page, Paper, Path as ScenePath, Scene, Summary,
};
use super::{Day, Items, Jpeg, PageItems, PhotoEntry, PhotoPages, Picture, MAX_PAGES, MAX_PINS};
use crate::cad::{Feature, Fill};
use crate::db::Store;
use crate::export::{
    failure_message, hard_link, is_read_only, place_with, safe_name, stamp_of, Stamp, Temp,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Drawing colour on the page, the same orange the map uses for drawings.
const DRAWING_COLOUR: [u8; 3] = [0xd9, 0x48, 0x0f];

/// How far, in degrees, a stored position may differ from the one the renderer sent and still be
/// the same position. Positions cross to the renderer and back as JSON numbers, which can lose the
/// last binary digit; about 0.1 mm on the ground, far below anything a page can show.
const SAME_POSITION_DEG: f64 = 1e-9;

/// One photo to print, at the position the person saw it.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhotoRef {
    pub id: i64,
    pub lon: f64,
    pub lat: f64,
}

/// One drawing to print and its display key (`DrawingInfo::display`) when the person set up the
/// page: content, placement, and which layers showed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingRef {
    pub id: i64,
    pub display: String,
}

/// What the renderer may ask for. Every field is typed; there is no path or free-form markup.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrintRequest {
    pub title: String,
    pub subtitle: String,
    pub paper: Paper,
    pub landscape: bool,
    pub margin: Margin,
    pub extent: Extent,
    /// The compass direction at the top of the map, in degrees; the extent is turned to it.
    #[serde(default)]
    pub bearing: f64,
    pub photos: Vec<PhotoRef>,
    pub drawings: Vec<DrawingRef>,
    /// The online map to print under the page, or `None` for a page on white.
    #[serde(default)]
    pub imagery: Option<ImageryChoice>,
    #[serde(default)]
    pub items: PageItems,
}

/// The pages of a file, frozen from the library but not yet drawn, so map imagery can be added
/// to them without holding the library lock while it downloads.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// The pages. For a published set their photos and drawings are left empty here and taken
    /// from `content` one page at a time while drawing, so a large drawing is held once, not once
    /// per sheet.
    pub scenes: Vec<Scene>,
    pub(super) content: Option<super::publish::Content>,
    pub(super) suggested_name: String,
    pub(super) binding: Option<super::publish::Binding>,
    /// The numbered pictures that follow the maps, when the person asked for them.
    pub(super) photo_pages: Option<PhotoPages>,
}

impl Draft {
    /// The ids of the photos each page could show, once each, in page order. The page that shows
    /// where the sheets are keeps plain dots, so it has none.
    fn page_photos(&self) -> Vec<Vec<i64>> {
        self.scenes
            .iter()
            .map(|scene| {
                if scene.items.plain_dots {
                    return Vec::new();
                }
                match &self.content {
                    Some(c) => {
                        ids_on_page(scene, &c.near(&turned_extent(scene.extent, scene.bearing)))
                    }
                    None => ids_on_page(scene, &scene.photos),
                }
            })
            .collect()
    }

    /// Every photo a page could show, once each.
    pub fn photo_ids(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = self.page_photos().into_iter().flatten().collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Gives every page pins: `taken` says when each photo was, and `picture` reads the picture of
    /// each photo that leads a pin on some page. Refused, with no picture read, when the pages
    /// would carry more than [`MAX_PINS`] pins.
    pub fn set_pictures(
        &mut self,
        taken: Vec<(i64, String)>,
        picture: impl Fn(i64) -> Option<Jpeg>,
    ) -> Result<(), String> {
        let mut pictures: HashMap<i64, Picture> = taken
            .into_iter()
            .map(|(id, taken)| {
                let taken = Some(taken);
                (id, Picture { jpeg: None, taken })
            })
            .collect();
        let leading: Vec<i64> = self
            .scenes
            .iter()
            .filter(|scene| !scene.items.plain_dots)
            .flat_map(|scene| match &self.content {
                Some(c) => {
                    let near = c.near(&turned_extent(scene.extent, scene.bearing));
                    pin_ids(scene, &near, &pictures)
                }
                None => pin_ids(scene, &scene.photos, &pictures),
            })
            .collect();
        // Counted page by page: a photo on several sheets is drawn on each.
        if leading.len() > MAX_PINS {
            return Err(format!(
                "These pages would carry more than {MAX_PINS} photo pins. Show fewer photos, make \
                 the pins larger or switch Photo pins off."
            ));
        }
        for id in leading.into_iter().collect::<HashSet<i64>>() {
            pictures.entry(id).or_default().jpeg = picture(id);
        }
        let pictures = std::sync::Arc::new(pictures);
        for scene in &mut self.scenes {
            scene.items.pictures = Some(pictures.clone());
        }
        Ok(())
    }

    /// Numbers the photos the pages could show, oldest first, so the maps carry numbered markers,
    /// and keeps each photo's picture for the pages that follow the maps. Refused, with no
    /// picture read, when there are too many photos or the pages would pass the file's limit.
    pub fn set_photo_pages(
        &mut self,
        taken: Vec<(i64, String)>,
        picture: impl Fn(i64) -> Option<Jpeg>,
    ) -> Result<(), String> {
        let ids = self.photo_ids();
        let Some(page) = self
            .scenes
            .iter()
            .find(|scene| !scene.items.plain_dots)
            .map(|scene| scene.page)
        else {
            return Ok(());
        };
        if ids.len() > photopages::MAX_NUMBERED {
            return Err(format!(
                "These pages would show more than {} photos. Show fewer photos or switch Photo pages off.",
                photopages::MAX_NUMBERED
            ));
        }
        if self.scenes.len() + PhotoPages::pages_for(page, ids.len()) > MAX_PAGES {
            return Err(format!(
                "The maps and the photo pages would pass the file's limit of {MAX_PAGES} pages. \
                 Show fewer photos or switch Photo pages off."
            ));
        }
        let taken: HashMap<i64, String> = taken.into_iter().collect();
        let numbers = std::sync::Arc::new(photopages::number(&ids, &taken));
        let mut ordered: Vec<(u32, i64)> = numbers.iter().map(|(id, n)| (*n, *id)).collect();
        ordered.sort_unstable();
        let date_format = self.scenes[0].items.date_format;
        let entries = ordered
            .into_iter()
            .map(|(number, id)| PhotoEntry {
                number,
                jpeg: picture(id),
                // From the photos' own times, so it does not depend on the date range option.
                day: taken.get(&id).and_then(|t| Day::parse(t)),
            })
            .collect();
        for scene in &mut self.scenes {
            scene.items.numbers = Some(numbers.clone());
        }
        self.photo_pages = (!ids.is_empty()).then_some(PhotoPages {
            page,
            entries,
            date_format,
        });
        Ok(())
    }

    /// Reads the pictures of the highlighted photos that some page shows, for the pages to draw.
    pub fn set_highlights(&mut self, picture: impl Fn(i64) -> Option<Jpeg>) {
        let on_pages: HashSet<i64> = self.photo_ids().into_iter().collect();
        let wanted: Vec<i64> = self
            .scenes
            .iter()
            .flat_map(|s| s.items.highlights.iter().copied())
            .filter(|id| on_pages.contains(id))
            .collect::<HashSet<i64>>()
            .into_iter()
            .collect();
        let pictures: HashMap<i64, Jpeg> = wanted
            .into_iter()
            .filter_map(|id| picture(id).map(|j| (id, j)))
            .collect();
        let pictures = std::sync::Arc::new(pictures);
        for scene in &mut self.scenes {
            scene.items.highlight_pictures = Some(pictures.clone());
        }
    }

    /// Draws every page into one file.
    pub fn render(self) -> Result<Prepared, String> {
        self.render_with(&Meter::silent())
    }

    /// As `render`, counting each page on `meter` once it is drawn.
    pub fn render_with(self, meter: &Meter) -> Result<Prepared, String> {
        let content = self.content;
        // A page's scene is asked for once the page before it is drawn.
        let mut drawn = 0;
        let pages = self.scenes.into_iter().map(|mut scene| {
            meter.did(drawn);
            drawn = progress::PAGE;
            if let Some(c) = &content {
                c.fill(&mut scene);
            }
            scene
        });
        meter.begin(Stage::Pages);
        let (pdf, summaries) =
            render_pages_and(pages, self.photo_pages.as_ref()).map_err(|e| e.to_string())?;
        meter.did(progress::PAGE);
        Ok(Prepared {
            pdf,
            summaries,
            suggested_name: self.suggested_name,
            binding: self.binding,
        })
    }
}

/// A composed file, ready to show and to save.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub pdf: Vec<u8>,
    /// One summary per page, in page order.
    pub summaries: Vec<Summary>,
    /// A file name to offer in the save dialog, made from the title.
    pub suggested_name: String,
    /// For a published set, the areas it was made from; saving refuses it once they change.
    /// A single page has none: it saves the bytes that were previewed, whatever changed since.
    pub binding: Option<super::publish::Binding>,
}

/// Most drawing paths and points one page gathers; the composer's own limits.
#[derive(Debug, Clone, Copy)]
pub(super) struct Budget {
    pub(super) paths: usize,
    pub(super) points: usize,
}

pub(super) const PAGE_BUDGET: Budget = Budget {
    paths: super::MAX_PATHS,
    points: super::MAX_POINTS,
};

/// Reads the requested photos and drawings from the library and composes the page, with no map
/// imagery.
pub fn prepare(store: &Store, request: &PrintRequest) -> Result<Prepared, String> {
    draft(store, request)?.render()
}

/// Reads the requested photos and drawings from the library into the page to draw.
pub fn draft(store: &Store, request: &PrintRequest) -> Result<Draft, String> {
    Ok(Draft {
        content: None,
        scenes: vec![freeze(store, request, PAGE_BUDGET)?],
        suggested_name: suggested_name(&request.title),
        binding: None,
        photo_pages: None,
    })
}

pub(super) fn suggested_name(title: &str) -> String {
    let base = safe_name(title.trim());
    if base.is_empty() || base == "_" {
        "photo-map.pdf".into()
    } else {
        format!("{base}.pdf")
    }
}

/// Builds the scene from the library as it is now, refusing anything that differs from what the
/// renderer showed. All reads share one read transaction, so they see one state of the library.
fn freeze(store: &Store, request: &PrintRequest, budget: Budget) -> Result<Scene, String> {
    let _read = store
        .conn()
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;
    let (photos, drawings) = freeze_content(store, &request.photos, &request.drawings, budget)?;
    let items = freeze_items(store, &request.items, &photos)?;
    let page = Page {
        paper: request.paper,
        landscape: request.landscape,
        margin_pt: request.margin.pt(),
    };
    let scene = Scene {
        title: request.title.clone(),
        subtitle: request.subtitle.clone(),
        attribution: Vec::new(),
        page,
        // The map's view, with more map around it to fill the page's map box.
        extent: filled_extent(request.extent, page),
        bearing: request.bearing,
        photos,
        drawings,
        backdrop: None,
        map_credit: None,
        outlines: Vec::new(),
        items,
    };
    let google = request
        .imagery
        .as_ref()
        .is_some_and(|c| c.source.starts_with("google"));
    if google {
        super::google::turn_fits(&scene)?;
    }
    Ok(scene)
}

/// The page's extras, with the day each photo was taken where the date range is asked for.
pub(super) fn freeze_items(
    store: &Store,
    asked: &PageItems,
    photos: &[Marker],
) -> Result<Items, String> {
    let days = if asked.date_range {
        let ids: Vec<i64> = photos.iter().map(|p| p.id).collect();
        store
            .photo_walls(&ids)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|(id, wall)| Some((id, Day::parse(&wall)?)))
            .collect()
    } else {
        HashMap::new()
    };
    Items::new(asked, days)
}

/// The requested photos and drawings as the library holds them now. Call it inside a read
/// transaction, so every read sees one state of the library.
pub(super) fn freeze_content(
    store: &Store,
    wanted_photos: &[PhotoRef],
    wanted_drawings: &[DrawingRef],
    budget: Budget,
) -> Result<(Vec<Marker>, Vec<ScenePath>), String> {
    if wanted_photos.len() > super::MAX_PHOTOS {
        return Err(format!(
            "A page can show at most {} photos.",
            super::MAX_PHOTOS
        ));
    }
    if wanted_drawings.len() > budget.paths {
        return Err("Too many drawings were chosen for one page.".into());
    }
    let photos = freeze_photos(store, wanted_photos)?;
    let listed = store.drawings().map_err(|e| e.to_string())?;
    let mut drawings = Vec::new();
    let mut points = 0usize;
    let mut seen = HashSet::new();
    for wanted in wanted_drawings {
        let current = match listed.iter().find(|d| d.id == wanted.id) {
            Some(d) if d.display == wanted.display && d.visible => d,
            _ => return Err(changed()),
        };
        if !seen.insert(wanted.id) {
            continue;
        }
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
        let kept = visible_paths(features, &hidden);
        // Counted before this drawing is kept and before the next one is read, so a page that is
        // over the limit stops here instead of gathering every drawing first.
        points = points.saturating_add(kept.iter().map(|p| p.points.len()).sum());
        if drawings.len() + kept.len() > budget.paths || points > budget.points {
            return Err(format!(
                "The drawings on this page have too much detail to print together (at most {} \
                 lines and {} points). Hide some drawings or layers and try again.",
                budget.paths, budget.points
            ));
        }
        drawings.extend(kept);
    }
    Ok((photos, drawings))
}

fn changed() -> String {
    "A drawing on this page changed, was moved, was hidden or was removed since the page was set \
     up. Refresh the page and try again."
        .into()
}

/// Each requested photo at its stored position, which must still be the position the renderer
/// showed. A photo that is gone, has lost its position or has moved (a reimport can replace the
/// position of a photo that keeps its id) refuses the page: printing it would quietly differ
/// from what the person saw. Only the requested rows are read.
fn freeze_photos(store: &Store, wanted: &[PhotoRef]) -> Result<Vec<Marker>, String> {
    let mut asked: HashMap<i64, PhotoRef> = HashMap::with_capacity(wanted.len());
    let mut differ = 0usize;
    for p in wanted {
        match asked.get(&p.id) {
            Some(first) if !same_position(first, p.lat, p.lon) => differ += 1,
            Some(_) => {}
            None => {
                asked.insert(p.id, *p);
            }
        }
    }
    let ids: Vec<i64> = asked.keys().copied().collect();
    let stored: HashMap<i64, (Option<f64>, Option<f64>)> = store
        .photo_positions(&ids)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| (p.id, (p.lat, p.lon)))
        .collect();
    let mut found = Vec::with_capacity(asked.len());
    for p in wanted {
        let Some(first) = asked.remove(&p.id) else {
            continue;
        };
        match stored.get(&first.id) {
            Some(&(Some(lat), Some(lon))) if same_position(&first, lat, lon) => {
                found.push(Marker {
                    id: first.id,
                    lon,
                    lat,
                })
            }
            _ => differ += 1,
        }
    }
    if differ > 0 {
        let noun = if differ == 1 {
            "photo is"
        } else {
            "photos are"
        };
        return Err(format!(
            "{differ} {noun} no longer in the library, no longer located, or in a different place \
             since the page was set up. Refresh the page and try again."
        ));
    }
    Ok(found)
}

fn same_position(p: &PhotoRef, lat: f64, lon: f64) -> bool {
    (p.lat - lat).abs() <= SAME_POSITION_DEG && (p.lon - lon).abs() <= SAME_POSITION_DEG
}

/// The drawing's features on visible layers, as scene paths. A filled area is kept or dropped
/// whole, by its outer ring's layer, so hiding a layer never leaves a hole without its area.
///
/// Placing a drawing gives longitudes between -180 and 180, so a path that crosses the
/// antimeridian steps from 179.9 to -179.9. Longitudes are made continuous here the way the map
/// does it: each line on its own, and a filled area's outer ring and its holes as one run, so
/// every ring of an area shifts the same way.
fn visible_paths(features: Vec<Feature>, hidden: &HashSet<&str>) -> Vec<ScenePath> {
    let mut out = Vec::new();
    let mut keep_group = true;
    let mut run = Unwrap::default();
    for f in features {
        let keep = match f.fill {
            Fill::Hole => keep_group,
            _ => {
                keep_group = !hidden.contains(f.layer.as_str());
                keep_group
            }
        };
        if f.fill != Fill::Hole {
            run = Unwrap::default();
        }
        let mut points = f.points;
        run.apply(&mut points);
        if keep {
            out.push(ScenePath {
                points,
                closed: f.closed,
                fill: f.fill,
                colour: DRAWING_COLOUR,
            });
        }
    }
    out
}

/// Makes longitudes continuous along a run of points, the same rule as the map's `unwrap`: when
/// the step from the previous point is more than half a turn, every later point is shifted by a
/// whole turn.
#[derive(Default)]
struct Unwrap {
    prev: Option<f64>,
    shift: f64,
}

impl Unwrap {
    fn apply(&mut self, points: &mut [[f64; 2]]) {
        for p in points {
            let lon = p[0];
            if let Some(prev) = self.prev {
                if lon - prev > 180.0 {
                    self.shift -= 360.0;
                } else if lon - prev < -180.0 {
                    self.shift += 360.0;
                }
            }
            self.prev = Some(lon);
            p[0] = lon + self.shift;
        }
    }
}

/// What the save dialog's path turned out to be when it was checked.
#[derive(Debug)]
pub enum Chosen {
    /// Nothing is at the name. Saving creates it and never replaces anything that appears there.
    New(Destination),
    /// A file is at the name. It is replaced only through [`Existing::confirmed`].
    Existing(Existing),
}

/// An ordinary file found at the chosen name, recorded when it was checked.
#[derive(Debug)]
pub struct Existing {
    dest: Destination,
    stamp: Stamp,
}

impl Existing {
    pub fn name(&self) -> &str {
        &self.dest.name
    }

    /// The destination that replaces this exact file. Call it only once the person has confirmed
    /// replacing it in a dialog the app showed after [`Destination::chosen`] returned. The native
    /// save dialog may have asked too, but the app cannot tell whether it did, or whether the file
    /// it asked about is this one: a file can appear between the dialog closing and the check.
    /// The file is replaced later only while it is still the file recorded here.
    pub fn confirmed(self) -> Destination {
        Destination {
            replace: Some(self.stamp),
            ..self.dest
        }
    }
}

/// Where the PDF goes: the folder and name from the save dialog, and, only after the person
/// confirmed it, the exact existing file to replace.
#[derive(Debug)]
pub struct Destination {
    folder: PathBuf,
    name: String,
    replace: Option<Stamp>,
}

impl Destination {
    /// Reads the path the save dialog returned. A name without ".pdf" gets it added; a file at the
    /// longer name was never shown to the person, so it is refused rather than offered for
    /// replacing. Choosing a path never by itself authorizes replacing what is there.
    pub fn chosen(path: &Path) -> Result<Chosen, String> {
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
        let dest = Destination {
            folder,
            name,
            replace: None,
        };
        match target.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Chosen::New(dest)),
            Err(_) => Err(format!(
                "{} cannot be checked, so it was not replaced.",
                dest.name
            )),
            Ok(_) if !has_extension => Err(format!(
                "A file named {} is already in that folder. Choose another name.",
                dest.name
            )),
            Ok(_) => match stamp_of(&target) {
                Some(stamp) => Ok(Chosen::Existing(Existing { dest, stamp })),
                None => Err(format!(
                    "{} is not an ordinary file that can be replaced. Choose another name.",
                    dest.name
                )),
            },
        }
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
    // A replacement is written owner-only, as export does, so the new page is not readable by
    // others while it is written and checked, nor if it is left behind after a failure up to
    // then. Just before the swap it takes the old file's ordinary permission bits; a leftover
    // from a failed swap keeps those bits, though its owner, ACLs and inherited permissions may
    // differ from the old file's. A new file gets the folder's usual permissions.
    let private = dest.replace.is_some();
    let mut temp = Temp::create_mode(&dest.folder, private)
        .map_err(|e| format!("Could not write to that folder: {e}"))?;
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
        None => {
            // Windows cannot link a file that is still open.
            temp.release();
            match place_with(&temp.path, &target, steps.link, steps.remove) {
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
            }
        }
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
            temp.take_permissions_of(&target).map_err(|_| {
                format!(
                    "{} could not be replaced with its own permissions, so it was left as it is.",
                    dest.name
                )
            })?;
            // Windows cannot rename a file that is still open.
            temp.release();
            (steps.rename)(&temp.path, &target)
                .map_err(|e| format!("{} could not be replaced: {e}", dest.name))?;
            temp.armed = false;
            Ok(saved(true, None))
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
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
    pub(crate) fn library(dir: &Scratch) -> (Store, Vec<i64>, i64) {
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

    fn info(s: &Store, id: i64) -> crate::drawing_store::DrawingInfo {
        s.drawings()
            .unwrap()
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
    }

    fn revision(s: &Store, id: i64) -> String {
        info(s, id).revision
    }

    fn display(s: &Store, id: i64) -> String {
        info(s, id).display
    }

    /// The photos as the renderer would send them: at their stored positions, or at a made-up one
    /// for an id the library does not have or a photo without a location.
    fn shown(s: &Store, ids: &[i64]) -> Vec<PhotoRef> {
        let all = s.all_photos().unwrap();
        ids.iter()
            .map(|&id| match all.iter().find(|p| p.id == id) {
                Some(p) => PhotoRef {
                    id,
                    lon: p.lon.unwrap_or(0.0),
                    lat: p.lat.unwrap_or(0.0),
                },
                None => PhotoRef {
                    id,
                    lon: 0.0,
                    lat: 0.0,
                },
            })
            .collect()
    }

    pub(crate) fn request(s: &Store, photos: &[i64], drawing: i64) -> PrintRequest {
        PrintRequest {
            title: "Site walk".into(),
            subtitle: String::new(),
            paper: Paper::Letter,
            landscape: true,
            margin: Margin::In050,
            bearing: 0.0,
            extent: Extent {
                west: -73.91,
                south: 40.69,
                east: -73.89,
                north: 40.71,
            },
            photos: shown(s, photos),
            imagery: None,
            drawings: vec![DrawingRef {
                id: drawing,
                display: display(s, drawing),
            }],
            items: Default::default(),
        }
    }

    #[test]
    fn the_request_is_typed_and_refuses_extra_fields() {
        let json = r#"{"title":"T","subtitle":"","paper":"tabloid","landscape":true,
            "margin":"0.5in","extent":{"west":0,"south":0,"east":1,"north":1},
            "photos":[{"id":1,"lon":-73.9,"lat":40.7}],"drawings":[{"id":3,"display":"k"}]}"#;
        let r: PrintRequest = serde_json::from_str(json).unwrap();
        assert_eq!(r.paper, Paper::Tabloid);
        assert_eq!(
            r.drawings,
            vec![DrawingRef {
                id: 3,
                display: "k".into()
            }]
        );
        let with_path = json.replace(r#""title":"T""#, r#""title":"T","path":"/tmp/x.pdf""#);
        assert!(serde_json::from_str::<PrintRequest>(&with_path).is_err());
    }

    #[test]
    fn photo_pages_follow_the_maps_and_number_the_markers() {
        let dir = Scratch::new("job-photo-pages");
        let (s, ids, drawing) = library(&dir);
        let mut draft = draft(&s, &request(&s, &ids[..2], drawing)).unwrap();
        let taken = s.photo_walls(&draft.photo_ids()).unwrap();
        let jpeg = Jpeg::from_bytes(
            super::super::imagery::encode(&image::RgbImage::new(32, 24))
                .unwrap()
                .bytes,
        )
        .unwrap();
        // The test photos have no captured time; give them one, with the date range option off.
        let dated: Vec<(i64, String)> = draft
            .photo_ids()
            .into_iter()
            .map(|id| (id, "2026:12:25 10:00:00".to_string()))
            .collect();
        draft
            .set_photo_pages(dated, |_| Some(jpeg.clone()))
            .unwrap();
        let made = draft.clone().render().unwrap();
        assert_eq!(made.summaries.len(), 2, "the map, then one page of photos");
        assert_eq!(made.summaries[1].photos, 2);
        let map = crate::print::preview::preview_page(&made.pdf, 0)
            .unwrap()
            .svg;
        assert_eq!(
            map.matches("<image ").count(),
            0,
            "numbered markers, not pictures"
        );
        let photos = crate::print::preview::preview_page(&made.pdf, 1)
            .unwrap()
            .svg;
        assert_eq!(photos.matches("<image ").count(), 2);
        assert!(
            photos.contains("2026/12/25"),
            "each photo's date is under it: {photos}"
        );
        if let Ok(out) = std::env::var("PHOTO_PAGES_SAMPLE") {
            std::fs::write(out, &made.pdf).unwrap();
        }

        // Too many photos are refused before any picture is read.
        draft.scenes[0].photos = (0..=photopages::MAX_NUMBERED as i64)
            .map(|i| Marker {
                id: 1000 + i,
                lon: -73.9,
                lat: 40.7,
            })
            .collect();
        let refused = draft.set_photo_pages(taken, |_| panic!("no picture is read"));
        assert!(refused.unwrap_err().contains("Photo pages off"));
    }

    #[test]
    fn highlighted_photos_are_drawn_large_as_pins_or_as_cards() {
        use super::super::{HighlightStyle, MapSide};
        let dir = Scratch::new("job-highlights");
        let (s, ids, drawing) = library(&dir);
        let mut draft = draft(&s, &request(&s, &ids[..2], drawing)).unwrap();
        let jpeg = Jpeg::from_bytes(
            super::super::imagery::encode(&image::RgbImage::new(32, 24))
                .unwrap()
                .bytes,
        )
        .unwrap();
        let first = draft.photo_ids()[0];
        for (style, side) in [
            (HighlightStyle::Pins, MapSide::Right),
            (HighlightStyle::Cards, MapSide::Left),
            (HighlightStyle::Cards, MapSide::Top),
        ] {
            for scene in &mut draft.scenes {
                scene.items.highlights = vec![first];
                scene.items.highlight_style = style;
                scene.items.highlight_side = side;
                // The photo stands inside the fixture's outline, so any line to it crosses the
                // outline; with the rule off nothing is counted as covered.
                scene.items.keep_clear = false;
            }
            draft.set_highlights(|_| Some(jpeg.clone()));
            let made = draft.clone().render().unwrap();
            assert_eq!(
                made.summaries[0].highlights_covering, 0,
                "{style:?} {side:?}"
            );
            let svg = crate::print::preview::preview_page(&made.pdf, 0)
                .unwrap()
                .svg;
            assert_eq!(svg.matches("<image ").count(), 1, "{style:?} {side:?}");
            assert_eq!(made.summaries[0].highlight_frames.len(), 1);
            if let Ok(out) = std::env::var("HIGHLIGHT_SAMPLE") {
                std::fs::write(format!("{out}-{style:?}-{side:?}.pdf"), &made.pdf).unwrap();
            }
        }
        // With the rule on, the line from a frame to a photo inside an outline crosses it, and
        // the summary says so.
        for scene in &mut draft.scenes {
            scene.items.keep_clear = true;
            scene.items.highlight_style = HighlightStyle::Cards;
        }
        let made = draft.clone().render().unwrap();
        assert_eq!(made.summaries[0].highlights_covering, 1);
        // Dragged to a place, it stays there: the frame's centre is the share asked for.
        for scene in &mut draft.scenes {
            scene.items.highlight_style = HighlightStyle::Pins;
            scene.items.highlight_spots = vec![super::super::HighlightSpot {
                id: first,
                style: None,
                at: Some([0.25, 0.75]),
            }];
        }
        let made = draft.clone().render().unwrap();
        let frame = &made.summaries[0].highlight_frames[0];
        let map = made.summaries[0].map_box;
        assert!(frame.by_hand);
        assert!((frame.rect[0] + frame.rect[2] / 2.0 - (map[0] + 0.25 * map[2])).abs() < 0.5);
        assert!((frame.rect[1] + frame.rect[3] / 2.0 - (map[1] + 0.25 * map[3])).abs() < 0.5);
    }

    #[test]
    fn pins_are_put_on_the_page_and_a_shared_one_reads_one_picture() {
        let dir = Scratch::new("job-pictures");
        let (s, ids, drawing) = library(&dir);
        let mut draft = draft(&s, &request(&s, &ids[..2], drawing)).unwrap();
        let wanted = draft.photo_ids();
        assert_eq!(wanted.len(), 2);
        let taken = s.photo_walls(&wanted).unwrap();
        let jpeg = Jpeg::from_bytes(
            super::super::imagery::encode(&image::RgbImage::new(32, 24))
                .unwrap()
                .bytes,
        )
        .unwrap();
        assert_eq!((jpeg.width, jpeg.height), (32, 24));
        let asked = std::cell::Cell::new(0);
        draft
            .set_pictures(taken.clone(), |_| {
                asked.set(asked.get() + 1);
                Some(jpeg.clone())
            })
            .unwrap();
        let pins = asked.get();
        let pdf = draft.clone().render().unwrap().pdf;
        let svg = crate::print::preview::preview(&pdf).unwrap().svg;
        assert_eq!(svg.matches("<image ").count(), pins);

        let crowded: Vec<Marker> = (0..200)
            .map(|i| Marker {
                id: 1000 + i,
                lon: -73.9,
                lat: 40.7,
            })
            .collect();
        draft.scenes[0].photos = crowded;
        asked.set(0);
        draft
            .set_pictures(taken.clone(), |_| {
                asked.set(asked.get() + 1);
                None
            })
            .unwrap();
        assert_eq!(asked.get(), 1, "one pin for one spot");
        assert_eq!(
            draft.clone().render().unwrap().summaries.len(),
            1,
            "no key page"
        );

        // Photos spread so far apart over the largest sheet that each keeps its own pin.
        let page = &mut draft.scenes[0].page;
        page.paper = super::super::Paper::parse("custom:200x200in").unwrap();
        draft.scenes[0].extent = Extent {
            west: 0.0,
            south: 0.0,
            east: 10.0,
            north: 10.0,
        };
        draft.scenes[0].photos = (0..=MAX_PINS as i64)
            .map(|i| Marker {
                id: 1000 + i,
                lon: 1.0 + (i % 80) as f64 * 0.1,
                lat: 1.0 + (i / 80) as f64 * 0.1,
            })
            .collect();
        let refused = draft.set_pictures(taken, |_| panic!("no picture is read"));
        assert!(refused.unwrap_err().contains("Photo pins off"));
    }

    #[test]
    fn only_the_photos_on_the_page_count_towards_reading_pictures() {
        let dir = Scratch::new("print-outside-view");
        let (s, ids, drawing) = library(&dir);
        let mut d = draft(&s, &request(&s, &ids[..1], drawing)).unwrap();
        // The one-page print is sent every filtered photo, far more than the page shows.
        let away = (0..=60).map(|i| Marker {
            id: 1000 + i,
            lon: 10.0,
            lat: 10.0,
        });
        d.scenes[0].photos.extend(away);
        assert_eq!(d.photo_ids(), [ids[0]]);
    }

    #[test]
    fn a_page_is_built_from_the_library_as_it_is_now() {
        let dir = Scratch::new("print-freeze");
        let (s, ids, drawing) = library(&dir);
        let prepared = prepare(&s, &request(&s, &ids[..3], drawing)).unwrap();
        assert!(prepared.pdf.starts_with(b"%PDF-1.4"));
        assert_eq!(prepared.summaries[0].photos, 3);
        // The filled area's two rings show; the line on the hidden layer does not.
        assert_eq!(prepared.summaries[0].paths, 2);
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
    fn a_photo_shown_at_another_position_refuses_the_page() {
        let dir = Scratch::new("print-moved");
        let (mut s, ids, drawing) = library(&dir);
        // Set up before a reimport that keeps the photo's id but replaces its position.
        let before = request(&s, &ids[..3], drawing);
        let root: i64 = s
            .conn()
            .query_row("SELECT id FROM source_root", [], |r| r.get(0))
            .unwrap();
        s.import_batch(
            root,
            &[photo(
                "a.jpg",
                "h1-edited",
                Gps::Located {
                    lat: 40.7005,
                    lon: -73.9,
                },
            )],
        )
        .unwrap();
        assert!(s.all_photos().unwrap().iter().any(|p| p.id == ids[0]));
        let err = prepare(&s, &before).unwrap_err();
        assert!(err.starts_with("1 photo is no longer"), "{err}");
        assert!(err.contains("different place"), "{err}");
        // Set up again after the reimport, the page is built with the new position.
        assert_eq!(
            prepare(&s, &request(&s, &ids[..3], drawing))
                .unwrap()
                .summaries[0]
                .photos,
            3
        );
        // The same id sent twice at two positions cannot both be what was shown.
        let mut twice = request(&s, &ids[..1], drawing);
        let mut other = twice.photos[0];
        other.lat += 0.001;
        twice.photos.push(other);
        assert!(prepare(&s, &twice).is_err());
    }

    #[test]
    fn only_the_requested_photos_are_read_across_chunks() {
        let dir = Scratch::new("print-chunks");
        let (s, ids, _) = library(&dir);
        // The real ids come last, after more than two chunks of ids the library does not have.
        let asked: Vec<i64> = (10_000..11_200).chain(ids.iter().copied()).collect();
        let found = s.photo_positions(&asked).unwrap();
        let mut got: Vec<i64> = found.iter().map(|p| p.id).collect();
        got.sort();
        assert_eq!(got, ids);
        assert_eq!(found.iter().filter(|p| p.lat.is_none()).count(), 1);
    }

    #[test]
    fn a_position_that_lost_its_last_digit_is_still_the_same_photo() {
        let dir = Scratch::new("print-roundtrip");
        let (s, ids, drawing) = library(&dir);
        let mut r = request(&s, &ids[..1], drawing);
        r.photos[0].lat = f64::from_bits(r.photos[0].lat.to_bits() + 1);
        assert_eq!(prepare(&s, &r).unwrap().summaries[0].photos, 1);
    }

    #[test]
    fn a_drawing_that_changed_or_was_hidden_refuses_the_page() {
        let dir = Scratch::new("print-changed");
        let (s, ids, drawing) = library(&dir);
        let mut r = request(&s, &ids[..1], drawing);
        r.drawings[0].display = "an older display".into();
        assert!(prepare(&s, &r).unwrap_err().contains("changed"));
        let r = request(&s, &ids[..1], drawing);
        s.set_drawing_visible(drawing, false).unwrap();
        assert!(prepare(&s, &r).unwrap_err().contains("hidden"));
        let mut r = request(&s, &ids[..1], drawing);
        r.drawings[0].id = 4242;
        assert!(prepare(&s, &r).unwrap_err().contains("removed"));
    }

    #[test]
    fn a_re_placed_drawing_or_a_toggled_layer_refuses_a_page_set_up_before() {
        let dir = Scratch::new("print-display");
        let (s, ids, drawing) = library(&dir);
        let shown = info(&s, drawing);

        // Placed again with other control points: same content, so the same revision.
        let before = request(&s, &ids[..1], drawing);
        let moved = [
            Control {
                drawing: [0.0, 0.0],
                lon: -73.901,
                lat: 40.7,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: -73.901 + 0.0118,
                lat: 40.7,
            },
        ];
        s.set_drawing_registration(drawing, &moved, &shown.revision)
            .unwrap();
        assert_eq!(revision(&s, drawing), shown.revision);
        assert!(prepare(&s, &before).unwrap_err().contains("moved"));

        // A layer shown or hidden since.
        let before = request(&s, &ids[..1], drawing);
        s.set_drawing_layer_visible(drawing, "NOTES", true).unwrap();
        assert!(prepare(&s, &before).is_err());
        let after = request(&s, &ids[..1], drawing);
        // The line on NOTES now shows too.
        assert_eq!(prepare(&s, &after).unwrap().summaries[0].paths, 3);

        // Opacity does not change the page, so it does not refuse it.
        s.set_drawing_opacity(drawing, 0.4).unwrap();
        assert!(prepare(&s, &after).is_ok());
    }

    #[test]
    fn drawings_over_the_page_budget_stop_before_the_next_is_read() {
        let dir = Scratch::new("print-budget");
        let (s, ids, drawing) = library(&dir);
        let mut r = request(&s, &ids[..1], drawing);
        // The visible filled area is two rings of four points. A second reference to the same
        // drawing would be skipped, so the next one is an id that is not in the library: reading
        // it would fail with "removed" rather than the budget message.
        r.drawings.push(DrawingRef {
            id: 4242,
            display: "x".into(),
        });
        let tight = Budget {
            paths: 10,
            points: 7,
        };
        let err = freeze(&s, &r, tight).unwrap_err();
        assert!(err.contains("too much detail"), "{err}");
        let few_paths = Budget {
            paths: 1,
            points: 100,
        };
        let one = request(&s, &ids[..1], drawing);
        let err = freeze(&s, &one, few_paths).unwrap_err();
        assert!(err.contains("too much detail"), "{err}");
        // Within budget, the next reference is read and refused as removed.
        let roomy = Budget {
            paths: 10,
            points: 8,
        };
        assert!(freeze(&s, &r, roomy).unwrap_err().contains("removed"));
    }

    #[test]
    fn a_drawing_placed_across_the_antimeridian_prints_like_the_map_shows_it() {
        let dir = Scratch::new("print-antimeridian");
        let mut s = store(&dir);
        let root = s.add_root("Site", "/fabricated/site").unwrap();
        s.import_batch(root, &[]).unwrap();
        let mut line = feature("SITE", 0.0, Fill::None);
        line.closed = false;
        let drawing = Drawing {
            units: Units::Meters,
            layers: vec![Layer {
                name: "SITE".into(),
                visible: true,
            }],
            features: vec![
                feature("SITE", 0.0, Fill::Outer),
                feature("SITE", 0.0, Fill::Hole),
                line,
            ],
            warnings: vec![],
            bounds: Some([-100.0, -100.0, 100.0, 100.0]),
        };
        let id = s
            .add_drawing(&NewDrawing {
                root_id: root,
                rel_path: "dateline.dxf",
                size_bytes: 1,
                content_hash: "d2",
                format: DrawingFormat::Dxf,
                drawing: &drawing,
                crs_hint: None,
            })
            .unwrap()
            .id;
        // The drawing's origin is just west of 180 degrees; 1 km east is past it.
        let east_km = 1.0 / (111.32 * 10f64.to_radians().cos());
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: 179.99995,
                lat: 10.0,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: 179.99995 + east_km - 360.0,
                lat: 10.0,
            },
        ];
        s.set_drawing_registration(id, &controls, &revision(&s, id))
            .unwrap();
        // Placed this way, every ring and the line step from about 180 to about -180.
        let stored = s.drawing_map_geometry(id).unwrap().unwrap();
        for f in &stored {
            assert!(f.points.iter().any(|p| p[0] > 179.9));
            assert!(f.points.iter().any(|p| p[0] < -179.9));
        }
        let r = PrintRequest {
            title: "Dateline".into(),
            subtitle: String::new(),
            paper: Paper::Letter,
            landscape: true,
            margin: Margin::In050,
            bearing: 0.0,
            extent: Extent {
                west: 179.995,
                south: 9.995,
                east: 180.005,
                north: 10.005,
            },
            photos: vec![],
            imagery: None,
            drawings: vec![DrawingRef {
                id,
                display: display(&s, id),
            }],
            items: Default::default(),
        };
        let prepared = prepare(&s, &r).unwrap();
        assert_eq!(prepared.summaries[0].paths, 3);
        // The same page seen from the other side of the line, with the area unwrapped westward.
        let mut west = r.clone();
        west.extent.west -= 360.0;
        west.extent.east -= 360.0;
        assert_eq!(prepare(&s, &west).unwrap().summaries[0].paths, 3);
    }

    /// A drawing of one 200 m square whose south-west corner is at the given grid position.
    fn grid_square(s: &mut Store, root: i64, rel: &str, hash: &str, e: f64, n: f64) -> i64 {
        let drawing = Drawing {
            units: Units::Meters,
            layers: vec![Layer {
                name: "SITE".into(),
                visible: true,
            }],
            features: vec![Feature {
                layer: "SITE".into(),
                points: vec![
                    [e, n],
                    [e + 200.0, n],
                    [e + 200.0, n + 200.0],
                    [e, n + 200.0],
                ],
                closed: true,
                fill: Fill::None,
            }],
            warnings: vec![],
            bounds: Some([e, n, e + 200.0, n + 200.0]),
        };
        s.add_drawing(&NewDrawing {
            root_id: root,
            rel_path: rel,
            size_bytes: 1,
            content_hash: hash,
            format: DrawingFormat::Dxf,
            drawing: &drawing,
            crs_hint: None,
        })
        .unwrap()
        .id
    }

    #[test]
    fn drawings_in_different_systems_sit_at_their_own_places_and_print_together() {
        use crate::cad::crs::Confirmation;
        let dir = Scratch::new("print-two-systems");
        let mut s = store(&dir);
        let root = s.add_root("Site", "/fabricated/site").unwrap();
        s.import_batch(root, &[]).unwrap();
        // One near New York (UTM 18N) and one near Seattle (UTM 10N): two projects, two grids.
        let ny = grid_square(&mut s, root, "ny.dxf", "n1", 585_000.0, 4_511_000.0);
        let sea = grid_square(&mut s, root, "sea.dxf", "s1", 550_000.0, 5_272_000.0);
        s.set_drawing_known_crs(
            ny,
            "EPSG:32618",
            Confirmation::Region {
                region: [-74.1, 40.6, -73.8, 40.9],
            },
            &revision(&s, ny),
        )
        .unwrap();
        let ny_before = s.drawing_map_geometry(ny).unwrap().unwrap();
        s.set_drawing_known_crs(
            sea,
            "EPSG:32610",
            Confirmation::Region {
                region: [-122.6, 47.4, -122.1, 47.8],
            },
            &revision(&s, sea),
        )
        .unwrap();
        // Placing the second leaves the first where it was.
        assert_eq!(s.drawing_map_geometry(ny).unwrap().unwrap(), ny_before);
        let near = |g: &[Feature], lon: f64, lat: f64| {
            g[0].points
                .iter()
                .all(|p| (p[0] - lon).abs() < 0.2 && (p[1] - lat).abs() < 0.2)
        };
        assert!(near(&ny_before, -74.0, 40.75));
        assert!(near(
            &s.drawing_map_geometry(sea).unwrap().unwrap(),
            -122.3,
            47.6
        ));

        let request = |extent: Extent, ids: &[i64]| PrintRequest {
            title: "Two".into(),
            subtitle: String::new(),
            paper: Paper::Letter,
            landscape: true,
            margin: Margin::In050,
            bearing: 0.0,
            extent,
            photos: vec![],
            imagery: None,
            drawings: ids
                .iter()
                .map(|&id| DrawingRef {
                    id,
                    display: display(&s, id),
                })
                .collect(),
            items: Default::default(),
        };
        // Both chosen for a page over each place: only the one there is drawn, with no error.
        let ny_page = Extent {
            west: -74.01,
            south: 40.74,
            east: -73.97,
            north: 40.77,
        };
        let sea_page = Extent {
            west: -122.35,
            south: 47.59,
            east: -122.31,
            north: 47.62,
        };
        assert_eq!(
            prepare(&s, &request(ny_page, &[ny, sea]))
                .unwrap()
                .summaries[0]
                .paths,
            1
        );
        assert_eq!(
            prepare(&s, &request(sea_page, &[ny, sea]))
                .unwrap()
                .summaries[0]
                .paths,
            1
        );
        // The same two drawings chosen together are both read without either disturbing the other.
        assert_eq!(
            prepare(&s, &request(ny_page, &[sea, ny]))
                .unwrap()
                .summaries[0]
                .paths,
            1
        );
    }

    #[test]
    fn an_area_and_its_holes_are_unwrapped_as_one_run() {
        let ring = |lons: [f64; 4]| Feature {
            layer: "A".into(),
            points: lons.iter().map(|&lon| [lon, 0.0]).collect(),
            closed: true,
            fill: Fill::None,
        };
        let mut outer = ring([179.0, -179.0, -179.0, 179.0]);
        outer.fill = Fill::Outer;
        // The hole starts on the far side, so on its own it would not be shifted at all.
        let mut hole = ring([-179.5, -179.2, -179.2, -179.5]);
        hole.fill = Fill::Hole;
        let line = ring([-179.0, 179.0, 179.0, -179.0]);
        let kept = visible_paths(vec![outer, hole, line], &HashSet::new());
        let lons = |i: usize| kept[i].points.iter().map(|p| p[0]).collect::<Vec<_>>();
        assert_eq!(lons(0), [179.0, 181.0, 181.0, 179.0]);
        assert_eq!(lons(1), [180.5, 180.8, 180.8, 180.5]);
        // A plain line starts its own run.
        assert_eq!(lons(2), [-179.0, -181.0, -181.0, -179.0]);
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

    fn new_name(path: &Path) -> Destination {
        match Destination::chosen(path).unwrap() {
            Chosen::New(d) => d,
            Chosen::Existing(e) => panic!("{} is already there", e.name()),
        }
    }

    fn existing(path: &Path) -> Existing {
        match Destination::chosen(path).unwrap() {
            Chosen::Existing(e) => e,
            Chosen::New(d) => panic!("{} is not there", d.name()),
        }
    }

    #[test]
    fn a_new_file_is_saved_whole_under_the_chosen_name() {
        let dir = Scratch::new("print-save-new");
        let dest = new_name(&dir.path().join("Site walk.pdf"));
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
        let dest = new_name(&dir.path().join("plan"));
        assert_eq!(dest.name(), "plan.pdf");
        publish(PAGE, &dest).unwrap();
        // The dialog asked about "plan", not "plan.pdf", so an existing "plan.pdf" is not replaced.
        let err = Destination::chosen(&dir.path().join("plan")).unwrap_err();
        assert!(err.contains("already in that folder"), "{err}");
    }

    #[test]
    fn a_file_that_appears_while_saving_is_never_replaced() {
        let dir = Scratch::new("print-save-race");
        let dest = new_name(&dir.path().join("map.pdf"));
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
        let dest = existing(&target).confirmed();
        let saved = publish(PAGE, &dest).unwrap();
        assert!(saved.replaced);
        assert_eq!(std::fs::read(&target).unwrap(), PAGE);
        assert_eq!(listing(dir.path()), ["map.pdf"]);

        std::fs::write(&target, b"old page").unwrap();
        let dest = existing(&target).confirmed();
        std::fs::write(&target, b"edited since").unwrap();
        let err = publish(PAGE, &dest).unwrap_err();
        assert!(err.contains("changed after you chose"), "{err}");
        assert_eq!(std::fs::read(&target).unwrap(), b"edited since");
        assert_eq!(listing(dir.path()), ["map.pdf"]);
    }

    #[test]
    fn a_file_created_after_the_dialog_closed_needs_its_own_confirmation() {
        // The dialog returned a name that was free; another program creates it before the app
        // checks. Checking finds a file, which is offered for confirmation, never replaced as a
        // new name, and nothing is written until the person confirms replacing that file.
        let dir = Scratch::new("print-save-after-dialog");
        let target = dir.path().join("map.pdf");
        std::fs::write(&target, b"another program's file").unwrap();
        let found = match Destination::chosen(&target).unwrap() {
            Chosen::Existing(e) => e,
            Chosen::New(_) => panic!("an existing file must not be a new name"),
        };
        assert_eq!(found.name(), "map.pdf");
        drop(found);
        assert_eq!(std::fs::read(&target).unwrap(), b"another program's file");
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
        let dest = new_name(&dir.path().join("map.pdf"));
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
        let dest = new_name(&dir.path().join("map.pdf"));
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

    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[cfg(unix)]
    #[test]
    fn a_replacement_keeps_the_old_permissions_and_is_private_until_then() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Scratch::new("print-save-mode");
        let target = dir.path().join("map.pdf");
        for old in [0o600, 0o640] {
            std::fs::write(&target, b"old page").unwrap();
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(old)).unwrap();
            publish(PAGE, &existing(&target).confirmed()).unwrap();
            assert_eq!(mode(&target), old);
        }

        // A replacement whose write fails and whose temporary file cannot be removed leaves an
        // owner-only file, whatever the umask.
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
        let steps = Steps {
            write: &|t, b| {
                t.write_synced(&b[..4])?;
                Err(std::io::Error::other("no space left on device"))
            },
            link: &|a, b| hard_link(a, b),
            rename: &|a, b| std::fs::rename(a, b),
            remove: &|_| Err(std::io::Error::other("busy")),
        };
        let err = publish_with(PAGE, &existing(&target).confirmed(), &steps).unwrap_err();
        let left = listing(dir.path())
            .into_iter()
            .find(|n| n != "map.pdf")
            .expect("the temporary file stays");
        assert!(err.contains(&left), "{err}");
        assert_eq!(mode(&dir.path().join(&left)), 0o600);
        assert_eq!(std::fs::read(&target).unwrap(), PAGE);
        std::fs::remove_file(dir.path().join(&left)).unwrap();

        // A swap that fails after the old permissions were given leaves a file with exactly
        // those permissions, named in the message, and the old file as it was.
        let steps = Steps {
            write: &|t, b| t.write_synced(b),
            link: &|a, b| hard_link(a, b),
            rename: &|_, _| Err(std::io::Error::other("device busy")),
            remove: &|_| Err(std::io::Error::other("busy")),
        };
        let err = publish_with(b"new page", &existing(&target).confirmed(), &steps).unwrap_err();
        let left = listing(dir.path())
            .into_iter()
            .find(|n| n != "map.pdf")
            .expect("the temporary file stays");
        assert!(err.contains(&left), "{err}");
        assert_eq!(mode(&dir.path().join(&left)), 0o644);
        assert_eq!(mode(&target), 0o644);
        assert_eq!(std::fs::read(&target).unwrap(), PAGE);
    }

    #[test]
    fn a_folder_without_hard_links_is_refused_rather_than_risk_a_replace() {
        let dir = Scratch::new("print-save-nolink");
        let dest = new_name(&dir.path().join("map.pdf"));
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

    #[test]
    fn only_the_key_page_keeps_plain_dots_not_a_sheet_with_its_area_framed() {
        let dir = Scratch::new("publish-framed-pictures");
        let (s, r) = crate::print::publish::tests::set_up(&dir);
        let d = crate::print::publish::draft_publish(&s, &r).unwrap();
        let pages = d.page_photos();
        assert!(pages[0].is_empty(), "the key page");
        let framed: Vec<usize> = (1..pages.len())
            .filter(|&i| !d.scenes[i].outlines.is_empty())
            .collect();
        assert!(!framed.is_empty(), "no sheet has a frame");
        assert!(framed.iter().any(|&i| !pages[i].is_empty()), "{pages:?}");
    }
}
