mod backup;
pub mod cad;
mod catalog;
mod db;
mod decode;
mod drawing_import;
mod drawing_store;
mod dwg;
mod export;
mod google_view;
/// The build script's icon drawing, compiled here only so that `cargo test` covers it.
#[cfg(test)]
#[path = "../icon.rs"]
mod icon;
mod import;
mod link;
mod lock;
mod metadata;
mod organize;
pub mod print;
mod profile;
mod relink;
mod remove;
mod restore;
mod snapshot;
#[cfg(test)]
mod test_support;
mod thumbs;
mod tiles;
#[cfg(windows)]
mod window_icon;

use print::progress::Meter;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

/// What the app's own metadata reader finds in one photo. Used only by `examples/b2_fixtures.rs
/// --verify`, so generated test photos are checked with the same code the importer uses.
#[doc(hidden)]
#[derive(Debug, Default, PartialEq)]
pub struct PhotoReadback {
    /// "located", "absent" or "invalid".
    pub gps_state: &'static str,
    pub position: Option<(f64, f64)>,
    pub orientation: Option<u8>,
    pub size: Option<(u32, u32)>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub captured_utc: Option<String>,
}

#[doc(hidden)]
pub fn read_back_photo(path: &Path) -> std::io::Result<PhotoReadback> {
    let mut reader = std::io::BufReader::new(std::fs::File::open(path)?);
    let found = metadata::extract(&mut reader)?;
    let (gps_state, position) = match found.gps() {
        catalog::Gps::Located { lat, lon } => ("located", Some((lat, lon))),
        catalog::Gps::Absent => ("absent", None),
        catalog::Gps::Invalid => ("invalid", None),
    };
    Ok(PhotoReadback {
        gps_state,
        position,
        orientation: found.orientation,
        size: found.width.zip(found.height),
        make: found.make,
        model: found.model,
        captured_utc: found.captured.and_then(|c| c.utc),
    })
}

/// What the app's own importer did with a list of files. Used only by `examples/b2_fixtures.rs`
/// tests, so a generated set is checked against the real import rules.
#[doc(hidden)]
#[derive(Debug, Default, PartialEq)]
pub struct ImportCheck {
    pub added: usize,
    pub duplicates: usize,
    pub failed: usize,
    /// File names the importer did not add, duplicates excluded (at most the importer's own limit).
    pub refused: Vec<String>,
}

/// Imports `files` into a new library in the folder `library`, with the same code the app runs.
#[doc(hidden)]
pub fn import_for_check(
    library: &Path,
    files: &[std::path::PathBuf],
) -> Result<ImportCheck, String> {
    let store = Store::open(&library.join("library.sqlite3")).map_err(|e| e.to_string())?;
    let store = Mutex::new(store);
    let report = import::run(
        &store,
        files,
        &AtomicBool::new(false),
        &library.join("thumbs"),
        |_| {},
    );
    Ok(ImportCheck {
        added: report.added,
        duplicates: report.duplicates,
        failed: report.failed,
        refused: report
            .problems
            .into_iter()
            .filter(|p| p.reason != import::Reason::Duplicate)
            .map(|p| p.name)
            .collect(),
    })
}

pub use db::{fixture_anchors, Anchor, Store, StoreError, FIXTURE_COUNT, SCHEMA_VERSION};

struct AppState {
    store: Mutex<Store>,
    started: Instant,
    bench: bool,
    isolated_profile: bool,
    /// Cancel flag of the running import; `None` when idle.
    import: Mutex<Option<Arc<AtomicBool>>>,
    /// Held while the app runs: no other copy may use this library folder.
    _lock: lock::LibraryLock,
    /// The library folder, where a staged restore waits.
    dir: std::path::PathBuf,
    /// A restore applied at this start, shown once in Settings.
    restored: Option<restore::Applied>,
    /// An export the app was stopped in the middle of, found at this start.
    interrupted_export: Option<export::Interrupted>,
    /// True while a backup runs, so two cannot overlap.
    backup: AtomicBool,
    /// Cancel flag of the running export; `None` when idle.
    export: Mutex<Option<Arc<AtomicBool>>>,
    /// The folder and preview an export will run against, set by `export_preview`.
    export_pending: Mutex<Option<ExportPending>>,
    /// Preview cache inside the library folder.
    thumbs_dir: std::path::PathBuf,
    /// Held for a whole import or file check, so a check's earlier view of the files can never
    /// overwrite the state a concurrent import just wrote, or the reverse.
    file_ops: Mutex<()>,
    /// One client per online map source, each built on that source's first tile request or on a
    /// cache clear, never at launch. Each caches in its own folder in the app data folder.
    tiles: tiles::Clients,
    /// Which online maps may be used, in sync with the library setting (see `tiles::Consent`).
    consent: tiles::Consent,
    /// The page last composed for printing and its number. Saving writes exactly these bytes,
    /// and only while they are still the page the window last previewed.
    print_page: Mutex<PrintSlot>,
    /// True while a page is being made or saved. Only one of either runs at a time (see
    /// `print_admit`).
    print_busy: AtomicBool,
    /// The pages of a print over Google's map and the window pictures taken for them so far,
    /// from `plan_google_print` until the next print over Google's map starts.
    google_print: Mutex<Option<print::google::Session>>,
    /// The number of the last print over Google's map that was started.
    google_sessions: std::sync::atomic::AtomicU64,
}

struct PrintPending {
    token: u64,
    prepared: print::job::Prepared,
    /// Pages (from 1) whose Google imagery may not have drawn; saving asks first.
    check: Vec<usize>,
}

/// The newest composed page and the number the next one gets. Both change together, under one
/// lock, so a page can never be kept under a number older than the page it replaced.
#[derive(Default)]
struct PrintSlot {
    last: u64,
    page: Option<PrintPending>,
}

impl PrintSlot {
    /// Keeps `prepared` as the newest page, replacing any older one, and returns its number.
    #[cfg(test)]
    fn keep(&mut self, prepared: print::job::Prepared) -> u64 {
        self.keep_checked(prepared, Vec::new())
    }

    /// As `keep`, with the pages (from 1) to check before saving.
    fn keep_checked(&mut self, prepared: print::job::Prepared, check: Vec<usize>) -> u64 {
        self.last += 1;
        self.page = Some(PrintPending {
            token: self.last,
            prepared,
            check,
        });
        self.last
    }

    /// Draws page `index` (from 0) of the file named by `token`, if it is still the newest one
    /// kept, with that page's summary.
    fn page(
        &self,
        token: u64,
        index: usize,
    ) -> CmdResult<(print::preview::Preview, print::Summary)> {
        match &self.page {
            Some(p) if p.token == token => {
                let summary = p
                    .prepared
                    .summaries
                    .get(index)
                    .cloned()
                    .ok_or_else(|| "That page is not in this file.".to_string())?;
                Ok((
                    print::preview::preview_page(&p.prepared.pdf, index)?,
                    summary,
                ))
            }
            _ => {
                Err("This page is no longer the one being previewed. Prepare it again.".to_string())
            }
        }
    }

    /// A copy of what saving needs for the page named by `token`, if it is still the newest one
    /// kept. An older preview, or none, is refused, so a save never writes a page that was not
    /// the one on screen.
    fn copy(&self, token: u64) -> CmdResult<ToSave> {
        match &self.page {
            Some(p) if p.token == token => Ok(ToSave {
                pdf: p.prepared.pdf.clone(),
                suggested_name: p.prepared.suggested_name.clone(),
                binding: p.prepared.binding.clone(),
                check: p.check.clone(),
            }),
            _ => {
                Err("This page is no longer the one being previewed. Prepare it again.".to_string())
            }
        }
    }
}

/// What saving a previewed file needs, copied out of the slot so no lock is held while the
/// save dialog is open.
struct ToSave {
    pdf: Vec<u8>,
    suggested_name: String,
    binding: Option<print::publish::Binding>,
    check: Vec<usize>,
}

impl ToSave {
    /// Refuses a published set whose areas changed after the preview. A single page has nothing
    /// to check.
    fn still_current(&self, store: &Store) -> CmdResult<()> {
        match &self.binding {
            Some(b) => print::publish::still_current(store, b),
            None => Ok(()),
        }
    }

    /// For a published set: takes the library lock, checks the set is unchanged and returns the
    /// lock, which the caller keeps until the file is written so the set cannot change between
    /// the check and the write. A single page has nothing to check and never touches the lock,
    /// so a slow destination cannot hold up the rest of the app.
    fn hold_if_bound<'a>(
        &self,
        store: &'a Mutex<Store>,
    ) -> CmdResult<Option<std::sync::MutexGuard<'a, Store>>> {
        if self.binding.is_none() {
            return Ok(None);
        }
        let guard = store
            .lock()
            .map_err(|_| "library lock poisoned".to_string())?;
        self.still_current(&guard)?;
        Ok(Some(guard))
    }
}

/// Admits one print step at a time, whichever command asks: making a page and saving one never
/// overlap, and neither does a second of either. This holds at the command boundary, not only
/// in the window, and keeps at most one page being composed and drawn at once. The admission
/// ends when the returned guard is dropped, on success, cancel or error alike.
fn print_admit(busy: &AtomicBool) -> CmdResult<backup::Running<'_>> {
    backup::Running::begin(busy).ok_or_else(|| {
        "A page is already being made or saved. Wait for it to finish, then try again.".to_string()
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    app_version: String,
    sqlite_version: String,
    schema_version: i64,
    isolated_profile: bool,
    bench: bool,
    backend_ready_ms: u128,
    /// An export the app was stopped in the middle of, found at this start.
    interrupted_export: Option<export::Interrupted>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    ready_ms: f64,
    frames: u32,
    p50_ms: f64,
    p95_ms: f64,
    max_ms: f64,
    webgl2: bool,
    /// Points and clusters drawn at first idle; zero means the map worker produced nothing.
    rendered: u32,
    /// Points the renderer loaded.
    points: u32,
    /// Median ms from a filter change to the list and counts updating, and to the map settling;
    /// -1 when no sample was valid. Samples are valid only from a settled start with right counts.
    filter_ui_p50_ms: f64,
    filter_idle_p50_ms: f64,
    filter_samples: u32,
    filter_valid: u32,
    /// performance.now() when the report was sent; lets the native side place ready_ms on its clock.
    sent_ms: f64,
}

type CmdResult<T> = Result<T, String>;

fn lock(state: &AppState) -> CmdResult<std::sync::MutexGuard<'_, Store>> {
    state
        .store
        .lock()
        .map_err(|_| "library lock poisoned".to_string())
}

