//! Library storage for read-only CAD drawings: where the original is, what was read from it, and
//! how the person wants it shown. The original file is never written; removing a drawing here
//! removes only its library rows.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::cad::crs::{self, Confirmation, KnownPlacement};
use crate::cad::register::{self, Control, Registration};
use crate::cad::{codec, Drawing, Feature, Units, Warning};
use crate::catalog::check_rel_path;
use crate::db::{Result, Store, StoreError};

/// Which reader produced a stored drawing. Each has its own reader version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingFormat {
    Dxf,
    LandXml,
}

impl DrawingFormat {
    fn as_str(self) -> &'static str {
        match self {
            DrawingFormat::Dxf => "dxf",
            DrawingFormat::LandXml => "landxml",
        }
    }

    fn reader_version(self) -> i64 {
        match self {
            DrawingFormat::Dxf => crate::cad::dxf::READER_VERSION,
            DrawingFormat::LandXml => crate::cad::landxml::READER_VERSION,
        }
    }
}

/// The coordinate system a file says it uses. Only a hint for the person: it never places the
/// drawing, and it is kept apart from a confirmed `known_crs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CrsHint {
    pub name: Option<String>,
    pub epsg: Option<u32>,
}

impl From<&crate::cad::landxml::CrsHint> for CrsHint {
    fn from(h: &crate::cad::landxml::CrsHint) -> Self {
        CrsHint {
            name: h.name.clone(),
            epsg: h.epsg,
        }
    }
}

pub struct NewDrawing<'a> {
    pub root_id: i64,
    pub rel_path: &'a str,
    pub size_bytes: u64,
    pub content_hash: &'a str,
    pub format: DrawingFormat,
    pub drawing: &'a Drawing,
    pub crs_hint: Option<&'a CrsHint>,
}

/// A stored drawing's file identity, for checking it again at a new location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawingFile {
    pub id: i64,
    pub rel_path: String,
    pub size_bytes: i64,
    pub content_hash: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    pub id: i64,
    /// False when the same file was already in the library and was refreshed in place.
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayerState {
    pub name: String,
    pub visible: bool,
}

/// A drawing placed by a known coordinate system, with what the person should still be told.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownCrsInfo {
    #[serde(flatten)]
    pub placement: KnownPlacement,
    pub name: String,
    /// Set when the system's datum differs from WGS 84 and no datum-grid shift is applied.
    pub datum_note: Option<&'static str>,
    /// Always false: datum-grid shifts are not available, so the placement can be off by metres.
    pub datum_shift_applied: bool,
}

/// Everything about a drawing except its geometry, which is fetched on its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingInfo {
    pub id: i64,
    pub root_id: i64,
    pub rel_path: String,
    pub size_bytes: i64,
    pub file_present: bool,
    /// The last reload failed; the geometry shown is from the last good read.
    pub stale: bool,
    pub units: Units,
    pub can_override_units: bool,
    pub feature_count: i64,
    pub bounds: Option<[f64; 4]>,
    pub warnings: Vec<Warning>,
    pub visible: bool,
    pub opacity: f64,
    pub layers: Vec<LayerState>,
    /// Control points the person gave; empty until registered.
    pub controls: Vec<Control>,
    /// `None` means unregistered: the drawing is listed but never placed on the map.
    pub registration: Option<Registration>,
    /// Set when the drawing is placed by a known coordinate system instead. Never both.
    pub known_crs: Option<KnownCrsInfo>,
    /// What the file itself says about its coordinate system, if anything. Not a placement.
    pub crs_hint: Option<CrsHint>,
    /// Identifies the exact file content and reader that produced the stored geometry. It changes
    /// whenever the geometry could have, even if the file size and feature count did not.
    pub revision: String,
    /// Identifies what the map shows for this drawing: its revision, its placement, whether it is
    /// shown, and which layers are. Opacity is left out. Any change to the rest changes this.
    pub display: String,
}

/// The `display` key: a SHA-256 over the revision, the stored placement, the drawing's visibility
/// and each layer's name and visibility, each part prefixed by its length so no two different
/// states can produce the same input.
fn display_key(
    revision: &str,
    registration: Option<&str>,
    known_crs: Option<&str>,
    visible: bool,
    layers: &[LayerState],
) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut part = |bytes: &[u8]| {
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    };
    part(revision.as_bytes());
    for placement in [registration, known_crs] {
        match placement {
            Some(text) => {
                part(b"1");
                part(text.as_bytes());
            }
            None => part(b"0"),
        }
    }
    part(if visible { b"1" } else { b"0" });
    for layer in layers {
        part(layer.name.as_bytes());
        part(if layer.visible { b"1" } else { b"0" });
    }
    h.finalize()
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use std::fmt::Write;
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn to_json<T: Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|_| StoreError::InvalidValue("unserializable drawing data"))
}

/// Most features and points `drawing_map_geometry` returns.
pub const MAP_MAX_FEATURES: usize = 250_000;
pub const MAP_MAX_POINTS: usize = 1_500_000;

/// Largest stored geometry read for the map: room for the feature and point caps plus layer names.
const MAP_MAX_BLOB_BYTES: i64 = 32 * 1024 * 1024;
/// Layer-name bytes the map copies for its features (one copy per feature). Ordinary drawings
/// need well under a tenth of this; it is about 250,000 features on 255-byte names.
const MAP_MAX_LAYER_BYTES: u64 = 64 * 1024 * 1024;

fn long_layer_names() -> StoreError {
    StoreError::InvalidValue(
        "this drawing's layer names are too long to show on the map; shorten them in the file and import it again",
    )
}

fn too_detailed() -> StoreError {
    StoreError::InvalidValue(
        "this drawing has too much detail to show on the map (limit 250,000 lines and 1,500,000 points); remove unneeded layers from the file and import it again",
    )
}

/// The data a coordinate-system suggestion is ranked from.
pub struct SuggestionInput {
    units: Units,
    bounds: Option<[f64; 4]>,
    photos: Vec<crate::cad::Pt>,
    partial: bool,
}

impl SuggestionInput {
    pub fn rank(&self) -> crate::cad::suggest::Suggestions {
        crate::cad::suggest::suggest(&self.photos, self.partial, self.bounds, self.units)
    }
}

