use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

use crate::tiles::Scope;

/// Bumped only with a migration; an unknown newer version is refused rather than guessed at.
pub const SCHEMA_VERSION: i64 = 19;
pub const FIXTURE_COUNT: usize = 1000;
/// Most synthetic points a measurement run may ask for.
pub const MAX_FIXTURES: usize = 20_000;

/// Fixture size for an isolated measurement profile: `PHOTO_MAPPER_FIXTURES`, a whole number from
/// 1 to `MAX_FIXTURES`; anything else, or no value, gives the default.
pub fn fixture_count(requested: Option<&str>) -> usize {
    requested
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=MAX_FIXTURES).contains(n))
        .unwrap_or(FIXTURE_COUNT)
}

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
    InvalidPath(String),
    /// A value outside what the library accepts, such as an opacity above 1.
    InvalidValue(&'static str),
    Poisoned,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Sql(e) => write!(f, "database error: {e}"),
            StoreError::NewerSchema(v) => write!(f, "library schema {v} is newer than this app"),
            StoreError::UnknownId(id) => write!(f, "no item with id {id}"),
            StoreError::InvalidPath(p) => write!(f, "invalid library path {p:?}"),
            StoreError::InvalidValue(what) => write!(f, "{what}"),
            StoreError::Poisoned => write!(f, "library lock poisoned"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Sql(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Schema steps; entry N upgrades version N to N + 1. Never edit a released step: add one.
pub(crate) const MIGRATIONS: [&str; SCHEMA_VERSION as usize] = [
    // v1: B1 shell. `anchor` holds synthetic fixture points only.
    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
     CREATE TABLE anchor (
         id INTEGER PRIMARY KEY,
         label TEXT NOT NULL,
         lon REAL NOT NULL CHECK (lon BETWEEN -180 AND 180),
         lat REAL NOT NULL CHECK (lat BETWEEN -90 AND 90),
         fixture INTEGER NOT NULL DEFAULT 0,
         flagged INTEGER NOT NULL DEFAULT 0
     );",
    // v2: B2 photo catalog. Originals are referenced, never copied: a photo is a path relative to
    // an approved source root. GPS is nullable with an explicit state, so a valid 0,0 is distinct
    // from absent or malformed data.
    "CREATE TABLE source_root (
         id INTEGER PRIMARY KEY,
         label TEXT NOT NULL,
         path TEXT NOT NULL UNIQUE,
         added_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
     );
     CREATE TABLE photo (
         id INTEGER PRIMARY KEY,
         root_id INTEGER NOT NULL REFERENCES source_root(id),
         rel_path TEXT NOT NULL
             CHECK (rel_path <> '' AND substr(rel_path, 1, 1) <> '/' AND instr(rel_path, ':') = 0),
         size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
         content_hash TEXT NOT NULL,
         file_state TEXT NOT NULL DEFAULT 'present' CHECK (file_state IN ('present', 'missing')),
         gps_state TEXT NOT NULL CHECK (gps_state IN ('located', 'absent', 'invalid')),
         lat REAL CHECK (lat BETWEEN -90 AND 90),
         lon REAL CHECK (lon BETWEEN -180 AND 180),
         captured_wall TEXT,
         captured_offset TEXT,
         captured_utc TEXT,
         make TEXT,
         model TEXT,
         orientation INTEGER CHECK (orientation BETWEEN 1 AND 8),
         width INTEGER CHECK (width > 0),
         height INTEGER CHECK (height > 0),
         flagged INTEGER NOT NULL DEFAULT 0,
         imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
         UNIQUE (root_id, rel_path),
         CHECK ((gps_state = 'located' AND lat IS NOT NULL AND lon IS NOT NULL)
             OR (gps_state <> 'located' AND lat IS NULL AND lon IS NULL))
     );
     CREATE INDEX photo_hash ON photo (content_hash);
     CREATE INDEX photo_located ON photo (gps_state, file_state);",
    // v3: B2c. Filesystem stamp (see `import::file_stamp`) seen when the content was last
    // verified, so the startup check re-hashes only originals that changed or came back.
    "ALTER TABLE photo ADD COLUMN file_stamp INTEGER;",
    // v4: B3. Per-library settings. Only known keys, so a stray write cannot invent one.
    "CREATE TABLE setting (
         key TEXT PRIMARY KEY CHECK (key IN ('online_maps')),
         value TEXT NOT NULL
     );",
    // v5: 4A. Read-only CAD drawings. The original stays where it is (source root + relative
    // path, like photos); the table keeps the geometry read from it so a drawing still shows when
    // the file is away. Coordinates are the drawing's own: registration to the map is a later step.
    "CREATE TABLE drawing (
         id INTEGER PRIMARY KEY,
         root_id INTEGER NOT NULL REFERENCES source_root(id),
         rel_path TEXT NOT NULL
             CHECK (rel_path <> '' AND substr(rel_path, 1, 1) <> '/' AND instr(rel_path, ':') = 0),
         format TEXT NOT NULL CHECK (format IN ('dxf')),
         size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
         content_hash TEXT NOT NULL,
         file_state TEXT NOT NULL DEFAULT 'present' CHECK (file_state IN ('present', 'missing')),
         stale INTEGER NOT NULL DEFAULT 0 CHECK (stale IN (0, 1)),
         units TEXT NOT NULL,
         reader_version INTEGER NOT NULL,
         feature_count INTEGER NOT NULL CHECK (feature_count >= 0),
         bounds TEXT,
         warnings TEXT NOT NULL,
         geometry BLOB NOT NULL,
         visible INTEGER NOT NULL DEFAULT 1 CHECK (visible IN (0, 1)),
         opacity REAL NOT NULL DEFAULT 1 CHECK (opacity BETWEEN 0 AND 1),
         imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
         UNIQUE (root_id, rel_path)
     );
     CREATE TABLE drawing_layer (
         drawing_id INTEGER NOT NULL REFERENCES drawing(id) ON DELETE CASCADE,
         name TEXT NOT NULL,
         visible INTEGER NOT NULL CHECK (visible IN (0, 1)),
         PRIMARY KEY (drawing_id, name)
     );",
    // v6: 4A. Where a drawing sits on the map: the control points the person gave and the fit
    // solved from them. NULL means unregistered, and an unregistered drawing is never drawn.
    "ALTER TABLE drawing ADD COLUMN controls TEXT;
     ALTER TABLE drawing ADD COLUMN registration TEXT;",
    // v7: 4A. A drawing placed by a known coordinate system (catalog code plus the confirmation the
    // person gave) instead of control points. NULL means not placed this way.
    "ALTER TABLE drawing ADD COLUMN known_crs TEXT;",
    // v8: #102. LandXML drawings, and the coordinate system a file declares (`crs_hint`). The hint
    // is only what the file says; a confirmed placement is still `known_crs`. SQLite cannot change
    // a CHECK in place, so the table is rebuilt with the same ids. Foreign keys are on during
    // migration and dropping `drawing` would cascade to its layers, so those are set aside first.
    "CREATE TEMP TABLE drawing_layer_keep AS SELECT drawing_id, name, visible FROM drawing_layer;
     DROP TABLE drawing_layer;
     CREATE TABLE drawing_v8 (
         id INTEGER PRIMARY KEY,
         root_id INTEGER NOT NULL REFERENCES source_root(id),
         rel_path TEXT NOT NULL
             CHECK (rel_path <> '' AND substr(rel_path, 1, 1) <> '/' AND instr(rel_path, ':') = 0),
         format TEXT NOT NULL CHECK (format IN ('dxf', 'landxml')),
         size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
         content_hash TEXT NOT NULL,
         file_state TEXT NOT NULL DEFAULT 'present' CHECK (file_state IN ('present', 'missing')),
         stale INTEGER NOT NULL DEFAULT 0 CHECK (stale IN (0, 1)),
         units TEXT NOT NULL,
         reader_version INTEGER NOT NULL,
         feature_count INTEGER NOT NULL CHECK (feature_count >= 0),
         bounds TEXT,
         warnings TEXT NOT NULL,
         geometry BLOB NOT NULL,
         visible INTEGER NOT NULL DEFAULT 1 CHECK (visible IN (0, 1)),
         opacity REAL NOT NULL DEFAULT 1 CHECK (opacity BETWEEN 0 AND 1),
         imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
         controls TEXT,
         registration TEXT,
         known_crs TEXT,
         crs_hint TEXT,
         UNIQUE (root_id, rel_path)
     );
     INSERT INTO drawing_v8 (id, root_id, rel_path, format, size_bytes, content_hash, file_state,
         stale, units, reader_version, feature_count, bounds, warnings, geometry, visible, opacity,
         imported_at, controls, registration, known_crs)
     SELECT id, root_id, rel_path, format, size_bytes, content_hash, file_state, stale, units,
         reader_version, feature_count, bounds, warnings, geometry, visible, opacity, imported_at,
         controls, registration, known_crs
     FROM drawing;
     DROP TABLE drawing;
     ALTER TABLE drawing_v8 RENAME TO drawing;
     CREATE TABLE drawing_layer (
         drawing_id INTEGER NOT NULL REFERENCES drawing(id) ON DELETE CASCADE,
         name TEXT NOT NULL,
         visible INTEGER NOT NULL CHECK (visible IN (0, 1)),
         PRIMARY KEY (drawing_id, name)
     );
     INSERT INTO drawing_layer (drawing_id, name, visible)
         SELECT drawing_id, name, visible FROM drawing_layer_keep;
     DROP TABLE drawing_layer_keep;",
    r#"ALTER TABLE drawing ADD COLUMN unit_override TEXT
        CHECK (unit_override IS NULL OR (format = 'dxf' AND units = '"unitless"'
            AND unit_override IN ('"meters"', '"feet"', '"us_survey_feet"')));
       ALTER TABLE drawing ADD COLUMN effective_units TEXT AS (coalesce(unit_override, units));
       ALTER TABLE drawing ADD COLUMN drawing_revision TEXT AS
          (content_hash || ':' || reader_version || coalesce(':' || unit_override, ''));"#,
    // v10: #143. Projects and tags: named groups of photos; a photo may be in any number of each.
    // AUTOINCREMENT so a deleted group's id is never given to a new one, and a stale request
    // cannot reach the wrong group. Deleting a group or a photo removes only its links.
    "CREATE TABLE photo_group (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         kind TEXT NOT NULL CHECK (kind IN ('project', 'tag')),
         name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 128),
         name_key TEXT NOT NULL CHECK (name_key <> ''),
         UNIQUE (kind, name_key)
     );
     CREATE TABLE photo_group_member (
         group_id INTEGER NOT NULL REFERENCES photo_group(id) ON DELETE CASCADE,
         photo_id INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
         PRIMARY KEY (group_id, photo_id)
     ) WITHOUT ROWID;
     CREATE INDEX photo_group_member_photo ON photo_group_member (photo_id);",
    // v11: #143. Photos can now be removed from the library, so a removed photo's id must never be
    // given to a later import: a preview, flag or project change still on its way would otherwise
    // reach a different photo. Only AUTOINCREMENT promises that, and SQLite cannot add it in
    // place, so the table is rebuilt with every row and id kept (the sequence starts at the
    // highest id). Dropping `photo` would cascade to project and tag links, so those are set
    // aside first, as v8 did for drawing layers.
    "CREATE TEMP TABLE photo_group_member_keep AS SELECT group_id, photo_id FROM photo_group_member;
     DROP TABLE photo_group_member;
     CREATE TABLE photo_v11 (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         root_id INTEGER NOT NULL REFERENCES source_root(id),
         rel_path TEXT NOT NULL
             CHECK (rel_path <> '' AND substr(rel_path, 1, 1) <> '/' AND instr(rel_path, ':') = 0),
         size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
         content_hash TEXT NOT NULL,
         file_state TEXT NOT NULL DEFAULT 'present' CHECK (file_state IN ('present', 'missing')),
         gps_state TEXT NOT NULL CHECK (gps_state IN ('located', 'absent', 'invalid')),
         lat REAL CHECK (lat BETWEEN -90 AND 90),
         lon REAL CHECK (lon BETWEEN -180 AND 180),
         captured_wall TEXT,
         captured_offset TEXT,
         captured_utc TEXT,
         make TEXT,
         model TEXT,
         orientation INTEGER CHECK (orientation BETWEEN 1 AND 8),
         width INTEGER CHECK (width > 0),
         height INTEGER CHECK (height > 0),
         flagged INTEGER NOT NULL DEFAULT 0,
         imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
         file_stamp INTEGER,
         UNIQUE (root_id, rel_path),
         CHECK ((gps_state = 'located' AND lat IS NOT NULL AND lon IS NOT NULL)
             OR (gps_state <> 'located' AND lat IS NULL AND lon IS NULL))
     );
     INSERT INTO photo_v11 (id, root_id, rel_path, size_bytes, content_hash, file_state, gps_state,
         lat, lon, captured_wall, captured_offset, captured_utc, make, model, orientation, width,
         height, flagged, imported_at, file_stamp)
     SELECT id, root_id, rel_path, size_bytes, content_hash, file_state, gps_state, lat, lon,
         captured_wall, captured_offset, captured_utc, make, model, orientation, width, height,
         flagged, imported_at, file_stamp
     FROM photo;
     DROP TABLE photo;
     ALTER TABLE photo_v11 RENAME TO photo;
     CREATE INDEX photo_hash ON photo (content_hash);
     CREATE INDEX photo_located ON photo (gps_state, file_state);
     CREATE TABLE photo_group_member (
         group_id INTEGER NOT NULL REFERENCES photo_group(id) ON DELETE CASCADE,
         photo_id INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
         PRIMARY KEY (group_id, photo_id)
     ) WITHOUT ROWID;
     CREATE INDEX photo_group_member_photo ON photo_group_member (photo_id);
     INSERT INTO photo_group_member (group_id, photo_id)
         SELECT group_id, photo_id FROM photo_group_member_keep;
     DROP TABLE photo_group_member_keep;",
    // v12: #103. Named sets of print areas, each set independent of the others. An area is a
    // rectangle in degrees (east may pass 180 when it crosses the antimeridian) with its own page
    // settings; `scale` is a fixed scale denominator, or NULL to fit the area to its page.
    // `revision` grows on every change, so a prepared publish can tell its areas changed.
    "CREATE TABLE print_set (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 128),
         name_key TEXT NOT NULL UNIQUE CHECK (name_key <> '')
     );
     CREATE TABLE print_area (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         set_id INTEGER NOT NULL REFERENCES print_set(id) ON DELETE CASCADE,
         position INTEGER NOT NULL CHECK (position >= 0),
         name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 128),
         name_key TEXT NOT NULL CHECK (name_key <> ''),
         west REAL NOT NULL CHECK (west >= -180 AND west < 180),
         south REAL NOT NULL CHECK (south >= -90),
         east REAL NOT NULL CHECK (east > west AND east - west <= 360),
         north REAL NOT NULL CHECK (north > south AND north <= 90),
         paper TEXT NOT NULL CHECK (paper IN ('letter', 'legal', 'tabloid', 'a4', 'a3')),
         landscape INTEGER NOT NULL CHECK (landscape IN (0, 1)),
         scale INTEGER CHECK (scale IS NULL OR scale IN (240, 480, 600, 1200, 500, 1000)),
         included INTEGER NOT NULL DEFAULT 1 CHECK (included IN (0, 1)),
         revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
         UNIQUE (set_id, name_key)
     );
     CREATE INDEX print_area_set ON print_area (set_id, position);",
    // v13: each print area keeps its own page margin, from the inch and millimetre steps the app
    // offers; existing areas get half an inch, the margin they had. Pages also got thinner title
    // and footer bands, so the map's box on a page grew. A fixed-scale area's stored box is the
    // page's map box at its scale, so each one is resized around its centre in code
    // (`print::areas::resize_fixed_boxes`, run by `migrate` in this step's transaction).
    "ALTER TABLE print_area ADD COLUMN margin TEXT NOT NULL DEFAULT '0.5in' CHECK (margin IN
         ('0.25in', '0.5in', '0.75in', '1in', '1.25in', '6mm', '13mm', '19mm', '25mm', '32mm'));",
    // v14: every standard paper size and custom sizes. SQLite cannot change a CHECK in place, so
    // the table is rebuilt with the same ids; nothing references it. The app checks the paper
    // name (`print::Paper::parse`) on every write and read.
    "CREATE TABLE print_area_v14 (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         set_id INTEGER NOT NULL REFERENCES print_set(id) ON DELETE CASCADE,
         position INTEGER NOT NULL CHECK (position >= 0),
         name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 128),
         name_key TEXT NOT NULL CHECK (name_key <> ''),
         west REAL NOT NULL CHECK (west >= -180 AND west < 180),
         south REAL NOT NULL CHECK (south >= -90),
         east REAL NOT NULL CHECK (east > west AND east - west <= 360),
         north REAL NOT NULL CHECK (north > south AND north <= 90),
         paper TEXT NOT NULL CHECK (length(paper) BETWEEN 2 AND 40),
         landscape INTEGER NOT NULL CHECK (landscape IN (0, 1)),
         scale INTEGER CHECK (scale IS NULL OR scale IN (240, 480, 600, 1200, 500, 1000)),
         included INTEGER NOT NULL DEFAULT 1 CHECK (included IN (0, 1)),
         revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
         margin TEXT NOT NULL DEFAULT '0.5in' CHECK (margin IN
             ('0.25in', '0.5in', '0.75in', '1in', '1.25in', '6mm', '13mm', '19mm', '25mm', '32mm')),
         UNIQUE (set_id, name_key)
     );
     INSERT INTO print_area_v14 (id, set_id, position, name, name_key, west, south, east, north,
         paper, landscape, scale, included, revision, margin)
     SELECT id, set_id, position, name, name_key, west, south, east, north, paper, landscape,
         scale, included, revision, margin
     FROM print_area;
     DROP TABLE print_area;
     ALTER TABLE print_area_v14 RENAME TO print_area;
     CREATE INDEX print_area_set ON print_area (set_id, position);",
    // v15: a sheet set belongs to a project and remembers its filters, map and page text. A
    // deleted project leaves its sets, without one.
    "ALTER TABLE print_set ADD COLUMN project_id INTEGER REFERENCES photo_group(id) ON DELETE SET NULL;
     ALTER TABLE print_set ADD COLUMN view TEXT;",
    // v16: a sheet's area can be turned.
    "ALTER TABLE print_area ADD COLUMN bearing REAL NOT NULL DEFAULT 0;",
    // v17: the map window has clean dimensions and no area is held to a fixed scale. Each keeps
    // its box as it was saved; only the scale is let go.
    "UPDATE print_area SET scale = NULL, revision = revision + 1 WHERE scale IS NOT NULL;",
    // v18: a sheet set's name is unique within its project (and among the sets with none), not
    // across the whole library. SQLite cannot drop a UNIQUE column constraint, so the table is
    // rebuilt with the same ids; `migrate` runs this step with foreign keys off, as SQLite's
    // table-rebuild procedure requires, so dropping the old table does not delete the areas that
    // refer to it.
    "CREATE TABLE print_set_v18 (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 128),
         name_key TEXT NOT NULL CHECK (name_key <> ''),
         project_id INTEGER REFERENCES photo_group(id) ON DELETE SET NULL,
         view TEXT
     );
     INSERT INTO print_set_v18 (id, name, name_key, project_id, view)
     SELECT id, name, name_key, project_id, view FROM print_set;
     DROP TABLE print_set;
     ALTER TABLE print_set_v18 RENAME TO print_set;
     CREATE UNIQUE INDEX print_set_name ON print_set (COALESCE(project_id, 0), name_key);",
    // v19: a drawing can belong to any number of projects, like a photo. A drawing in no project
    // is shown with every project. Deleting a project or a drawing removes only the link.
    "CREATE TABLE project_drawing (
         project_id INTEGER NOT NULL REFERENCES photo_group(id) ON DELETE CASCADE,
         drawing_id INTEGER NOT NULL REFERENCES drawing(id) ON DELETE CASCADE,
         PRIMARY KEY (project_id, drawing_id)
     ) WITHOUT ROWID;
     CREATE INDEX project_drawing_drawing ON project_drawing (drawing_id);",
];

