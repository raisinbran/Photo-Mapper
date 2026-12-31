//! Print sets and their areas (#103, schema v12): named lists of map areas to print together
//! into one file, like publishing several sheets at once from a CAD program. Kept in the library
//! only. Sets are independent of each other and of projects and tags, so unrelated work can keep
//! its own sets side by side.

use super::setview::SetView;
use super::{
    centre, fixed_extent, projects_large_enough, Extent, Margin, Page, Paper, FIXED_SCALES, MAX_LAT,
};
use crate::db::{Result, Store, StoreError};
use crate::organize::{clean_name, MAX_NAME_CHARS};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

/// Most areas one set holds.
pub const MAX_AREAS_PER_SET: usize = 100;
/// The margin an area or a page starts with: half an inch, which every office and plotter
/// printer prints inside. Each area keeps its own margin, and a fixed-scale area is sized for its
/// page with that margin when it is saved, so the box that is stored, shown and printed is one
/// box. Schema v13 gave every stored area this margin and resized the fixed-scale boxes for the
/// thinner title and footer bands (`resize_fixed_boxes`).
pub const DEFAULT_MARGIN: Margin = Margin::In050;
/// How far, in degrees, a stored fixed-scale box may differ from the box its centre, page and
/// scale give, and still be that box: about a millimetre, far below anything a page shows,
/// and far above the rounding of storing and recomputing it.
pub const SAME_BOX_DEG: f64 = 1e-8;
/// Smallest width or height of an area, in degrees, about a metre at the equator.
const MIN_SPAN_DEG: f64 = 1e-5;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrintSet {
    pub id: i64,
    pub name: String,
    /// The project the set belongs to.
    pub project: Option<i64>,
    /// What the set remembers, once something has been saved.
    pub view: Option<SetView>,
    /// The set's areas in sheet order.
    pub areas: Vec<PrintArea>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrintArea {
    pub id: i64,
    pub set_id: i64,
    pub name: String,
    pub extent: Extent,
    pub paper: Paper,
    pub landscape: bool,
    pub margin: Margin,
    /// The scale as a denominator (1:`scale`), or `None` to fit the area to the page.
    /// The compass direction at the top of the area's sheet, in degrees; `extent` is turned to it
    /// about its middle.
    pub bearing: f64,
    pub scale: Option<u32>,
    /// Whether the area is printed when the set is.
    pub included: bool,
    /// Goes up by one on every change, so a publish can tell the area changed since it was shown.
    pub revision: i64,
}

/// What the window may set on an area. Every field is typed.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AreaInput {
    pub name: String,
    pub extent: Extent,
    pub paper: Paper,
    pub landscape: bool,
    pub margin: Margin,
    /// The compass direction at the top of the area's sheet, in degrees; `extent` is turned to it
    /// about its middle.
    #[serde(default)]
    pub bearing: f64,
    pub scale: Option<u32>,
    pub included: bool,
}

impl AreaInput {
    /// The page the area prints on.
    pub fn page(&self) -> Page {
        Page {
            paper: self.paper,
            landscape: self.landscape,
            margin_pt: self.margin.pt(),
        }
    }
}

impl PrintArea {
    /// The page the area prints on.
    pub fn page(&self) -> Page {
        Page {
            paper: self.paper,
            landscape: self.landscape,
            margin_pt: self.margin.pt(),
        }
    }
}

/// The extent as stored: west moved into [-180, 180) by whole turns, inside the map's latitude
/// limit, at least about a metre each way. A fixed-scale area is sized for its page around the
/// centre it was given, so the stored box is the one that prints.
pub fn clean_extent(e: Extent, page: Page, scale: Option<u32>) -> Result<Extent> {
    let bad = |why| Err(StoreError::InvalidValue(why));
    if ![e.west, e.south, e.east, e.north]
        .iter()
        .all(|v| v.is_finite())
    {
        return bad("An area's edges must be numbers.");
    }
    if e.east - e.west < MIN_SPAN_DEG || e.north - e.south < MIN_SPAN_DEG {
        return bad("An area is too small to publish.");
    }
    if e.east - e.west > 360.0 {
        return bad("An area can be at most once around the world.");
    }
    if e.south < -MAX_LAT || e.north > MAX_LAT {
        return bad("An area reaches beyond the map's latitude limit.");
    }
    let e = match scale {
        None => e,
        Some(s) => {
            if !FIXED_SCALES.contains(&s) {
                return bad("That scale is not one the app offers.");
            }
            let (lon, lat) = centre(e);
            fixed_extent(lon, lat, page, s).map_err(|_| {
                StoreError::InvalidValue("At that scale the area reaches beyond the map's limit.")
            })?
        }
    };
    let turns = ((e.west + 180.0) / 360.0).floor() * 360.0;
    let mut out = Extent {
        west: e.west - turns,
        east: e.east - turns,
        ..e
    };
    // Rounding can leave west a hair under -180 or at 180.
    if out.west < -180.0 {
        out.west += 360.0;
        out.east += 360.0;
    } else if out.west >= 180.0 {
        out.west -= 360.0;
        out.east -= 360.0;
    }
    if !projects_large_enough(out) {
        return bad("An area is too small to publish.");
    }
    Ok(out)
}

/// The bearing as stored: within (-180, 180], to a hundredth of a degree.
pub fn clean_bearing(b: f64) -> Result<f64> {
    if !b.is_finite() || b.abs() > 360.0 {
        return Err(StoreError::InvalidValue(
            "An area's turn must be a number of degrees from -360 to 360.",
        ));
    }
    let b = (b * 100.0).round() / 100.0;
    let b = b - 360.0 * ((b - 180.0) / 360.0).ceil();
    // No negative zero, so a stored value reads back as itself.
    Ok(b + 0.0)
}

