//! Removing photos from the library. Only catalog rows go: the original files are never touched,
//! and a removed photo's id is never handed out again (see the v11 migration), so a request that
//! still names it is refused instead of reaching a later photo.

use crate::db::{Result, Store, StoreError};
use crate::organize::MAX_BATCH;

/// What one removal did.
#[derive(Debug, PartialEq)]
pub struct Removed {
    /// How many photos left the library.
    pub count: usize,
    /// Content hashes no remaining photo has, whose cached previews can be thrown away.
    pub unused_hashes: Vec<String>,
}

impl Store {
    /// Removes the given photos, all or nothing: an id the library does not have (already removed,
    /// or never a photo) changes nothing. Their project and tag links go with them; source folders,
    /// drawings and every other photo stay as they are.
    pub fn remove_photos(&mut self, ids: &[i64]) -> Result<Removed> {
        if ids.len() > MAX_BATCH {
            return Err(StoreError::InvalidValue(
                "At most 10,000 photos can be removed at once.",
            ));
        }
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let tx = self.conn_mut().transaction()?;
        let mut hashes = Vec::with_capacity(ids.len());
        {
            let mut hash_of = tx.prepare("SELECT content_hash FROM photo WHERE id = ?1")?;
            let mut delete = tx.prepare("DELETE FROM photo WHERE id = ?1")?;
            for &id in &ids {
                let hash: String = hash_of.query_row([id], |r| r.get(0)).map_err(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => StoreError::UnknownId(id),
                    e => e.into(),
                })?;
                delete.execute([id])?;
                hashes.push(hash);
            }
            hashes.sort_unstable();
            hashes.dedup();
            let mut in_use = tx.prepare("SELECT 1 FROM photo WHERE content_hash = ?1")?;
            let mut unused = Vec::new();
            for h in hashes {
                if !in_use.exists([&h])? {
                    unused.push(h);
                }
            }
            hashes = unused;
        }
        tx.commit()?;
        Ok(Removed {
            count: ids.len(),
            unused_hashes: hashes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organize::GroupKind;
    use crate::test_support::Scratch;
    use rusqlite::params;

    /// Photos added the way an import adds them: no id given, so the library picks it.
    fn add(store: &Store, rel: &str, hash: &str) -> i64 {
        let c = store.conn();
        c.execute(
            "INSERT OR IGNORE INTO source_root (id, label, path) VALUES (1, 'synthetic', '/synthetic')",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO photo (root_id, rel_path, size_bytes, content_hash, gps_state)
             VALUES (1, ?1, 1, ?2, 'absent')",
            params![rel, hash],
        )
        .unwrap();
        c.last_insert_rowid()
    }

    fn ids(store: &Store) -> Vec<i64> {
        store
            .conn()
            .prepare("SELECT id FROM photo ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn removes_rows_and_links_only_and_never_reuses_an_id() {
        let dir = Scratch::new("remove-basic");
        let mut store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        let a = add(&store, "a.jpg", "ha");
        let b = add(&store, "b.jpg", "hb");
        // `c` is the highest id, which plain rowid allocation would hand out again.
        let c = add(&store, "c.jpg", "hb");
        let p = store.create_group(GroupKind::Project, "North").unwrap().id;
        store
            .set_group_members(GroupKind::Project, p, &[a, b, c], true)
            .unwrap();

        let removed = store.remove_photos(&[c, a, c]).unwrap();
        // `hb` is still used by `b`, so only `ha` lost its last photo.
        assert_eq!(
            removed,
            Removed {
                count: 2,
                unused_hashes: vec!["ha".into()]
            }
        );
        assert_eq!(ids(&store), [b]);
        let group = store.groups().unwrap();
        assert_eq!(group[0].photo_ids, [b], "links of removed photos are gone");
        let roots: i64 = store
            .conn()
            .query_row("SELECT count(*) FROM source_root", [], |r| r.get(0))
            .unwrap();
        assert_eq!(roots, 1, "the source folder stays");

        let next = add(&store, "d.jpg", "hd");
        assert!(next > c, "a new photo gets a new id, not {c}");
        // A stale request for a removed photo is refused rather than reaching another photo.
        assert!(store.set_photo_flag(c, true).is_err());
        assert!(store
            .set_group_members(GroupKind::Project, p, &[c], true)
            .is_err());
    }

    #[test]
    fn one_unknown_id_removes_nothing() {
        let dir = Scratch::new("remove-unknown");
        let mut store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        let a = add(&store, "a.jpg", "ha");
        let b = add(&store, "b.jpg", "hb");
        assert!(matches!(
            store.remove_photos(&[a, b + 100]),
            Err(StoreError::UnknownId(id)) if id == b + 100
        ));
        assert_eq!(ids(&store), [a, b]);
        store.remove_photos(&[a]).unwrap();
        // Removing it a second time is a stale request too.
        assert!(matches!(
            store.remove_photos(&[a]),
            Err(StoreError::UnknownId(id)) if id == a
        ));
        assert!(store.remove_photos(&vec![b; MAX_BATCH + 1]).is_err());
        assert_eq!(ids(&store), [b]);
    }

    #[test]
    fn the_last_photo_can_go_and_the_next_import_still_gets_a_new_id() {
        let dir = Scratch::new("remove-last");
        let path = dir.path().join("library.sqlite3");
        let last = {
            let mut store = Store::open(&path).unwrap();
            let a = add(&store, "a.jpg", "ha");
            store.remove_photos(&[a]).unwrap();
            assert_eq!(store.catalog_counts().unwrap().total, 0);
            a
        };
        // Still true after the library is closed and opened again.
        let store = Store::open(&path).unwrap();
        assert!(add(&store, "a.jpg", "ha") > last);
    }

    #[test]
    fn a_removed_original_imports_again_as_a_new_photo() {
        use crate::metadata::fixtures::{real_jpeg, Spec};
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let lib = Scratch::new("remove-reimport-lib");
        let src = Scratch::new("remove-reimport-src");
        let file = src.path().join("a.jpg");
        let bytes = real_jpeg(&Spec {
            datetime_original: Some("2024:05:06 07:08:09"),
            size: (64, 48),
            ..Spec::default()
        });
        std::fs::write(&file, &bytes).unwrap();
        let store = Mutex::new(Store::open(&lib.path().join("library.sqlite3")).unwrap());
        let import = || {
            crate::import::run(
                &store,
                std::slice::from_ref(&file),
                &AtomicBool::new(false),
                |_| {},
            )
        };
        assert_eq!(import().added, 1);
        let first = ids(&store.lock().unwrap())[0];
        store.lock().unwrap().remove_photos(&[first]).unwrap();
        assert_eq!(import().added, 1);
        let again = ids(&store.lock().unwrap());
        assert_eq!(again.len(), 1);
        assert!(again[0] > first, "the same file comes back under a new id");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            bytes,
            "the original was not touched"
        );
    }

    #[test]
    fn a_v10_library_upgrades_keeping_every_photo_column_and_link() {
        use crate::db::MIGRATIONS;
        let dir = Scratch::new("remove-v10");
        let path = dir.path().join("library.sqlite3");
        let all = "SELECT id, root_id, rel_path, size_bytes, content_hash, file_state, gps_state,
                       lat, lon, captured_wall, captured_offset, captured_utc, make, model,
                       orientation, width, height, flagged, imported_at, file_stamp
                   FROM photo ORDER BY id";
        let rows = |c: &rusqlite::Connection| -> Vec<Vec<rusqlite::types::Value>> {
            let mut stmt = c.prepare(all).unwrap();
            stmt.query_map([], |r| (0..20).map(|i| r.get(i)).collect())
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        let before = {
            let c = rusqlite::Connection::open(&path).unwrap();
            c.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..10] {
                c.execute_batch(step).unwrap();
            }
            c.execute_batch(
                "INSERT INTO source_root (id, label, path) VALUES (1, 'r', '/r');
                 INSERT INTO photo (id, root_id, rel_path, size_bytes, content_hash, file_state,
                     gps_state, lat, lon, captured_wall, captured_offset, captured_utc, make, model,
                     orientation, width, height, flagged, imported_at, file_stamp)
                 VALUES (3, 1, 'a.jpg', 10, 'h3', 'missing', 'located', 1.5, -2.5,
                         '2024-05-06T07:08:09', '+02:00', '2024-05-06T05:08:09Z', 'Make', 'Model',
                         6, 64, 48, 1, '2024-01-01T00:00:00.000Z', 1234),
                        (9, 1, 'b.jpg', 20, 'h9', 'present', 'absent', NULL, NULL,
                         NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 0, '2024-01-02T00:00:00.000Z', NULL);
                 INSERT INTO photo_group (id, kind, name, name_key) VALUES (4, 'project', 'P', 'p'),
                     (5, 'tag', 'T', 't');
                 INSERT INTO photo_group_member (group_id, photo_id) VALUES (4, 3), (4, 9), (5, 9);
                 PRAGMA user_version = 10;",
            )
            .unwrap();
            rows(&c)
        };
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        let c = store.conn();
        assert_eq!(rows(c), before, "every photo keeps its id and every column");
        let groups: Vec<(i64, Vec<i64>)> = store
            .groups()
            .unwrap()
            .into_iter()
            .map(|g| (g.id, g.photo_ids))
            .collect();
        assert_eq!(groups, [(4, vec![3, 9]), (5, vec![9])]);
        let broken: i64 = c
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(broken, 0);
        let left: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name IN ('photo_v11', 'photo_hash',
                     'photo_located', 'photo_group_member_photo')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            left, 3,
            "the indexes are back and the working table is gone"
        );
        let kept: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_temp_master WHERE name = 'photo_group_member_keep'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 0, "the set-aside copy is gone");
        // The highest photo goes, and its id is not given to the next one.
        store.remove_photos(&[9]).unwrap();
        assert_eq!(store.groups().unwrap()[1].photo_ids, Vec::<i64>::new());
        assert!(add(&store, "c.jpg", "hc") > 9);
    }
}
