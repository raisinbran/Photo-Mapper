use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

/// Bumped only with a migration; an unknown newer version is refused rather than guessed at.
pub const SCHEMA_VERSION: i64 = 1;
pub const FIXTURE_COUNT: usize = 1000;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Anchor {
    pub id: i64,
    pub label: String,
    pub lon: f64,
    pub lat: f64,
    pub flagged: bool,
}

#[derive(Debug)]
pub enum StoreError {
    Sql(rusqlite::Error),
    NewerSchema(i64),
    UnknownId(i64),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Sql(e) => write!(f, "database error: {e}"),
            StoreError::NewerSchema(v) => write!(f, "library schema {v} is newer than this app"),
            StoreError::UnknownId(id) => write!(f, "no anchor with id {id}"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Sql(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// The library's only connection. Callers hold it behind one mutex, so there is a single writer.
pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        let mut store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let version: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::NewerSchema(version));
        }
        if version == 0 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE anchor (
                     id INTEGER PRIMARY KEY,
                     label TEXT NOT NULL,
                     lon REAL NOT NULL CHECK (lon BETWEEN -180 AND 180),
                     lat REAL NOT NULL CHECK (lat BETWEEN -90 AND 90),
                     fixture INTEGER NOT NULL DEFAULT 0,
                     flagged INTEGER NOT NULL DEFAULT 0
                 );",
            )?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Inserts the synthetic anchors once per library. Returns how many were added.
    pub fn seed_fixture(&mut self) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let seeded: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = 'fixture'", [], |r| {
                r.get(0)
            })
            .optional()?;
        if seeded.is_some() {
            return Ok(0);
        }
        {
            let mut insert = tx.prepare(
                "INSERT INTO anchor (id, label, lon, lat, fixture) VALUES (?1, ?2, ?3, ?4, 1)",
            )?;
            for a in fixture_anchors(FIXTURE_COUNT) {
                insert.execute(params![a.id, a.label, a.lon, a.lat])?;
            }
        }
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('fixture', ?1)",
            [FIXTURE_COUNT.to_string()],
        )?;
        tx.commit()?;
        Ok(FIXTURE_COUNT)
    }

    pub fn anchors(&self) -> Result<Vec<Anchor>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, label, lon, lat, flagged FROM anchor ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(Anchor {
                id: r.get(0)?,
                label: r.get(1)?,
                lon: r.get(2)?,
                lat: r.get(3)?,
                flagged: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_flag(&self, id: i64, flagged: bool) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE anchor SET flagged = ?2 WHERE id = ?1",
            params![id, flagged],
        )?;
        if changed == 0 {
            return Err(StoreError::UnknownId(id));
        }
        Ok(())
    }
}

/// Deterministic invented positions. Ids 1-3 sit on the zero lines, ids 4-9 share one point.
pub fn fixture_anchors(count: usize) -> Vec<Anchor> {
    let mut seed: u64 = 0x5eed_1234_abcd_0001;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let centres = [
        (-73.9, 40.7),
        (2.35, 48.85),
        (139.7, 35.7),
        (-0.1, 51.5),
        (151.2, -33.9),
    ];
    (1..=count as i64)
        .map(|id| {
            let (lon, lat) = match id {
                1 => (0.0, 0.0),
                2 => (0.0, 51.48),
                3 => (32.58, 0.0),
                4..=9 => (2.2945, 48.8584),
                _ => {
                    let (cx, cy) = centres[(id as usize) % centres.len()];
                    let spread = if id % 7 == 0 { 8.0 } else { 0.6 };
                    (cx + (next() - 0.5) * spread, cy + (next() - 0.5) * spread)
                }
            };
            Anchor {
                id,
                label: format!("Fixture {id:04}"),
                lon,
                lat,
                flagged: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_library(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pm-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("library.sqlite3")
    }

    #[test]
    fn schema_initialises_and_survives_reopen() {
        let path = temp_library("reopen");
        {
            let mut store = Store::open(&path).unwrap();
            assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
            assert_eq!(store.seed_fixture().unwrap(), FIXTURE_COUNT);
            store.set_flag(42, true).unwrap();
        }
        let mut store = Store::open(&path).unwrap();
        assert_eq!(
            store.seed_fixture().unwrap(),
            0,
            "seeding is once per library"
        );
        let anchors = store.anchors().unwrap();
        assert_eq!(anchors.len(), FIXTURE_COUNT);
        assert_eq!(anchors[0].id, 1);
        assert_eq!(anchors[FIXTURE_COUNT - 1].id, FIXTURE_COUNT as i64);
        assert!(anchors[41].flagged && anchors[41].id == 42);
        assert_eq!(anchors.iter().filter(|a| a.flagged).count(), 1);
    }

    #[test]
    fn fixture_keeps_zero_and_coincident_positions() {
        let path = temp_library("fixture");
        let mut store = Store::open(&path).unwrap();
        store.seed_fixture().unwrap();
        let anchors = store.anchors().unwrap();
        assert_eq!((anchors[0].lon, anchors[0].lat), (0.0, 0.0));
        assert_eq!(anchors[1].lon, 0.0);
        assert_eq!(anchors[2].lat, 0.0);
        let same = anchors
            .iter()
            .filter(|a| (a.lon, a.lat) == (2.2945, 48.8584))
            .count();
        assert_eq!(same, 6);
        assert!(anchors
            .iter()
            .all(|a| (-180.0..=180.0).contains(&a.lon) && (-90.0..=90.0).contains(&a.lat)));
    }

    #[test]
    fn unknown_id_is_an_error() {
        let path = temp_library("unknown");
        let mut store = Store::open(&path).unwrap();
        store.seed_fixture().unwrap();
        assert!(matches!(
            store.set_flag(99_999, true),
            Err(StoreError::UnknownId(99_999))
        ));
    }

    #[test]
    fn newer_schema_is_refused() {
        let path = temp_library("newer");
        drop(Store::open(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        drop(conn);
        assert!(matches!(
            Store::open(&path),
            Err(StoreError::NewerSchema(v)) if v == SCHEMA_VERSION + 1
        ));
    }
}