/// Schema v13: resizes every stored fixed-scale box to the page's map box at its scale around
/// the box's own centre, now that pages have quarter-inch margins and thinner bands. An area
/// whose larger box would reach past the map's latitude limit keeps its box and fits it to the
/// page instead, so the library still opens. Each changed area's revision goes up, so a publish
/// prepared before the change is refused.
pub(crate) fn resize_fixed_boxes(conn: &rusqlite::Connection) -> Result<()> {
    let rows: Vec<(i64, Extent, String, bool, u32)> = {
        // Every row has the default margin here: the column was added in this step.
        let mut stmt = conn.prepare(
            "SELECT id, west, south, east, north, paper, landscape, scale FROM print_area
             WHERE scale IS NOT NULL ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                Extent {
                    west: r.get(1)?,
                    south: r.get(2)?,
                    east: r.get(3)?,
                    north: r.get(4)?,
                },
                r.get(5)?,
                r.get::<_, i64>(6)? == 1,
                r.get(7)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (id, extent, paper, landscape, scale) in rows {
        // An unknown paper is left for the library's own check to refuse, as before.
        let Some(paper) = Paper::parse(&paper) else {
            continue;
        };
        let page = Page {
            paper,
            landscape,
            margin_pt: DEFAULT_MARGIN.pt(),
        };
        match clean_extent(extent, page, Some(scale)) {
            Ok(e) => conn.execute(
                "UPDATE print_area SET west = ?1, south = ?2, east = ?3, north = ?4,
                 revision = revision + 1 WHERE id = ?5",
                params![e.west, e.south, e.east, e.north, id],
            )?,
            Err(_) => conn.execute(
                "UPDATE print_area SET scale = NULL, revision = revision + 1 WHERE id = ?1",
                params![id],
            )?,
        };
    }
    Ok(())
}

/// Whether a stored box is the one its scale, page and centre give, within [`SAME_BOX_DEG`].
fn fits_its_scale(a: &PrintArea) -> bool {
    let Some(scale) = a.scale else {
        return true;
    };
    clean_extent(a.extent, a.page(), Some(scale)).is_ok_and(|e| {
        [
            (e.west, a.extent.west),
            (e.south, a.extent.south),
            (e.east, a.extent.east),
            (e.north, a.extent.north),
        ]
        .iter()
        .all(|(x, y)| (x - y).abs() <= SAME_BOX_DEG)
    })
}

fn read_area(r: &Row<'_>) -> rusqlite::Result<(PrintArea, String, String)> {
    let scale: Option<i64> = r.get(9)?;
    Ok((
        PrintArea {
            id: r.get(0)?,
            set_id: r.get(1)?,
            name: r.get(2)?,
            extent: Extent {
                west: r.get(3)?,
                south: r.get(4)?,
                east: r.get(5)?,
                north: r.get(6)?,
            },
            // Set from the stored name by the caller, which refuses one it does not know.
            paper: Paper::Letter,
            landscape: r.get::<_, i64>(8)? == 1,
            margin: {
                let stored: String = r.get(13)?;
                Margin::parse(&stored).ok_or_else(|| {
                    rusqlite::Error::FromSqlConversionFailure(
                        13,
                        rusqlite::types::Type::Text,
                        "an area's margin is not one the app offers".into(),
                    )
                })?
            },
            scale: scale.and_then(|s| u32::try_from(s).ok()),
            included: r.get::<_, i64>(10)? == 1,
            revision: r.get(11)?,
            bearing: r.get(14)?,
        },
        r.get(12)?,
        r.get(7)?,
    ))
}

/// Every area row in set order with its stored place, for the read check.
fn read_area_placed(r: &Row<'_>) -> rusqlite::Result<((PrintArea, String, String), i64)> {
    Ok((read_area(r)?, r.get(15)?))
}

const AREA_COLUMNS: &str = "id, set_id, name, west, south, east, north, paper, landscape, \
                            scale, included, revision, name_key, margin, bearing";

/// The name with " copy", or " copy 2" and up, cut so the whole stays within the name limit.
fn copy_name(name: &str, n: usize) -> String {
    let suffix = if n == 1 {
        " copy".to_string()
    } else {
        format!(" copy {n}")
    };
    let keep = MAX_NAME_CHARS - suffix.chars().count();
    let base: String = name.chars().take(keep).collect();
    format!("{}{suffix}", base.trim_end())
}

impl Store {
    /// Every print set with its areas, sets in name order. Fails if a stored value is not one
    /// the app would write (a restored library is read with this): a bad name, paper, scale or
    /// box, a fixed-scale box that is not the one its scale gives, places in a set that are not
    /// 0, 1, 2 and on, or more areas in a set than it may hold. Nothing is changed or dropped.
    pub fn print_sets(&self) -> Result<Vec<PrintSet>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, name_key, project_id, view FROM print_set ORDER BY name_key, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?;
        let mut sets = Vec::new();
        for row in rows {
            let (id, name, key, project, view) = row?;
            let view = view
                .map(|v| {
                    SetView::from_stored(&v).ok_or(StoreError::InvalidValue(
                        "A sheet set's saved view in this library is not valid.",
                    ))
                })
                .transpose()?;
            match clean_name(&name) {
                Ok(clean) if clean == (name.clone(), key) => {}
                _ => {
                    return Err(StoreError::InvalidValue(
                        "A sheet set name in this library is not valid.",
                    ))
                }
            }
            sets.push(PrintSet {
                id,
                name,
                project,
                view,
                areas: Vec::new(),
            });
        }
        let index: std::collections::HashMap<i64, usize> =
            sets.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let mut stmt = conn.prepare(&format!(
            "SELECT {AREA_COLUMNS}, position FROM print_area ORDER BY set_id, position, id"
        ))?;
        let rows = stmt.query_map([], read_area_placed)?;
        let bad = || StoreError::InvalidValue("An area in this library is not valid.");
        for row in rows {
            let ((mut area, key, paper), position) = row?;
            area.paper = Paper::parse(&paper).ok_or_else(bad)?;
            let name_ok = matches!(clean_name(&area.name), Ok(c) if c == (area.name.clone(), key));
            let extent_ok =
                clean_extent(area.extent, area.page(), None).is_ok_and(|e| e == area.extent);
            let scale_ok = area.scale.is_none_or(|s| FIXED_SCALES.contains(&s));
            let bearing_ok = clean_bearing(area.bearing).is_ok_and(|b| b == area.bearing);
            if !name_ok || !extent_ok || !bearing_ok || !scale_ok || !fits_its_scale(&area) {
                return Err(bad());
            }
            let set = index.get(&area.set_id).ok_or_else(bad)?;
            let areas = &mut sets[*set].areas;
            if usize::try_from(position).ok() != Some(areas.len())
                || areas.len() >= MAX_AREAS_PER_SET
            {
                return Err(StoreError::InvalidValue(
                    "A sheet set in this library has areas out of order or too many areas.",
                ));
            }
            areas.push(area);
        }
        Ok(sets)
    }

    /// One set with its areas.
    pub fn print_set(&self, id: i64) -> Result<PrintSet> {
        self.print_sets()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or(StoreError::UnknownId(id))
    }

    /// A new empty set, in a project or in none. Its name must be new among that project's sets.
    pub fn create_print_set(&self, raw_name: &str, project: Option<i64>) -> Result<PrintSet> {
        let (name, key) = clean_name(raw_name)?;
        self.require_project(project)?;
        if self.set_name_in_use(&key, project, None)? {
            return Err(set_taken());
        }
        self.conn().execute(
            "INSERT INTO print_set (name, name_key, project_id) VALUES (?1, ?2, ?3)",
            params![name, key, project],
        )?;
        Ok(PrintSet {
            id: self.conn().last_insert_rowid(),
            name,
            project,
            view: None,
            areas: Vec::new(),
        })
    }

    fn require_project(&self, project: Option<i64>) -> Result<()> {
        if let Some(p) = project {
            let found: bool = self.conn().query_row(
                "SELECT EXISTS (SELECT 1 FROM photo_group WHERE id = ?1 AND kind = 'project')",
                [p],
                |r| r.get(0),
            )?;
            if !found {
                return Err(StoreError::UnknownId(p));
            }
        }
        Ok(())
    }

    /// Puts the set in a project, or in none. Refused if that project already has a set of the
    /// same name.
    pub fn set_print_set_project(&self, id: i64, project: Option<i64>) -> Result<()> {
        self.require_set(id)?;
        self.require_project(project)?;
        let key: String =
            self.conn()
                .query_row("SELECT name_key FROM print_set WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
        if self.set_name_in_use(&key, project, Some(id))? {
            return Err(set_taken());
        }
        self.conn().execute(
            "UPDATE print_set SET project_id = ?2 WHERE id = ?1",
            params![id, project],
        )?;
        Ok(())
    }

    /// Keeps what the set remembers.
    pub fn save_print_set_view(&self, id: i64, view: &SetView) -> Result<()> {
        let stored = view.to_stored().ok_or(StoreError::InvalidValue(
            "That text or filter is too long to keep with the sheet set.",
        ))?;
        self.require_set(id)?;
        self.conn().execute(
            "UPDATE print_set SET view = ?2 WHERE id = ?1",
            params![id, stored],
        )?;
        Ok(())
    }

    /// Renaming to a different letter case of the same name is allowed.
    pub fn rename_print_set(&self, id: i64, raw_name: &str) -> Result<String> {
        let (name, key) = clean_name(raw_name)?;
        self.require_set(id)?;
        let project: Option<i64> = self.conn().query_row(
            "SELECT project_id FROM print_set WHERE id = ?1",
            [id],
            |r| r.get(0),
        )?;
        if self.set_name_in_use(&key, project, Some(id))? {
            return Err(set_taken());
        }
        self.conn().execute(
            "UPDATE print_set SET name = ?2, name_key = ?3 WHERE id = ?1",
            params![id, name, key],
        )?;
        Ok(name)
    }

    /// Removes the set and its areas. Nothing else in the library changes.
    pub fn delete_print_set(&self, id: i64) -> Result<()> {
        let changed = self
            .conn()
            .execute("DELETE FROM print_set WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(StoreError::UnknownId(id));
        }
        Ok(())
    }

    /// Adds an area at the end of the set.
    pub fn add_print_area(&mut self, set_id: i64, input: &AreaInput) -> Result<PrintArea> {
        let (name, key) = clean_name(&input.name)?;
        let extent = clean_extent(input.extent, input.page(), input.scale)?;
        let tx = self.conn_mut().transaction()?;
        let id = insert_area(&tx, set_id, None, &name, &key, extent, input)?;
        tx.commit()?;
        self.print_area(id)
    }

    /// Changes every setting of an area and moves its revision on.
    pub fn update_print_area(&self, id: i64, input: &AreaInput) -> Result<PrintArea> {
        let (name, key) = clean_name(&input.name)?;
        let extent = clean_extent(input.extent, input.page(), input.scale)?;
        let set_id = self.print_area(id)?.set_id;
        if self.area_name_in_use(set_id, &key, Some(id))? {
            return Err(area_taken());
        }
        self.conn().execute(
            "UPDATE print_area SET name = ?2, name_key = ?3, west = ?4, south = ?5, east = ?6,
             north = ?7, paper = ?8, landscape = ?9, scale = ?10, included = ?11, margin = ?12,
             bearing = ?13, revision = revision + 1
             WHERE id = ?1",
            params![
                id,
                name,
                key,
                extent.west,
                extent.south,
                extent.east,
                extent.north,
                input.paper.name(),
                i64::from(input.landscape),
                input.scale,
                i64::from(input.included),
                input.margin.as_str(),
                clean_bearing(input.bearing)?,
            ],
        )?;
        self.print_area(id)
    }

    /// Removes an area; the areas after it move up one place.
    pub fn delete_print_area(&mut self, id: i64) -> Result<()> {
        let area = self.print_area_position(id)?;
        let tx = self.conn_mut().transaction()?;
        tx.execute("DELETE FROM print_area WHERE id = ?1", [id])?;
        tx.execute(
            "UPDATE print_area SET position = position - 1 WHERE set_id = ?1 AND position > ?2",
            params![area.0, area.1],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// A copy of an area, named "… copy" (or "… copy 2" and up), placed right after it.
    pub fn duplicate_print_area(&mut self, id: i64) -> Result<PrintArea> {
        let original = self.print_area(id)?;
        let (set_id, position) = self.print_area_position(id)?;
        let mut n = 1;
        let (name, key) = loop {
            let (name, key) = clean_name(&copy_name(&original.name, n))?;
            if !self.area_name_in_use(set_id, &key, None)? {
                break (name, key);
            }
            n += 1;
            if n > MAX_AREAS_PER_SET + 1 {
                return Err(area_taken());
            }
        };
        let input = AreaInput {
            bearing: original.bearing,
            name: name.clone(),
            extent: original.extent,
            paper: original.paper,
            landscape: original.landscape,
            margin: original.margin,
            scale: original.scale,
            included: original.included,
        };
        let tx = self.conn_mut().transaction()?;
        let new_id = insert_area(
            &tx,
            set_id,
            Some(position + 1),
            &name,
            &key,
            original.extent,
            &input,
        )?;
        tx.commit()?;
        self.print_area(new_id)
    }

    /// Puts the set's areas in the order given, which must name each of its areas exactly once.
    pub fn reorder_print_areas(&mut self, set_id: i64, ids: &[i64]) -> Result<()> {
        let set = self.print_set(set_id)?;
        let mut current: Vec<i64> = set.areas.iter().map(|a| a.id).collect();
        let mut asked = ids.to_vec();
        current.sort_unstable();
        asked.sort_unstable();
        if current != asked {
            return Err(StoreError::InvalidValue(
                "The new order must list each of the set's areas once. Refresh and try again.",
            ));
        }
        let tx = self.conn_mut().transaction()?;
        // Moved out of the way first, so no two areas ever share a place mid-way.
        tx.execute(
            "UPDATE print_area SET position = position + ?2 WHERE set_id = ?1",
            params![set_id, i64::try_from(ids.len()).unwrap_or(i64::MAX / 2)],
        )?;
        for (place, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE print_area SET position = ?2 WHERE id = ?1",
                params![id, i64::try_from(place).unwrap_or(0)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn print_area(&self, id: i64) -> Result<PrintArea> {
        let row = self
            .conn()
            .query_row(
                &format!("SELECT {AREA_COLUMNS} FROM print_area WHERE id = ?1"),
                [id],
                read_area,
            )
            .optional()?;
        let (mut area, _, paper) = row.ok_or(StoreError::UnknownId(id))?;
        area.paper = Paper::parse(&paper).ok_or(StoreError::InvalidValue(
            "An area in this library is not valid.",
        ))?;
        Ok(area)
    }

    fn print_area_position(&self, id: i64) -> Result<(i64, i64)> {
        self.conn()
            .query_row(
                "SELECT set_id, position FROM print_area WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(StoreError::UnknownId(id))
    }

    fn require_set(&self, id: i64) -> Result<()> {
        let found: Option<i64> = self
            .conn()
            .query_row("SELECT id FROM print_set WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        found.map(|_| ()).ok_or(StoreError::UnknownId(id))
    }

    fn set_name_in_use(
        &self,
        key: &str,
        project: Option<i64>,
        except: Option<i64>,
    ) -> Result<bool> {
        Ok(self
            .conn()
            .prepare(
                "SELECT 1 FROM print_set WHERE name_key = ?1 AND project_id IS ?2 AND id IS NOT ?3",
            )?
            .exists(params![key, project, except])?)
    }

    fn area_name_in_use(&self, set_id: i64, key: &str, except: Option<i64>) -> Result<bool> {
        Ok(self
            .conn()
            .prepare(
                "SELECT 1 FROM print_area WHERE set_id = ?1 AND name_key = ?2 AND id IS NOT ?3",
            )?
            .exists(params![set_id, key, except])?)
    }
}

/// Inserts an area at `place` (or at the end), moving later areas down one. Checks the set,
/// its size and the name inside the transaction.
fn insert_area(
    tx: &rusqlite::Transaction<'_>,
    set_id: i64,
    place: Option<i64>,
    name: &str,
    key: &str,
    extent: Extent,
    input: &AreaInput,
) -> Result<i64> {
    let exists: Option<i64> = tx
        .query_row("SELECT id FROM print_set WHERE id = ?1", [set_id], |r| {
            r.get(0)
        })
        .optional()?;
    exists.ok_or(StoreError::UnknownId(set_id))?;
    let count: i64 = tx.query_row(
        "SELECT count(*) FROM print_area WHERE set_id = ?1",
        [set_id],
        |r| r.get(0),
    )?;
    if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_AREAS_PER_SET {
        return Err(StoreError::InvalidValue(
            "A sheet set can hold at most 100 areas.",
        ));
    }
    if tx
        .prepare("SELECT 1 FROM print_area WHERE set_id = ?1 AND name_key = ?2")?
        .exists(params![set_id, key])?
    {
        return Err(area_taken());
    }
    let place = place.unwrap_or(count);
    // Moved from the end backwards, so no two areas ever share a place mid-way.
    let mut later = tx.prepare(
        "SELECT id FROM print_area WHERE set_id = ?1 AND position >= ?2 ORDER BY position DESC",
    )?;
    let ids: Vec<i64> = later
        .query_map(params![set_id, place], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids {
        tx.execute(
            "UPDATE print_area SET position = position + 1 WHERE id = ?1",
            [id],
        )?;
    }
    tx.execute(
        "INSERT INTO print_area (set_id, position, name, name_key, west, south, east, north,
         paper, landscape, scale, included, margin, bearing)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            set_id,
            place,
            name,
            key,
            extent.west,
            extent.south,
            extent.east,
            extent.north,
            input.paper.name(),
            i64::from(input.landscape),
            input.scale,
            i64::from(input.included),
            input.margin.as_str(),
            clean_bearing(input.bearing)?,
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

fn set_taken() -> StoreError {
    StoreError::InvalidValue("A sheet set in that project already has that name.")
}

fn area_taken() -> StoreError {
    StoreError::InvalidValue("An area with that name is already in this set.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::MIGRATIONS;
    use crate::organize::GroupKind;
    use crate::test_support::Scratch;
    use rusqlite::Connection;

    fn store(dir: &Scratch) -> Store {
        Store::open(&dir.path().join("library.sqlite3")).unwrap()
    }

    fn area(name: &str, west: f64) -> AreaInput {
        AreaInput {
            bearing: 0.0,
            name: name.into(),
            extent: Extent {
                west,
                south: 40.0,
                east: west + 0.01,
                north: 40.01,
            },
            paper: Paper::Letter,
            landscape: true,
            margin: DEFAULT_MARGIN,
            scale: None,
            included: true,
        }
    }

    fn page(paper: Paper, landscape: bool) -> Page {
        Page {
            paper,
            landscape,
            margin_pt: DEFAULT_MARGIN.pt(),
        }
    }

    fn names(s: &Store, set: i64) -> Vec<String> {
        s.print_set(set)
            .unwrap()
            .areas
            .into_iter()
            .map(|a| a.name)
            .collect()
    }

    #[test]
    fn a_v11_library_upgrades_with_no_print_sets() {
        let dir = Scratch::new("areas-v11");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..11] {
                conn.execute_batch(step).unwrap();
            }
            conn.pragma_update(None, "user_version", 11).unwrap();
        }
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        assert!(s.print_sets().unwrap().is_empty());
        let set = s.create_print_set("Site A", None).unwrap().id;
        s.add_print_area(set, &area("North", -73.9)).unwrap();
        assert_eq!(names(&s, set), ["North"]);
    }

    #[test]
    fn a_v17_library_keeps_its_sets_and_areas_and_lets_projects_reuse_names() {
        let dir = Scratch::new("areas-v17");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..17] {
                conn.execute_batch(step).unwrap();
            }
            conn.execute_batch(
                "INSERT INTO photo_group (id, kind, name, name_key) VALUES (1, 'project', 'P', 'p'),
                     (2, 'project', 'Q', 'q');
                 INSERT INTO print_set (id, name, name_key, project_id, view)
                     VALUES (5, 'Final', 'final', 1, NULL), (6, 'Other', 'other', NULL, NULL);",
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 17).unwrap();
            conn.execute(
                "INSERT INTO print_area (set_id, position, name, name_key, west, south, east, north,
                     paper, landscape, scale, included, revision, margin, bearing)
                 VALUES (5, 0, 'North', 'north', -74, 40, -73, 41, 'letter', 1, NULL, 1, 1, '0.5in', 0)",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        let sets = s.print_sets().unwrap();
        assert_eq!(sets.len(), 2);
        let five = sets.iter().find(|x| x.id == 5).unwrap();
        assert_eq!(five.project, Some(1));
        assert_eq!(five.areas.len(), 1, "the upgrade must not delete areas");
        // The same name in another project, and none, now works; in the same project it does not.
        assert!(s.create_print_set("Final", Some(2)).is_ok());
        assert!(s.create_print_set("final", None).is_ok());
        assert!(s.create_print_set("FINAL", Some(1)).is_err());
        assert!(s.create_print_set("Nobody", Some(99)).is_err());
    }

    #[test]
    fn a_set_moves_or_is_renamed_only_to_a_free_name_in_its_project() {
        let dir = Scratch::new("areas-scope");
        let s = store(&dir);
        let p = s
            .create_group(crate::organize::GroupKind::Project, "P")
            .unwrap()
            .id;
        let q = s
            .create_group(crate::organize::GroupKind::Project, "Q")
            .unwrap()
            .id;
        let a = s.create_print_set("Final", Some(p)).unwrap().id;
        let b = s.create_print_set("Final", Some(q)).unwrap().id;
        let loose = s.create_print_set("Final", None).unwrap().id;
        // Moving one into a project that has the name is refused, and nothing changes.
        assert!(s.set_print_set_project(loose, Some(p)).is_err());
        assert_eq!(s.print_set(loose).unwrap().project, None);
        // A rename is checked against the set's own project only.
        let c = s.create_print_set("Draft", Some(p)).unwrap().id;
        assert!(s.rename_print_set(c, "final").is_err());
        assert!(s.rename_print_set(b, "Draft").is_ok());
        // Leaving a project for the unassigned sets is checked the same way.
        assert!(s.set_print_set_project(a, None).is_err());
        assert_eq!(s.print_set(a).unwrap().project, Some(p));
    }

    #[test]
    fn deleting_a_project_keeps_its_sets_renaming_any_that_clash_with_an_unassigned_one() {
        let dir = Scratch::new("areas-project-delete");
        let s = store(&dir);
        let p = s
            .create_group(crate::organize::GroupKind::Project, "P")
            .unwrap()
            .id;
        let mine = s.create_print_set("Final", Some(p)).unwrap().id;
        let plain = s.create_print_set("Plan", Some(p)).unwrap().id;
        let loose = s.create_print_set("Final", None).unwrap().id;
        s.create_print_set("Final (2)", None).unwrap();
        s.delete_group(crate::organize::GroupKind::Project, p)
            .unwrap();
        let sets = s.print_sets().unwrap();
        assert_eq!(sets.len(), 4, "no set is lost");
        assert!(sets.iter().all(|x| x.project.is_none()));
        let name = |id: i64| sets.iter().find(|x| x.id == id).unwrap().name.clone();
        assert_eq!(name(loose), "Final");
        assert_eq!(name(mine), "Final (3)");
        assert_eq!(name(plain), "Plan");
    }

    #[test]
    fn a_failed_project_delete_changes_no_set() {
        let snapshot = |s: &Store| -> Vec<(i64, String, Option<i64>)> {
            s.print_sets()
                .unwrap()
                .into_iter()
                .map(|x| (x.id, x.name, x.project))
                .collect()
        };
        for trigger in [
            // A later set's change fails.
            "CREATE TRIGGER t BEFORE UPDATE ON print_set WHEN NEW.name = 'Final (3)'
                 BEGIN SELECT RAISE(ABORT, 'no'); END",
            // The project's own delete fails.
            "CREATE TRIGGER t BEFORE DELETE ON photo_group BEGIN SELECT RAISE(ABORT, 'no'); END",
        ] {
            let dir = Scratch::new("areas-delete-fails");
            let s = store(&dir);
            let p = s
                .create_group(crate::organize::GroupKind::Project, "P")
                .unwrap()
                .id;
            s.create_print_set("Plan", Some(p)).unwrap();
            s.create_print_set("Final", Some(p)).unwrap();
            s.create_print_set("Final", None).unwrap();
            s.create_print_set("Final (2)", None).unwrap();
            let before = snapshot(&s);
            s.conn().execute_batch(trigger).unwrap();
            assert!(s
                .delete_group(crate::organize::GroupKind::Project, p)
                .is_err());
            assert_eq!(snapshot(&s), before, "no set was renamed or detached");
            assert!(
                s.groups().unwrap().iter().any(|g| g.id == p),
                "the project stays"
            );
        }
    }

    #[test]
    fn sets_are_named_once_whatever_the_case_and_stay_apart() {
        let dir = Scratch::new("areas-sets");
        let mut s = store(&dir);
        let a = s.create_print_set("  Site A ", None).unwrap();
        assert_eq!(a.name, "Site A");
        assert!(s.create_print_set("site a", None).is_err());
        assert!(s.create_print_set("", None).is_err());
        let b = s.create_print_set("Site B", None).unwrap().id;
        assert!(s.rename_print_set(b, "SITE A").is_err());
        assert_eq!(s.rename_print_set(a.id, "SITE A").unwrap(), "SITE A");
        // The same area name in two sets is two areas.
        s.add_print_area(a.id, &area("North", -73.9)).unwrap();
        s.add_print_area(b, &area("North", 10.0)).unwrap();
        assert!(s.add_print_area(b, &area("north", 11.0)).is_err());
        s.delete_print_set(a.id).unwrap();
        let left = s.print_sets().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].areas.len(), 1);
        let rows: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM print_area", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1, "the deleted set's areas go with it");
        assert!(matches!(
            s.delete_print_set(a.id),
            Err(StoreError::UnknownId(_))
        ));
        assert!(s.add_print_area(a.id, &area("East", 0.0)).is_err());
    }

    #[test]
    fn areas_keep_their_order_through_every_change() {
        let dir = Scratch::new("areas-order");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let a = s.add_print_area(set, &area("A", 0.0)).unwrap();
        let b = s.add_print_area(set, &area("B", 1.0)).unwrap();
        let c = s.add_print_area(set, &area("C", 2.0)).unwrap();
        assert_eq!(names(&s, set), ["A", "B", "C"]);
        let copy = s.duplicate_print_area(a.id).unwrap();
        assert_eq!(copy.extent, a.extent);
        s.duplicate_print_area(a.id).unwrap();
        assert_eq!(names(&s, set), ["A", "A copy 2", "A copy", "B", "C"]);
        s.delete_print_area(copy.id).unwrap();
        assert_eq!(names(&s, set), ["A", "A copy 2", "B", "C"]);
        let ids: Vec<i64> = s
            .print_set(set)
            .unwrap()
            .areas
            .iter()
            .map(|a| a.id)
            .collect();
        s.reorder_print_areas(set, &[c.id, ids[1], a.id, b.id])
            .unwrap();
        assert_eq!(names(&s, set), ["C", "A copy 2", "A", "B"]);
        // Not every area once: refused, order unchanged.
        assert!(s.reorder_print_areas(set, &[c.id, a.id, b.id]).is_err());
        assert!(s
            .reorder_print_areas(set, &[c.id, c.id, a.id, b.id])
            .is_err());
        assert_eq!(names(&s, set), ["C", "A copy 2", "A", "B"]);
        let positions: Vec<i64> = s
            .conn()
            .prepare("SELECT position FROM print_area WHERE set_id = ?1 ORDER BY position")
            .unwrap()
            .query_map([set], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(positions, [0, 1, 2, 3]);
    }

    #[test]
    fn an_update_moves_the_revision_on_and_a_long_name_copies_within_the_limit() {
        let dir = Scratch::new("areas-update");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let long = "x".repeat(MAX_NAME_CHARS);
        let a = s.add_print_area(set, &area(&long, 0.0)).unwrap();
        assert_eq!(a.revision, 1);
        let copy = s.duplicate_print_area(a.id).unwrap();
        assert_eq!(copy.name.chars().count(), MAX_NAME_CHARS);
        assert!(copy.name.ends_with(" copy"));
        let mut changed = area("Renamed", 5.0);
        changed.included = false;
        let after = s.update_print_area(a.id, &changed).unwrap();
        assert_eq!(after.revision, 2);
        assert!(!after.included);
        assert_eq!(after.name, "Renamed");
        assert!(s.update_print_area(a.id, &area(&copy.name, 0.0)).is_err());
        assert!(matches!(
            s.update_print_area(9999, &area("Z", 0.0)),
            Err(StoreError::UnknownId(9999))
        ));
    }

    #[test]
    fn extents_are_checked_and_moved_onto_the_first_world() {
        let p = Paper::Letter;
        let e = |west: f64, south: f64, east: f64, north: f64| Extent {
            west,
            south,
            east,
            north,
        };
        // Panned two turns east: same place, west back in [-180, 180).
        let moved = clean_extent(e(530.0, 1.0, 531.0, 2.0), page(p, false), None).unwrap();
        assert!((moved.west - 170.0).abs() < 1e-9 && (moved.east - 171.0).abs() < 1e-9);
        let across = clean_extent(e(179.5, 1.0, 180.5, 2.0), page(p, false), None).unwrap();
        assert_eq!((across.west, across.east), (179.5, 180.5));
        for bad in [
            e(0.0, 1.0, 0.0, 2.0),
            e(0.0, 2.0, 1.0, 1.0),
            e(0.0, 1.0, 361.0, 2.0),
            e(0.0, 80.0, 1.0, 86.0),
            e(f64::NAN, 1.0, 1.0, 2.0),
        ] {
            assert!(clean_extent(bad, page(p, false), None).is_err(), "{bad:?}");
        }
        assert!(clean_extent(e(0.0, 1.0, 1.0, 2.0), page(p, false), Some(250)).is_err());
    }

    #[test]
    fn a_fixed_scale_area_is_sized_for_its_page_around_its_centre() {
        let dir = Scratch::new("areas-scale");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let mut input = area("Scaled", -122.4);
        input.scale = Some(240);
        let a = s.add_print_area(set, &input).unwrap();
        let (lon, lat) = centre(a.extent);
        let (was_lon, was_lat) = centre(input.extent);
        assert!((lon - was_lon).abs() < 1e-9 && (lat - was_lat).abs() < 1e-9);
        let page = Page {
            paper: Paper::Letter,
            landscape: true,
            margin_pt: DEFAULT_MARGIN.pt(),
        };
        assert_eq!(a.extent, fixed_extent(was_lon, was_lat, page, 240).unwrap());
        // Read back as saved, which a restored library is checked against.
        assert_eq!(s.print_sets().unwrap()[0].areas[0], a);
    }

    #[test]
    fn a_stored_value_the_app_would_not_write_is_refused_on_read() {
        let dir = Scratch::new("areas-bad");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let a = s.add_print_area(set, &area("A", 0.0)).unwrap();
        s.conn()
            .execute("UPDATE print_area SET name = ' A' WHERE id = ?1", [a.id])
            .unwrap();
        assert!(s.print_sets().is_err());
        s.conn()
            .execute(
                "UPDATE print_area SET name = 'A', north = 89 WHERE id = ?1",
                [a.id],
            )
            .unwrap();
        assert!(s.print_sets().is_err());
        s.conn()
            .execute("UPDATE print_area SET north = 40.01 WHERE id = ?1", [a.id])
            .unwrap();
        assert!(s.print_sets().is_ok());
        // The table itself refuses a scale the app does not offer; a paper name it does not know
        // is refused when read.
        assert!(s
            .conn()
            .execute("UPDATE print_area SET scale = 250 WHERE id = ?1", [a.id])
            .is_err());
        s.conn()
            .execute(
                "UPDATE print_area SET paper = 'poster' WHERE id = ?1",
                [a.id],
            )
            .unwrap();
        assert!(s.print_sets().is_err());
    }

    #[test]
    fn every_paper_size_and_a_custom_one_can_be_saved() {
        let dir = Scratch::new("areas-paper");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let names = ["arch_e1", "jis_b3", "custom:30x100in"];
        for (i, name) in names.into_iter().enumerate() {
            let mut input = area(name, f64::from(i as u32));
            input.paper = Paper::parse(name).unwrap();
            s.add_print_area(set, &input).unwrap();
        }
        let saved: Vec<String> = s
            .print_set(set)
            .unwrap()
            .areas
            .iter()
            .map(|a| a.paper.name())
            .collect();
        assert_eq!(saved, names);
    }

    #[test]
    fn a_set_holds_at_most_its_limit_of_areas() {
        let dir = Scratch::new("areas-limit");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        for i in 0..MAX_AREAS_PER_SET {
            s.add_print_area(set, &area(&format!("A{i}"), 0.0)).unwrap();
        }
        assert!(s.add_print_area(set, &area("One more", 0.0)).is_err());
        let first = s.print_set(set).unwrap().areas[0].id;
        assert!(s.duplicate_print_area(first).is_err());
    }

    #[test]
    fn a_set_must_hold_its_areas_in_places_0_1_2_and_no_more_than_its_limit() {
        let dir = Scratch::new("areas-places");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let a = s.add_print_area(set, &area("A", 0.0)).unwrap().id;
        let b = s.add_print_area(set, &area("B", 1.0)).unwrap().id;
        let place = |s: &Store, id: i64, at: i64| {
            s.conn()
                .execute(
                    "UPDATE print_area SET position = ?2 WHERE id = ?1",
                    [id, at],
                )
                .unwrap();
        };
        for (at_a, at_b) in [(0, 10), (0, 0), (1, 2)] {
            place(&s, a, at_a);
            place(&s, b, at_b);
            assert!(s.print_sets().is_err(), "{at_a} {at_b}");
        }
        place(&s, a, 1);
        place(&s, b, 0);
        assert_eq!(names(&s, set), ["B", "A"]);
        // More areas than a set may hold, written past the app.
        for i in 2..=MAX_AREAS_PER_SET {
            s.conn()
                .execute(
                    "INSERT INTO print_area (set_id, position, name, name_key, west, south, east,
                     north, paper, landscape) VALUES (?1, ?2, ?3, ?3, 0, 40, 0.01, 40.01,
                     'letter', 1)",
                    rusqlite::params![set, i as i64, format!("x{i}")],
                )
                .unwrap();
        }
        assert!(s.print_sets().is_err());
    }

    #[test]
    fn a_stored_fixed_scale_box_must_be_the_one_its_scale_gives() {
        let dir = Scratch::new("areas-scale-read");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let mut input = area("Scaled", 10.0);
        input.scale = Some(500);
        let a = s.add_print_area(set, &input).unwrap();
        let nudge = |s: &Store, by: f64| {
            s.conn()
                .execute(
                    "UPDATE print_area SET east = ?2 WHERE id = ?1",
                    rusqlite::params![a.id, a.extent.east + by],
                )
                .unwrap();
        };
        nudge(&s, SAME_BOX_DEG / 10.0);
        assert!(s.print_sets().is_ok(), "within the tolerance");
        nudge(&s, 0.001);
        assert!(s.print_sets().is_err(), "not the box 1:500 gives");
        // The same box fitted to the page is fine.
        nudge(&s, 0.0);
        s.conn()
            .execute("UPDATE print_area SET scale = NULL WHERE id = ?1", [a.id])
            .unwrap();
        assert!(s.print_sets().is_ok());
    }

    #[test]
    fn a_v12_library_resizes_its_fixed_scale_boxes_to_the_larger_map_box() {
        let dir = Scratch::new("areas-v12");
        let path = dir.path().join("library.sqlite3");
        let (scaled, near_limit, fitted) = (
            Extent {
                west: -122.401,
                south: 37.769,
                east: -122.399,
                north: 37.771,
            },
            Extent {
                west: 10.0,
                south: 85.0500,
                east: 10.002,
                north: 85.0510,
            },
            Extent {
                west: 2.30,
                south: 48.84,
                east: 2.36,
                north: 48.88,
            },
        );
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..12] {
                conn.execute_batch(step).unwrap();
            }
            conn.pragma_update(None, "user_version", 12).unwrap();
            conn.execute(
                "INSERT INTO print_set (id, name, name_key) VALUES (1, 'Sheets', 'sheets')",
                [],
            )
            .unwrap();
            for (i, (name, e, scale)) in [
                ("Scaled", scaled, Some(240)),
                ("Polar", near_limit, Some(1000)),
                ("Fitted", fitted, None),
            ]
            .into_iter()
            .enumerate()
            {
                conn.execute(
                    "INSERT INTO print_area (set_id, position, name, name_key, west, south, east,
                     north, paper, landscape, scale) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                     'letter', 1, ?8)",
                    rusqlite::params![
                        i as i64,
                        name,
                        name.to_lowercase(),
                        e.west,
                        e.south,
                        e.east,
                        e.north,
                        scale
                    ],
                )
                .unwrap();
            }
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        let areas = s.print_set(1).unwrap().areas;
        let page = Page {
            paper: Paper::Letter,
            landscape: true,
            margin_pt: DEFAULT_MARGIN.pt(),
        };
        // Resized around the same centre at the same scale by v13; v17 then lets the scale go and
        // keeps that box.
        let (lon, lat) = centre(scaled);
        assert_eq!(areas[0].scale, None);
        assert_eq!(areas[0].extent, fixed_extent(lon, lat, page, 240).unwrap());
        assert_eq!(areas[0].revision, 3);
        // One that would now reach past the latitude limit keeps its box, fitted to the page.
        assert_eq!((areas[1].scale, areas[1].extent), (None, near_limit));
        assert_eq!(areas[1].revision, 2);
        // A fitted area is left alone.
        assert_eq!((areas[2].extent, areas[2].revision), (fitted, 1));
    }

    #[test]
    fn each_area_keeps_its_margin_and_a_fixed_scale_box_is_sized_inside_it() {
        let dir = Scratch::new("areas-margin");
        let mut s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let mut input = area("Scaled", 10.0);
        input.scale = Some(500);
        let half = s.add_print_area(set, &input).unwrap();
        assert_eq!(half.margin, DEFAULT_MARGIN);
        input.margin = Margin::Mm32;
        let wide = s.update_print_area(half.id, &input).unwrap();
        assert_eq!(wide.margin, Margin::Mm32);
        // A wider margin leaves a smaller box at the same scale, around the same centre.
        assert!(wide.extent.east - wide.extent.west < half.extent.east - half.extent.west);
        let (lon, lat) = centre(input.extent);
        assert_eq!(
            wide.extent,
            fixed_extent(lon, lat, wide.page(), 500).unwrap()
        );
        // Read back as saved, and copied with the area.
        assert_eq!(s.print_sets().unwrap()[0].areas[0], wide);
        assert_eq!(
            s.duplicate_print_area(wide.id).unwrap().margin,
            Margin::Mm32
        );
        // The table refuses a margin the app does not offer.
        assert!(s
            .conn()
            .execute(
                "UPDATE print_area SET margin = '2in' WHERE id = ?1",
                [wide.id]
            )
            .is_err());
        // Every margin the app offers is one the table takes, and back.
        for m in Margin::ALL {
            assert_eq!(Margin::parse(m.as_str()), Some(m));
            input.margin = m;
            assert_eq!(s.update_print_area(wide.id, &input).unwrap().margin, m);
        }
    }

    #[test]
    fn a_sheet_set_belongs_to_a_project_and_remembers_its_view() {
        let dir = Scratch::new("set-view");
        let s = store(&dir);
        let set = s.create_print_set("Sheets", None).unwrap().id;
        let project = s.create_group(GroupKind::Project, "Site A").unwrap().id;
        let tag = s.create_group(GroupKind::Tag, "Roof").unwrap().id;
        assert!(s.set_print_set_project(set, Some(tag)).is_err());
        s.set_print_set_project(set, Some(project)).unwrap();
        let view: SetView = serde_json::from_str(
            r#"{"title":"North","basemap":"usgs","imagery":true,
                "filters":{"camera":"","from":"2026-01-01","to":"","undated":"hide","tags":[2],"search":"roof","area":null},
                "items":{"count":true,"dateRange":false,"printDate":true,"revised":"2026-12-24","caption":"","notes":"","corner":"topLeft","logos":["off"],"logoSize":"medium",
                         "places":{"count":"left","dateRange":"left","printed":"right","revised":"left"}}}"#,
        )
        .unwrap();
        s.save_print_set_view(set, &view).unwrap();
        let read = &s.print_sets().unwrap()[0];
        assert_eq!(
            (read.project, read.view.as_ref()),
            (Some(project), Some(&view))
        );
        let long = SetView {
            title: "x".repeat(501),
            ..view.clone()
        };
        assert!(s.save_print_set_view(set, &long).is_err());
        s.delete_group(GroupKind::Project, project).unwrap();
        let read = &s.print_sets().unwrap()[0];
        assert_eq!((read.project, read.view.as_ref()), (None, Some(&view)));
    }

    #[test]
    fn an_areas_turn_is_kept_within_half_a_turn_and_survives_a_copy() {
        let dir = Scratch::new("areas-turned");
        let mut s = store(&dir);
        let set = s.create_print_set("Turned", None).unwrap().id;
        let turned = AreaInput {
            bearing: 270.0,
            ..area("North", -73.9)
        };
        let a = s.add_print_area(set, &turned).unwrap();
        assert_eq!(a.bearing, -90.0);
        assert_eq!(s.duplicate_print_area(a.id).unwrap().bearing, -90.0);
        let back = AreaInput {
            bearing: -180.0,
            ..turned
        };
        assert_eq!(s.update_print_area(a.id, &back).unwrap().bearing, 180.0);
        assert_eq!(s.print_sets().unwrap()[0].areas[0].bearing, 180.0);
        for bad in [f64::NAN, 361.0] {
            let bad = AreaInput {
                bearing: bad,
                ..back.clone()
            };
            assert!(s.update_print_area(a.id, &bad).is_err());
        }
    }
}