#[tauri::command]
fn app_info(state: tauri::State<'_, AppState>) -> CmdResult<AppInfo> {
    let schema_version = lock(&state)?.schema_version().map_err(|e| e.to_string())?;
    Ok(AppInfo {
        app_version: env!("CARGO_PKG_VERSION").into(),
        sqlite_version: rusqlite::version().into(),
        schema_version,
        isolated_profile: state.isolated_profile,
        bench: state.bench,
        backend_ready_ms: state.started.elapsed().as_millis(),
        interrupted_export: state.interrupted_export.clone(),
    })
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum PointSource {
    Photos,
    Fixtures,
}

/// A list item. `lat`/`lon` are both set or both absent; only set ones are drawn on the map.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MapPoint {
    id: i64,
    label: String,
    lat: Option<f64>,
    lon: Option<f64>,
    flagged: bool,
    missing: bool,
    /// Content revision for previews: the photo's fingerprint, or `None` for fixture points.
    rev: Option<String>,
    camera: Option<String>,
    /// Camera calendar date, `YYYY-MM-DD`, with no time zone applied.
    taken: Option<String>,
    /// The camera's date and time text, so photos from one day still sort in the order taken.
    taken_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MapPoints {
    source: PointSource,
    points: Vec<MapPoint>,
    counts: catalog::CatalogCounts,
}

/// What the list shows: every imported photo, including unlocated ones and ones whose original is
/// missing; the map draws the located subset. Isolated test profiles show the synthetic fixture
/// points until something is imported; a real library never shows them (rows seeded by a B1
/// build are kept, not deleted). Fixture and photo ids are separate namespaces, told apart by
/// `source`.
fn map_points(store: &Store, isolated: bool) -> Result<MapPoints, StoreError> {
    let counts = store.catalog_counts()?;
    if counts.total == 0 && isolated {
        let points = store
            .anchors()?
            .into_iter()
            .map(|a| MapPoint {
                id: a.id,
                label: a.label,
                lat: Some(a.lat),
                lon: Some(a.lon),
                flagged: a.flagged,
                missing: false,
                rev: None,
                camera: None,
                taken: None,
                taken_at: None,
            })
            .collect();
        return Ok(MapPoints {
            source: PointSource::Fixtures,
            points,
            counts,
        });
    }
    let points = store
        .all_photos()?
        .into_iter()
        .map(|p| MapPoint {
            id: p.id,
            label: p.name,
            lat: p.lat,
            lon: p.lon,
            flagged: p.flagged,
            missing: p.missing,
            rev: Some(p.content_hash),
            camera: p.camera,
            taken: p.taken,
            taken_at: p.taken_at,
        })
        .collect();
    Ok(MapPoints {
        source: PointSource::Photos,
        points,
        counts,
    })
}

#[tauri::command]
fn list_points(state: tauri::State<'_, AppState>) -> CmdResult<MapPoints> {
    map_points(&*lock(&state)?, state.isolated_profile).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_flag(
    state: tauri::State<'_, AppState>,
    source: PointSource,
    id: i64,
    flagged: bool,
) -> CmdResult<()> {
    let store = lock(&state)?;
    match source {
        PointSource::Photos => store.set_photo_flag(id, flagged),
        PointSource::Fixtures => store.set_flag(id, flagged),
    }
    .map_err(|e| e.to_string())
}

/// Opens the native file picker, then imports the chosen files on a worker thread. Returns `None`
/// when the user closes the picker. Only file names and counts cross to the renderer.
#[tauri::command]
async fn import_photos(
    app: tauri::AppHandle,
    window: tauri::Window,
    progress: Channel<import::Progress>,
) -> CmdResult<Option<import::Report>> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<AppState>();
        let mut running = state.import.lock().map_err(|_| "import lock poisoned")?;
        if running.is_some() {
            return Err("An import is already running.".into());
        }
        *running = Some(cancel.clone());
    }
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        // Some platform pickers match extensions case-sensitively.
        let upper: Vec<String> = import::EXTENSIONS
            .iter()
            .map(|e| e.to_ascii_uppercase())
            .collect();
        let exts: Vec<&str> = import::EXTENSIONS
            .iter()
            .copied()
            .chain(upper.iter().map(String::as_str))
            .collect();
        let picked = worker
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Import photos")
            .add_filter("JPEG and PNG photos", &exts)
            .blocking_pick_files()?;
        let files: Vec<_> = picked
            .into_iter()
            .filter_map(|f| f.into_path().ok())
            .collect();
        let state = worker.state::<AppState>();
        let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
        let mut last_sent = Instant::now();
        Some(import::run(
            &state.store,
            &files,
            &cancel,
            &state.thumbs_dir,
            |p| {
                // A message per file would flood the IPC bridge on large selections.
                if p.done == p.total || last_sent.elapsed() >= Duration::from_millis(100) {
                    last_sent = Instant::now();
                    let _ = progress.send(p);
                }
            },
        ))
    })
    .await;
    if let Ok(mut running) = app.state::<AppState>().import.lock() {
        *running = None;
    }
    result.map_err(|e| format!("The import stopped unexpectedly: {e}"))
}

#[tauri::command]
fn cancel_import(state: tauri::State<'_, AppState>) {
    if let Ok(running) = state.import.lock() {
        if let Some(flag) = running.as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

/// The folder chosen for an export and what was previewed there; `export_photos` runs only
/// against exactly this, so the renderer never sends a path.
struct ExportPending {
    dest: std::path::PathBuf,
    ids: Vec<i64>,
    approved: std::collections::HashMap<i64, export::Stamp>,
}

/// Opens the native folder picker, then lists which of the given photos would meet a file of the
/// same name there. Writes nothing. Returns `None` when the person closes the picker.
#[tauri::command]
async fn export_preview(
    app: tauri::AppHandle,
    window: tauri::Window,
    ids: Vec<i64>,
) -> CmdResult<Option<export::Preview>> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<AppState>();
        let mut running = state.export.lock().map_err(|_| "export lock poisoned")?;
        if running.is_some() {
            return Err("An export is already running.".into());
        }
        *running = Some(cancel);
    }
    let worker = app.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || -> CmdResult<Option<export::Preview>> {
            let state = worker.state::<AppState>();
            *state
                .export_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            let Some(picked) = worker
                .dialog()
                .file()
                .set_parent(&window)
                .set_title("Export originals to")
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let dest = picked.into_path().map_err(|e| e.to_string())?;
            let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
            let items = export_items(&state, &ids)?;
            let pv = export::preview(&items, &dest)?;
            *state
                .export_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(ExportPending {
                dest,
                ids,
                approved: pv.approved(),
            });
            Ok(Some(pv))
        })
        .await;
    if let Ok(mut running) = app.state::<AppState>().export.lock() {
        *running = None;
    }
    result.map_err(|e| format!("The export stopped unexpectedly: {e}"))?
}

fn export_items(state: &AppState, ids: &[i64]) -> CmdResult<Vec<export::Item>> {
    let files = lock(state)?.photo_files().map_err(|e| e.to_string())?;
    items_for(files, ids)
}

/// The export items for exactly these photos, in catalog order. If any of them is no longer in
/// the library (removed after the person chose what to export), nothing is exported, rather than
/// quietly leaving that photo out.
fn items_for(files: Vec<catalog::PhotoFile>, ids: &[i64]) -> CmdResult<Vec<export::Item>> {
    let wanted: std::collections::HashSet<i64> = ids.iter().copied().collect();
    let items: Vec<export::Item> = files
        .into_iter()
        .filter(|f| wanted.contains(&f.id))
        .map(|f| export::item_for(&f))
        .collect();
    if items.len() != wanted.len() {
        return Err(
            "Some of these photos are no longer in the library. Open the export again.".into(),
        );
    }
    Ok(items)
}

/// Copies the originals of the given photos, unchanged, into the folder `export_preview` chose.
/// An existing file is replaced only with `replace`, and only a regular file the preview listed
/// as different that is still as previewed; with `rename` a copy is saved as "name (2).ext",
/// otherwise that photo is skipped.
#[tauri::command]
async fn export_photos(
    app: tauri::AppHandle,
    ids: Vec<i64>,
    on_conflict: export::OnConflict,
    progress: Channel<export::Progress>,
) -> CmdResult<export::Report> {
    let cancel = Arc::new(AtomicBool::new(false));
    let pending = {
        let state = app.state::<AppState>();
        let mut running = state.export.lock().map_err(|_| "export lock poisoned")?;
        if running.is_some() {
            return Err("An export is already running.".into());
        }
        let mut slot = state
            .export_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match slot.take() {
            Some(p) if p.ids == ids => {
                *running = Some(cancel.clone());
                p
            }
            _ => return Err("Choose the export folder again.".into()),
        }
    };
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> CmdResult<export::Report> {
        let state = worker.state::<AppState>();
        // One file job at a time: a relink must not change source paths under a running export.
        let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
        let items = export_items(&state, &pending.ids)?;
        // Removed when this export ends; left behind only if the app itself is stopped.
        let _running = export::Running::begin(&state.dir, &pending.dest);
        let mut throttle = export::Throttle::new(Duration::from_millis(100));
        export::run_with(
            &items,
            &pending.dest,
            on_conflict,
            &pending.approved,
            &cancel,
            |done, total| {
                if throttle.admit(done, total, Instant::now()) {
                    let _ = progress.send(export::Progress { done, total });
                }
            },
        )
    })
    .await;
    if let Ok(mut running) = app.state::<AppState>().export.lock() {
        *running = None;
    }
    result.map_err(|e| format!("The export stopped unexpectedly: {e}"))?
}