impl Store {
    /// Adds a drawing, or refreshes the one already stored for this file. A refresh keeps the
    /// person's drawing and layer settings, clears the stale flag and marks the file present.
    pub fn add_drawing(&mut self, new: &NewDrawing) -> Result<Added> {
        check_rel_path(new.rel_path)?;
        let size = i64::try_from(new.size_bytes)
            .map_err(|_| StoreError::InvalidPath(new.rel_path.to_string()))?;
        let d = new.drawing;
        let geometry = codec::encode(&d.features);
        let units = to_json(&d.units)?;
        let warnings = to_json(&d.warnings)?;
        let bounds = d.bounds.as_ref().map(to_json).transpose()?;
        let hint = new.crs_hint.map(to_json).transpose()?;
        let tx = self.conn_mut().transaction()?;
        let prior: Option<i64> = tx
            .query_row(
                "SELECT id FROM drawing WHERE root_id = ?1 AND rel_path = ?2",
                params![new.root_id, new.rel_path],
                |r| r.get(0),
            )
            .optional()?;
        tx.execute(
            "INSERT INTO drawing (root_id, rel_path, format, size_bytes, content_hash, units,
                 reader_version, feature_count, bounds, warnings, geometry, crs_hint)
             VALUES (?1, ?2, ?11, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?12)
             ON CONFLICT (root_id, rel_path) DO UPDATE SET
                 format = excluded.format, crs_hint = excluded.crs_hint,
                 size_bytes = excluded.size_bytes, content_hash = excluded.content_hash,
                 file_state = 'present', stale = 0, units = excluded.units,
                 unit_override = CASE WHEN excluded.format = 'dxf' AND drawing.units = excluded.units
                                      THEN drawing.unit_override END,
                 reader_version = excluded.reader_version,
                 feature_count = excluded.feature_count, bounds = excluded.bounds,
                 warnings = excluded.warnings, geometry = excluded.geometry,
                 -- A placement was confirmed against one geometry. If the file changed, or a newer
                 -- reader produced different geometry or units from the same file, the controls
                 -- stay as a proposal and the placement must be confirmed again. A reader change
                 -- that leaves the geometry identical keeps it.
                 registration = CASE WHEN drawing.content_hash = excluded.content_hash
                                        AND drawing.geometry = excluded.geometry
                                        AND drawing.units = excluded.units
                                     THEN drawing.registration ELSE NULL END,
                 known_crs = CASE WHEN drawing.content_hash = excluded.content_hash
                                     AND drawing.geometry = excluded.geometry
                                     AND drawing.units = excluded.units
                                  THEN drawing.known_crs ELSE NULL END",
            params![
                new.root_id,
                new.rel_path,
                size,
                new.content_hash,
                units,
                new.format.reader_version(),
                d.features.len() as i64,
                bounds,
                warnings,
                geometry,
                new.format.as_str(),
                hint
            ],
        )?;
        let id: i64 = tx.query_row(
            "SELECT id FROM drawing WHERE root_id = ?1 AND rel_path = ?2",
            params![new.root_id, new.rel_path],
            |r| r.get(0),
        )?;
        {
            let mut keep = tx.prepare(
                "INSERT OR IGNORE INTO drawing_layer (drawing_id, name, visible) VALUES (?1, ?2, ?3)",
            )?;
            for l in &d.layers {
                keep.execute(params![id, l.name, l.visible])?;
            }
        }
        // Drop layers the new read no longer has; SQLite has no "NOT IN (list)" for a bound list.
        let known: std::collections::HashSet<&str> =
            d.layers.iter().map(|l| l.name.as_str()).collect();
        let stored: Vec<String> = {
            let mut q = tx.prepare("SELECT name FROM drawing_layer WHERE drawing_id = ?1")?;
            let rows = q.query_map([id], |r| r.get(0))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        for name in stored.iter().filter(|n| !known.contains(n.as_str())) {
            tx.execute(
                "DELETE FROM drawing_layer WHERE drawing_id = ?1 AND name = ?2",
                params![id, name],
            )?;
        }
        tx.commit()?;
        Ok(Added {
            id,
            created: prior.is_none(),
        })
    }

    /// The drawing stored for this file, if any. `root_path` is the folder's stored path.
    pub fn drawing_id_at(&self, root_path: &str, rel_path: &str) -> Result<Option<i64>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT d.id FROM drawing d JOIN source_root r ON r.id = d.root_id
                 WHERE r.path = ?1 AND d.rel_path = ?2",
                params![root_path, rel_path],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// What a relocation check needs to verify each drawing of one source folder.
    pub fn drawing_files(&self, root_id: i64) -> Result<Vec<DrawingFile>> {
        let mut q = self.conn().prepare(
            "SELECT id, rel_path, size_bytes, content_hash FROM drawing WHERE root_id = ?1 ORDER BY id",
        )?;
        let rows = q.query_map([root_id], |r| {
            Ok(DrawingFile {
                id: r.get(0)?,
                rel_path: r.get(1)?,
                size_bytes: r.get(2)?,
                content_hash: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn drawings(&self) -> Result<Vec<DrawingInfo>> {
        let mut layers: std::collections::HashMap<i64, Vec<LayerState>> = Default::default();
        {
            let mut q = self.conn().prepare(
                "SELECT drawing_id, name, visible FROM drawing_layer ORDER BY drawing_id, name",
            )?;
            let rows = q.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    LayerState {
                        name: r.get(1)?,
                        visible: r.get(2)?,
                    },
                ))
            })?;
            for row in rows {
                let (id, layer) = row?;
                layers.entry(id).or_default().push(layer);
            }
        }
        let mut q = self.conn().prepare(
            "SELECT id, root_id, rel_path, size_bytes, file_state, stale, effective_units, feature_count,
                    bounds, warnings, visible, opacity, controls, registration,
                    known_crs, drawing_revision, crs_hint, format = 'dxf' AND (unit_override IS NOT NULL OR units = ?1)
             FROM drawing ORDER BY id",
        )?;
        let rows = q.query_map([to_json(&Units::Unitless)?], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, bool>(10)?,
                r.get::<_, f64>(11)?,
                r.get::<_, Option<String>>(12)?,
                r.get::<_, Option<String>>(13)?,
                r.get::<_, Option<String>>(14)?,
                r.get::<_, String>(15)?,
                r.get::<_, Option<String>>(16)?,
                r.get::<_, bool>(17)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                id,
                root_id,
                rel_path,
                size_bytes,
                state,
                stale,
                units,
                count,
                bounds,
                warnings,
                visible,
                opacity,
                controls,
                registration,
                known_crs,
                revision,
                crs_hint,
                can_override_units,
            ) = row?;
            let bad = |_| StoreError::InvalidValue("stored drawing data is unreadable");
            let layers = layers.remove(&id).unwrap_or_default();
            let display = display_key(
                &revision,
                registration.as_deref(),
                known_crs.as_deref(),
                visible,
                &layers,
            );
            out.push(DrawingInfo {
                id,
                root_id,
                rel_path,
                size_bytes,
                file_present: state == "present",
                stale,
                units: serde_json::from_str(&units).map_err(bad)?,
                can_override_units,
                feature_count: count,
                bounds: bounds
                    .map(|b| serde_json::from_str(&b))
                    .transpose()
                    .map_err(bad)?,
                warnings: serde_json::from_str(&warnings).map_err(bad)?,
                visible,
                opacity,
                layers,
                controls: controls
                    .map(|c| serde_json::from_str(&c))
                    .transpose()
                    .map_err(bad)?
                    .unwrap_or_default(),
                registration: registration
                    .map(|r| serde_json::from_str(&r))
                    .transpose()
                    .map_err(bad)?,
                known_crs: known_crs
                    .map(|k| {
                        let placement: KnownPlacement = serde_json::from_str(&k).map_err(bad)?;
                        let def = crs::lookup(&placement.code).ok_or(StoreError::InvalidValue(
                            "stored drawing data is unreadable",
                        ))?;
                        Ok::<_, StoreError>(KnownCrsInfo {
                            name: def.name,
                            datum_note: def.datum_note,
                            datum_shift_applied: false,
                            placement,
                        })
                    })
                    .transpose()?,
                crs_hint: crs_hint
                    .map(|h| serde_json::from_str(&h))
                    .transpose()
                    .map_err(bad)?,
                revision,
                display,
            });
        }
        Ok(out)
    }