/// Steps that rebuild a table other tables refer to, run with foreign keys off (the list holds
/// the step's index in `MIGRATIONS`).
const REBUILD_STEPS: [usize; 1] = [17];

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

    /// Runs each pending step in its own transaction, so a failed step leaves the library at the
    /// last completed version with its data intact.
    fn migrate(&mut self) -> Result<()> {
        let version: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::NewerSchema(version));
        }
        for (target, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let rebuild = REBUILD_STEPS.contains(&target);
            if rebuild {
                self.conn.pragma_update(None, "foreign_keys", false)?;
            }
            let done = (|| -> Result<()> {
                let tx = self.conn.transaction()?;
                tx.execute_batch(sql)?;
                if target == 12 {
                    crate::print::areas::resize_fixed_boxes(&tx)?;
                }
                if rebuild {
                    let broken = tx.prepare("PRAGMA foreign_key_check")?.exists([])?;
                    if broken {
                        return Err(StoreError::InvalidValue(
                            "A library step left a link to something that no longer exists.",
                        ));
                    }
                }
                tx.pragma_update(None, "user_version", target as i64 + 1)?;
                tx.commit()?;
                Ok(())
            })();
            if rebuild {
                self.conn.pragma_update(None, "foreign_keys", true)?;
            }
            done?;
        }
        Ok(())
    }

    /// Which online maps this library may use. All of them until the person says otherwise: no
    /// row means the setting was never changed. The stored value "on" was written before the
    /// aerial and satellite services existed, when Settings asked about OpenStreetMap alone, so it
    /// allows that service only. "all" is written when the person turns maps on. A saved "off"
    /// stays off, and so does anything unknown.
    pub fn online_scope(&self) -> Result<Scope> {
        let value: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM setting WHERE key = 'online_maps'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match value.as_deref() {
            Some("on") => Scope::Street,
            Some("all") | None => Scope::All,
            _ => Scope::Off,
        })
    }

    /// Whether any online map is allowed.
    pub fn online_maps(&self) -> Result<bool> {
        Ok(self.online_scope()? != Scope::Off)
    }

    pub fn set_online_scope(&self, scope: Scope) -> Result<()> {
        let value = match scope {
            Scope::Off => "off",
            Scope::Street => "on",
            Scope::All => "all",
        };
        self.conn.execute(
            "INSERT INTO setting (key, value) VALUES ('online_maps', ?1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [value],
        )?;
        Ok(())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Inserts the synthetic anchors once per library. Returns how many were added.
    pub fn seed_fixture(&mut self) -> Result<usize> {
        self.seed_fixture_n(FIXTURE_COUNT)
    }

    /// Like `seed_fixture` with a chosen size, for measurement profiles.
    pub fn seed_fixture_n(&mut self, count: usize) -> Result<usize> {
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
            for a in fixture_anchors(count) {
                insert.execute(params![a.id, a.label, a.lon, a.lat])?;
            }
        }
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('fixture', ?1)",
            [count.to_string()],
        )?;
        tx.commit()?;
        Ok(count)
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
    use crate::test_support::Scratch;

    #[test]
    fn schema_initialises_and_survives_reopen() {
        let dir = Scratch::new("reopen");
        let path = dir.path().join("library.sqlite3");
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
        let dir = Scratch::new("fixture");
        let path = dir.path().join("library.sqlite3");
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
        let dir = Scratch::new("unknown");
        let path = dir.path().join("library.sqlite3");
        let mut store = Store::open(&path).unwrap();
        store.seed_fixture().unwrap();
        assert!(matches!(
            store.set_flag(99_999, true),
            Err(StoreError::UnknownId(99_999))
        ));
    }

    fn v1_library(dir: &Scratch) -> std::path::PathBuf {
        let path = dir.path().join("library.sqlite3");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.execute_batch(
            "INSERT INTO anchor (id, label, lon, lat, fixture, flagged)
             VALUES (1, 'Fixture 0001', 0, 0, 1, 1), (2, 'Fixture 0002', 5, 6, 1, 0);
             INSERT INTO meta (key, value) VALUES ('fixture', '2');",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        path
    }

    #[test]
    fn v1_library_upgrades_to_v2_keeping_anchors_and_flags() {
        let dir = Scratch::new("v1-to-v2");
        let path = v1_library(&dir);
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(store.seed_fixture().unwrap(), 0, "no duplicate seed rows");
        let anchors = store.anchors().unwrap();
        assert_eq!(anchors.len(), 2);
        assert!(anchors[0].flagged && !anchors[1].flagged);
        assert_eq!(store.catalog_counts().unwrap().total, 0);
    }

    #[test]
    fn v7_library_upgrades_to_current_keeping_drawings_layers_and_placements() {
        let dir = Scratch::new("v7-to-v8");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..7] {
                conn.execute_batch(step).unwrap();
            }
            conn.execute_batch(
                "INSERT INTO source_root (id, label, path) VALUES (1, 'r', '/r');
                 INSERT INTO drawing (id, root_id, rel_path, format, size_bytes, content_hash,
                     stale, units, reader_version, feature_count, warnings, geometry, visible,
                     opacity, controls, registration, known_crs)
                 VALUES (3, 1, 'a.dxf', 'dxf', 10, 'h3', 1, '\"meters\"', 1, 0, '[]', x'00',
                         0, 0.25, '[1]', '{\"r\":1}', NULL),
                        (9, 1, 'b.dxf', 'dxf', 20, 'h9', 0, '\"feet\"', 1, 0, '[]', x'01',
                         1, 1, NULL, NULL, '{\"k\":2}');
                 INSERT INTO drawing_layer (drawing_id, name, visible)
                 VALUES (3, 'ROAD', 0), (3, 'TREE', 1), (9, 'ROAD', 1);
                 PRAGMA user_version = 7;",
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let unchanged: i64 = store.conn().query_row(
            "SELECT count(*) FROM drawing WHERE unit_override IS NULL AND effective_units = units",
            [], |r| r.get(0)).unwrap();
        assert_eq!(unchanged, 2);
        type Row = (
            i64,
            String,
            String,
            bool,
            f64,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let rows: Vec<Row> = store
            .conn()
            .prepare(
                "SELECT id, rel_path, format, stale, opacity, registration, known_crs, crs_hint
                 FROM drawing ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            })
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (
                    3,
                    "a.dxf".into(),
                    "dxf".into(),
                    true,
                    0.25,
                    Some("{\"r\":1}".into()),
                    None,
                    None
                ),
                (
                    9,
                    "b.dxf".into(),
                    "dxf".into(),
                    false,
                    1.0,
                    None,
                    Some("{\"k\":2}".into()),
                    None
                ),
            ]
        );
        let layers: Vec<(i64, String, bool)> = store
            .conn()
            .prepare(
                "SELECT drawing_id, name, visible FROM drawing_layer ORDER BY drawing_id, name",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(
            layers,
            [
                (3, "ROAD".into(), false),
                (3, "TREE".into(), true),
                (9, "ROAD".into(), true)
            ]
        );
        let c = store.conn();
        let none: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_temp_master WHERE name = 'drawing_layer_keep'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(none, 0, "the set-aside copy is gone");
        // LandXML is now a format, other values are still refused, and layers still follow
        // their drawing.
        c.execute(
            "INSERT INTO drawing (root_id, rel_path, format, size_bytes, content_hash, units,
                 reader_version, feature_count, warnings, geometry, crs_hint)
             VALUES (1, 'c.xml', 'landxml', 1, 'h', '\"meters\"', 1, 0, '[]', x'00', '{}')",
            [],
        )
        .unwrap();
        assert!(c
            .execute(
                "INSERT INTO drawing (root_id, rel_path, format, size_bytes, content_hash, units,
                     reader_version, feature_count, warnings, geometry)
                 VALUES (1, 'd.dwg', 'dwg', 1, 'h', '\"meters\"', 1, 0, '[]', x'00')",
                [],
            )
            .is_err());
        assert!(c
            .execute(
                "INSERT INTO drawing_layer (drawing_id, name, visible) VALUES (999, 'X', 1)",
                []
            )
            .is_err());
        c.execute("DELETE FROM drawing WHERE id = 3", []).unwrap();
        let left: i64 = c
            .query_row("SELECT count(*) FROM drawing_layer", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn v2_library_upgrades_to_v3_keeping_photos() {
        let dir = Scratch::new("v2-to-v3");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            for step in &MIGRATIONS[..2] {
                conn.execute_batch(step).unwrap();
            }
            conn.execute_batch(
                "INSERT INTO source_root (label, path) VALUES ('r', '/r');
                 INSERT INTO photo (root_id, rel_path, size_bytes, content_hash, gps_state, flagged)
                 VALUES (1, 'a.jpg', 1, 'h', 'absent', 1);
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let (flagged, stamp): (bool, Option<i64>) = store
            .conn()
            .query_row("SELECT flagged, file_stamp FROM photo", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((flagged, stamp), (true, None));
    }

    #[test]
    fn fixture_count_accepts_only_a_sane_whole_number() {
        assert_eq!(fixture_count(None), FIXTURE_COUNT);
        assert_eq!(fixture_count(Some("10000")), 10_000);
        assert_eq!(fixture_count(Some(" 250 ")), 250);
        for bad in ["0", "20001", "-5", "1e4", "many", ""] {
            assert_eq!(fixture_count(Some(bad)), FIXTURE_COUNT, "{bad}");
        }
        let dir = Scratch::new("fixture-n");
        let mut store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        assert_eq!(store.seed_fixture_n(25).unwrap(), 25);
        assert_eq!(store.anchors().unwrap().len(), 25);
    }

    #[test]
    fn online_maps_is_on_by_default_and_a_choice_is_remembered() {
        let dir = Scratch::new("online-maps");
        let path = dir.path().join("library.sqlite3");
        {
            let store = Store::open(&path).unwrap();
            assert!(store.online_maps().unwrap());
            store.set_online_scope(Scope::Off).unwrap();
            assert!(!store.online_maps().unwrap());
            store.set_online_scope(Scope::All).unwrap();
            assert!(store.online_maps().unwrap());
            assert_eq!(store.online_scope().unwrap(), Scope::All);
        }
        let store = Store::open(&path).unwrap();
        assert!(store.online_maps().unwrap());
        store.set_online_scope(Scope::Off).unwrap();
        assert!(!store.online_maps().unwrap());
        assert!(store
            .conn()
            .execute("INSERT INTO setting (key, value) VALUES ('other', 'x')", [])
            .is_err());
    }

    /// Libraries opted in before the aerial and satellite services existed agreed to OpenStreetMap
    /// alone. That agreement survives the upgrade and a restart, and covers nothing else.
    #[test]
    fn consent_from_before_the_imagery_services_stays_street_only() {
        let dir = Scratch::new("online-legacy");
        let path = dir.path().join("library.sqlite3");
        {
            // A library from the version that added the setting (v4), opted in then.
            let conn = Connection::open(&path).unwrap();
            for step in &MIGRATIONS[..4] {
                conn.execute_batch(step).unwrap();
            }
            conn.execute(
                "INSERT INTO setting (key, value) VALUES ('online_maps', 'on')",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 4).unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(store.online_scope().unwrap(), Scope::Street);
        assert!(store.online_maps().unwrap());
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.online_scope().unwrap(),
            Scope::Street,
            "after a restart"
        );
        assert!(Scope::Street.permits(crate::tiles::Source::Osm));
        assert!(!Scope::Street.permits(crate::tiles::Source::UsgsImagery));
        assert!(!Scope::Street.permits(crate::tiles::Source::Eox2016));

        // A library where maps were turned off stays off, and a new one starts with them on.
        store.set_online_scope(Scope::Off).unwrap();
        assert_eq!(store.online_scope().unwrap(), Scope::Off);
        let fresh = Scratch::new("online-new");
        let new = Store::open(&fresh.path().join("library.sqlite3")).unwrap();
        assert_eq!(new.online_scope().unwrap(), Scope::All);

        // Agreeing now covers every service and is what a later start reads.
        store.set_online_scope(Scope::All).unwrap();
        drop(store);
        assert_eq!(
            Store::open(&path).unwrap().online_scope().unwrap(),
            Scope::All
        );

        // An unknown stored value is off, never a guess.
        let conn = Connection::open(&path).unwrap();
        conn.execute("UPDATE setting SET value = 'yes'", [])
            .unwrap();
        drop(conn);
        assert_eq!(
            Store::open(&path).unwrap().online_scope().unwrap(),
            Scope::Off
        );
    }

    #[test]
    fn failed_step_leaves_the_previous_version_intact() {
        let dir = Scratch::new("v2-fails");
        let path = v1_library(&dir);
        // A table the v2 step must create already exists, so that step fails part-way.
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE photo (x INTEGER);")
            .unwrap();
        assert!(Store::open(&path).is_err());
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'source_root'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0, "the partial v2 step was rolled back");
        let anchors: i64 = conn
            .query_row("SELECT count(*) FROM anchor", [], |r| r.get(0))
            .unwrap();
        assert_eq!(anchors, 2);
    }

    #[test]
    fn location_columns_match_the_gps_state() {
        let dir = Scratch::new("db-gps");
        let store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        let conn = store.conn();
        conn.execute(
            "INSERT INTO source_root (label, path) VALUES ('r', '/r')",
            [],
        )
        .unwrap();
        let insert = |rel: &str, state: &str, lat: Option<f64>, lon: Option<f64>| {
            conn.execute(
                "INSERT INTO photo (root_id, rel_path, size_bytes, content_hash, gps_state, lat, lon)
                 VALUES (1, ?1, 1, 'h', ?2, ?3, ?4)",
                params![rel, state, lat, lon],
            )
        };
        assert!(insert("zero.jpg", "located", Some(0.0), Some(0.0)).is_ok());
        assert!(insert("none.jpg", "absent", None, None).is_ok());
        for (rel, state, lat, lon) in [
            ("a.jpg", "located", Some(1.0), None),
            ("b.jpg", "located", None, Some(1.0)),
            ("c.jpg", "absent", Some(1.0), None),
            ("d.jpg", "invalid", None, Some(1.0)),
            ("e.jpg", "invalid", Some(1.0), Some(1.0)),
            ("f.jpg", "located", Some(91.0), Some(0.0)),
            ("g.jpg", "located", Some(f64::NAN), Some(0.0)),
        ] {
            assert!(insert(rel, state, lat, lon).is_err(), "{rel} {state}");
        }
        assert!(insert("C:x.jpg", "absent", None, None).is_err());
    }

    #[test]
    fn newer_schema_is_refused() {
        let dir = Scratch::new("newer");
        let path = dir.path().join("library.sqlite3");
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

#[cfg(test)]
mod store_error_text {
    use super::StoreError;

    #[test]
    fn invalid_value_reads_as_plain_wording() {
        let text = StoreError::InvalidValue("opacity must be between 0 and 1").to_string();
        assert_eq!(text, "opacity must be between 0 and 1");
    }
}