#[tauri::command]
fn cancel_export(state: tauri::State<'_, AppState>) {
    if let Ok(running) = state.export.lock() {
        if let Some(flag) = running.as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

/// A small JPEG preview of an imported photo, sent as raw bytes.
#[tauri::command]
async fn thumbnail(app: tauri::AppHandle, id: i64) -> CmdResult<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        thumbs::get(&state.store, &state.thumbs_dir, id)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A larger picture of one photo for the viewer, read from the original and not kept.
#[tauri::command]
async fn photo_view(app: tauri::AppHandle, id: i64) -> CmdResult<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        thumbs::view(&state.store, id)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Which online maps this library may use: "off", "street" (OpenStreetMap only, agreed before the
/// aerial and satellite services were offered) or "all". Off by default.
#[tauri::command]
fn online_maps(state: tauri::State<'_, AppState>) -> CmdResult<&'static str> {
    Ok(lock(&state)?
        .online_scope()
        .map_err(|e| e.to_string())?
        .as_str())
}

/// Writes the setting and the in-memory consent together, under the consent lock (the store lock
/// is taken inside it, never the other way round). The window can only turn maps off or agree to
/// every listed service; "street" exists only as earlier consent carried forward.
#[tauri::command]
fn set_online_maps(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    scope: String,
) -> CmdResult<()> {
    let scope = match scope.as_str() {
        "off" => tiles::Scope::Off,
        "all" => tiles::Scope::All,
        _ => return Err("Unknown online map setting.".into()),
    };
    state.consent.set(scope, || {
        lock(&state)?
            .set_online_scope(scope)
            .map_err(|e| e.to_string())
    })?;
    if scope == tiles::Scope::Off {
        // Google's pages for a print stop loading with everything else.
        google_view::close(&app);
        // Requests that began before this are refused from here on; waiting ones give up now.
        state.tiles.wake_all();
    }
    Ok(())
}

/// Image bytes of one tile from the named online map source (`osm`, `usgs`, `eox2016`, the keyed
/// Esri and MapTiler maps such as `esri` or `maptiler-topo`, or `custom-<id>`; anything else is
/// refused). A keyed service with no key
/// saved is refused. The request is bound to the current consent epoch on entry,
/// before it can wait anywhere, and checked against it after any wait for a slot, after the
/// cooldown, and once more immediately before it is handed to the HTTP library. That last check is
/// the logical admission point. Revocation that lands after it cannot recall the request: the
/// library may still open the connection, and one already open finishes. No lock is held across
/// network traffic.
#[tauri::command]
async fn online_tile(
    app: tauri::AppHandle,
    source: String,
    z: u32,
    x: u32,
    y: u32,
) -> CmdResult<tauri::ipc::Response> {
    // `custom-<id>` names the person's own source as it was when the window built its layer; any
    // other custom name is refused. The id is checked again below, under the same lock that
    // swaps sources, so a request for a replaced source can never reach the new one.
    let (source, custom_id) = match tiles::parse_custom_name(&source) {
        Some(id) => (tiles::Source::Custom, Some(id.to_string())),
        None => (
            tiles::Source::parse(&source).ok_or("Unknown map source.")?,
            None,
        ),
    };
    // Bound here, before the work is handed to the blocking pool, so time spent waiting for a
    // pool thread cannot move the request into a later epoch.
    let epoch = {
        let state = app.state::<AppState>();
        state
            .consent
            .begin(source)
            .ok_or_else(|| tiles::TileError::NotPermitted.to_string())?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let key = tiles::TileKey::new(source, z, x, y).map_err(|e| e.to_string())?;
        let allowed = || state.consent.allows(source, epoch);
        let client = match custom_id.as_deref() {
            Some(id) => state.tiles.get_custom(id),
            None => state.tiles.get(source),
        }
        .map_err(|e| e.to_string())?;
        client
            .tile_if(key, &allowed)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Deletes the cached online map tiles. Safe at any time: they are fetched again when needed.
#[tauri::command]
async fn clear_tile_cache(app: tauri::AppHandle) -> CmdResult<tiles::Cleared> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Through every source's client, so tiles still downloading are not saved afterwards.
        state.tiles.clear_all().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The host, credit and id of the person's own imagery source, or `None`. The address itself,
/// which may hold a key, is never sent back to the window.
#[tauri::command]
fn custom_imagery(state: tauri::State<'_, AppState>) -> CmdResult<Option<tiles::CustomInfo>> {
    Ok(state.tiles.custom_info())
}

/// Saves the person's own imagery source after the checks in `tiles::CustomSource::new`. Saving
/// is a deliberate act naming the host, so it needs no separate consent; requests to it still
/// need the library's online-maps consent for every service (see `tiles::Scope`).
#[tauri::command]
fn set_custom_imagery(
    state: tauri::State<'_, AppState>,
    template: String,
    credit: String,
) -> CmdResult<Option<tiles::CustomInfo>> {
    let source = tiles::CustomSource::new(&template, &credit)?;
    state.tiles.set_custom(Some(source))
}

#[tauri::command]
fn remove_custom_imagery(
    state: tauri::State<'_, AppState>,
) -> CmdResult<Option<tiles::CustomInfo>> {
    state.tiles.set_custom(None)
}

/// A keyed map service named by the window (`esri` or `maptiler`); anything else is refused.
fn keyed_service(service: &str) -> CmdResult<tiles::Source> {
    tiles::Source::parse(service)
        .filter(|s| tiles::Source::KEY_OWNERS.contains(s))
        .ok_or_else(|| "Unknown map service.".to_string())
}

/// Which keyed map services have a key saved. The keys themselves never go to the window.
#[tauri::command]
fn map_keys(state: tauri::State<'_, AppState>) -> CmdResult<tiles::KeysInfo> {
    Ok(state.tiles.keys_info())
}

/// Saves the person's own key for a keyed map service (see `tiles::MapKeys::check`). Saving is a
/// deliberate act naming the service; requests to it still need the library's online-maps consent
/// for every service.
#[tauri::command]
fn set_map_key(
    state: tauri::State<'_, AppState>,
    service: String,
    key: String,
) -> CmdResult<tiles::KeysInfo> {
    let source = keyed_service(&service)?;
    state.tiles.set_key(source, Some(key))
}

/// Removes the saved key for a keyed map service, and that service's cached tiles.
#[tauri::command]
fn remove_map_key(
    state: tauri::State<'_, AppState>,
    service: String,
) -> CmdResult<tiles::KeysInfo> {
    let source = keyed_service(&service)?;
    state.tiles.set_key(source, None)
}

/// After removing a key left some of its cached tiles behind: deletes them again. Refused while
/// a key is saved for the service, so this can never remove a key.
#[tauri::command]
fn clear_map_key_tiles(
    state: tauri::State<'_, AppState>,
    service: String,
) -> CmdResult<tiles::KeysInfo> {
    let source = keyed_service(&service)?;
    state.tiles.clear_leftover(source)
}

/// MapTiler's logo (SVG bytes), which its Free plan asks to show on the map. Same consent rules
/// as a MapTiler tile, and refused when no MapTiler key is saved.
#[tauri::command]
async fn maptiler_logo(app: tauri::AppHandle) -> CmdResult<tauri::ipc::Response> {
    let source = tiles::Source::MapTiler;
    let epoch = {
        let state = app.state::<AppState>();
        state
            .consent
            .begin(source)
            .ok_or_else(|| tiles::TileError::NotPermitted.to_string())?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let allowed = || state.consent.allows(source, epoch);
        let client = state.tiles.get(source).map_err(|e| e.to_string())?;
        client
            .logo_if(&allowed)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens the native folder picker, then writes a verified backup of the library catalog there.
/// Returns `None` when the person closes the picker. Photos and previews are not part of it.
#[tauri::command]
async fn backup_library(
    app: tauri::AppHandle,
    window: tauri::Window,
) -> CmdResult<Option<backup::BackupInfo>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Taken before the picker opens, so a second request is refused at once.
        let Some(_running) = backup::Running::begin(&state.backup) else {
            return Err("A backup is already running.".to_string());
        };
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Back up the library to")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let dest = picked.into_path().map_err(|e| e.to_string())?;
        backup::create(&state.store, &dest).map(Some)
    })
    .await
    .map_err(|e| format!("The backup stopped unexpectedly: {e}"))?
}

/// What restoring currently looks like: a staged backup and/or one applied at this start.
#[tauri::command]
fn restore_state(state: tauri::State<'_, AppState>) -> restore::RestoreState {
    restore::RestoreState {
        staged: restore::staged(&state.dir),
        applied: state.restored.as_ref().map(|a| restore::Applied {
            photos: a.photos,
            previous: a.previous.clone(),
        }),
    }
}

/// Opens the native file picker for a backup and stages it to replace the library at the next
/// start. The running library is not changed. Returns `None` when the picker is closed.
#[tauri::command]
async fn stage_restore(
    app: tauri::AppHandle,
    window: tauri::Window,
) -> CmdResult<Option<restore::Staged>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose a library backup")
            .add_filter("Library backup", &["sqlite3"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let file = picked.into_path().map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        restore::stage(&state.dir, &file).map(Some)
    })
    .await
    .map_err(|e| format!("The restore stopped unexpectedly: {e}"))?
}

/// A composed page as the window shows it: an SVG drawn from the PDF bytes that saving writes,
/// with the number that names this page when saving.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrintPreview {
    token: u64,
    svg: String,
    width_pt: f64,
    height_pt: f64,
    summary: print::Summary,
    suggested_name: String,
    bytes: usize,
    /// Pages in the file; the preview shows the first.
    pages: usize,
    /// Pages (from 1) where Google's map may not have drawn (a picture was nearly one colour).
    check_pages: Vec<usize>,
}

/// Keeps a composed file for saving and returns the preview of its first page. `check` names the
/// pages (from 0) whose Google imagery may not have drawn, for the person to check.
fn keep_print(
    state: &AppState,
    prepared: print::job::Prepared,
    check: Vec<usize>,
) -> CmdResult<PrintPreview> {
    let view = print::preview::preview(&prepared.pdf)?;
    let summary = prepared
        .summaries
        .first()
        .cloned()
        .ok_or_else(|| "The file has no pages.".to_string())?;
    let suggested_name = prepared.suggested_name.clone();
    let bytes = prepared.pdf.len();
    let pages = prepared.summaries.len();
    let check: Vec<usize> = check.into_iter().map(|p| p + 1).collect();
    let token = state
        .print_page
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keep_checked(prepared, check.clone());
    Ok(PrintPreview {
        token,
        svg: view.svg,
        width_pt: view.width_pt,
        height_pt: view.height_pt,
        summary,
        suggested_name,
        bytes,
        pages,
        check_pages: check,
    })
}

/// The map's own tile client as the printer uses it: every tile under the consent the request
/// began with, so switching online maps off stops a print that is still downloading.
struct PrintTiles<'a> {
    client: std::sync::Arc<tiles::TileClient>,
    source: tiles::Source,
    consent: &'a tiles::Consent,
    epoch: u64,
}

impl print::imagery::TileSource for PrintTiles<'_> {
    fn max_zoom(&self) -> u32 {
        self.source.max_zoom()
    }
    fn floor_zoom(&self) -> Option<u32> {
        self.source.world_zoom()
    }
    fn fetch(&self, z: u32, x: u32, y: u32) -> Result<print::imagery::Fetched, String> {
        let key = tiles::TileKey::new(self.source, z, x, y).map_err(|e| e.to_string())?;
        let allowed = || self.consent.allows(self.source, self.epoch);
        match self.client.tile_if(key, &allowed) {
            Ok(bytes) => Ok(print::imagery::Fetched::Image(bytes)),
            Err(tiles::TileError::Missing) => Ok(print::imagery::Fetched::Missing),
            Err(e) => Err(e.to_string()),
        }
    }
    fn forget(&self, z: u32, x: u32, y: u32) {
        if let Ok(key) = tiles::TileKey::new(self.source, z, x, y) {
            self.client.forget(key);
        }
    }
}

/// The map a print asked for and the online-maps consent it was asked under. Taken when the
/// command arrives, before it waits for the library or another print, so turning online maps off
/// (even if they are turned on again) while it waits stops it: every tile checks this grant.
enum PrintGrant {
    Tiles {
        source: tiles::Source,
        /// Labels drawn over the imagery (Esri's hybrid map).
        labels: Option<tiles::Source>,
        custom_id: Option<String>,
        epoch: u64,
    },
    /// Google's embedded map, which needs every online map allowed.
    Google { epoch: u64 },
}

/// Whether a print names one of Google's embedded maps, which are captured from the window.
fn is_google(source: &str) -> bool {
    matches!(source, "google" | "google-map" | "google-terrain")
}

fn print_grant(
    consent: &tiles::Consent,
    choice: &print::imagery::ImageryChoice,
) -> CmdResult<PrintGrant> {
    if is_google(&choice.source) {
        let epoch = consent
            .begin_all()
            .ok_or_else(|| tiles::TileError::NotPermitted.to_string())?;
        return Ok(PrintGrant::Google { epoch });
    }
    let (source, labels, custom_id) = match tiles::parse_custom_name(&choice.source) {
        Some(id) => (tiles::Source::Custom, None, Some(id.to_string())),
        None => {
            let (source, labels) =
                print::imagery::print_layers(&choice.source).ok_or("Unknown map source.")?;
            (source, labels, None)
        }
    };
    let epoch = consent
        .begin(source)
        .filter(|_| labels.is_none_or(|l| consent.begin(l).is_some()))
        .ok_or_else(|| tiles::TileError::NotPermitted.to_string())?;
    Ok(PrintGrant::Tiles {
        source,
        labels,
        custom_id,
        epoch,
    })
}

/// Puts the chosen online map's imagery under every page, with its credit. The window names the
/// map the way its map layer does; the address, any key and the credit come from native state.
/// Returns the pages (from 0) to check before saving: Google pictures that may not show the map.
fn add_imagery(
    state: &AppState,
    draft: &mut print::job::Draft,
    choice: &print::imagery::ImageryChoice,
    grant: PrintGrant,
    meter: &Meter,
) -> CmdResult<Vec<usize>> {
    use print::imagery;
    let (source, labels, custom_id, epoch) = match grant {
        PrintGrant::Google { epoch } => return add_google(state, draft, choice, epoch),
        PrintGrant::Tiles {
            source,
            labels,
            custom_id,
            epoch,
        } => (source, labels, custom_id, epoch),
    };
    let dpi = imagery::PRINT_DPI;
    if source.key_owner() == Some(tiles::Source::MapTiler) {
        imagery::maptiler_allows(&draft.scenes, choice.plan_prints, dpi)?;
    }
    if !state.consent.allows(source, epoch) {
        return Err(tiles::TileError::NotPermitted.to_string());
    }
    let (client, credit) = match custom_id.as_deref() {
        Some(id) => {
            let info = state
                .tiles
                .custom_info()
                .filter(|c| c.id == id)
                .ok_or_else(|| tiles::TileError::StaleSource.to_string())?;
            (state.tiles.get_custom(id), info.credit)
        }
        None => (
            state.tiles.get(source),
            imagery::credit(labels.unwrap_or(source)).to_string(),
        ),
    };
    let tiles = PrintTiles {
        client: client.map_err(|e| e.to_string())?,
        source,
        consent: &state.consent,
        epoch,
    };
    let labels = match labels {
        Some(l) => Some(PrintTiles {
            client: state.tiles.get(l).map_err(|e| e.to_string())?,
            source: l,
            consent: &state.consent,
            epoch,
        }),
        None => None,
    };
    imagery::underlay(
        &mut draft.scenes,
        &tiles,
        labels
            .as_ref()
            .map(|l| l as &dyn print::imagery::TileSource),
        dpi,
        imagery::service_name(source),
        &credit,
        imagery::file_tiles(source),
        meter,
    )?;
    Ok(Vec::new())
}

/// Google's map under the pages, from the window pictures taken for exactly this print: the
/// session the window captured for (`choice.capture`), for the same Google map, under the same
/// consent as when it started, with nothing turned off since.
fn add_google(
    state: &AppState,
    draft: &mut print::job::Draft,
    choice: &print::imagery::ImageryChoice,
    epoch: u64,
) -> CmdResult<Vec<usize>> {
    let mut slot = state
        .google_print
        .lock()
        .map_err(|_| "Google's map could not be used.".to_string())?;
    let session = slot
        .as_mut()
        .ok_or("Google's map was not captured for these pages. Make the pages again.")?;
    google_session_fits(&state.consent, session, choice, epoch)?;
    session.finish(
        &mut draft.scenes,
        print::imagery::PRINT_DPI,
        print::imagery::MAX_SIDE_PX,
    )
}

/// The pages a print over Google's map needs captured. The window asks for the same print it
/// will prepare (one page, or a print set) and says where Google's map sits in the window now.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GooglePrintFor {
    print: Option<print::job::PrintRequest>,
    publish: Option<print::publish::PublishRequest>,
    frame: print::google::Frame,
}

