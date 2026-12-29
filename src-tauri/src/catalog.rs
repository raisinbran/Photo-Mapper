//! The photo catalog inside the B1 `Store` (schema v2). Rows reference originals by a path relative
//! to an approved source root; nothing here reads or writes the photo files themselves.

use crate::db::{Result, Store, StoreError};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub enum Gps {
    /// Finite, in range. 0,0 is a valid location.
    Located { lat: f64, lon: f64 },
    /// The file has no GPS position.
    Absent,
    /// GPS tags exist but do not form a usable position.
    Invalid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capture {
    /// The camera's original date/time text, kept exactly as read.
    pub wall: String,
    /// UTC offset such as "+02:00", when the file records one.
    pub offset: Option<String>,
    /// RFC 3339 instant, only when the offset is known.
    pub utc: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewPhoto {
    pub rel_path: String,
    pub size_bytes: u64,
    pub content_hash: String,
    pub gps: Gps,
    pub captured: Option<Capture>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub orientation: Option<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Modification time of the bytes that were hashed, in ns since the Unix epoch.
    pub stamp: Option<i64>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct ImportSummary {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapPhoto {
    pub id: i64,
    pub name: String,
    /// Both set for located photos, both `None` otherwise.
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub flagged: bool,
    /// The original is unavailable; metadata and any cached preview remain.
    pub missing: bool,
    /// SHA-256 of the imported content; changes when a changed file is re-imported under the
    /// same id, so a preview made from older content can be told apart.
    pub content_hash: String,
    /// Camera make and model, joined; `None` when neither was recorded.
    pub camera: Option<String>,
    /// Calendar date as printed by the camera (`YYYY-MM-DD`), with no time zone applied.
    pub taken: Option<String>,
    /// The capture date and time as the camera wrote it, only when `taken` could be read from it.
    pub taken_at: Option<String>,
}

/// Make and model as one label. Many cameras repeat the make inside the model ("Canon" and
/// "Canon EOS R5"), so the make is dropped when the model already starts with its first word.
pub fn camera_label(make: Option<&str>, model: Option<&str>) -> Option<String> {
    fn clean(t: Option<&str>) -> Option<&str> {
        t.map(str::trim).filter(|t| !t.is_empty())
    }
    match (clean(make), clean(model)) {
        (Some(mk), Some(md)) => {
            // "NIKON CORPORATION" with "NIKON D850": compare the make's first word.
            let word = mk.split_whitespace().next().unwrap_or(mk);
            let repeats = md.get(..word.len()).is_some_and(|head| {
                head.eq_ignore_ascii_case(word)
                    && md[word.len()..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace)
            });
            Some(if repeats {
                md.into()
            } else {
                format!("{mk} {md}")
            })
        }
        (Some(t), None) | (None, Some(t)) => Some(t.into()),
        (None, None) => None,
    }
}

/// The calendar date of a camera wall-clock stamp (`YYYY:MM:DD hh:mm:ss`), or `None` if the text
/// does not start with a plausible date. The stamp carries no zone, so none is assumed.
pub fn wall_date(wall: &str) -> Option<String> {
    let d = wall.get(..10)?;
    let b = d.as_bytes();
    if b[4] != b':' || b[7] != b':' {
        return None;
    }
    if !d
        .bytes()
        .enumerate()
        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| d[r].parse::<u32>().ok();
    let (y, m, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    if y == 0 || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!("{y:04}-{m:02}-{day:02}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoFile {
    pub id: i64,
    pub root: String,
    pub rel_path: String,
    pub size_bytes: i64,
    pub content_hash: String,
    pub stamp: Option<i64>,
    pub present: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RootInfo {
    pub id: i64,
    pub label: String,
    pub path: String,
    pub photos: i64,
    pub drawings: i64,
    /// Missing photos and drawings together.
    pub missing: i64,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCounts {
    pub total: i64,
    pub located: i64,
    pub absent: i64,
    pub invalid: i64,
    pub missing: i64,
}

/// Root-relative paths use '/' and may not escape the root or carry empty segments. The rule is
/// the same on every OS, so a library written on one stays safe on another: ':' is refused because
/// on Windows it starts a drive prefix (`C:x`, which would replace the root when joined) or an
/// alternate data stream (`a.jpg:s`). Control characters are refused too.
pub(crate) fn check_rel_path(rel: &str) -> Result<()> {
    let bad = rel.is_empty()
        || rel.starts_with('/')
        || rel.contains(['\\', ':'])
        || rel.chars().any(char::is_control)
        || rel
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..");
    if bad {
        return Err(StoreError::InvalidPath(rel.to_string()));
    }
    Ok(())
}

/// A photo's stored position; `None` when it has no location.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoPosition {
    pub id: i64,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

impl Store {
    /// Registers an approved folder, or returns the id it already has.
    pub fn add_root(&self, label: &str, path: &str) -> Result<i64> {
        Ok(self.conn().query_row(
            "INSERT INTO source_root (label, path) VALUES (?1, ?2)
             ON CONFLICT (path) DO UPDATE SET label = label
             RETURNING id",
            params![label, path],
            |r| r.get(0),
        )?)
    }

    /// Every source folder with how many photos and drawings it holds and how many are missing.
    pub fn roots(&self) -> Result<Vec<RootInfo>> {
        let mut stmt = self.conn().prepare(
            "SELECT r.id, r.label, r.path,
                    (SELECT count(*) FROM photo p WHERE p.root_id = r.id),
                    (SELECT count(*) FROM drawing d WHERE d.root_id = r.id),
                    (SELECT count(*) FROM photo p
                      WHERE p.root_id = r.id AND p.file_state = 'missing')
                    + (SELECT count(*) FROM drawing d
                        WHERE d.root_id = r.id AND d.file_state = 'missing')
             FROM source_root r ORDER BY r.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(RootInfo {
                id: r.get(0)?,
                label: r.get(1)?,
                path: r.get(2)?,
                photos: r.get(3)?,
                drawings: r.get(4)?,
                missing: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Points a source folder at a new location (when `new_path` is given) and records the
    /// verified state of its photos, all in one transaction: either both happen or neither.
    /// Fails if another folder already has that path, or a listed photo does not exist.
    pub fn relink_root(
        &mut self,
        root_id: i64,
        new_path: Option<&str>,
        states: &[(i64, bool, Option<i64>)],
        drawing_states: &[(i64, bool)],
    ) -> Result<()> {
        let tx = self.conn_mut().transaction()?;
        if let Some(path) = new_path {
            let changed = tx.execute(
                "UPDATE source_root SET path = ?2 WHERE id = ?1",
                params![root_id, path],
            )?;
            if changed == 0 {
                return Err(StoreError::UnknownId(root_id));
            }
        }
        {
            let mut set = tx.prepare(
                "UPDATE photo SET file_state = ?2, file_stamp = coalesce(?3, file_stamp)
                 WHERE id = ?1 AND root_id = ?4",
            )?;
            for (id, present, stamp) in states {
                let state = if *present { "present" } else { "missing" };
                if set.execute(params![id, state, stamp, root_id])? == 0 {
                    return Err(StoreError::UnknownId(*id));
                }
            }
        }
        {
            let mut set =
                tx.prepare("UPDATE drawing SET file_state = ?2 WHERE id = ?1 AND root_id = ?3")?;
            for (id, present) in drawing_states {
                let state = if *present { "present" } else { "missing" };
                if set.execute(params![id, state, root_id])? == 0 {
                    return Err(StoreError::UnknownId(*id));
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn root_path(&self, root_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT path FROM source_root WHERE id = ?1",
                [root_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Adds or refreshes a batch in one transaction: any invalid row rolls back the whole batch.
    /// A path already in the catalog keeps its id and flag; its metadata is replaced only when
    /// the file's content changed.
    pub fn import_batch(&mut self, root_id: i64, photos: &[NewPhoto]) -> Result<ImportSummary> {
        let tx = self.conn_mut().transaction()?;
        let mut summary = ImportSummary::default();
        {
            let mut existing = tx.prepare(
                "SELECT content_hash, size_bytes FROM photo WHERE root_id = ?1 AND rel_path = ?2",
            )?;
            let mut insert = tx.prepare(
                "INSERT INTO photo (root_id, rel_path, size_bytes, content_hash, gps_state, lat, lon,
                     captured_wall, captured_offset, captured_utc, make, model, orientation, width,
                     height, file_stamp)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT (root_id, rel_path) DO UPDATE SET
                     size_bytes = excluded.size_bytes, content_hash = excluded.content_hash,
                     file_state = 'present', gps_state = excluded.gps_state, lat = excluded.lat,
                     lon = excluded.lon, captured_wall = excluded.captured_wall,
                     captured_offset = excluded.captured_offset,
                     captured_utc = excluded.captured_utc, make = excluded.make,
                     model = excluded.model, orientation = excluded.orientation,
                     width = excluded.width, height = excluded.height,
                     file_stamp = excluded.file_stamp",
            )?;
            let mut present = tx.prepare(
                "UPDATE photo SET file_state = 'present', file_stamp = ?3
                 WHERE root_id = ?1 AND rel_path = ?2",
            )?;
            for p in photos {
                check_rel_path(&p.rel_path)?;
                let size = i64::try_from(p.size_bytes)
                    .map_err(|_| StoreError::InvalidPath(p.rel_path.clone()))?;
                let prior: Option<(String, i64)> = existing
                    .query_row(params![root_id, p.rel_path], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                if prior.as_ref() == Some(&(p.content_hash.clone(), size)) {
                    present.execute(params![root_id, p.rel_path, p.stamp])?;
                    summary.unchanged += 1;
                    continue;
                }
                let (state, lat, lon) = match p.gps {
                    Gps::Located { lat, lon } => ("located", Some(lat), Some(lon)),
                    Gps::Absent => ("absent", None, None),
                    Gps::Invalid => ("invalid", None, None),
                };
                let cap = p.captured.as_ref();
                insert.execute(params![
                    root_id,
                    p.rel_path,
                    size,
                    p.content_hash,
                    state,
                    lat,
                    lon,
                    cap.map(|c| &c.wall),
                    cap.and_then(|c| c.offset.as_ref()),
                    cap.and_then(|c| c.utc.as_ref()),
                    p.make,
                    p.model,
                    p.orientation,
                    p.width,
                    p.height,
                    p.stamp,
                ])?;
                if prior.is_some() {
                    summary.updated += 1;
                } else {
                    summary.added += 1;
                }
            }
        }
        tx.commit()?;
        Ok(summary)
    }

    /// After a full scan of a root: paths not seen are marked missing, never deleted.
    pub fn mark_missing(&mut self, root_id: i64, seen: &HashSet<String>) -> Result<usize> {
        let tx = self.conn_mut().transaction()?;
        let mut missing = 0;
        {
            let mut all = tx.prepare("SELECT id, rel_path FROM photo WHERE root_id = ?1")?;
            let rows: Vec<(i64, String)> = all
                .query_map([root_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut set = tx.prepare("UPDATE photo SET file_state = ?2 WHERE id = ?1")?;
            for (id, rel) in rows {
                let state = if seen.contains(&rel) {
                    "present"
                } else {
                    missing += 1;
                    "missing"
                };
                set.execute(params![id, state])?;
            }
        }
        tx.commit()?;
        Ok(missing)
    }

    /// Where a fingerprint is already catalogued, if anywhere.
    pub fn find_by_hash(&self, hash: &str) -> Result<Option<(i64, String)>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT root_id, rel_path FROM photo WHERE content_hash = ?1 ORDER BY id LIMIT 1",
                [hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Every catalogued file with its root folder and recorded size, for the availability check.
    pub fn photo_files(&self) -> Result<Vec<PhotoFile>> {
        let mut stmt = self.conn().prepare(
            "SELECT p.id, r.path, p.rel_path, p.size_bytes, p.content_hash, p.file_stamp,
                    p.file_state = 'present'
             FROM photo p JOIN source_root r ON r.id = p.root_id ORDER BY p.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PhotoFile {
                id: r.get(0)?,
                root: r.get(1)?,
                rel_path: r.get(2)?,
                size_bytes: r.get(3)?,
                content_hash: r.get(4)?,
                stamp: r.get(5)?,
                present: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Sets present/missing for many photos in one transaction, recording the modification time
    /// of re-verified originals where one is given.
    /// Forgets every recorded file stamp, so the next check re-reads and re-hashes each original
    /// instead of trusting a stamp. Used on a restored backup, whose stamps describe another
    /// profile's files.
    pub fn clear_file_stamps(&self) -> Result<()> {
        self.conn()
            .execute("UPDATE photo SET file_stamp = NULL", [])?;
        Ok(())
    }

    pub fn set_file_states(&mut self, states: &[(i64, bool, Option<i64>)]) -> Result<()> {
        let tx = self.conn_mut().transaction()?;
        {
            let mut set = tx.prepare(
                "UPDATE photo SET file_state = ?2, file_stamp = coalesce(?3, file_stamp)
                 WHERE id = ?1",
            )?;
            for (id, present, stamp) in states {
                let state = if *present { "present" } else { "missing" };
                set.execute(params![id, state, stamp])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_photo_flag(&self, id: i64, flagged: bool) -> Result<()> {
        let changed = self.conn().execute(
            "UPDATE photo SET flagged = ?2 WHERE id = ?1",
            params![id, flagged],
        )?;
        if changed == 0 {
            return Err(StoreError::UnknownId(id));
        }
        Ok(())
    }

    /// Every catalogued photo, located or not, available or not, in import order.
    /// The stored position of each listed photo that is in the library. Ids not in the library
    /// are left out. Reads only these rows, in chunks, so a small request
    /// does not load the whole catalog.
    pub fn photo_positions(&self, ids: &[i64]) -> Result<Vec<PhotoPosition>> {
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut stmt = self.conn().prepare(&format!(
                "SELECT id, lat, lon FROM photo WHERE id IN ({marks}) ORDER BY id"
            ))?;
            let rows = stmt.query_map(rusqlite::params_from_iter(chunk), |r| {
                Ok(PhotoPosition {
                    id: r.get(0)?,
                    lat: r.get(1)?,
                    lon: r.get(2)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// The file names of these photos, without their folders.
    pub fn photo_names(&self, ids: &[i64]) -> Result<Vec<(i64, String)>> {
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut stmt = self.conn().prepare(&format!(
                "SELECT id, rel_path FROM photo WHERE id IN ({marks})"
            ))?;
            let rows = stmt.query_map(rusqlite::params_from_iter(chunk), |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (id, path) = row?;
                let name = path.rsplit('/').next().unwrap_or(&path).to_string();
                out.push((id, name));
            }
        }
        Ok(out)
    }

    /// The camera's local date and time of each photo that has one.
    pub fn photo_walls(&self, ids: &[i64]) -> Result<Vec<(i64, String)>> {
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut stmt = self.conn().prepare(&format!(
                "SELECT id, captured_wall FROM photo
                 WHERE id IN ({marks}) AND captured_wall IS NOT NULL"
            ))?;
            let rows = stmt.query_map(rusqlite::params_from_iter(chunk), |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// Distinct `[longitude, latitude]` cells (rounded to 0.001 degree, about 100 m) of photos that
    /// have a location, at most `limit`. The flag is true when there were more, so the answer is
    /// from a part of the library.
    pub fn located_cells(&self, limit: usize) -> Result<(Vec<[f64; 2]>, bool)> {
        let mut stmt = self.conn().prepare(
            "SELECT DISTINCT round(lon, 3), round(lat, 3) FROM photo
             WHERE gps_state = 'located' LIMIT ?1",
        )?;
        let mut cells: Vec<[f64; 2]> = stmt
            .query_map([limit as i64 + 1], |r| Ok([r.get(0)?, r.get(1)?]))?
            .collect::<rusqlite::Result<_>>()?;
        let more = cells.len() > limit;
        cells.truncate(limit);
        Ok((cells, more))
    }

    pub fn all_photos(&self) -> Result<Vec<MapPhoto>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, rel_path, lat, lon, flagged, file_state = 'missing', content_hash,
                    make, model, captured_wall
             FROM photo ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            let rel: String = r.get(1)?;
            let make: Option<String> = r.get(7)?;
            let model: Option<String> = r.get(8)?;
            let wall: Option<String> = r.get(9)?;
            Ok(MapPhoto {
                camera: camera_label(make.as_deref(), model.as_deref()),
                taken: wall.as_deref().and_then(wall_date),
                taken_at: wall.filter(|w| wall_date(w).is_some()),
                id: r.get(0)?,
                name: rel.rsplit('/').next().unwrap_or(&rel).to_string(),
                lat: r.get(2)?,
                lon: r.get(3)?,
                flagged: r.get(4)?,
                missing: r.get(5)?,
                content_hash: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn catalog_counts(&self) -> Result<CatalogCounts> {
        Ok(self.conn().query_row(
            "SELECT count(*),
                    count(*) FILTER (WHERE gps_state = 'located'),
                    count(*) FILTER (WHERE gps_state = 'absent'),
                    count(*) FILTER (WHERE gps_state = 'invalid'),
                    count(*) FILTER (WHERE file_state = 'missing')
             FROM photo",
            [],
            |r| {
                Ok(CatalogCounts {
                    total: r.get(0)?,
                    located: r.get(1)?,
                    absent: r.get(2)?,
                    invalid: r.get(3)?,
                    missing: r.get(4)?,
                })
            },
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    #[test]
    fn wall_date_reads_the_printed_date_and_rejects_junk() {
        assert_eq!(
            wall_date("2024:06:01 14:30:05").as_deref(),
            Some("2024-06-01")
        );
        assert_eq!(wall_date("2024:06:01").as_deref(), Some("2024-06-01"));
        assert_eq!(wall_date("0000:00:00 00:00:00"), None);
        assert_eq!(wall_date("2024-06-01 14:30:05"), None);
        assert_eq!(wall_date("2024:13:01 00:00:00"), None);
        assert_eq!(wall_date("20é4:06:01"), None);
        assert_eq!(wall_date("2024:+6:01"), None);
        assert_eq!(wall_date(""), None);
    }

    #[test]
    fn camera_label_joins_without_repeating_the_make() {
        let l = camera_label;
        assert_eq!(
            l(Some("Canon"), Some("Canon EOS R5")).as_deref(),
            Some("Canon EOS R5")
        );
        assert_eq!(
            l(Some("NIKON CORPORATION"), Some("NIKON D850")).as_deref(),
            Some("NIKON D850")
        );
        assert_eq!(
            l(Some("Apple"), Some("iPhone 15")).as_deref(),
            Some("Apple iPhone 15")
        );
        assert_eq!(l(Some("Canon"), None).as_deref(), Some("Canon"));
        assert_eq!(l(None, Some(" Pixel 8 ")).as_deref(), Some("Pixel 8"));
        assert_eq!(l(Some("  "), Some("")), None);
        assert_eq!(l(None, None), None);
        assert_eq!(l(Some("é"), Some("Éos")).as_deref(), Some("é Éos"));
        assert_eq!(
            l(Some("Leica"), Some("Leicaflex")).as_deref(),
            Some("Leica Leicaflex")
        );
    }

    #[test]
    fn all_photos_reports_camera_and_taken_date() {
        let dir = Scratch::new("cat-camera");
        let mut s = store(&dir);
        let root = s.add_root("Trip", "/fabricated/trip").unwrap();
        let mut both = photo("a.jpg", "h1", Gps::Absent);
        both.make = Some("Canon".into());
        both.model = Some("Canon EOS R5".into());
        let mut blank = photo("b.jpg", "h2", Gps::Absent);
        blank.make = Some("  ".into());
        blank.model = None;
        blank.captured = None;
        let mut odd = photo("c.jpg", "h3", Gps::Absent);
        odd.captured = Some(Capture {
            wall: "0000:00:00 00:00:00".into(),
            offset: None,
            utc: None,
        });
        s.import_batch(root, &[both, blank, odd]).unwrap();
        let rows = s.all_photos().unwrap();
        assert_eq!(rows[0].camera.as_deref(), Some("Canon EOS R5"));
        assert_eq!(rows[0].taken.as_deref(), Some("2024-06-01"));
        assert!(rows[0]
            .taken_at
            .as_deref()
            .is_some_and(|t| t.starts_with("2024:06:01 ")));
        assert_eq!(
            (rows[1].camera.clone(), rows[1].taken.clone()),
            (None, None)
        );
        assert_eq!(rows[2].camera.as_deref(), Some("Fabricated Model 1"));
        assert_eq!(rows[2].taken, None);
    }

    fn photo(rel: &str, hash: &str, gps: Gps) -> NewPhoto {
        NewPhoto {
            rel_path: rel.into(),
            size_bytes: 100,
            content_hash: hash.into(),
            gps,
            captured: Some(Capture {
                wall: "2024:06:01 14:30:05".into(),
                offset: Some("+02:00".into()),
                utc: Some("2024-06-01T12:30:05Z".into()),
            }),
            make: Some("Fabricated".into()),
            model: Some("Model 1".into()),
            orientation: Some(6),
            width: Some(4000),
            height: Some(3000),
            stamp: None,
        }
    }

    fn store(dir: &Scratch) -> Store {
        Store::open(&dir.path().join("library.sqlite3")).unwrap()
    }

    #[test]
    fn located_includes_zero_and_excludes_absent_invalid_and_missing() {
        let dir = Scratch::new("cat-located");
        let mut s = store(&dir);
        let root = s.add_root("Trip", "/fabricated/trip").unwrap();
        let batch = [
            photo("a/zero.jpg", "h1", Gps::Located { lat: 0.0, lon: 0.0 }),
            photo("a/none.jpg", "h2", Gps::Absent),
            photo("a/bad.jpg", "h3", Gps::Invalid),
            photo(
                "b/gone.jpg",
                "h4",
                Gps::Located {
                    lat: 10.0,
                    lon: 20.0,
                },
            ),
        ];
        assert_eq!(s.import_batch(root, &batch).unwrap().added, 4);
        let seen: HashSet<String> = ["a/zero.jpg", "a/none.jpg", "a/bad.jpg"]
            .map(String::from)
            .into();
        assert_eq!(s.mark_missing(root, &seen).unwrap(), 1);
        let located: Vec<_> = s
            .all_photos()
            .unwrap()
            .into_iter()
            .filter(|p| p.lat.is_some() && !p.missing)
            .collect();
        assert_eq!(located.len(), 1);
        assert_eq!((located[0].lat, located[0].lon), (Some(0.0), Some(0.0)));
        assert_eq!(located[0].name, "zero.jpg");
        assert_eq!(
            s.catalog_counts().unwrap(),
            CatalogCounts {
                total: 4,
                located: 2,
                absent: 1,
                invalid: 1,
                missing: 1
            }
        );
    }

    #[test]
    fn reimport_keeps_ids_and_flags_and_reports_changes() {
        let dir = Scratch::new("cat-reimport");
        let mut s = store(&dir);
        let root = s.add_root("Trip", "/fabricated/trip").unwrap();
        assert_eq!(s.add_root("Renamed", "/fabricated/trip").unwrap(), root);
        let first = photo("x.jpg", "h1", Gps::Located { lat: 1.0, lon: 2.0 });
        s.import_batch(root, &[first.clone(), photo("y.jpg", "h2", Gps::Absent)])
            .unwrap();
        let id = s.all_photos().unwrap()[0].id;
        s.conn()
            .execute("UPDATE photo SET flagged = 1 WHERE id = ?1", [id])
            .unwrap();
        let mut changed = first.clone();
        changed.content_hash = "h1-edited".into();
        changed.gps = Gps::Located { lat: 3.0, lon: 4.0 };
        let summary = s
            .import_batch(root, &[changed, photo("y.jpg", "h2", Gps::Absent)])
            .unwrap();
        assert_eq!(
            summary,
            ImportSummary {
                added: 0,
                updated: 1,
                unchanged: 1
            }
        );
        let after = &s.all_photos().unwrap()[0];
        assert_eq!((after.id, after.lat, after.flagged), (id, Some(3.0), true));
    }

    #[test]
    fn a_bad_row_rolls_back_the_whole_batch() {
        let dir = Scratch::new("cat-rollback");
        let mut s = store(&dir);
        let root = s.add_root("Trip", "/fabricated/trip").unwrap();
        let out_of_range = photo(
            "c.jpg",
            "h3",
            Gps::Located {
                lat: 91.0,
                lon: 0.0,
            },
        );
        let batch = [photo("a.jpg", "h1", Gps::Absent), out_of_range];
        assert!(s.import_batch(root, &batch).is_err());
        assert_eq!(s.catalog_counts().unwrap().total, 0);
        let not_finite = photo(
            "d.jpg",
            "h4",
            Gps::Located {
                lat: f64::NAN,
                lon: 0.0,
            },
        );
        assert!(s.import_batch(root, &[not_finite]).is_err());
        assert_eq!(s.catalog_counts().unwrap().total, 0);
    }

    #[test]
    fn escaping_or_malformed_paths_are_refused() {
        let dir = Scratch::new("cat-paths");
        let mut s = store(&dir);
        let root = s.add_root("Trip", "/fabricated/trip").unwrap();
        for rel in [
            "",
            "/abs.jpg",
            "../up.jpg",
            "a/../b.jpg",
            "a//b.jpg",
            "a\\b.jpg",
            "./a.jpg",
            "C:/drive.jpg",
            "C:drive-relative.jpg",
            "a.jpg:stream",
            "a/b.jpg::$DATA",
            "tab\tname.jpg",
            "nul\0.jpg",
        ] {
            let err = s.import_batch(root, &[photo(rel, "h", Gps::Absent)]);
            assert!(matches!(err, Err(StoreError::InvalidPath(_))), "{rel:?}");
        }
        assert_eq!(s.catalog_counts().unwrap().total, 0);
    }

    #[test]
    fn unknown_root_is_refused() {
        let dir = Scratch::new("cat-root");
        let mut s = store(&dir);
        assert!(s
            .import_batch(42, &[photo("a.jpg", "h", Gps::Absent)])
            .is_err());
        assert_eq!(s.root_path(42).unwrap(), None);
    }
}
