//! Projects and tags (schema v10): named groups of photos, kept in the library only. Nothing here
//! reads or writes photo files, and nothing here deletes a photo.

use crate::db::{Result, Store, StoreError};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Longest name, in Unicode scalar values. The table enforces the same limit.
pub const MAX_NAME_CHARS: usize = 128;
/// Most photos one add or remove may name.
pub const MAX_BATCH: usize = 10_000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GroupKind {
    Project,
    Tag,
}

impl GroupKind {
    fn as_str(self) -> &'static str {
        match self {
            GroupKind::Project => "project",
            GroupKind::Tag => "tag",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "project" => Some(GroupKind::Project),
            "tag" => Some(GroupKind::Tag),
            _ => None,
        }
    }

    fn taken(self) -> &'static str {
        match self {
            GroupKind::Project => "A project with that name already exists.",
            GroupKind::Tag => "A tag with that name already exists.",
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PhotoGroup {
    pub id: i64,
    pub kind: GroupKind,
    pub name: String,
    /// Member photo ids, ascending.
    pub photo_ids: Vec<i64>,
    /// Member drawing ids, ascending. Only projects have any; a tag's list is always empty.
    pub drawing_ids: Vec<i64>,
}

/// The name as stored (trimmed, NFC) and its comparison key. Names differing only in letter case
/// are the same name, so "Site A" and "site a" cannot both exist as tags. The key is Unicode
/// canonical caseless matching (NFD, default case folding, then NFC): lowercasing alone misses
/// pairs such as "οδοσ"/"ΟΔΟΣ" and "straße"/"STRAẞE".
/// Keys are stored and re-checked on read, so upgrading `caseless` or `unicode-normalization`
/// needs a check that existing keys are unchanged, or a migration that rebuilds them.
pub fn clean_name(raw: &str) -> Result<(String, String)> {
    let name: String = raw.trim().nfc().collect();
    if name.is_empty() {
        return Err(StoreError::InvalidValue("A name cannot be empty."));
    }
    if name.chars().any(char::is_control) {
        return Err(StoreError::InvalidValue(
            "A name cannot contain control characters.",
        ));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(StoreError::InvalidValue(
            "A name can be at most 128 characters.",
        ));
    }
    let key = caseless::default_case_fold_str(&name.nfd().collect::<String>())
        .nfc()
        .collect();
    Ok((name, key))
}

impl Store {
    /// Every project and tag with its members, projects first, each kind in name order. Fails if a
    /// stored name is not one `clean_name` would produce (a restored library is read with this).
    pub fn groups(&self) -> Result<Vec<PhotoGroup>> {
        let conn = self.conn();
        // `ORDER BY kind` puts 'project' before 'tag'.
        let mut stmt = conn.prepare(
            "SELECT id, kind, name, name_key FROM photo_group ORDER BY kind, name_key, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut groups = Vec::new();
        for row in rows {
            let (id, kind, name, key) = row?;
            let bad =
                StoreError::InvalidValue("A project or tag name in this library is not valid.");
            let kind = GroupKind::parse(&kind).ok_or(StoreError::InvalidValue(
                "A project or tag in this library has an unknown kind.",
            ))?;
            match clean_name(&name) {
                Ok(clean) if clean == (name.clone(), key) => {}
                _ => return Err(bad),
            }
            groups.push(PhotoGroup {
                id,
                kind,
                name,
                photo_ids: Vec::new(),
                drawing_ids: Vec::new(),
            });
        }
        let index: std::collections::HashMap<i64, usize> =
            groups.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
        let mut stmt = conn.prepare(
            "SELECT group_id, photo_id FROM photo_group_member ORDER BY group_id, photo_id",
        )?;
        let links = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for link in links {
            let (group, photo) = link?;
            if let Some(&i) = index.get(&group) {
                groups[i].photo_ids.push(photo);
            }
        }
        let mut stmt = conn.prepare(
            "SELECT project_id, drawing_id FROM project_drawing ORDER BY project_id, drawing_id",
        )?;
        let links = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for link in links {
            let (group, drawing) = link?;
            if let Some(&i) = index.get(&group) {
                groups[i].drawing_ids.push(drawing);
            }
        }
        Ok(groups)
    }

    pub fn create_group(&self, kind: GroupKind, raw_name: &str) -> Result<PhotoGroup> {
        let (name, key) = clean_name(raw_name)?;
        if self.name_in_use(kind, &key, None)? {
            return Err(StoreError::InvalidValue(kind.taken()));
        }
        self.conn().execute(
            "INSERT INTO photo_group (kind, name, name_key) VALUES (?1, ?2, ?3)",
            params![kind.as_str(), name, key],
        )?;
        Ok(PhotoGroup {
            id: self.conn().last_insert_rowid(),
            kind,
            name,
            photo_ids: Vec::new(),
            drawing_ids: Vec::new(),
        })
    }

    /// Renaming to a different letter case of the same name is allowed.
    pub fn rename_group(&self, kind: GroupKind, id: i64, raw_name: &str) -> Result<String> {
        let (name, key) = clean_name(raw_name)?;
        self.require_group(kind, id)?;
        if self.name_in_use(kind, &key, Some(id))? {
            return Err(StoreError::InvalidValue(kind.taken()));
        }
        self.conn().execute(
            "UPDATE photo_group SET name = ?2, name_key = ?3 WHERE id = ?1",
            params![id, name, key],
        )?;
        Ok(name)
    }

    /// Removes the group and its links. Its photos stay in the library.
    pub fn delete_group(&self, kind: GroupKind, id: i64) -> Result<()> {
        // The renames of a project's sets and the delete stand or fall together.
        let tx = self.conn().unchecked_transaction()?;
        if kind == GroupKind::Project {
            self.free_set_names_for(id)?;
        }
        let changed = tx.execute(
            "DELETE FROM photo_group WHERE id = ?1 AND kind = ?2",
            params![id, kind.as_str()],
        )?;
        if changed == 0 {
            return Err(StoreError::UnknownId(id));
        }
        tx.commit()?;
        Ok(())
    }

    /// Before a project goes, its sheet sets are left without one, and a set name need be new
    /// only within its project, so a set whose name an unassigned set already has is renamed
    /// "<name> (2)", "(3)" and on, to a name that is free. Nothing else changes.
    fn free_set_names_for(&self, project: i64) -> Result<()> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, name_key FROM print_set WHERE project_id = ?1 ORDER BY id",
        )?;
        let sets: Vec<(i64, String, String)> = stmt
            .query_map([project], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        drop(stmt);
        let taken = |key: &str| -> Result<bool> {
            Ok(self
                .conn()
                .prepare("SELECT 1 FROM print_set WHERE name_key = ?1 AND project_id IS NULL")?
                .exists([key])?)
        };
        for (id, name, key) in sets {
            if !taken(&key)? {
                // Later sets of this project may share a name with each other only if they
                // already differ in key, which they do.
                self.conn()
                    .execute("UPDATE print_set SET project_id = NULL WHERE id = ?1", [id])?;
                continue;
            }
            for n in 2.. {
                let suffix = format!(" ({n})");
                let base: String = name
                    .chars()
                    .take(MAX_NAME_CHARS - suffix.chars().count())
                    .collect();
                let (new_name, new_key) = clean_name(&format!("{base}{suffix}"))?;
                if !taken(&new_key)? {
                    self.conn().execute(
                        "UPDATE print_set SET name = ?2, name_key = ?3, project_id = NULL WHERE id = ?1",
                        params![id, new_name, new_key],
                    )?;
                    break;
                }
            }
        }
        Ok(())
    }

    /// Adds (`member`) or removes the named photos, all or nothing: one unknown photo id changes
    /// nothing. Repeats in the list, adding a member and removing a non-member are no-ops.
    /// Returns how many links changed.
    pub fn set_group_members(
        &mut self,
        kind: GroupKind,
        id: i64,
        photo_ids: &[i64],
        member: bool,
    ) -> Result<usize> {
        if photo_ids.len() > MAX_BATCH {
            return Err(StoreError::InvalidValue(
                "At most 10,000 photos can be changed at once.",
            ));
        }
        let mut ids = photo_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        self.require_group(kind, id)?;
        let tx = self.conn_mut().transaction()?;
        let mut changed = 0;
        {
            let mut exists = tx.prepare("SELECT 1 FROM photo WHERE id = ?1")?;
            let mut change = tx.prepare(if member {
                "INSERT OR IGNORE INTO photo_group_member (group_id, photo_id) VALUES (?1, ?2)"
            } else {
                "DELETE FROM photo_group_member WHERE group_id = ?1 AND photo_id = ?2"
            })?;
            for &photo in &ids {
                if !exists.exists([photo])? {
                    return Err(StoreError::UnknownId(photo));
                }
                changed += change.execute(params![id, photo])?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Adds (`member`) or removes the named drawings in a project, all or nothing, like
    /// `set_group_members`. Returns how many links changed.
    pub fn set_project_drawings(
        &mut self,
        project_id: i64,
        drawing_ids: &[i64],
        member: bool,
    ) -> Result<usize> {
        if drawing_ids.len() > MAX_BATCH {
            return Err(StoreError::InvalidValue(
                "At most 10,000 drawings can be changed at once.",
            ));
        }
        let mut ids = drawing_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        self.require_group(GroupKind::Project, project_id)?;
        let tx = self.conn_mut().transaction()?;
        let mut changed = 0;
        {
            let mut exists = tx.prepare("SELECT 1 FROM drawing WHERE id = ?1")?;
            let mut change = tx.prepare(if member {
                "INSERT OR IGNORE INTO project_drawing (project_id, drawing_id) VALUES (?1, ?2)"
            } else {
                "DELETE FROM project_drawing WHERE project_id = ?1 AND drawing_id = ?2"
            })?;
            for &drawing in &ids {
                if !exists.exists([drawing])? {
                    return Err(StoreError::UnknownId(drawing));
                }
                changed += change.execute(params![project_id, drawing])?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    fn require_group(&self, kind: GroupKind, id: i64) -> Result<()> {
        let found: Option<i64> = self
            .conn()
            .query_row(
                "SELECT id FROM photo_group WHERE id = ?1 AND kind = ?2",
                params![id, kind.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        found.map(|_| ()).ok_or(StoreError::UnknownId(id))
    }

    fn name_in_use(&self, kind: GroupKind, key: &str, except: Option<i64>) -> Result<bool> {
        Ok(self
            .conn()
            .prepare(
                "SELECT 1 FROM photo_group WHERE kind = ?1 AND name_key = ?2 AND id IS NOT ?3",
            )?
            .exists(params![kind.as_str(), key, except])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::MIGRATIONS;
    use crate::test_support::Scratch;
    use rusqlite::Connection;

    fn store_with_photos(dir: &Scratch, n: i64) -> Store {
        let mut store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        let tx = store.conn_mut().transaction().unwrap();
        tx.execute(
            "INSERT INTO source_root (id, label, path) VALUES (1, 'synthetic', '/synthetic')",
            [],
        )
        .unwrap();
        for i in 1..=n {
            tx.execute(
                "INSERT INTO photo (id, root_id, rel_path, size_bytes, content_hash, gps_state)
                 VALUES (?1, 1, ?2, 1, ?3, 'absent')",
                params![i, format!("synthetic-{i}.jpg"), format!("h{i}")],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        store
    }

    fn members(store: &Store, id: i64) -> Vec<i64> {
        store
            .groups()
            .unwrap()
            .into_iter()
            .find(|g| g.id == id)
            .unwrap()
            .photo_ids
    }

    #[test]
    fn names_are_trimmed_normalised_and_compared_without_case() {
        assert_eq!(
            clean_name("  Site A\u{301} ").unwrap(),
            ("Site Á".to_string(), "site á".to_string())
        );
        for bad in ["", "   ", "a\u{7}b", "line\nbreak"] {
            assert!(clean_name(bad).is_err(), "{bad:?}");
        }
        assert!(
            clean_name(&"é".repeat(128)).is_ok(),
            "the limit counts characters"
        );
        assert!(clean_name(&"x".repeat(129)).is_err());

        let dir = Scratch::new("org-names");
        let store = store_with_photos(&dir, 0);
        let a = store.create_group(GroupKind::Tag, "Site A").unwrap();
        assert!(matches!(
            store.create_group(GroupKind::Tag, "site a"),
            Err(StoreError::InvalidValue(_))
        ));
        // Projects and tags are separate namespaces.
        store.create_group(GroupKind::Project, "site a").unwrap();
        // Changing only the case of a group's own name is a rename, not a clash.
        assert_eq!(
            store.rename_group(GroupKind::Tag, a.id, "SITE A").unwrap(),
            "SITE A"
        );
        let b = store.create_group(GroupKind::Tag, "Other").unwrap();
        assert!(store.rename_group(GroupKind::Tag, b.id, "site a").is_err());

        // These differ only in case, but plain lowercasing keeps "οδοσ" apart from the others.
        assert_eq!(clean_name("ΟΔΟΣ").unwrap().1, clean_name("οδος").unwrap().1);
        assert_eq!(clean_name("ΟΔΟΣ").unwrap().1, clean_name("οδοσ").unwrap().1);
        for same in ["STRASSE", "STRAẞE", "strasse"] {
            assert_eq!(
                clean_name("Straße").unwrap().1,
                clean_name(same).unwrap().1,
                "{same}"
            );
        }
        // Dotless i is a different letter, not a case of "i".
        assert_ne!(clean_name("ı").unwrap().1, clean_name("i").unwrap().1);
        store.create_group(GroupKind::Tag, "οδος").unwrap();
        assert!(store.create_group(GroupKind::Tag, "ΟΔΟΣ").is_err());
        assert!(store.create_group(GroupKind::Tag, "οδοσ").is_err());
        assert!(store.rename_group(GroupKind::Tag, b.id, "ΟΔΟΣ").is_err());
        store.create_group(GroupKind::Tag, "Straße").unwrap();
        assert!(store.create_group(GroupKind::Tag, "STRAẞE").is_err());
        assert!(store.create_group(GroupKind::Tag, "STRASSE").is_err());
        assert!(store.rename_group(GroupKind::Tag, b.id, "STRAẞE").is_err());
    }

    #[test]
    fn a_photo_can_be_in_two_projects_and_batches_are_all_or_nothing() {
        let dir = Scratch::new("org-members");
        let mut store = store_with_photos(&dir, 5);
        let p1 = store.create_group(GroupKind::Project, "North").unwrap().id;
        let p2 = store.create_group(GroupKind::Project, "South").unwrap().id;
        let t = store.create_group(GroupKind::Tag, "Damage").unwrap().id;

        assert_eq!(
            store
                .set_group_members(GroupKind::Project, p1, &[1, 2, 2, 3], true)
                .unwrap(),
            3
        );
        assert_eq!(
            store
                .set_group_members(GroupKind::Project, p2, &[2, 4], true)
                .unwrap(),
            2
        );
        assert_eq!(
            store
                .set_group_members(GroupKind::Project, p1, &[1, 2], true)
                .unwrap(),
            0
        );
        assert_eq!(
            store
                .set_group_members(GroupKind::Tag, t, &[2], true)
                .unwrap(),
            1
        );
        assert_eq!(members(&store, p1), vec![1, 2, 3]);
        assert_eq!(members(&store, p2), vec![2, 4]);

        // One unknown photo id (here a fixture-only id) changes nothing.
        assert!(matches!(
            store.set_group_members(GroupKind::Project, p2, &[5, 999], true),
            Err(StoreError::UnknownId(999))
        ));
        assert_eq!(members(&store, p2), vec![2, 4]);
        // A group id of the other kind is unknown here.
        assert!(store
            .set_group_members(GroupKind::Tag, p1, &[1], true)
            .is_err());
        assert!(store
            .set_group_members(GroupKind::Project, p1, &vec![1; MAX_BATCH + 1], true)
            .is_err());

        assert_eq!(
            store
                .set_group_members(GroupKind::Project, p1, &[3, 5], false)
                .unwrap(),
            1
        );
        assert_eq!(members(&store, p1), vec![1, 2]);
        // A removal naming an unknown photo after a real member also changes nothing.
        assert!(store
            .set_group_members(GroupKind::Project, p1, &[1, 999], false)
            .is_err());
        assert_eq!(members(&store, p1), vec![1, 2]);

        let order: Vec<_> = store
            .groups()
            .unwrap()
            .into_iter()
            .map(|g| g.name)
            .collect();
        assert_eq!(order, ["North", "South", "Damage"]);
    }

    #[test]
    fn deleting_a_group_keeps_photos_and_its_id_is_not_reused() {
        let dir = Scratch::new("org-delete");
        let mut store = store_with_photos(&dir, 3);
        let keep = store.create_group(GroupKind::Project, "Keep").unwrap().id;
        // The highest id so far, which plain rowid allocation would hand out again.
        let p = store.create_group(GroupKind::Project, "Old").unwrap().id;
        store
            .set_group_members(GroupKind::Project, p, &[1, 2], true)
            .unwrap();
        store
            .set_group_members(GroupKind::Project, keep, &[2], true)
            .unwrap();
        assert!(
            store.delete_group(GroupKind::Tag, p).is_err(),
            "kind must match"
        );
        store.delete_group(GroupKind::Project, p).unwrap();
        assert!(store.delete_group(GroupKind::Project, p).is_err());

        let photos: i64 = store
            .conn()
            .query_row("SELECT count(*) FROM photo", [], |r| r.get(0))
            .unwrap();
        assert_eq!(photos, 3);
        assert_eq!(members(&store, keep), vec![2]);
        let new = store.create_group(GroupKind::Project, "Old").unwrap().id;
        assert!(new > p, "a deleted group's id is never handed out again");
        assert!(store
            .set_group_members(GroupKind::Project, p, &[1], true)
            .is_err());

        // A photo leaving the catalog takes only its own links with it.
        store
            .conn()
            .execute("DELETE FROM photo WHERE id = 2", [])
            .unwrap();
        assert_eq!(members(&store, keep), Vec::<i64>::new());
    }

    #[test]
    fn a_stored_name_or_key_that_clean_name_would_not_produce_is_refused() {
        let dir = Scratch::new("org-tampered");
        let store = store_with_photos(&dir, 0);
        // Untrimmed, and keys that are not the case fold (final sigma and sharp s kept).
        for (name, key) in [
            (" padded", " padded"),
            ("οδος", "οδος"),
            ("Straße", "straße"),
            ("STRAẞE", "straße"),
        ] {
            store.conn().execute("DELETE FROM photo_group", []).unwrap();
            store
                .conn()
                .execute(
                    "INSERT INTO photo_group (kind, name, name_key) VALUES ('tag', ?1, ?2)",
                    [name, key],
                )
                .unwrap();
            assert!(store.groups().is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_v9_library_upgrades_keeping_photo_ids_and_flags() {
        let dir = Scratch::new("org-v9");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..9] {
                conn.execute_batch(step).unwrap();
            }
            conn.execute_batch(
                "INSERT INTO source_root (id, label, path) VALUES (1, 'r', '/r');
                 INSERT INTO photo (id, root_id, rel_path, size_bytes, content_hash, gps_state, flagged)
                 VALUES (7, 1, 'a.jpg', 1, 'h7', 'absent', 1), (12, 1, 'b.jpg', 1, 'h12', 'absent', 0);
                 PRAGMA user_version = 9;",
            )
            .unwrap();
        }
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        let rows: Vec<(i64, bool)> = store
            .conn()
            .prepare("SELECT id, flagged FROM photo ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(rows, [(7, true), (12, false)]);
        assert!(store.groups().unwrap().is_empty());
        let t = store.create_group(GroupKind::Tag, "t").unwrap().id;
        assert_eq!(
            store
                .set_group_members(GroupKind::Tag, t, &[7, 12], true)
                .unwrap(),
            2
        );
    }
}