/// A print over Google's map, started: its number, which the pictures and the print name, the
/// area and size of each page, and the part of the map pictures keep (left, top, width, height,
/// in CSS pixels from the map's top left).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GooglePrintStarted {
    session: u64,
    pages: Vec<print::google::PagePlan>,
    usable: [f64; 4],
}

/// Starts a print over Google's map: says which area each page shows and at what size, and
/// forgets any pictures taken for an earlier print. Refused unless the print is over Google's map
/// and every online map is allowed; turning online maps off later ends it.
#[tauri::command]
async fn plan_google_print(
    app: tauri::AppHandle,
    request: GooglePrintFor,
) -> CmdResult<GooglePrintStarted> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        request.frame.check()?;
        let (choice, draft) = match (&request.print, &request.publish) {
            (Some(r), None) => (&r.imagery, print::job::draft(&*lock(&state)?, r)?),
            (None, Some(r)) => (
                &r.imagery,
                print::publish::draft_publish(&*lock(&state)?, r)?,
            ),
            _ => return Err("Name one PDF.".to_string()),
        };
        let source = choice
            .as_ref()
            .map(|c| c.source.as_str())
            .filter(|s| is_google(s))
            .ok_or("This PDF is not over Google's map.")?;
        let epoch = state
            .consent
            .begin_all()
            .ok_or_else(|| tiles::TileError::NotPermitted.to_string())?;
        let plans = print::google::plans(
            &draft.scenes,
            print::imagery::PRINT_DPI,
            print::imagery::MAX_SIDE_PX,
        );
        let session = state
            .google_sessions
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        google_view::open(
            &app,
            request.frame.viewport,
            state.isolated_profile.then_some(state.dir.as_path()),
        )?;
        let [ux, uy, uw, uh] = request.frame.usable();
        let [mx, my, _, _] = request.frame.map;
        *state
            .google_print
            .lock()
            .map_err(|_| "Google's map could not be used.".to_string())? = Some(
            print::google::Session::new(session, source, epoch, request.frame, plans.clone()),
        );
        Ok(GooglePrintStarted {
            session,
            pages: plans,
            usable: [ux - mx, uy - my, uw, uh],
        })
    })
    .await
    .map_err(|e| format!("Preparing the pages stopped unexpectedly: {e}"))?
}

/// One picture for a print over Google's map: the print it is for, the page, where Google's map
/// sits in the window now, and the area the map's usable part shows. Which parts of the window
/// are kept is native code's choice, made when the print started.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GoogleCapture {
    session: u64,
    page: usize,
    frame: print::google::Frame,
    bounds: print::google::Bounds,
}

/// Whether the captured `session` is for the print that asks for it (`choice`, whose grant is
/// `epoch`): the same capture and Google map, under the consent it started with, unchanged since.
fn google_session_fits(
    consent: &tiles::Consent,
    session: &print::google::Session,
    choice: &print::imagery::ImageryChoice,
    epoch: u64,
) -> CmdResult<()> {
    if Some(session.id()) != choice.capture || session.source() != choice.source {
        return Err("Google's map was captured for another PDF. Make the pages again.".to_string());
    }
    if session.epoch() != epoch || !consent.allows_all(epoch) {
        return Err(tiles::TileError::NotPermitted.to_string());
    }
    Ok(())
}

/// Whether `session` is the print over Google's map that `capture` is for, still allowed and with
/// the map where it was when it started.
fn google_session_current(
    consent: &tiles::Consent,
    session: Option<&print::google::Session>,
    capture: &GoogleCapture,
) -> CmdResult<()> {
    let session = session
        .filter(|s| s.id() == capture.session)
        .ok_or("This picture is not for the PDF being made. Make the pages again.")?;
    if !consent.allows_all(session.epoch()) {
        return Err(tiles::TileError::NotPermitted.to_string());
    }
    if !session.frame().same(&capture.frame) {
        return Err(print::google::FRAME_CHANGED.to_string());
    }
    Ok(())
}

/// One place for the view to show: the centre and whole zoom step of the app's map.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GoogleShot {
    lng: f64,
    lat: f64,
    zoom: f64,
}

/// What the view for Google's map is to show: the picture to take next, then the ones after it,
/// which load meanwhile. Addresses are made by the view's own page.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GoogleShow {
    session: u64,
    shots: Vec<GoogleShot>,
}

/// Longest wait for Google's page for one view to load and draw.
const GOOGLE_PAGE_WAIT: Duration = Duration::from_secs(22);

/// Has the view show the next picture of a print over Google's map. Answers `Waiting` when
/// Google's page did not load in time, and `Hidden` at once while the window is covered or
/// minimized, for the window to ask again. Checked while waiting, so a print ended or turned off
/// meanwhile stops.
#[tauri::command]
async fn show_google_view(
    app: tauri::AppHandle,
    request: GoogleShow,
) -> CmdResult<google_view::Shown> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let shots = serde_json::to_string(&request.shots).map_err(|e| e.to_string())?;
        let end = Instant::now() + GOOGLE_PAGE_WAIT;
        while Instant::now() < end {
            let source = {
                let slot = state
                    .google_print
                    .lock()
                    .map_err(|_| "Google's map could not be used.".to_string())?;
                let session = slot
                    .as_ref()
                    .filter(|s| s.id() == request.session)
                    .ok_or("This picture is not for the PDF being made. Make the pages again.")?;
                if !state.consent.allows_all(session.epoch()) {
                    return Err(tiles::TileError::NotPermitted.to_string());
                }
                session.source().to_string()
            };
            match google_view::show(&google_view::get(&app)?, &source, &shots)? {
                google_view::Shown::Ready => return Ok(google_view::Shown::Ready),
                google_view::Shown::Hidden => {
                    std::thread::sleep(Duration::from_millis(250));
                    return Ok(google_view::Shown::Hidden);
                }
                google_view::Shown::Waiting => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        Ok(google_view::Shown::Waiting)
    })
    .await
    .map_err(|e| format!("Showing Google's map stopped unexpectedly: {e}"))?
}

/// Closes the view for Google's map once its pictures are taken, or the capture has failed. The
/// pictures stay for the print that asks for them.
#[tauri::command]
async fn end_google_print(app: tauri::AppHandle) {
    google_view::close(&app);
}

/// Takes a picture of the view and keeps the map's part of it, and Google's credit line, for one
/// page of the print that `plan_google_print` started. Says false, keeping nothing, while Google's
/// map is still drawing: the window then asks again. The picture itself never leaves native code. Checked again once the picture is taken, so a print started, ended or turned off
/// meanwhile never gets it.
#[tauri::command]
async fn capture_google_view(app: tauri::AppHandle, capture: GoogleCapture) -> CmdResult<bool> {
    {
        let state = app.state::<AppState>();
        let slot = state
            .google_print
            .lock()
            .map_err(|_| "Google's map could not be used.".to_string())?;
        google_session_current(&state.consent, slot.as_ref(), &capture)?;
    }
    let shot = snapshot::take(&google_view::get(&app)?).await?;
    tauri::async_runtime::spawn_blocking(move || {
        // Covered or minimized while the picture was taken: it may be blank, so it is not counted.
        if !google_view::steady(&google_view::get(&app)?)? {
            return Ok(false);
        }
        let state = app.state::<AppState>();
        let mut slot = state
            .google_print
            .lock()
            .map_err(|_| "Google's map could not be used.".to_string())?;
        google_session_current(&state.consent, slot.as_ref(), &capture)?;
        let session = slot
            .as_mut()
            .ok_or("No PDF over Google's map is being made.")?;
        let frame = *session.frame();
        let (part, credit) = frame.parts(&shot, cfg!(target_os = "macos"))?;
        if !session.settled(capture.page, &part, capture.bounds, &credit) {
            return Ok(false);
        }
        session.add(capture.page, &part, capture.bounds, credit)?;
        Ok(true)
    })
    .await
    .map_err(|e| format!("Capturing the map stopped unexpectedly: {e}"))?
}

/// Puts the kept logo on every page that asks for it.
fn set_logo(
    state: &AppState,
    draft: &mut print::job::Draft,
    asked: &print::PageItems,
) -> CmdResult<()> {
    let Some(asked) = asked.logo else {
        return Ok(());
    };
    let logo = print::logo::load(&state.dir)?.ok_or("Choose a logo file first.")?;
    for scene in &mut draft.scenes {
        scene.items.logo = Some((asked.side, logo.clone()));
    }
    Ok(())
}

/// Puts each photo's name, and its picture where the page can carry pictures, on every page. A
/// picture that cannot be read leaves an empty box; a page is never refused for one.
fn set_pictures(
    state: &AppState,
    draft: &mut print::job::Draft,
    asked: &print::PageItems,
) -> CmdResult<()> {
    if !asked.pictures {
        return Ok(());
    }
    let names = lock(state)?
        .photo_names(&draft.photo_ids())
        .map_err(|e| e.to_string())?;
    draft.set_pictures(names, |id| {
        thumbs::get(&state.store, &state.thumbs_dir, id)
            .ok()
            .and_then(print::Jpeg::from_bytes)
    });
    Ok(())
}

/// Asks for a picture file and keeps a copy of it as the logo. `None` when the picker is closed.
#[tauri::command]
async fn choose_print_logo(
    app: tauri::AppHandle,
    window: tauri::Window,
) -> CmdResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose a logo")
            .add_filter(
                "PNG or JPEG picture",
                &["png", "jpg", "jpeg", "PNG", "JPG", "JPEG"],
            )
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        let logo = print::logo::choose(&app.state::<AppState>().dir, &path)?;
        Ok(Some(print::preview::jpeg_address(&logo)))
    })
    .await
    .map_err(|e| format!("Choosing the logo stopped unexpectedly: {e}"))?
}

/// The kept logo as the window shows it, or `None`.
#[tauri::command]
async fn print_logo(app: tauri::AppHandle) -> CmdResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let logo = print::logo::load(&app.state::<AppState>().dir)?;
        Ok(logo.map(|l| print::preview::jpeg_address(&l)))
    })
    .await
    .map_err(|e| format!("Reading the logo stopped unexpectedly: {e}"))?
}

#[tauri::command]
async fn remove_print_logo(app: tauri::AppHandle) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || print::logo::remove(&app.state::<AppState>().dir))
        .await
        .map_err(|e| format!("Removing the logo stopped unexpectedly: {e}"))?
}