    /// Checks every stored drawing the way the app will read it: its JSON columns and placement
    /// parse, and its geometry blob passes the decoder's own checks with the feature count the row
    /// claims. The blob is walked, never decoded: decoding copies a layer name per feature, so a
    /// compact backup could demand far more memory than its size. Memory use here does not depend
    /// on what the blobs claim, and no size limit is applied, so a legitimate large drawing passes.
    pub fn check_drawings(&self) -> Result<()> {
        self.drawings()?;
        let bad = || StoreError::InvalidValue("stored drawing geometry is unreadable");
        let mut q = self
            .conn()
            .prepare("SELECT feature_count, geometry FROM drawing")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let claimed: i64 = r.get(0)?;
            let blob = r.get_ref(1)?.as_blob().map_err(|_| bad())?;
            let (features, _) = codec::count(blob).ok_or_else(bad)?;
            if features as i64 != claimed {
                return Err(bad());
            }
        }
        Ok(())
    }

    /// The stored geometry, or `None` for an unknown id. A blob that fails to decode is an error,
    /// not an empty drawing.
    pub fn drawing_geometry(&self, id: i64) -> Result<Option<Vec<Feature>>> {
        let blob: Option<Vec<u8>> = self
            .conn()
            .query_row("SELECT geometry FROM drawing WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        match blob {
            None => Ok(None),
            Some(b) => codec::decode(&b)
                .map(|g| Some(g.features))
                .ok_or(StoreError::InvalidValue(
                    "stored drawing geometry is unreadable",
                )),
        }
    }

    /// Fits the drawing to the map from `controls` and stores both. Returns the fit so the caller
    /// can show its residuals. Nothing is stored when the controls cannot be fitted.
    ///
    /// `expected_revision` is the revision the person was shown when they placed it. If the file
    /// was reloaded with different content since, nothing is stored: the controls were checked
    /// against a drawing that is no longer the one stored. The check and the write are one
    /// statement, so a reload cannot slip between them.
    pub fn set_drawing_registration(
        &self,
        id: i64,
        controls: &[Control],
        expected_revision: &str,
    ) -> Result<Registration> {
        let fit = register::solve(controls).map_err(|e| StoreError::InvalidValue(e.message()))?;
        let rows = self.conn().execute(
            "UPDATE drawing SET controls = ?2, registration = ?3, known_crs = NULL
             WHERE id = ?1 AND drawing_revision = ?4",
            params![id, to_json(&controls)?, to_json(&fit)?, expected_revision],
        )?;
        if rows == 0 {
            let exists: bool = self.conn().query_row(
                "SELECT EXISTS (SELECT 1 FROM drawing WHERE id = ?1)",
                [id],
                |r| r.get(0),
            )?;
            return Err(if exists {
                StoreError::InvalidValue(
                    "The drawing file changed while you were placing it. Check the control points against the reloaded drawing and try again.",
                )
            } else {
                StoreError::UnknownId(id)
            });
        }
        Ok(fit)
    }

    pub fn set_drawing_unit(&self, id: i64, unit: Units, expected_revision: &str) -> Result<()> {
        let choice = match unit {
            Units::Unitless => None,
            Units::Meters | Units::Feet | Units::UsSurveyFeet => Some(to_json(&unit)?),
            _ => return Err(StoreError::InvalidValue("Unsupported drawing unit.")),
        };
        // Keep the controls as a proposal, just as for changed geometry.
        let rows = self.conn().execute(
            "UPDATE drawing SET unit_override = ?2,
                registration = CASE WHEN unit_override IS ?2 THEN registration END,
                known_crs = CASE WHEN unit_override IS ?2 THEN known_crs END
             WHERE id = ?1 AND format = 'dxf' AND units = ?3 AND drawing_revision = ?4",
            params![id, choice, to_json(&Units::Unitless)?, expected_revision],
        )?;
        if rows == 0 {
            return Err(StoreError::InvalidValue(
                "Check the current drawing. Only a DXF without declared units can be changed.",
            ));
        }
        Ok(())
    }

    /// Places the drawing with a catalog coordinate system, after checking the choice against the
    /// region or places the person gave. Replaces any control-point placement. The revision check
    /// works as in `set_drawing_registration`.
    pub fn set_drawing_known_crs(
        &self,
        id: i64,
        code: &str,
        confirmation: Confirmation,
        expected_revision: &str,
    ) -> Result<KnownPlacement> {
        let row: Option<(String, Option<String>)> = self
            .conn()
            .query_row(
                "SELECT effective_units, bounds FROM drawing WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (units, bounds) = row.ok_or(StoreError::UnknownId(id))?;
        let bad = |_| StoreError::InvalidValue("stored drawing data is unreadable");
        let units: Units = serde_json::from_str(&units).map_err(bad)?;
        let bounds: Option<[f64; 4]> = bounds
            .map(|b| serde_json::from_str(&b))
            .transpose()
            .map_err(bad)?;
        let placement = crs::confirm(code, units, bounds, confirmation)
            .map_err(|e| StoreError::InvalidValue(e.message()))?;
        let rows = self.conn().execute(
            "UPDATE drawing SET known_crs = ?2, registration = NULL, controls = NULL
             WHERE id = ?1 AND drawing_revision = ?3",
            params![id, to_json(&placement)?, expected_revision],
        )?;
        if rows == 0 {
            return Err(StoreError::InvalidValue(
                "The drawing file changed while you were placing it. Check the placement against the reloaded drawing and try again.",
            ));
        }
        Ok(placement)
    }

    /// What a suggestion needs, read in one short hold of the library: the drawing's unit and
    /// bounds, and the located-photo cells. Ranking happens afterwards, outside the lock.
    pub fn suggestion_input(&self, id: i64) -> Result<SuggestionInput> {
        let (units, bounds): (String, Option<String>) = self
            .conn()
            .query_row(
                "SELECT effective_units, bounds FROM drawing WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(StoreError::UnknownId(id))?;
        let bad = |_| StoreError::InvalidValue("stored drawing data is unreadable");
        let units: Units = serde_json::from_str(&units).map_err(bad)?;
        let bounds: Option<[f64; 4]> = bounds
            .map(|b| serde_json::from_str(&b))
            .transpose()
            .map_err(bad)?;
        let (photos, partial) = self.located_cells(crate::cad::suggest::MAX_PHOTO_CELLS)?;
        Ok(SuggestionInput {
            units,
            bounds,
            photos,
            partial,
        })
    }

    /// Catalog systems that would put the drawing near the library's located photos, best first.
    pub fn suggest_drawing_crs(&self, id: i64) -> Result<crate::cad::suggest::Suggestions> {
        Ok(self.suggestion_input(id)?.rank())
    }

    /// Takes the drawing off the map again; its controls are forgotten.
    pub fn clear_drawing_registration(&self, id: i64) -> Result<()> {
        self.changed(
            self.conn().execute(
                "UPDATE drawing SET controls = NULL, registration = NULL, known_crs = NULL
                 WHERE id = ?1",
                [id],
            )?,
            id,
        )
    }

    /// The geometry as `[longitude, latitude]` points, or `None` for an unknown id. A drawing
    /// that has not been registered is an error: it must never be drawn from guessed coordinates.
    pub fn drawing_map_geometry(&self, id: i64) -> Result<Option<Vec<Feature>>> {
        type MapRow = (Option<String>, Option<String>, String, i64, i64);
        let row: Option<MapRow> = self
            .conn()
            .query_row(
                "SELECT registration, known_crs, effective_units, feature_count, length(geometry)
                 FROM drawing WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((reg, known, units, feature_count, blob_len)) = row else {
            return Ok(None);
        };
        // Refuse from the stored counts before the blob is read, so an oversized drawing is never
        // loaded just to be turned away.
        if feature_count > MAP_MAX_FEATURES as i64 || blob_len > MAP_MAX_BLOB_BYTES {
            return Err(too_detailed());
        }
        let unreadable = || StoreError::InvalidValue("stored drawing data is unreadable");
        enum Placed {
            Fit(Registration),
            Known(crs::CrsDef, Units),
        }
        let placed = match (reg, known) {
            (_, Some(k)) => {
                let k: KnownPlacement = serde_json::from_str(&k).map_err(|_| unreadable())?;
                let def = crs::lookup(&k.code).ok_or_else(unreadable)?;
                let units: Units = serde_json::from_str(&units).map_err(|_| unreadable())?;
                Placed::Known(def, units)
            }
            (Some(r), None) => Placed::Fit(serde_json::from_str(&r).map_err(|_| unreadable())?),
            (None, None) => {
                return Err(StoreError::InvalidValue(
                    "the drawing is not placed on the map yet",
                ))
            }
        };
        let blob: Vec<u8> =
            self.conn()
                .query_row("SELECT geometry FROM drawing WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
        // Counted from the bytes, without allocating, before anything is decoded or copied. A
        // part-drawn plan would mislead, so a bigger one is refused rather than clipped.
        let c = codec::counts(&blob).ok_or(StoreError::InvalidValue(
            "stored drawing geometry is unreadable",
        ))?;
        if c.features > MAP_MAX_FEATURES || c.points > MAP_MAX_POINTS {
            return Err(too_detailed());
        }
        if c.layer_bytes > MAP_MAX_LAYER_BYTES {
            return Err(long_layer_names());
        }
        let features = codec::decode(&blob)
            .ok_or(StoreError::InvalidValue(
                "stored drawing geometry is unreadable",
            ))?
            .features;
        drop(blob);
        let out = match placed {
            Placed::Fit(reg) => features
                .into_iter()
                .map(|f| {
                    reg.to_lonlat_all(&f.points)
                        .map(|points| Feature { points, ..f })
                        .map_err(|e| StoreError::InvalidValue(e.message()))
                })
                .collect::<Result<Vec<_>>>()?,
            Placed::Known(def, units) => crs::project_features(&def, units, features)
                .map_err(|e| StoreError::InvalidValue(e.message()))?,
        };
        Ok(Some(out))
    }

    pub fn set_drawing_visible(&self, id: i64, visible: bool) -> Result<()> {
        self.changed(
            self.conn().execute(
                "UPDATE drawing SET visible = ?2 WHERE id = ?1",
                params![id, visible],
            )?,
            id,
        )
    }

    pub fn set_drawing_opacity(&self, id: i64, opacity: f64) -> Result<()> {
        if !(0.0..=1.0).contains(&opacity) {
            return Err(StoreError::InvalidValue("opacity must be between 0 and 1"));
        }
        self.changed(
            self.conn().execute(
                "UPDATE drawing SET opacity = ?2 WHERE id = ?1",
                params![id, opacity],
            )?,
            id,
        )
    }

    pub fn set_drawing_layer_visible(&self, id: i64, layer: &str, visible: bool) -> Result<()> {
        self.changed(
            self.conn().execute(
                "UPDATE drawing_layer SET visible = ?3 WHERE drawing_id = ?1 AND name = ?2",
                params![id, layer, visible],
            )?,
            id,
        )
    }

    /// A reload failed: keep the last good geometry and flag it. Unknown ids are an error.
    pub fn mark_drawing_stale(&self, id: i64) -> Result<()> {
        self.changed(
            self.conn()
                .execute("UPDATE drawing SET stale = 1 WHERE id = ?1", [id])?,
            id,
        )
    }

    /// Removes the library's record of a drawing. The file itself is never touched.
    pub fn remove_drawing(&self, id: i64) -> Result<()> {
        self.changed(
            self.conn()
                .execute("DELETE FROM drawing WHERE id = ?1", [id])?,
            id,
        )
    }

    fn changed(&self, rows: usize, id: i64) -> Result<()> {
        if rows == 0 {
            return Err(StoreError::UnknownId(id));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::{Layer, WarningCode};
    use crate::test_support::Scratch;

    fn open(dir: &Scratch) -> Store {
        Store::open(&dir.path().join("library.sqlite3")).unwrap()
    }

    fn drawing(layers: &[(&str, bool)], x: f64) -> Drawing {
        Drawing {
            units: Units::UsSurveyFeet,
            layers: layers
                .iter()
                .map(|(n, v)| Layer {
                    name: n.to_string(),
                    visible: *v,
                })
                .collect(),
            features: vec![Feature {
                layer: "ROAD".into(),
                points: vec![[x, 0.0], [x + 10.0, 5.0]],
                closed: false,
                fill: crate::cad::Fill::None,
            }],
            warnings: vec![Warning {
                code: WarningCode::Unsupported,
                subject: "SPLINE".into(),
                count: 3,
            }],
            bounds: Some([x, 0.0, x + 10.0, 5.0]),
        }
    }

    fn add(store: &mut Store, root: i64, rel: &str, d: &Drawing) -> Added {
        add_h(store, root, rel, d, "abc")
    }

    fn rev(s: &Store, id: i64) -> String {
        s.drawings()
            .unwrap()
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
            .revision
    }

    #[test]
    fn a_placement_made_against_an_older_revision_is_refused() {
        let dir = Scratch::new("drw-reg-rev");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let d = drawing(&[("ROAD", true)], 0.0);
        let id = add_h(&mut s, root, "a.dxf", &d, "h1").id;
        let shown = rev(&s, id);
        // The file is reloaded with different content while the person is still typing.
        add_h(&mut s, root, "a.dxf", &d, "h2");
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: -73.9,
                lat: 40.7,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: -73.8882,
                lat: 40.7,
            },
        ];
        assert!(matches!(
            s.set_drawing_registration(id, &controls, &shown),
            Err(StoreError::InvalidValue(m)) if m.contains("changed")
        ));
        let info = &s.drawings().unwrap()[0];
        assert!(info.registration.is_none() && info.controls.is_empty());
        // The current revision is accepted.
        assert!(s
            .set_drawing_registration(id, &controls, &rev(&s, id))
            .is_ok());
    }

    #[test]
    fn suggestions_use_located_photos_and_never_place_the_drawing() {
        use crate::catalog::{Gps, NewPhoto};
        let dir = Scratch::new("drw-suggest");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/fabricated/site").unwrap();
        // Fabricated drawing in Florida East, US survey feet, near downtown Fort Lauderdale.
        let mut d = drawing(&[("ROAD", true)], 937100.0);
        d.bounds = Some([937100.0, 651000.0, 937200.0, 651200.0]);
        let id = add_h(&mut s, root, "a.dxf", &d, "h1").id;
        let none = s.suggest_drawing_crs(id).unwrap();
        assert!(none.items.is_empty() && none.note.unwrap().contains("No photo"));
        let photo = |rel: &str, gps| NewPhoto {
            rel_path: rel.into(),
            size_bytes: 1,
            content_hash: rel.into(),
            gps,
            captured: None,
            make: None,
            model: None,
            orientation: None,
            width: None,
            height: None,
            stamp: None,
        };
        s.import_batch(
            root,
            &[
                photo(
                    "a.jpg",
                    Gps::Located {
                        lat: 26.1224,
                        lon: -80.1437,
                    },
                ),
                photo("b.jpg", Gps::Absent),
            ],
        )
        .unwrap();
        let got = s.suggest_drawing_crs(id).unwrap();
        assert_eq!(got.items[0].plain, "Florida East, US survey feet");
        let info = &s.drawings().unwrap()[0];
        assert!(info.known_crs.is_none() && info.registration.is_none());
        assert!(matches!(
            s.suggest_drawing_crs(999),
            Err(StoreError::UnknownId(999))
        ));
    }

    #[test]
    fn photo_cells_are_distinct_bounded_and_say_when_cut_short() {
        use crate::catalog::{Gps, NewPhoto};
        let dir = Scratch::new("drw-cells");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/fabricated/site").unwrap();
        let photo = |rel: &str, lat: f64| NewPhoto {
            rel_path: rel.into(),
            size_bytes: 1,
            content_hash: rel.into(),
            gps: Gps::Located { lat, lon: -80.1437 },
            captured: None,
            make: None,
            model: None,
            orientation: None,
            width: None,
            height: None,
            stamp: None,
        };
        // Two photos in one 100 m cell, then two more cells.
        s.import_batch(
            root,
            &[
                photo("a.jpg", 26.1224),
                photo("b.jpg", 26.12241),
                photo("c.jpg", 26.2),
                photo("d.jpg", 26.3),
            ],
        )
        .unwrap();
        let (all, more) = s.located_cells(10).unwrap();
        assert_eq!((all.len(), more), (3, false));
        let (cut, more) = s.located_cells(2).unwrap();
        assert_eq!((cut.len(), more), (2, true));
        let (exact, more) = s.located_cells(3).unwrap();
        assert_eq!((exact.len(), more), (3, false));
    }

    fn add_h(store: &mut Store, root: i64, rel: &str, d: &Drawing, hash: &str) -> Added {
        add_f(store, root, rel, d, hash, DrawingFormat::Dxf, None)
    }

    fn add_f(
        store: &mut Store,
        root: i64,
        rel: &str,
        d: &Drawing,
        hash: &str,
        format: DrawingFormat,
        crs_hint: Option<&CrsHint>,
    ) -> Added {
        store
            .add_drawing(&NewDrawing {
                root_id: root,
                rel_path: rel,
                size_bytes: 123,
                content_hash: hash,
                format,
                drawing: d,
                crs_hint,
            })
            .unwrap()
    }

    fn format_and_reader(s: &Store, id: i64) -> (String, i64) {
        s.conn()
            .query_row(
                "SELECT format, reader_version FROM drawing WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    #[test]
    fn each_format_is_stored_with_its_own_reader_version() {
        let dir = Scratch::new("drw-formats");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let d = drawing(&[("ROAD", true)], 0.0);
        let a = add_f(&mut s, root, "a.dxf", &d, "h1", DrawingFormat::Dxf, None).id;
        let b = add_f(
            &mut s,
            root,
            "b.xml",
            &d,
            "h1",
            DrawingFormat::LandXml,
            None,
        )
        .id;
        assert_eq!(
            format_and_reader(&s, a),
            ("dxf".into(), crate::cad::dxf::READER_VERSION)
        );
        assert_eq!(
            format_and_reader(&s, b),
            ("landxml".into(), crate::cad::landxml::READER_VERSION)
        );
        let list = s.drawings().unwrap();
        assert!(list[0]
            .revision
            .ends_with(&format!(":{}", crate::cad::dxf::READER_VERSION)));
        assert!(list[1]
            .revision
            .ends_with(&format!(":{}", crate::cad::landxml::READER_VERSION)));
    }

    #[test]
    fn a_crs_hint_is_kept_apart_from_a_confirmed_placement_and_follows_the_file() {
        let dir = Scratch::new("drw-hint");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let d = utm_drawing();
        let hint = CrsHint {
            name: Some("Synthetic grid".into()),
            epsg: Some(32618),
        };
        let id = add_f(
            &mut s,
            root,
            "a.xml",
            &d,
            "h1",
            DrawingFormat::LandXml,
            Some(&hint),
        )
        .id;
        let info = &s.drawings().unwrap()[0];
        assert_eq!(info.crs_hint.as_ref(), Some(&hint));
        assert!(
            info.known_crs.is_none() && info.registration.is_none(),
            "a hint never places"
        );
        assert!(matches!(
            s.drawing_map_geometry(id),
            Err(StoreError::InvalidValue(_))
        ));

        // Confirming a system keeps the hint as it was; the two stay separate.
        s.set_drawing_known_crs(id, "EPSG:32618", ny_region(), &rev(&s, id))
            .unwrap();
        let info = &s.drawings().unwrap()[0];
        assert!(info.known_crs.is_some());
        assert_eq!(info.crs_hint.as_ref(), Some(&hint));

        // A re-read replaces the hint with whatever the file says now, even nothing.
        add_f(
            &mut s,
            root,
            "a.xml",
            &d,
            "h1",
            DrawingFormat::LandXml,
            None,
        );
        let info = &s.drawings().unwrap()[0];
        assert!(info.crs_hint.is_none());
        assert!(
            info.known_crs.is_some(),
            "same content keeps the confirmed placement"
        );

        // A stored hint that does not read back is an error, not a missing hint.
        s.conn()
            .execute("UPDATE drawing SET crs_hint = '{\"epsg\":\"x\"}'", [])
            .unwrap();
        assert!(s.drawings().is_err());
    }

    #[test]
    fn a_drawing_survives_a_restart_with_geometry_units_and_warnings() {
        let dir = Scratch::new("drw-restart");
        let root;
        {
            let mut s = open(&dir);
            root = s.add_root("Site", "/data/site").unwrap();
            let added = add(
                &mut s,
                root,
                "plans/a.dxf",
                &drawing(&[("ROAD", true), ("OLD", false)], 5.0),
            );
            assert!(added.created);
        }
        let s = open(&dir);
        let list = s.drawings().unwrap();
        assert_eq!(list.len(), 1);
        let d = &list[0];
        assert_eq!(
            (d.root_id, d.rel_path.as_str(), d.size_bytes),
            (root, "plans/a.dxf", 123)
        );
        assert_eq!(d.units, Units::UsSurveyFeet);
        assert_eq!(d.bounds, Some([5.0, 0.0, 15.0, 5.0]));
        assert_eq!(d.feature_count, 1);
        assert_eq!(d.warnings[0].subject, "SPLINE");
        assert!(d.file_present && !d.stale && d.visible && d.opacity == 1.0);
        let layers: Vec<(&str, bool)> = d
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.visible))
            .collect();
        assert_eq!(layers, [("OLD", false), ("ROAD", true)]);
        let g = s.drawing_geometry(d.id).unwrap().unwrap();
        assert_eq!(g[0].points, vec![[5.0, 0.0], [15.0, 5.0]]);
        assert!(s.drawing_geometry(999).unwrap().is_none());
    }

    #[test]
    fn a_refresh_keeps_settings_and_replaces_geometry_and_layers() {
        let dir = Scratch::new("drw-refresh");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let first = add(
            &mut s,
            root,
            "a.dxf",
            &drawing(&[("ROAD", true), ("OLD", true)], 0.0),
        );
        s.set_drawing_visible(first.id, false).unwrap();
        s.set_drawing_opacity(first.id, 0.4).unwrap();
        s.set_drawing_layer_visible(first.id, "ROAD", false)
            .unwrap();
        s.mark_drawing_stale(first.id).unwrap();

        let second = add(
            &mut s,
            root,
            "a.dxf",
            &drawing(&[("ROAD", true), ("NEW", true)], 100.0),
        );
        assert_eq!(
            second,
            Added {
                id: first.id,
                created: false
            }
        );
        let d = &s.drawings().unwrap()[0];
        assert!(!d.visible && d.opacity == 0.4 && !d.stale);
        let layers: Vec<(&str, bool)> = d
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.visible))
            .collect();
        // ROAD keeps the person's choice; OLD is gone; NEW arrives with the drawing's default.
        assert_eq!(layers, [("NEW", true), ("ROAD", false)]);
        assert_eq!(
            s.drawing_geometry(first.id).unwrap().unwrap()[0].points[0],
            [100.0, 0.0]
        );
        assert_eq!(s.drawings().unwrap().len(), 1);
    }

    #[test]
    fn invalid_input_is_refused() {
        let dir = Scratch::new("drw-invalid");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let d = drawing(&[("ROAD", true)], 0.0);
        for rel in ["", "/abs.dxf", "../x.dxf", "c:x.dxf", "a\\b.dxf"] {
            let r = s.add_drawing(&NewDrawing {
                root_id: root,
                rel_path: rel,
                size_bytes: 1,
                content_hash: "h",
                drawing: &d,
                format: DrawingFormat::Dxf,
                crs_hint: None,
            });
            assert!(matches!(r, Err(StoreError::InvalidPath(_))), "{rel:?}");
        }
        let r = s.add_drawing(&NewDrawing {
            root_id: 9999,
            rel_path: "a.dxf",
            size_bytes: 1,
            content_hash: "h",
            drawing: &d,
            format: DrawingFormat::Dxf,
            crs_hint: None,
        });
        assert!(matches!(r, Err(StoreError::Sql(_))), "unknown root");
        let id = add(&mut s, root, "a.dxf", &d).id;
        for bad in [-0.1, 1.1, f64::NAN] {
            assert!(matches!(
                s.set_drawing_opacity(id, bad),
                Err(StoreError::InvalidValue(_))
            ));
        }
        assert!(matches!(
            s.set_drawing_visible(77, true),
            Err(StoreError::UnknownId(77))
        ));
        assert!(matches!(
            s.set_drawing_layer_visible(id, "NOPE", true),
            Err(StoreError::UnknownId(_))
        ));
        assert!(matches!(
            s.remove_drawing(77),
            Err(StoreError::UnknownId(77))
        ));
    }

    #[test]
    fn removing_a_drawing_removes_its_layers_and_leaves_the_file_alone() {
        let dir = Scratch::new("drw-remove");
        let file = dir.path().join("a.dxf");
        std::fs::write(&file, b"keep me").unwrap();
        let mut s = open(&dir);
        let root = s.add_root("Site", dir.path().to_str().unwrap()).unwrap();
        let id = add(&mut s, root, "a.dxf", &drawing(&[("ROAD", true)], 0.0)).id;
        s.remove_drawing(id).unwrap();
        assert!(s.drawings().unwrap().is_empty());
        let layers: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM drawing_layer", [], |r| r.get(0))
            .unwrap();
        assert_eq!(layers, 0);
        assert_eq!(std::fs::read(&file).unwrap(), b"keep me");
    }

    #[test]
    fn a_damaged_geometry_blob_is_an_error_not_an_empty_drawing() {
        let dir = Scratch::new("drw-damaged");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let id = add(&mut s, root, "a.dxf", &drawing(&[("ROAD", true)], 0.0)).id;
        s.conn()
            .execute(
                "UPDATE drawing SET geometry = x'00010203' WHERE id = ?1",
                [id],
            )
            .unwrap();
        assert!(matches!(
            s.drawing_geometry(id),
            Err(StoreError::InvalidValue(_))
        ));
    }

    #[test]
    fn a_filled_area_and_its_hole_survive_storage_and_placement_in_order() {
        use crate::cad::Fill;
        let dir = Scratch::new("drw-fill");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let ring = |size: f64, fill: Fill| Feature {
            layer: "ROAD".into(),
            points: vec![[0.0, 0.0], [size, 0.0], [size, size], [0.0, size]],
            closed: true,
            fill,
        };
        let mut d = drawing(&[("ROAD", true)], 0.0);
        d.features = vec![ring(10.0, Fill::Outer), ring(2.0, Fill::Hole)];
        let id = add(&mut s, root, "a.dxf", &d).id;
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
        s.set_drawing_registration(id, &controls, &rev(&s, id))
            .unwrap();
        let g = s.drawing_map_geometry(id).unwrap().unwrap();
        let fills: Vec<(Fill, usize)> = g.iter().map(|f| (f.fill, f.points.len())).collect();
        assert_eq!(fills, [(Fill::Outer, 4), (Fill::Hole, 4)]);
        assert!(g.iter().all(|f| f.closed));
    }

    #[test]
    fn registration_is_stored_survives_restart_and_refresh_and_gates_map_geometry() {
        let dir = Scratch::new("drw-reg");
        let id;
        {
            let mut s = open(&dir);
            let root = s.add_root("Site", "/data/site").unwrap();
            id = add(&mut s, root, "a.dxf", &drawing(&[("ROAD", true)], 0.0)).id;
            assert!(s.drawings().unwrap()[0].registration.is_none());
            // Unregistered: never drawn from guessed coordinates.
            assert!(matches!(
                s.drawing_map_geometry(id),
                Err(StoreError::InvalidValue(_))
            ));
            assert!(s.drawing_map_geometry(99).unwrap().is_none());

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
            let fit = s
                .set_drawing_registration(id, &controls, &rev(&s, id))
                .unwrap();
            assert!(fit.max_m < 1e-4 && fit.redundant == 0);
            assert!(
                (fit.scale - 1.0).abs() < 0.01,
                "about 1 m per unit east-west: {}",
                fit.scale
            );
            // A refresh from the file keeps the placement.
            let again = add(&mut s, root, "a.dxf", &drawing(&[("ROAD", true)], 0.0));
            assert_eq!(again.id, id);
        }
        let s = open(&dir);
        let info = &s.drawings().unwrap()[0];
        assert_eq!(info.controls.len(), 2);
        assert!(info.registration.is_some());
        let g = s.drawing_map_geometry(id).unwrap().unwrap();
        // The feature starts at the first control and runs 10 units east and 5 north.
        assert!((g[0].points[0][0] + 73.9).abs() < 1e-6 && (g[0].points[0][1] - 40.7).abs() < 1e-6);
        assert!(g[0].points[1][0] > g[0].points[0][0] && g[0].points[1][1] > g[0].points[0][1]);

        s.clear_drawing_registration(id).unwrap();
        let info = &s.drawings().unwrap()[0];
        assert!(info.controls.is_empty() && info.registration.is_none());
        assert!(matches!(
            s.drawing_map_geometry(id),
            Err(StoreError::InvalidValue(_))
        ));
    }

    #[test]
    fn unit_override_survives_reload_and_invalidates_placements() {
        let dir = Scratch::new("drw-unit");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let mut d = utm_drawing();
        d.units = Units::Unitless;
        let id = add(&mut s, root, "a.dxf", &d).id;
        let initial = rev(&s, id);
        assert!(s.drawings().unwrap()[0].can_override_units);
        s.set_drawing_unit(id, Units::Meters, &initial).unwrap();
        assert!(s.set_drawing_unit(id, Units::Feet, &initial).is_err());
        let metric = rev(&s, id);
        s.set_drawing_known_crs(id, "EPSG:26918", ny_region(), &metric)
            .unwrap();
        add(&mut s, root, "a.dxf", &d);
        drop(s);
        let mut s = open(&dir);
        s.set_drawing_unit(id, Units::Meters, &metric).unwrap();
        assert!(s.drawing_map_geometry(id).unwrap().is_some());
        s.set_drawing_unit(id, Units::Feet, &metric).unwrap();
        assert!(s.drawings().unwrap()[0].known_crs.is_none());
        let controls = [
            Control {
                drawing: [0., 0.],
                lon: -73.9,
                lat: 40.7,
            },
            Control {
                drawing: [10., 0.],
                lon: -73.899,
                lat: 40.7,
            },
        ];
        assert!(s.set_drawing_registration(id, &controls, &metric).is_err());
        s.set_drawing_registration(id, &controls, &rev(&s, id))
            .unwrap();
        s.set_drawing_unit(id, Units::UsSurveyFeet, &rev(&s, id))
            .unwrap();
        let info = &s.drawings().unwrap()[0];
        assert!(info.registration.is_none());
        assert_eq!(info.units, Units::UsSurveyFeet);
        add(&mut s, root, "a.dxf", &utm_drawing());
        let info = &s.drawings().unwrap()[0];
        assert!(!info.can_override_units);
        assert_eq!(info.units, Units::Meters);
        assert!(s.set_drawing_unit(id, Units::Feet, &info.revision).is_err());
    }

    #[test]
    fn only_unitless_dxf_accepts_the_three_choices_and_reset() {
        let dir = Scratch::new("drw-unit-scope");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let mut d = utm_drawing();
        d.units = Units::Unitless;
        let xml = add_f(
            &mut s,
            root,
            "a.xml",
            &d,
            "xml",
            DrawingFormat::LandXml,
            None,
        )
        .id;
        assert!(s.set_drawing_unit(xml, Units::Feet, &rev(&s, xml)).is_err());
        let id = add(&mut s, root, "a.dxf", &d).id;
        assert!(s.set_drawing_unit(id, Units::Inches, &rev(&s, id)).is_err());
        s.set_drawing_unit(id, Units::Feet, &rev(&s, id)).unwrap();
        s.set_drawing_unit(id, Units::Unitless, &rev(&s, id))
            .unwrap();
        assert!(s
            .drawings()
            .unwrap()
            .iter()
            .all(|d| d.units == Units::Unitless));
    }

    fn utm_drawing() -> Drawing {
        let mut d = drawing(&[("ROAD", true)], 585_650.0);
        d.units = Units::Meters;
        d.features[0].points = vec![[585_650.0, 4_511_369.0], [585_750.0, 4_511_369.0]];
        d.bounds = Some([585_650.0, 4_511_369.0, 585_750.0, 4_511_369.0]);
        d
    }

    fn ny_region() -> Confirmation {
        Confirmation::Region {
            region: [-74.1, 40.6, -73.8, 40.9],
        }
    }

    #[test]
    fn a_v18_library_with_sets_and_areas_upgrades_and_can_link_drawings() {
        use crate::db::MIGRATIONS;
        let dir = Scratch::new("drw-v18");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", true).unwrap();
            for step in &MIGRATIONS[..18] {
                conn.execute_batch(step).unwrap();
            }
            conn.pragma_update(None, "user_version", 18).unwrap();
            conn.execute_batch(
                "INSERT INTO photo_group (id, kind, name, name_key) VALUES (1, 'project', 'P', 'p');
                 INSERT INTO print_set (id, name, name_key, project_id, view)
                     VALUES (5, 'Final', 'final', 1, NULL);
                 INSERT INTO print_area (set_id, position, name, name_key, west, south, east, north,
                     paper, landscape, scale, included, revision, margin, bearing)
                     VALUES (5, 0, 'North', 'north', -74, 40, -73, 41, 'letter', 1, NULL, 1, 1, '0.5in', 0);
                 INSERT INTO source_root (id, path, label) VALUES (1, '/data/site', 'Site');
                 INSERT INTO drawing (id, root_id, rel_path, format, size_bytes, content_hash, units,
                     reader_version, feature_count, warnings, geometry)
                     VALUES (3, 1, 'a.dxf', 'dxf', 1, 'h', '\"meters\"', 1, 0, '[]', x'00');",
            )
            .unwrap();
        }
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        let sets = s.print_sets().unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].areas.len(), 1, "the upgrade keeps the areas");
        assert!(s.groups().unwrap()[0].drawing_ids.is_empty());
        assert_eq!(s.set_project_drawings(1, &[3], true).unwrap(), 1);
        assert_eq!(s.groups().unwrap()[0].drawing_ids, [3]);
    }

    #[test]
    fn a_drawing_can_be_in_several_projects_and_a_removed_one_leaves_no_link() {
        use crate::organize::GroupKind;
        let dir = Scratch::new("drw-projects");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let a = add_f(
            &mut s,
            root,
            "a.dxf",
            &drawing(&[("ROAD", true)], 0.0),
            "p1",
            DrawingFormat::Dxf,
            None,
        )
        .id;
        let b = add_f(
            &mut s,
            root,
            "b.dxf",
            &drawing(&[("ROAD", true)], 5.0),
            "p2",
            DrawingFormat::Dxf,
            None,
        )
        .id;
        let one = s.create_group(GroupKind::Project, "Bridge").unwrap().id;
        let two = s.create_group(GroupKind::Project, "Harbour").unwrap().id;
        let tag = s.create_group(GroupKind::Tag, "Old").unwrap().id;
        assert_eq!(s.set_project_drawings(one, &[a, b, a], true).unwrap(), 2);
        assert_eq!(s.set_project_drawings(two, &[a], true).unwrap(), 1);
        // Repeating changes nothing; a tag is not a project; an unknown drawing changes nothing.
        assert_eq!(s.set_project_drawings(two, &[a], true).unwrap(), 0);
        assert!(s.set_project_drawings(tag, &[a], true).is_err());
        assert!(s.set_project_drawings(two, &[b, 999], true).is_err());
        let ids = |s: &Store, g: i64| {
            s.groups()
                .unwrap()
                .into_iter()
                .find(|x| x.id == g)
                .unwrap()
                .drawing_ids
        };
        assert_eq!(ids(&s, one), [a, b]);
        assert_eq!(ids(&s, two), [a]);
        assert!(ids(&s, tag).is_empty());
        assert_eq!(s.set_project_drawings(one, &[b], false).unwrap(), 1);
        assert_eq!(ids(&s, one), [a]);
        // Removing a drawing or a project removes only the links.
        s.remove_drawing(a).unwrap();
        assert!(ids(&s, one).is_empty() && ids(&s, two).is_empty());
        s.set_project_drawings(one, &[b], true).unwrap();
        s.delete_group(GroupKind::Project, one).unwrap();
        assert_eq!(s.drawings().unwrap().len(), 1);
        let left: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM project_drawing", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_known_system_places_the_drawing_only_after_confirmation_and_replaces_a_fit() {
        let dir = Scratch::new("drw-crs");
        let id;
        {
            let mut s = open(&dir);
            let root = s.add_root("Site", "/data/site").unwrap();
            id = add(&mut s, root, "a.dxf", &utm_drawing()).id;
            // The wrong zone is refused and stores nothing.
            assert!(s
                .set_drawing_known_crs(id, "EPSG:32617", ny_region(), &rev(&s, id))
                .is_err());
            assert!(s.drawings().unwrap()[0].known_crs.is_none());
            assert!(s.drawing_map_geometry(id).is_err());
            // Right zone, confirmed by region.
            s.set_drawing_known_crs(id, "EPSG:26918", ny_region(), &rev(&s, id))
                .unwrap();
            let info = &s.drawings().unwrap()[0];
            let k = info.known_crs.as_ref().unwrap();
            assert!(k.name.contains("UTM zone 18N") && !k.datum_shift_applied);
            assert!(k.datum_note.unwrap().contains("no datum grid"));
            assert!(info.registration.is_none());
            // A refresh with identical content keeps it.
            add(&mut s, root, "a.dxf", &utm_drawing());
            assert!(s.drawings().unwrap()[0].known_crs.is_some());
        }
        let mut s = open(&dir);
        let g = s.drawing_map_geometry(id).unwrap().unwrap();
        assert!(
            (g[0].points[0][0] + 73.985).abs() < 0.001
                && (g[0].points[0][1] - 40.749).abs() < 0.001
        );
        assert!(g[0].points[1][0] > g[0].points[0][0]);
        // Control points replace it, and it replaces control points.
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
        s.set_drawing_registration(id, &controls, &rev(&s, id))
            .unwrap();
        assert!(s.drawings().unwrap()[0].known_crs.is_none());
        s.set_drawing_known_crs(id, "EPSG:32618", ny_region(), &rev(&s, id))
            .unwrap();
        let info = &s.drawings().unwrap()[0];
        assert!(info.registration.is_none() && info.controls.is_empty());
        // Changed content drops the placement.
        let mut other = utm_drawing();
        other.features[0].points[1] = [585_760.0, 4_511_369.0];
        let root = s.drawings().unwrap()[0].root_id;
        add(&mut s, root, "a.dxf", &other);
        assert!(s.drawings().unwrap()[0].known_crs.is_none());
        s.set_drawing_known_crs(id, "EPSG:32618", ny_region(), &rev(&s, id))
            .unwrap();
        s.clear_drawing_registration(id).unwrap();
        assert!(s.drawings().unwrap()[0].known_crs.is_none());
    }

    #[test]
    fn a_known_system_placement_against_an_older_revision_is_refused() {
        let dir = Scratch::new("drw-crs-rev");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let id = add(&mut s, root, "a.dxf", &utm_drawing()).id;
        let old = rev(&s, id);
        add_h(&mut s, root, "a.dxf", &utm_drawing(), "different");
        assert!(s
            .set_drawing_known_crs(id, "EPSG:32618", ny_region(), &old)
            .is_err());
        assert!(s.drawings().unwrap()[0].known_crs.is_none());
        assert!(matches!(
            s.set_drawing_known_crs(99, "EPSG:32618", ny_region(), &old),
            Err(StoreError::UnknownId(99))
        ));
    }

    /// A registered drawing whose features are `shape` clones of one feature.
    fn placed(s: &mut Store, root: i64, rel: &str, features: Vec<Feature>) -> i64 {
        let mut d = drawing(&[("ROAD", true)], 0.0);
        d.features = features;
        let id = add(s, root, rel, &d).id;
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
        s.set_drawing_registration(id, &controls, &rev(s, id))
            .unwrap();
        id
    }

    fn line(points: usize) -> Feature {
        Feature {
            layer: "ROAD".into(),
            points: (0..points).map(|i| [i as f64 * 1e-6, 0.0]).collect(),
            closed: false,
            fill: crate::cad::Fill::None,
        }
    }

    fn refused(r: Result<Option<Vec<Feature>>>) {
        match r {
            Err(StoreError::InvalidValue(m)) => assert!(m.contains("too much detail"), "{m}"),
            other => panic!(
                "expected a refusal, got {:?}",
                other.map(|o| o.map(|v| v.len()))
            ),
        }
    }

    /// Stores `blob` as the geometry of a placed drawing, as a backup could.
    fn with_blob(s: &mut Store, blob: Vec<u8>, features: i64) -> i64 {
        let root = s.add_root("Site", "/data/site").unwrap();
        let id = placed(s, root, "amp.dxf", vec![line(2)]);
        s.conn()
            .execute(
                "UPDATE drawing SET geometry = ?2, feature_count = ?3 WHERE id = ?1",
                params![id, blob, features],
            )
            .unwrap();
        id
    }

    #[test]
    fn layer_names_that_would_expand_hugely_are_refused_before_anything_is_copied() {
        let dir = Scratch::new("drw-amp");
        let mut s = open(&dir);
        // About 1.8 MB stored; copying the name per feature would take about 100 GB.
        let id = with_blob(&mut s, codec::shared_layer_blob(1 << 20, 100_000), 100_000);
        match s.drawing_map_geometry(id) {
            Err(StoreError::InvalidValue(m)) => assert!(m.contains("layer names"), "{m}"),
            other => panic!(
                "expected a refusal, got {:?}",
                other.map(|o| o.map(|v| v.len()))
            ),
        }
        assert!(matches!(
            s.drawing_geometry(id),
            Err(StoreError::InvalidValue(m)) if m.contains("unreadable")
        ));
    }

    #[test]
    fn a_large_drawing_with_ordinary_layer_names_is_not_refused_for_them() {
        let dir = Scratch::new("drw-amp-ok");
        let mut s = open(&dir);
        let id = with_blob(&mut s, codec::shared_layer_blob(200, 100_000), 100_000);
        assert_eq!(s.drawing_map_geometry(id).unwrap().unwrap().len(), 100_000);
    }

    #[test]
    fn map_geometry_feature_cap_is_exact() {
        let dir = Scratch::new("drw-map-cap-f");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let at = placed(&mut s, root, "at.dxf", vec![line(2); MAP_MAX_FEATURES]);
        assert_eq!(
            s.drawing_map_geometry(at).unwrap().unwrap().len(),
            MAP_MAX_FEATURES
        );
        let over = placed(
            &mut s,
            root,
            "over.dxf",
            vec![line(2); MAP_MAX_FEATURES + 1],
        );
        refused(s.drawing_map_geometry(over));
    }

    #[test]
    fn map_geometry_point_cap_is_exact() {
        let dir = Scratch::new("drw-map-cap-p");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let at = placed(&mut s, root, "at.dxf", vec![line(MAP_MAX_POINTS)]);
        let g = s.drawing_map_geometry(at).unwrap().unwrap();
        assert_eq!(g[0].points.len(), MAP_MAX_POINTS);
        let over = placed(&mut s, root, "over.dxf", vec![line(MAP_MAX_POINTS + 1)]);
        refused(s.drawing_map_geometry(over));
    }

    #[test]
    fn an_oversized_stored_drawing_is_refused_from_its_counts_without_decoding() {
        let dir = Scratch::new("drw-map-cap-b");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let id = placed(&mut s, root, "a.dxf", vec![line(2)]);
        // Counts that disagree with a tiny blob: only the stored counts can have refused this,
        // because the blob itself would decode fine.
        s.conn()
            .execute(
                "UPDATE drawing SET feature_count = ?2 WHERE id = ?1",
                params![id, MAP_MAX_FEATURES as i64 + 1],
            )
            .unwrap();
        refused(s.drawing_map_geometry(id));
        // A blob over the byte ceiling is refused the same way.
        s.conn()
            .execute(
                "UPDATE drawing SET feature_count = 1, geometry = zeroblob(?2) WHERE id = ?1",
                params![id, MAP_MAX_BLOB_BYTES + 1],
            )
            .unwrap();
        refused(s.drawing_map_geometry(id));
    }

    #[test]
    fn changed_content_clears_the_placement_but_keeps_the_controls() {
        for (rel, format) in [
            ("a.dxf", DrawingFormat::Dxf),
            ("a.xml", DrawingFormat::LandXml),
        ] {
            changed_content_clears_the_placement(rel, format);
        }
    }

    fn changed_content_clears_the_placement(rel: &str, format: DrawingFormat) {
        let dir = Scratch::new("drw-reg-change");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let d = drawing(&[("ROAD", true)], 0.0);
        let id = add_f(&mut s, root, rel, &d, "h1", format, None).id;
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: -73.9,
                lat: 40.7,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: -73.8882,
                lat: 40.7,
            },
        ];
        s.set_drawing_registration(id, &controls, &rev(&s, id))
            .unwrap();
        let first = s.drawings().unwrap()[0].revision.clone();
        // Identical content keeps the placement and the revision.
        add_f(&mut s, root, rel, &d, "h1", format, None);
        assert!(s.drawings().unwrap()[0].registration.is_some());
        assert_eq!(s.drawings().unwrap()[0].revision, first);
        // Different content (for example new units or origin) must not reuse it.
        add_f(&mut s, root, rel, &d, "h2", format, None);
        let info = &s.drawings().unwrap()[0];
        assert!(info.registration.is_none());
        assert_ne!(info.revision, first, "same size and count, new content");
        assert_eq!(info.controls.len(), 2);
        assert!(matches!(
            s.drawing_map_geometry(id),
            Err(StoreError::InvalidValue(_))
        ));
    }

    #[test]
    fn a_legacy_read_keeps_the_placement_only_when_the_geometry_is_identical() {
        let dir = Scratch::new("drw-legacy");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let d = drawing(&[("ROAD", true)], 0.0);
        let id = add_h(&mut s, root, "a.dxf", &d, "h1").id;
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: -73.9,
                lat: 40.7,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: -73.8882,
                lat: 40.7,
            },
        ];
        s.set_drawing_registration(id, &controls, &rev(&s, id))
            .unwrap();
        let as_legacy = |s: &Store| {
            s.conn()
                .execute("UPDATE drawing SET reader_version = 1 WHERE id = ?1", [id])
                .unwrap();
        };
        // A stored v1 drawing stays usable as it is until its file is read again.
        as_legacy(&s);
        assert!(s.drawing_map_geometry(id).unwrap().is_some());
        let legacy = rev(&s, id);
        assert!(legacy.ends_with(":1"));
        // Same file, same geometry from the newer reader: the placement survives, the revision
        // moves on (so the renderer's cache is refreshed).
        add_h(&mut s, root, "a.dxf", &d, "h1");
        let info = &s.drawings().unwrap()[0];
        assert!(info.registration.is_some());
        assert_ne!(info.revision, legacy);
        // Same file, different geometry from the newer reader: the placement is cleared, the
        // controls stay as a proposal, and the revision changes.
        as_legacy(&s);
        let legacy = rev(&s, id);
        add_h(
            &mut s,
            root,
            "a.dxf",
            &drawing(&[("ROAD", true)], 5.0),
            "h1",
        );
        let info = &s.drawings().unwrap()[0];
        assert!(info.registration.is_none());
        assert_eq!(info.controls.len(), 2);
        assert_ne!(info.revision, legacy);
        assert!(matches!(
            s.drawing_map_geometry(id),
            Err(StoreError::InvalidValue(_))
        ));
    }

    #[test]
    fn bad_controls_store_nothing_and_say_why() {
        let dir = Scratch::new("drw-reg-bad");
        let mut s = open(&dir);
        let root = s.add_root("Site", "/data/site").unwrap();
        let id = add(&mut s, root, "a.dxf", &drawing(&[("ROAD", true)], 0.0)).id;
        let one = [Control {
            drawing: [0.0, 0.0],
            lon: 0.0,
            lat: 0.0,
        }];
        match s.set_drawing_registration(id, &one, &rev(&s, id)) {
            Err(StoreError::InvalidValue(m)) => assert!(m.contains("two")),
            other => panic!("{other:?}"),
        }
        assert!(s.drawings().unwrap()[0].registration.is_none());
        let two = [
            Control {
                drawing: [0.0, 0.0],
                lon: 0.0,
                lat: 0.0,
            },
            Control {
                drawing: [1.0, 0.0],
                lon: 0.001,
                lat: 0.0,
            },
        ];
        assert!(matches!(
            s.set_drawing_registration(77, &two, "abc:1"),
            Err(StoreError::UnknownId(77))
        ));
        assert!(matches!(
            s.clear_drawing_registration(77),
            Err(StoreError::UnknownId(77))
        ));
    }

    #[test]
    fn a_version_4_library_upgrades_and_keeps_its_photos() {
        let dir = Scratch::new("drw-upgrade");
        let path = dir.path().join("library.sqlite3");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            for sql in crate::db::MIGRATIONS.iter().take(4) {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 4).unwrap();
            conn.execute(
                "INSERT INTO source_root (label, path) VALUES ('r', '/r')",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), crate::db::SCHEMA_VERSION);
        assert_eq!(s.roots().unwrap().len(), 1);
        assert!(s.drawings().unwrap().is_empty());
    }
}