/// Composes the page from the library as it is now (refusing it if anything differs from what
/// the window showed) and keeps the PDF for saving. A newer page replaces an older one. Refused
/// while another page is being made or saved. `progress` hears how much of the work is done, as
/// for `prepare_publish`.
#[tauri::command]
async fn prepare_print(
    app: tauri::AppHandle,
    request: print::job::PrintRequest,
    progress: Channel<print::progress::Progress>,
) -> CmdResult<PrintPreview> {
    let grant = {
        let state = app.state::<AppState>();
        let consent = &state.consent;
        request
            .imagery
            .as_ref()
            .map(|c| print_grant(consent, c))
            .transpose()?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _admitted = print_admit(&state.print_busy)?;
        // The library lock covers reading only; map imagery downloads without it.
        let mut draft = print::job::draft(&*lock(&state)?, &request)?;
        set_logo(&state, &mut draft, &request.items)?;
        set_pictures(&state, &mut draft, &request.items)?;
        let meter = Meter::new(move |p| {
            let _ = progress.send(p);
        });
        meter.expect(draft.scenes.len() * print::progress::PAGE + print::progress::LAST);
        let check = match (&request.imagery, grant) {
            (Some(choice), Some(grant)) => add_imagery(&state, &mut draft, choice, grant, &meter)?,
            _ => Vec::new(),
        };
        keep_print(&state, draft.render_with(&meter)?, check)
    })
    .await
    .map_err(|e| format!("Preparing the page stopped unexpectedly: {e}"))?
}

/// Composes every included area of a print set into one file, as `prepare_print` does for one
/// page, and keeps it for saving. Saving uses `save_print`. `progress` hears how much of the work
/// is done; it never says all of it, since only the answer means the pages are ready.
#[tauri::command]
async fn prepare_publish(
    app: tauri::AppHandle,
    request: print::publish::PublishRequest,
    progress: Channel<print::progress::Progress>,
) -> CmdResult<PrintPreview> {
    let grant = {
        let state = app.state::<AppState>();
        let consent = &state.consent;
        request
            .imagery
            .as_ref()
            .map(|c| print_grant(consent, c))
            .transpose()?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _admitted = print_admit(&state.print_busy)?;
        let mut draft = print::publish::draft_publish(&*lock(&state)?, &request)?;
        set_logo(&state, &mut draft, &request.items)?;
        set_pictures(&state, &mut draft, &request.items)?;
        let meter = Meter::new(move |p| {
            let _ = progress.send(p);
        });
        meter.expect(draft.scenes.len() * print::progress::PAGE + print::progress::LAST);
        let check = match (&request.imagery, grant) {
            (Some(choice), Some(grant)) => add_imagery(&state, &mut draft, choice, grant, &meter)?,
            _ => Vec::new(),
        };
        keep_print(&state, draft.render_with(&meter)?, check)
    })
    .await
    .map_err(|e| format!("Preparing the pages stopped unexpectedly: {e}"))?
}

/// One page of the file being previewed, drawn from the bytes that saving writes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrintPagePreview {
    svg: String,
    width_pt: f64,
    height_pt: f64,
    summary: print::Summary,
}

#[tauri::command]
async fn print_page_preview(
    app: tauri::AppHandle,
    token: u64,
    page: usize,
) -> CmdResult<PrintPagePreview> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _admitted = print_admit(&state.print_busy)?;
        let (view, summary) = state
            .print_page
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .page(token, page)?;
        Ok(PrintPagePreview {
            svg: view.svg,
            width_pt: view.width_pt,
            height_pt: view.height_pt,
            summary,
        })
    })
    .await
    .map_err(|e| format!("Drawing the page stopped unexpectedly: {e}"))?
}

/// What saving asks when Google's map may not have drawn on some pages (from 1); `None` when
/// there are none.
fn check_question(pages: &[usize]) -> Option<String> {
    let list = match pages {
        [] => return None,
        [one] => format!("page {one}"),
        [rest @ .., last] => format!(
            "pages {} and {last}",
            rest.iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Some(format!(
        "Google's map looked blank in part of {list}: it may not have finished drawing, or it \
         may be open water or empty land there. Check {} in the preview before saving. Save \
         anyway?",
        if pages.len() == 1 {
            "that page"
        } else {
            "those pages"
        }
    ))
}

/// Saves the previewed page named by `token`. Opens the native save dialog; if a file is at the
/// chosen name, asks in a dialog of the app's own whether to replace that file, and replaces it
/// only if it is still the file that was found. The window never sends a path. Returns `None`
/// when the person closes the save dialog or chooses not to replace. While it runs, no page can
/// be made or saved, so the bytes copied at the start are the ones written. A single page never
/// takes the library lock. A published set takes it briefly to check the set before the dialog,
/// and again for the last check and the write; it is never held while a dialog is open.
#[tauri::command]
async fn save_print(
    app: tauri::AppHandle,
    window: tauri::Window,
    token: u64,
) -> CmdResult<Option<print::job::Saved>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _admitted = print_admit(&state.print_busy)?;
        let saving = state
            .print_page
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .copy(token)?;
        // Checked now so a stale set is refused before the person picks a file; the lock is
        // dropped at the end of this statement.
        drop(saving.hold_if_bound(&state.store)?);
        // Asked here, by native code, so a file with pages to check is never saved unasked.
        if let Some(question) = check_question(&saving.check) {
            let save = app
                .dialog()
                .message(question)
                .title("Check Google's map first")
                .kind(tauri_plugin_dialog::MessageDialogKind::Warning)
                .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                    "Save anyway".into(),
                    "Cancel".into(),
                ))
                .parent(&window)
                .blocking_show();
            if !save {
                return Ok(None);
            }
        }
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Save the map as PDF")
            .set_file_name(&saving.suggested_name)
            .add_filter("PDF", &["pdf"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        let dest = match print::job::Destination::chosen(&path)? {
            print::job::Chosen::New(dest) => dest,
            print::job::Chosen::Existing(existing) => {
                // Asked here, after the file was found and recorded, whatever the save dialog
                // asked: only this exact file is replaced, and only on this answer.
                let replace = app
                    .dialog()
                    .message(format!(
                        "A file named \"{}\" is already in that folder. Replace it with this \
                         map? The file it replaces cannot be recovered from the app.",
                        existing.name()
                    ))
                    .title("Replace the file?")
                    .kind(tauri_plugin_dialog::MessageDialogKind::Warning)
                    .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                        "Replace".into(),
                        "Cancel".into(),
                    ))
                    .parent(&window)
                    .blocking_show();
                if !replace {
                    return Ok(None);
                }
                existing.confirmed()
            }
        };
        // For a published set, held through the write; for a single page, no lock at all.
        let _held = saving.hold_if_bound(&state.store)?;
        print::job::publish(&saving.pdf, &dest).map(Some)
    })
    .await
    .map_err(|e| format!("Saving the page stopped unexpectedly: {e}"))?
}

/// The library's source folders with how many photos and drawings each holds and how many are missing.
#[tauri::command]
fn list_roots(state: tauri::State<'_, AppState>) -> CmdResult<Vec<catalog::RootInfo>> {
    lock(&state)?.roots().map_err(|e| e.to_string())
}

/// Opens the native folder picker and points source folder `root_id` at the chosen folder if the
/// photos there are the same files. Returns `None` when the picker is closed. Waits for any
/// import or export to finish first.
#[tauri::command]
async fn relink_root(
    app: tauri::AppHandle,
    window: tauri::Window,
    root_id: i64,
) -> CmdResult<Option<relink::Relinked>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose the folder these files moved to")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let dest = picked.into_path().map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
        relink::relink(&state.store, root_id, &dest).map(Some)
    })
    .await
    .map_err(|e| format!("The relink stopped unexpectedly: {e}"))?
}

/// Opens the native file picker for a DWG, ASCII DXF or LandXML drawing and adds it to the library, or refreshes
/// it if it is already there. The file is only read. Returns `None` when the picker is closed.
#[tauri::command]
async fn import_drawing(
    app: tauri::AppHandle,
    window: tauri::Window,
) -> CmdResult<Option<drawing_import::Imported>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose a drawing")
            .add_filter("Drawing (DWG, DXF or LandXML)", drawing_import::EXTENSIONS)
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let file = picked.into_path().map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
        let resources = app.path().resource_dir().map_err(|e| e.to_string())?;
        drawing_import::import(&state.store, &file, &dwg::converter_in(&resources)).map(Some)
    })
    .await
    .map_err(|e| format!("The drawing import stopped unexpectedly: {e}"))?
}

/// Every drawing in the library with its display settings, without geometry.
#[tauri::command]
fn list_drawings(state: tauri::State<'_, AppState>) -> CmdResult<Vec<drawing_store::DrawingInfo>> {
    lock(&state)?.drawings().map_err(|e| e.to_string())
}

/// The stored geometry of one drawing, in the drawing's own coordinates.
#[tauri::command]
fn drawing_geometry(state: tauri::State<'_, AppState>, id: i64) -> CmdResult<Vec<cad::Feature>> {
    lock(&state)?
        .drawing_geometry(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| StoreError::UnknownId(id).to_string())
}

#[tauri::command]
fn set_drawing_visible(state: tauri::State<'_, AppState>, id: i64, visible: bool) -> CmdResult<()> {
    lock(&state)?
        .set_drawing_visible(id, visible)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_drawing_opacity(state: tauri::State<'_, AppState>, id: i64, opacity: f64) -> CmdResult<()> {
    lock(&state)?
        .set_drawing_opacity(id, opacity)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_drawing_layer_visible(
    state: tauri::State<'_, AppState>,
    id: i64,
    layer: String,
    visible: bool,
) -> CmdResult<()> {
    lock(&state)?
        .set_drawing_layer_visible(id, &layer, visible)
        .map_err(|e| e.to_string())
}

/// Fits control points without saving anything, so the screen can show the residuals first.
#[tauri::command]
fn preview_registration(
    controls: Vec<cad::register::Control>,
) -> CmdResult<cad::register::Registration> {
    cad::register::solve(&controls).map_err(|e| e.message().to_string())
}

/// Places a drawing on the map from control points. Returns the fit.
#[tauri::command]
fn set_drawing_unit(
    state: tauri::State<'_, AppState>,
    id: i64,
    unit: cad::Units,
    expected_revision: String,
) -> CmdResult<()> {
    lock(&state)?
        .set_drawing_unit(id, unit, &expected_revision)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn register_drawing(
    state: tauri::State<'_, AppState>,
    id: i64,
    controls: Vec<cad::register::Control>,
    expected_revision: String,
) -> CmdResult<cad::register::Registration> {
    lock(&state)?
        .set_drawing_registration(id, &controls, &expected_revision)
        .map_err(|e| e.to_string())
}

/// The coordinate systems a drawing can be placed with, for the picker.
#[tauri::command]
fn list_known_crs() -> Vec<cad::crs::CrsDef> {
    cad::crs::all()
}

/// Catalog systems whose area overlaps a region `[west, south, east, north]`. A suggestion only.
#[tauri::command]
fn suggest_known_crs(region: [f64; 4]) -> Vec<cad::crs::CrsDef> {
    cad::crs::candidates(region)
}

/// Systems that would put a drawing near the library's located photos, ranked. A suggestion only:
/// placing still needs a region or places the person knows.
#[tauri::command]
async fn suggest_crs_for_drawing(
    app: tauri::AppHandle,
    id: i64,
) -> CmdResult<cad::suggest::Suggestions> {
    // One lookup at a time; the ranking is CPU work on a worker, never under the library lock.
    static RUNNING: AtomicBool = AtomicBool::new(false);
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            RUNNING.store(false, Ordering::SeqCst);
        }
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("A lookup is already running. Try again in a moment.".into());
    }
    let release = Release;
    tauri::async_runtime::spawn_blocking(move || {
        let _release = release;
        let state = app.state::<AppState>();
        let input = lock(&state)?
            .suggestion_input(id)
            .map_err(|e| e.to_string())?;
        Ok(input.rank())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Places a drawing with a catalog coordinate system. Refused unless the person's region or known
/// places agree with where the system puts the drawing.
#[tauri::command]
fn place_drawing_with_crs(
    state: tauri::State<'_, AppState>,
    id: i64,
    code: String,
    confirmation: cad::crs::Confirmation,
    expected_revision: String,
) -> CmdResult<cad::crs::KnownPlacement> {
    lock(&state)?
        .set_drawing_known_crs(id, &code, confirmation, &expected_revision)
        .map_err(|e| e.to_string())
}

/// Takes a drawing off the map. Its controls are forgotten; the drawing stays in the library.
#[tauri::command]
fn clear_drawing_registration(state: tauri::State<'_, AppState>, id: i64) -> CmdResult<()> {
    lock(&state)?
        .clear_drawing_registration(id)
        .map_err(|e| e.to_string())
}

/// A registered drawing's geometry as `[longitude, latitude]` points. Fails for an unregistered
/// drawing, which is never drawn.
#[tauri::command]
fn drawing_map_geometry(
    state: tauri::State<'_, AppState>,
    id: i64,
) -> CmdResult<Vec<cad::Feature>> {
    lock(&state)?
        .drawing_map_geometry(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| StoreError::UnknownId(id).to_string())
}

/// Removes a drawing from the library. The file on disk is not touched.
#[tauri::command]
fn remove_drawing(state: tauri::State<'_, AppState>, id: i64) -> CmdResult<()> {
    lock(&state)?.remove_drawing(id).map_err(|e| e.to_string())
}

/// Removes the given photos from the library, all or nothing, and returns how many went. No file
/// is touched, originals or cached previews. Refused at once (not queued) while an import, file
/// check, relink or export is running, so a file job never loses a photo part-way. An export
/// that included any of them has to be opened again.
#[tauri::command]
async fn remove_photos(app: tauri::AppHandle, ids: Vec<i64>) -> CmdResult<usize> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let busy = "Wait for the import, file check, relink or export to finish, then try again.";
        let _ops = match state.file_ops.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return Err(busy.to_string()),
        };
        let running =
            |job: &Mutex<Option<Arc<AtomicBool>>>| job.lock().map(|j| j.is_some()).unwrap_or(true);
        if running(&state.import) || running(&state.export) {
            return Err(busy.to_string());
        }
        let removed = lock(&state)?
            .remove_photos(&ids)
            .map_err(|e| e.to_string())?;
        // An export already started is caught by `export_items`, which refuses removed photos;
        // a preview waiting for its Export click is dropped here.
        let mut pending = state
            .export_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if pending
            .as_ref()
            .is_some_and(|p| p.ids.iter().any(|id| ids.contains(id)))
        {
            *pending = None;
        }
        Ok(removed)
    })
    .await
    .map_err(|e| format!("Removing photos stopped unexpectedly: {e}"))?
}

/// Every project and tag with its member photo ids.
#[tauri::command]
fn list_groups(state: tauri::State<'_, AppState>) -> CmdResult<Vec<organize::PhotoGroup>> {
    lock(&state)?.groups().map_err(|e| e.to_string())
}

#[tauri::command]
fn create_group(
    state: tauri::State<'_, AppState>,
    kind: organize::GroupKind,
    name: String,
) -> CmdResult<organize::PhotoGroup> {
    lock(&state)?
        .create_group(kind, &name)
        .map_err(|e| e.to_string())
}

/// Returns the name as stored.
#[tauri::command]
fn rename_group(
    state: tauri::State<'_, AppState>,
    kind: organize::GroupKind,
    id: i64,
    name: String,
) -> CmdResult<String> {
    lock(&state)?
        .rename_group(kind, id, &name)
        .map_err(|e| e.to_string())
}

/// Removes the project or tag and its links; the photos stay in the library.
#[tauri::command]
fn delete_group(
    state: tauri::State<'_, AppState>,
    kind: organize::GroupKind,
    id: i64,
) -> CmdResult<()> {
    lock(&state)?
        .delete_group(kind, id)
        .map_err(|e| e.to_string())
}

/// Every print set with its areas in sheet order.
#[tauri::command]
fn list_print_sets(state: tauri::State<'_, AppState>) -> CmdResult<Vec<print::areas::PrintSet>> {
    lock(&state)?.print_sets().map_err(|e| e.to_string())
}

#[tauri::command]
fn create_print_set(
    state: tauri::State<'_, AppState>,
    name: String,
) -> CmdResult<print::areas::PrintSet> {
    lock(&state)?
        .create_print_set(&name)
        .map_err(|e| e.to_string())
}

/// Returns the name as stored.
#[tauri::command]
fn rename_print_set(state: tauri::State<'_, AppState>, id: i64, name: String) -> CmdResult<String> {
    lock(&state)?
        .rename_print_set(id, &name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_print_set_project(
    state: tauri::State<'_, AppState>,
    id: i64,
    project: Option<i64>,
) -> CmdResult<()> {
    lock(&state)?
        .set_print_set_project(id, project)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_print_set_view(
    state: tauri::State<'_, AppState>,
    id: i64,
    view: print::setview::SetView,
) -> CmdResult<()> {
    lock(&state)?
        .save_print_set_view(id, &view)
        .map_err(|e| e.to_string())
}

/// Removes the set and its areas; nothing else changes.
#[tauri::command]
fn delete_print_set(state: tauri::State<'_, AppState>, id: i64) -> CmdResult<()> {
    lock(&state)?
        .delete_print_set(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn add_print_area(
    state: tauri::State<'_, AppState>,
    set_id: i64,
    area: print::areas::AreaInput,
) -> CmdResult<print::areas::PrintArea> {
    lock(&state)?
        .add_print_area(set_id, &area)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_print_area(
    state: tauri::State<'_, AppState>,
    id: i64,
    area: print::areas::AreaInput,
) -> CmdResult<print::areas::PrintArea> {
    lock(&state)?
        .update_print_area(id, &area)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_print_area(state: tauri::State<'_, AppState>, id: i64) -> CmdResult<()> {
    lock(&state)?
        .delete_print_area(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn duplicate_print_area(
    state: tauri::State<'_, AppState>,
    id: i64,
) -> CmdResult<print::areas::PrintArea> {
    lock(&state)?
        .duplicate_print_area(id)
        .map_err(|e| e.to_string())
}

/// Puts a set's areas in the given order, which must list each of them once.
#[tauri::command]
fn reorder_print_areas(
    state: tauri::State<'_, AppState>,
    set_id: i64,
    ids: Vec<i64>,
) -> CmdResult<()> {
    lock(&state)?
        .reorder_print_areas(set_id, &ids)
        .map_err(|e| e.to_string())
}

/// Adds or removes the listed photos, all or nothing. Returns how many links changed.
#[tauri::command]
fn set_group_members(
    state: tauri::State<'_, AppState>,
    kind: organize::GroupKind,
    id: i64,
    photo_ids: Vec<i64>,
    member: bool,
) -> CmdResult<usize> {
    lock(&state)?
        .set_group_members(kind, id, &photo_ids, member)
        .map_err(|e| e.to_string())
}

/// Cancels a staged restore; the current library stays as it is.
#[tauri::command]
fn discard_restore(state: tauri::State<'_, AppState>) -> CmdResult<()> {
    restore::discard(&state.dir)
}

/// Opens the OpenStreetMap copyright page in the browser. Takes no input: the address is fixed.
#[tauri::command]
fn open_osm_copyright() -> CmdResult<()> {
    link::open_osm_copyright()
}

/// Opens MapTiler's home page, which its credit links to. Takes no input: the address is fixed.
#[tauri::command]
fn open_maptiler() -> CmdResult<()> {
    link::open_maptiler()
}

/// Re-checks that each original still exists with its recorded size.
#[tauri::command]
async fn check_files(app: tauri::AppHandle) -> CmdResult<catalog::CatalogCounts> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
        import::check_files(&state.store).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Bench runs only: prints the renderer's timings for the measurement script to read.
#[tauri::command]
fn report_metrics(state: tauri::State<'_, AppState>, metrics: Metrics) {
    if state.bench {
        let since_ready_ms = (metrics.sent_ms - metrics.ready_ms).max(0.0);
        let launch_to_map_ms = state.started.elapsed().as_secs_f64() * 1000.0 - since_ready_ms;
        println!(
            "[pm-metrics] launch_to_map_ms={:.0} page_ready_ms={:.0} frames={} p50_ms={:.1} p95_ms={:.1} max_ms={:.1} webgl2={} rendered={} points={} filter_ui_p50_ms={:.1} filter_idle_p50_ms={:.1} filter_valid={}/{}",
            launch_to_map_ms,
            metrics.ready_ms,
            metrics.frames,
            metrics.p50_ms,
            metrics.p95_ms,
            metrics.max_ms,
            metrics.webgl2,
            metrics.rendered,
            metrics.points,
            metrics.filter_ui_p50_ms,
            metrics.filter_idle_p50_ms,
            metrics.filter_valid,
            metrics.filter_samples
        );
    }
}

/// Synthetic fixture points are seeded only into isolated test profiles, never a real library.
fn open_library(dir: &Path, seed_fixture: bool) -> Result<Store, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let mut store = Store::open(&dir.join("library.sqlite3")).map_err(|e| e.to_string())?;
    if seed_fixture {
        // Only an isolated profile reaches here, so a measurement run may choose its size.
        let n = db::fixture_count(std::env::var("PHOTO_MAPPER_FIXTURES").ok().as_deref());
        store.seed_fixture_n(n).map_err(|e| e.to_string())?;
    }
    Ok(store)
}

pub fn run() {
    let started = Instant::now();
    let started_at = std::time::SystemTime::now();
    // Resolve an isolated profile before Tauri starts, so a rejected one exits cleanly with a
    // message instead of a setup panic, and before the WebView creates any data folder.
    let requested = std::env::var_os("PHOTO_MAPPER_PROFILE");
    let isolated_dir = match requested {
        None => None,
        Some(path) => match profile::library_dir(Some(&path), &std::env::temp_dir(), || {
            unreachable!("only called without a request")
        }) {
            Ok((dir, _)) => Some(dir),
            Err(message) => {
                eprintln!("{message}");
                std::process::exit(2);
            }
        },
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // Everything that can stop the library opening is in this one step, so each failure
            // reaches the dialog below.
            let started_up = (|| {
                let (dir, isolated) = match &isolated_dir {
                    Some(dir) => (dir.clone(), true),
                    None => (
                        app.path()
                            .app_data_dir()
                            .map_err(|e| format!("Could not find the library folder: {e}"))?,
                        false,
                    ),
                };
                std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("Could not create the library folder: {e}"))?;
                // First, before anything restores, moves or opens the library.
                let library_lock = lock::acquire(&dir)?;
                // Before the library opens: a staged restore replaces it, keeping the old one aside.
                let restored = restore::apply_pending(&dir, &restore::now_stamp())?;
                let store = open_library(&dir, isolated).map_err(|e| e.to_string())?;
                // Only once the library has opened, so a start that fails keeps the marker. The
                // lock proves that the app that left it has stopped.
                let interrupted = export::recover_interrupted(&dir, started_at);
                Ok::<_, String>((dir, isolated, library_lock, restored, interrupted, store))
            })();
            let (dir, isolated, library_lock, restored, interrupted_export, store) =
                match started_up {
                    Ok(parts) => parts,
                    Err(message) => {
                        // Without a window the person would see nothing at all. Say why, then quit.
                        eprintln!("{message}");
                        let handle = app.handle().clone();
                        app.dialog()
                            .message(message)
                            .title("Photo Mapper cannot open the library")
                            .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                            .show(move |_| handle.exit(1));
                        return Ok(());
                    }
                };
            // An unreadable setting counts as off.
            let consent = tiles::Consent::new(store.online_scope().unwrap_or(tiles::Scope::Off));
            app.manage(AppState {
                store: Mutex::new(store),
                started,
                bench: isolated && std::env::var_os("PHOTO_MAPPER_BENCH").is_some(),
                isolated_profile: isolated,
                import: Mutex::new(None),
                export: Mutex::new(None),
                export_pending: Mutex::new(None),
                print_page: Mutex::new(PrintSlot::default()),
                print_busy: AtomicBool::new(false),
                google_print: Mutex::new(None),
                google_sessions: std::sync::atomic::AtomicU64::new(0),
                _lock: library_lock,
                dir: dir.clone(),
                restored,
                interrupted_export,
                backup: AtomicBool::new(false),
                thumbs_dir: dir.join("thumbs"),
                file_ops: Mutex::new(()),
                tiles: tiles::Clients::new(&dir),
                consent,
            });
            // The window is built here rather than from config so that an isolated profile also
            // holds the WebView's own data (WebView2 and WebKitGTK caches, storage).
            let config = app
                .config()
                .app
                .windows
                .first()
                .ok_or("no window configured")?
                .clone();
            let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?
                .initialization_script(include_str!("../freeze-main-frame.js"))
                .initialization_script_for_all_frames(include_str!("../google-frame.js"));
            if isolated {
                window = window.data_directory(dir.join("webview"));
                // WKWebView has no data directory: a per-profile data store keeps an isolated run's
                // web storage apart from the normal one (macOS 14+; older versions use the default).
                #[cfg(target_os = "macos")]
                {
                    window = window.profile_identifier(profile::webview_store_id(&dir));
                }
            }
            let _window = window.build()?;
            #[cfg(windows)]
            window_icon::keep_sized(&_window)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_points,
            set_flag,
            report_metrics,
            import_photos,
            cancel_import,
            export_preview,
            export_photos,
            cancel_export,
            check_files,
            thumbnail,
            photo_view,
            online_maps,
            set_online_maps,
            online_tile,
            clear_tile_cache,
            custom_imagery,
            set_custom_imagery,
            remove_custom_imagery,
            map_keys,
            set_map_key,
            remove_map_key,
            clear_map_key_tiles,
            maptiler_logo,
            open_maptiler,
            backup_library,
            restore_state,
            stage_restore,
            discard_restore,
            list_roots,
            relink_root,
            open_osm_copyright,
            import_drawing,
            list_drawings,
            drawing_geometry,
            set_drawing_visible,
            set_drawing_opacity,
            set_drawing_layer_visible,
            remove_drawing,
            list_groups,
            create_group,
            rename_group,
            delete_group,
            set_group_members,
            remove_photos,
            preview_registration,
            register_drawing,
            set_drawing_unit,
            list_known_crs,
            suggest_known_crs,
            suggest_crs_for_drawing,
            place_drawing_with_crs,
            clear_drawing_registration,
            drawing_map_geometry,
            prepare_print,
            save_print,
            choose_print_logo,
            print_logo,
            remove_print_logo,
            list_print_sets,
            create_print_set,
            rename_print_set,
            delete_print_set,
            set_print_set_project,
            save_print_set_view,
            add_print_area,
            update_print_area,
            delete_print_area,
            duplicate_print_area,
            reorder_print_areas,
            prepare_publish,
            print_page_preview,
            plan_google_print,
            show_google_view,
            end_google_print,
            capture_google_view,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Photo Mapper");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Gps, NewPhoto};
    use crate::test_support::Scratch;

    #[test]
    fn a_print_waiting_while_maps_go_off_and_on_again_sends_nothing() {
        use print::imagery::TileSource;
        let dir = Scratch::new("print-grant");
        let consent = tiles::Consent::new(tiles::Scope::All);
        let choice = print::imagery::ImageryChoice {
            source: "osm".into(),
            plan_prints: false,
            capture: None,
        };
        // Taken when the command arrives, before it waits for the library or another print.
        let grant = print_grant(&consent, &choice).unwrap();
        // While it waits, the person turns online maps off and on again.
        consent.set(tiles::Scope::Off, || Ok::<(), ()>(())).unwrap();
        consent.set(tiles::Scope::All, || Ok::<(), ()>(())).unwrap();
        assert!(
            consent.begin(tiles::Source::Osm).is_some(),
            "a new print may start"
        );
        let PrintGrant::Tiles { source, epoch, .. } = grant else {
            panic!("a tile grant");
        };
        let clients = tiles::Clients::new(dir.path());
        let old = PrintTiles {
            client: clients.get(source).unwrap(),
            source,
            consent: &consent,
            epoch,
        };
        // Refused before any request: tile_if checks the grant before the cache and the network.
        for (z, x, y) in [(3, 1, 2), (10, 163, 395), (16, 10_485, 25_340)] {
            assert_eq!(
                old.fetch(z, x, y),
                Err(tiles::TileError::NotPermitted.to_string())
            );
        }
        // With maps off, the print is refused when it arrives.
        consent.set(tiles::Scope::Off, || Ok::<(), ()>(())).unwrap();
        assert!(print_grant(&consent, &choice).is_err());
    }

    #[test]
    fn a_print_over_esri_hybrid_takes_the_imagery_and_its_labels_and_terrain_is_googles() {
        let consent = tiles::Consent::new(tiles::Scope::All);
        let choice = |source: &str| print::imagery::ImageryChoice {
            source: source.into(),
            plan_prints: false,
            capture: None,
        };
        match print_grant(&consent, &choice("esri-hybrid")).unwrap() {
            PrintGrant::Tiles { source, labels, .. } => {
                assert_eq!(source, tiles::Source::Esri);
                assert_eq!(labels, Some(tiles::Source::EsriLabels));
            }
            PrintGrant::Google { .. } => panic!("a tile grant"),
        }
        match print_grant(&consent, &choice("maptiler-topo")).unwrap() {
            PrintGrant::Tiles { source, labels, .. } => {
                assert_eq!(source, tiles::Source::MapTilerTopo);
                assert_eq!(labels, None);
            }
            PrintGrant::Google { .. } => panic!("a tile grant"),
        }
        assert!(matches!(
            print_grant(&consent, &choice("google-terrain")).unwrap(),
            PrintGrant::Google { .. }
        ));
        assert!(print_grant(&consent, &choice("esri-labels")).is_err());
        // Only the two services take a key; their other maps do not.
        assert_eq!(keyed_service("esri"), Ok(tiles::Source::Esri));
        assert!(keyed_service("maptiler-topo").is_err());
        assert!(keyed_service("esri-outdoor").is_err());
        consent
            .set(tiles::Scope::Street, || Ok::<(), ()>(()))
            .unwrap();
        assert!(print_grant(&consent, &choice("esri-hybrid")).is_err());
    }

    fn google_session(id: u64, epoch: u64) -> print::google::Session {
        let frame = print::google::Frame {
            map: [0.0, 0.0, 476.0, 348.0],
            viewport: [800.0, 600.0],
        };
        print::google::Session::new(id, "google", epoch, frame, Vec::new())
    }

    fn google_capture(session: u64, map: [f64; 4]) -> GoogleCapture {
        GoogleCapture {
            session,
            page: 0,
            frame: print::google::Frame {
                map,
                viewport: [800.0, 600.0],
            },
            bounds: print::google::Bounds {
                west: 0.0,
                south: 0.0,
                east: 1.0,
                north: 0.5,
            },
        }
    }

    #[test]
    fn a_google_picture_reaches_only_the_print_it_was_taken_for() {
        // #186 G3: a picture taken while another print started, while maps were turned off and
        // on, or after the window changed never reaches the print being made.
        let consent = tiles::Consent::new(tiles::Scope::All);
        let epoch = consent.begin_all().unwrap();
        let map = [0.0, 0.0, 476.0, 348.0];
        let current = google_session(2, epoch);
        assert!(google_session_current(&consent, Some(&current), &google_capture(2, map)).is_ok());
        // Print 1's picture arrives after print 2 replaced it.
        let err =
            google_session_current(&consent, Some(&current), &google_capture(1, map)).unwrap_err();
        assert!(err.contains("not for the PDF being made"), "{err}");
        assert!(google_session_current(&consent, None, &google_capture(2, map)).is_err());
        // The window was made wider.
        let wider = [0.0, 0.0, 676.0, 348.0];
        let err = google_session_current(&consent, Some(&current), &google_capture(2, wider))
            .unwrap_err();
        assert!(err.contains("changed size"), "{err}");
        // Maps turned off and on again.
        consent.set(tiles::Scope::Off, || Ok::<(), ()>(())).unwrap();
        consent.set(tiles::Scope::All, || Ok::<(), ()>(())).unwrap();
        assert!(google_session_current(&consent, Some(&current), &google_capture(2, map)).is_err());
        // Street maps only: Google's map is not allowed at all.
        consent
            .set(tiles::Scope::Street, || Ok::<(), ()>(()))
            .unwrap();
        assert!(consent.begin_all().is_none());
    }

    #[test]
    fn a_print_uses_only_its_own_google_capture_under_unchanged_consent() {
        let consent = tiles::Consent::new(tiles::Scope::All);
        let epoch = consent.begin_all().unwrap();
        let session = google_session(5, epoch);
        let choice = |source: &str, capture| print::imagery::ImageryChoice {
            source: source.into(),
            plan_prints: false,
            capture,
        };
        let grant = match print_grant(&consent, &choice("google", Some(5))).unwrap() {
            PrintGrant::Google { epoch } => epoch,
            PrintGrant::Tiles { .. } => panic!("a Google grant"),
        };
        assert!(google_session_fits(&consent, &session, &choice("google", Some(5)), grant).is_ok());
        // Another capture, none at all, or the street map captured for the satellite one.
        for wrong in [
            choice("google", Some(4)),
            choice("google", None),
            choice("google-map", Some(5)),
        ] {
            let err = google_session_fits(&consent, &session, &wrong, grant).unwrap_err();
            assert!(err.contains("another PDF"), "{err}");
        }
        // Maps turned off and on between the capture and the print.
        consent.set(tiles::Scope::Off, || Ok::<(), ()>(())).unwrap();
        consent.set(tiles::Scope::All, || Ok::<(), ()>(())).unwrap();
        let later = consent.begin_all().unwrap();
        assert!(
            google_session_fits(&consent, &session, &choice("google", Some(5)), later).is_err()
        );
        assert!(
            google_session_fits(&consent, &session, &choice("google", Some(5)), grant).is_err()
        );
    }

    #[test]
    fn saving_asks_about_each_page_to_check() {
        assert_eq!(check_question(&[]), None);
        assert!(check_question(&[2]).unwrap().contains("part of page 2:"));
        let q = check_question(&[1, 4, 7]).unwrap();
        assert!(
            q.contains("pages 1, 4 and 7") && q.contains("those pages"),
            "{q}"
        );
    }

    #[test]
    fn a_kept_print_carries_its_pages_to_check_to_saving() {
        let mut slot = PrintSlot::default();
        let prepared = print::job::Prepared {
            pdf: vec![1],
            summaries: Vec::new(),
            suggested_name: "x.pdf".into(),
            binding: None,
        };
        let token = slot.keep_checked(prepared, vec![2]);
        assert_eq!(slot.copy(token).unwrap().check, vec![2]);
    }

    fn photo(rel: &str, hash: &str, gps: Gps) -> NewPhoto {
        NewPhoto {
            rel_path: rel.into(),
            size_bytes: 10,
            content_hash: hash.into(),
            gps,
            captured: None,
            make: None,
            model: None,
            orientation: None,
            width: Some(1),
            height: Some(1),
            stamp: None,
        }
    }

    fn prepared(text: &str) -> print::job::Prepared {
        print::job::Prepared {
            pdf: text.as_bytes().to_vec(),
            summaries: vec![print::Summary {
                photos: 0,
                paths: 0,
                map_box: [0.0; 4],
                scale_bar_m: 1.0,
            }],
            suggested_name: "map.pdf".into(),
            binding: None,
        }
    }

    #[test]
    fn each_page_of_the_newest_file_can_be_previewed() {
        let page = print::Scene {
            title: "T".into(),
            subtitle: String::new(),
            attribution: vec![],
            page: print::Page {
                paper: print::Paper::Letter,
                landscape: false,
                margin_pt: 36.0,
            },
            bearing: 0.0,
            extent: print::Extent {
                west: 0.0,
                south: 0.0,
                east: 1.0,
                north: 1.0,
            },
            photos: vec![],
            drawings: vec![],
            backdrop: None,
            map_credit: None,
            outlines: vec![],
            items: Default::default(),
        };
        let (pdf, summaries) = print::render_pages([&page, &page]).unwrap();
        let mut slot = PrintSlot::default();
        let token = slot.keep(print::job::Prepared {
            pdf,
            summaries,
            suggested_name: "map.pdf".into(),
            binding: None,
        });
        assert_eq!(slot.page(token, 1).unwrap().0.width_pt, 612.0);
        assert!(slot.page(token, 2).is_err());
        assert!(slot.page(token + 1, 0).is_err());
    }

    #[test]
    fn only_the_newest_previewed_page_can_be_saved() {
        let mut slot = PrintSlot::default();
        assert!(slot.copy(1).is_err(), "nothing prepared yet");
        let first = slot.keep(prepared("page 1"));
        let second = slot.keep(prepared("page 2"));
        assert!(second > first);
        let kept = slot.copy(second).unwrap();
        assert_eq!(
            (kept.pdf, kept.suggested_name),
            (b"page 2".to_vec(), "map.pdf".to_string())
        );
        assert!(slot.copy(first).is_err());
    }

    #[test]
    fn saving_a_single_page_never_takes_the_library_lock() {
        let dir = Scratch::new("lib-save-lock");
        let (s, r) = print::publish::tests::set_up(&dir);
        let bound = print::publish::prepare_publish(&s, &r).unwrap();
        let store = Mutex::new(s);
        // A poisoned lock fails whoever takes it, so it shows whether a save tried to.
        let _ = std::thread::scope(|t| {
            t.spawn(|| {
                let _g = store.lock().unwrap();
                panic!("poison the library lock");
            })
            .join()
        });
        assert!(store.is_poisoned());
        let mut slot = PrintSlot::default();
        let token = slot.keep(prepared("one page"));
        assert!(slot
            .copy(token)
            .unwrap()
            .hold_if_bound(&store)
            .unwrap()
            .is_none());
        let token = slot.keep(bound);
        assert!(slot.copy(token).unwrap().hold_if_bound(&store).is_err());
    }

    #[test]
    fn a_published_set_that_changed_after_its_preview_cannot_be_saved() {
        use print::areas::AreaInput;
        let dir = Scratch::new("lib-publish-stale");
        let (mut s, r) = print::publish::tests::set_up(&dir);
        let other = s.create_print_set("Other job").unwrap().id;
        let mut slot = PrintSlot::default();
        let token = slot.keep(print::publish::prepare_publish(&s, &r).unwrap());
        assert!(slot.copy(token).unwrap().still_current(&s).is_ok());

        // Another set, or a left-out area that stays left out, changes nothing.
        let input = |name: &str, included: bool| AreaInput {
            bearing: 0.0,
            name: name.into(),
            extent: print::Extent {
                west: 10.0,
                south: 10.0,
                east: 10.1,
                north: 10.1,
            },
            paper: print::Paper::A4,
            margin: print::areas::DEFAULT_MARGIN,
            landscape: false,
            scale: None,
            included,
        };
        s.add_print_area(other, &input("Elsewhere", true)).unwrap();
        let areas = s.print_set(r.set_id).unwrap().areas;
        let skipped = areas.iter().find(|a| !a.included).unwrap().id;
        s.update_print_area(skipped, &input("Still skipped", false))
            .unwrap();
        assert!(slot.copy(token).unwrap().still_current(&s).is_ok());

        // An included area edited after the preview: refused, and again on retry.
        s.update_print_area(areas[0].id, &input("North", true))
            .unwrap();
        for _ in 0..2 {
            let err = slot.copy(token).unwrap().still_current(&s).unwrap_err();
            assert!(err.contains("Prepare the pages again"), "{err}");
        }
        // Prepared again: the new preview saves, the old one is gone.
        let mut fresh = r.clone();
        fresh.areas[0].revision += 1;
        let again = slot.keep(print::publish::prepare_publish(&s, &fresh).unwrap());
        assert!(slot.copy(again).unwrap().still_current(&s).is_ok());
        assert!(slot.copy(token).is_err());

        // A left-out area put back in, a new order or the set deleted: refused.
        let mut put_back = input("Still skipped", true);
        put_back.name = "Back in".into();
        s.update_print_area(skipped, &put_back).unwrap();
        assert!(slot.copy(again).unwrap().still_current(&s).is_err());
        s.update_print_area(skipped, &input("Out again", false))
            .unwrap();
        assert!(slot.copy(again).unwrap().still_current(&s).is_ok());
        let ids: Vec<i64> = s
            .print_set(r.set_id)
            .unwrap()
            .areas
            .iter()
            .rev()
            .map(|a| a.id)
            .collect();
        s.reorder_print_areas(r.set_id, &ids).unwrap();
        assert!(slot.copy(again).unwrap().still_current(&s).is_err());

        // A single page saves the bytes it previewed, whatever the sets do.
        let page = print::job::tests::request(&s, &[], r.drawings[0].id);
        let single = slot.keep(print::job::prepare(&s, &page).unwrap());
        s.delete_print_set(r.set_id).unwrap();
        assert!(slot.copy(single).unwrap().still_current(&s).is_ok());
        assert!(print::publish::still_current(
            &s,
            &print::publish::Binding {
                set_id: r.set_id,
                areas: fresh.areas.clone(),
            }
        )
        .is_err());
    }

    #[test]
    fn print_steps_are_admitted_one_at_a_time_and_released_on_every_exit() {
        let busy = AtomicBool::new(false);
        // A save is running: a prepare and a second save are both refused.
        let saving = print_admit(&busy).unwrap();
        assert!(print_admit(&busy).is_err());
        assert!(print_admit(&busy).is_err());
        drop(saving);
        // A step that fails or is cancelled part way still lets the next one in.
        let failing = |busy: &AtomicBool| -> CmdResult<()> {
            let _admitted = print_admit(busy)?;
            Err("could not compose".into())
        };
        let cancelled = |busy: &AtomicBool| -> CmdResult<Option<()>> {
            let _admitted = print_admit(busy)?;
            Ok(None)
        };
        assert!(failing(&busy).is_err());
        assert_eq!(cancelled(&busy).unwrap(), None);
        assert!(print_admit(&busy).is_ok());
        // A step refused for being busy leaves the running one admitted.
        let running = print_admit(&busy).unwrap();
        assert!(failing(&busy)
            .unwrap_err()
            .contains("already being made or saved"));
        assert!(busy.load(Ordering::Acquire));
        drop(running);
        assert!(!busy.load(Ordering::Acquire));
    }

    #[test]
    fn fixtures_show_only_in_an_empty_isolated_library() {
        let dir = Scratch::new("points");
        let mut store = open_library(dir.path(), true).unwrap();
        let p = map_points(&store, true).unwrap();
        assert_eq!(
            (p.source, p.points.len()),
            (PointSource::Fixtures, FIXTURE_COUNT)
        );
        let p = map_points(&store, false).unwrap();
        assert_eq!((p.source, p.points.len()), (PointSource::Photos, 0));

        let root = store.add_root("r", "/r").unwrap();
        let located = Gps::Located { lat: 1.0, lon: 2.0 };
        store
            .import_batch(
                root,
                &[
                    photo("a.jpg", "h1", located),
                    photo("b.jpg", "h2", Gps::Absent),
                ],
            )
            .unwrap();
        let p = map_points(&store, true).unwrap();
        assert_eq!(p.source, PointSource::Photos);
        assert_eq!(p.points.len(), 2, "unlocated photos are listed too");
        assert_eq!((p.points[0].lat, p.points[1].lat), (Some(1.0), None));
        assert_eq!(p.counts.total, 2);

        store.set_photo_flag(p.points[0].id, true).unwrap();
        assert!(map_points(&store, true).unwrap().points[0].flagged);
        assert!(matches!(
            store.set_photo_flag(999, true),
            Err(StoreError::UnknownId(999))
        ));

        // Removing every photo returns an isolated profile to its fixtures, marked as such, and
        // leaves a real library empty; the flag on a fixture is its own, not the removed photo's.
        let ids: Vec<i64> = p.points.iter().map(|q| q.id).collect();
        store.remove_photos(&ids).unwrap();
        let p = map_points(&store, true).unwrap();
        assert_eq!(p.source, PointSource::Fixtures);
        assert!(!p.points.iter().any(|q| q.flagged));
        let p = map_points(&store, false).unwrap();
        assert_eq!((p.source, p.points.len()), (PointSource::Photos, 0));
    }

    #[test]
    fn an_export_that_names_a_removed_photo_is_refused_whole() {
        let dir = Scratch::new("export-removed");
        let mut store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
        let root = store.add_root("r", "/r").unwrap();
        store
            .import_batch(
                root,
                &[
                    photo("a.jpg", "h1", Gps::Absent),
                    photo("b.jpg", "h2", Gps::Absent),
                    photo("c.jpg", "h3", Gps::Absent),
                ],
            )
            .unwrap();
        let ids: Vec<i64> = store.photo_files().unwrap().iter().map(|f| f.id).collect();
        // Asked in list order; exported in catalog order.
        let asked = [ids[2], ids[0]];
        let items = items_for(store.photo_files().unwrap(), &asked).unwrap();
        assert_eq!(
            items.iter().map(|i| i.id).collect::<Vec<_>>(),
            [ids[0], ids[2]]
        );
        store.remove_photos(&[ids[2]]).unwrap();
        assert!(items_for(store.photo_files().unwrap(), &asked).is_err());
        assert_eq!(
            items_for(store.photo_files().unwrap(), &[ids[0]])
                .unwrap()
                .len(),
            1
        );
    }

    /// One original disappears while another comes back: the missing count is unchanged, but the
    /// snapshot must say which photo is which.
    #[test]
    fn a_swap_of_missing_photos_changes_the_snapshot_not_the_count() {
        let dir = Scratch::new("points-swap");
        let mut store = open_library(dir.path(), false).unwrap();
        let root = store.add_root("r", "/r").unwrap();
        let located = |lat| Gps::Located { lat, lon: 0.0 };
        store
            .import_batch(
                root,
                &[
                    photo("a.jpg", "h1", located(1.0)),
                    photo("b.jpg", "h2", located(2.0)),
                    photo("c.jpg", "h3", Gps::Invalid),
                ],
            )
            .unwrap();
        let ids: Vec<i64> = map_points(&store, false)
            .unwrap()
            .points
            .iter()
            .map(|p| p.id)
            .collect();
        let missing = |store: &Store| -> Vec<String> {
            let p = map_points(store, false).unwrap();
            p.points
                .into_iter()
                .filter(|p| p.missing)
                .map(|p| p.label)
                .collect()
        };
        store.set_file_states(&[(ids[0], false, None)]).unwrap();
        assert_eq!(missing(&store), ["a.jpg"]);
        store
            .set_file_states(&[(ids[0], true, None), (ids[1], false, None)])
            .unwrap();
        assert_eq!(missing(&store), ["b.jpg"]);
        assert_eq!(map_points(&store, false).unwrap().counts.missing, 1);
        // Missing and invalid photos stay listed.
        assert_eq!(map_points(&store, false).unwrap().points.len(), 3);
    }
}
