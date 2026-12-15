mod backup;
pub mod cad;
mod catalog;
mod db;
mod decode;
mod drawing_import;
mod drawing_store;
mod export;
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
#[cfg(test)]
mod test_support;
mod thumbs;
mod tiles;

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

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
    /// One client per online map source, each built on that source's first tile request, never
    /// before. Indexed by `tiles::Source::index`.
    tiles: Mutex<[Option<Arc<tiles::TileClient>>; 4]>,
    /// The imagery source the person added, kept in `custom-imagery.json` in the app data folder
    /// (never in the library, so backups and exports cannot carry it). Locked after `tiles`.
    custom: Mutex<Option<tiles::CustomSource>>,
    /// Whether online maps may be used, in sync with the library setting (see `tiles::Consent`).
    consent: tiles::Consent,
    /// The app data folder; each source caches tiles in its own folder inside it.
    tiles_root: std::path::PathBuf,
    /// The page last composed for printing and its number. Saving writes exactly these bytes,
    /// and only while they are still the page the window last previewed.
    print_page: Mutex<PrintSlot>,
    /// True while a page is being made or saved. Only one of either runs at a time (see
    /// `print_admit`).
    print_busy: AtomicBool,
}

struct PrintPending {
    token: u64,
    prepared: print::job::Prepared,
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
    fn keep(&mut self, prepared: print::job::Prepared) -> u64 {
        self.last += 1;
        self.page = Some(PrintPending {
            token: self.last,
            prepared,
        });
        self.last
    }

    /// A copy of the bytes and suggested name of the page named by `token`, if it is still the
    /// newest one kept. An older preview, or none, is refused, so a save never writes a page
    /// that was not the one on screen.
    fn copy(&self, token: u64) -> CmdResult<(Vec<u8>, String)> {
        match &self.page {
            Some(p) if p.token == token => {
                Ok((p.prepared.pdf.clone(), p.prepared.suggested_name.clone()))
            }
            _ => {
                Err("This page is no longer the one being previewed. Prepare it again.".to_string())
            }
        }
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
    window: tauri::WebviewWindow,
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
        Some(import::run(&state.store, &files, &cancel, |p| {
            // A message per file would flood the IPC bridge on large selections.
            if p.done == p.total || last_sent.elapsed() >= Duration::from_millis(100) {
                last_sent = Instant::now();
                let _ = progress.send(p);
            }
        }))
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
    window: tauri::WebviewWindow,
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

/// Whether this library may contact the online map service. Off by default.
#[tauri::command]
fn online_maps(state: tauri::State<'_, AppState>) -> CmdResult<bool> {
    lock(&state)?.online_maps().map_err(|e| e.to_string())
}

/// Writes the setting and the in-memory consent together, under the consent lock (the store lock
/// is taken inside it, never the other way round).
#[tauri::command]
fn set_online_maps(state: tauri::State<'_, AppState>, enabled: bool) -> CmdResult<()> {
    state.consent.set(enabled, || {
        lock(&state)?
            .set_online_maps(enabled)
            .map_err(|e| e.to_string())
    })?;
    if !enabled {
        // Requests that began before this are refused from here on; waiting ones give up now.
        if let Ok(slots) = state.tiles.lock() {
            for client in slots.iter().flatten() {
                client.wake();
            }
        }
    }
    Ok(())
}

/// Image bytes of one tile from the named online map source (`osm`, `usgs`, `eox2016` or `custom`; anything
/// else is refused). The request is bound to the current consent epoch on entry,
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
            .begin()
            .ok_or_else(|| tiles::TileError::NotPermitted.to_string())?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let key = tiles::TileKey::new(source, z, x, y).map_err(|e| e.to_string())?;
        let allowed = || state.consent.allows(epoch);
        let client = {
            let mut slots = state.tiles.lock().map_err(|_| "tile lock poisoned")?;
            let slot = &mut slots[source.index()];
            match slot {
                Some(c) => {
                    // The slot holds the client of the configuration current when it was built;
                    // `replace_custom` empties it under this same lock when that changes.
                    if source == tiles::Source::Custom {
                        let custom = state.custom.lock().map_err(|_| "custom lock poisoned")?;
                        if custom.as_ref().map(|c| c.id()) != custom_id.as_deref() {
                            return Err(STALE_CUSTOM.to_string());
                        }
                    }
                    c.clone()
                }
                None => {
                    let client = if source == tiles::Source::Custom {
                        let custom = state.custom.lock().map_err(|_| "custom lock poisoned")?;
                        let custom = custom
                            .as_ref()
                            .filter(|c| Some(c.id()) == custom_id.as_deref())
                            .ok_or(STALE_CUSTOM)?;
                        let dir = state.tiles_root.join(tiles::custom_dir_name(custom.id()));
                        tiles::TileClient::new_custom(custom, &dir)
                    } else {
                        let dir = state.tiles_root.join(source.dir_name());
                        tiles::TileClient::new(source, &dir)
                    };
                    let c = Arc::new(client.map_err(|e| e.to_string())?);
                    *slot = Some(c.clone());
                    c
                }
            }
        };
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
        // Through each client that exists, so tiles still downloading are not saved afterwards.
        let clients = state
            .tiles
            .lock()
            .map_err(|_| "tile lock poisoned")?
            .clone();
        let mut total = tiles::Cleared::default();
        let custom_dir = state
            .custom
            .lock()
            .map_err(|_| "custom lock poisoned")?
            .as_ref()
            .map(|c| tiles::custom_dir_name(c.id()));
        let dirs = tiles::Source::ALL
            .into_iter()
            .map(|s| (s, s.dir_name().to_string()))
            .chain(custom_dir.map(|d| (tiles::Source::Custom, d)));
        for (source, dir) in dirs {
            let cleared = match &clients[source.index()] {
                Some(c) => c.clear(),
                None => tiles::clear_cache(&state.tiles_root.join(dir)),
            }
            .map_err(|e| e.to_string())?;
            total.files += cleared.files;
            total.bytes += cleared.bytes;
        }
        Ok(total)
    })
    .await
    .map_err(|e| e.to_string())?
}

const CUSTOM_FILE: &str = "custom-imagery.json";
const STALE_CUSTOM: &str = "That imagery source was replaced or removed.";

/// The saved own imagery source, if the file is there and still passes every check. An unreadable
/// or invalid file counts as no source. Cache folders of any other configuration are removed, so
/// an interrupted replacement or a failed deletion leaves nothing readable behind.
fn load_custom(dir: &std::path::Path) -> Option<tiles::CustomSource> {
    let loaded = std::fs::read_to_string(dir.join(CUSTOM_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<tiles::CustomSource>(&text).ok())
        .and_then(|saved| tiles::CustomSource::restore(&saved));
    tiles::sweep_custom_caches(dir, loaded.as_ref().map(|c| c.id()));
    loaded
}

/// The host, credit and id of the person's own imagery source, or `None`. The address itself,
/// which may hold a key, is never sent back to the window.
#[tauri::command]
fn custom_imagery(state: tauri::State<'_, AppState>) -> CmdResult<Option<tiles::CustomInfo>> {
    let custom = state.custom.lock().map_err(|_| "custom lock poisoned")?;
    Ok(custom.as_ref().map(|c| c.info()))
}

/// Saves (or, with `None`, removes) the person's own imagery source. The new configuration is
/// written first and only then does anything in memory change, so a failed write changes nothing.
/// The old client is retired, which refuses what it still has queued and stops it saving what it is
/// fetching; its cache folder is deleted best effort, and the next start deletes whatever is left.
/// Every saved configuration has a new id and so a cache folder of its own: the new source can
/// never be answered from the old one's tiles, whether or not that deletion worked.
fn replace_custom(
    state: &AppState,
    next: Option<tiles::CustomSource>,
) -> Result<Option<tiles::CustomInfo>, String> {
    let mut slots = state.tiles.lock().map_err(|_| "tile lock poisoned")?;
    let mut custom = state.custom.lock().map_err(|_| "custom lock poisoned")?;
    let file = state.tiles_root.join(CUSTOM_FILE);
    match &next {
        Some(c) => {
            let json = serde_json::to_vec(c).map_err(|_| "The source could not be saved.")?;
            tiles::write_private(&file, &json).map_err(|_| "The source could not be saved.")?;
        }
        None => match std::fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("The source could not be removed.".into()),
        },
    }
    if let Some(old) = slots[tiles::Source::Custom.index()].take() {
        old.retire();
    }
    *custom = next;
    tiles::sweep_custom_caches(&state.tiles_root, custom.as_ref().map(|c| c.id()));
    Ok(custom.as_ref().map(|c| c.info()))
}

#[tauri::command]
fn set_custom_imagery(
    state: tauri::State<'_, AppState>,
    template: String,
    credit: String,
) -> CmdResult<Option<tiles::CustomInfo>> {
    let source = tiles::CustomSource::new(&template, &credit)?;
    replace_custom(&state, Some(source))
}

#[tauri::command]
fn remove_custom_imagery(
    state: tauri::State<'_, AppState>,
) -> CmdResult<Option<tiles::CustomInfo>> {
    replace_custom(&state, None)
}

/// Opens the native folder picker, then writes a verified backup of the library catalog there.
/// Returns `None` when the person closes the picker. Photos and previews are not part of it.
#[tauri::command]
async fn backup_library(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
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
    window: tauri::WebviewWindow,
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
}

/// Composes the page from the library as it is now (refusing it if anything differs from what
/// the window showed) and keeps the PDF for saving. A newer page replaces an older one. Refused
/// while another page is being made or saved.
#[tauri::command]
async fn prepare_print(
    app: tauri::AppHandle,
    request: print::job::PrintRequest,
) -> CmdResult<PrintPreview> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _admitted = print_admit(&state.print_busy)?;
        // The library lock covers reading and composing only.
        let prepared = print::job::prepare(&*lock(&state)?, &request)?;
        let view = print::preview::preview(&prepared.pdf)?;
        let summary = prepared.summary.clone();
        let suggested_name = prepared.suggested_name.clone();
        let bytes = prepared.pdf.len();
        let token = state
            .print_page
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keep(prepared);
        Ok(PrintPreview {
            token,
            svg: view.svg,
            width_pt: view.width_pt,
            height_pt: view.height_pt,
            summary,
            suggested_name,
            bytes,
        })
    })
    .await
    .map_err(|e| format!("Preparing the page stopped unexpectedly: {e}"))?
}

/// Saves the previewed page named by `token`. Opens the native save dialog; if a file is at the
/// chosen name, asks in a dialog of the app's own whether to replace that file, and replaces it
/// only if it is still the file that was found. The window never sends a path. Returns `None`
/// when the person closes the save dialog or chooses not to replace. While it runs, no page can
/// be made or saved, so the bytes copied at the start are the ones written; the library lock is
/// not held at any point, including while a dialog is open.
#[tauri::command]
async fn save_print(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    token: u64,
) -> CmdResult<Option<print::job::Saved>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _admitted = print_admit(&state.print_busy)?;
        let (pdf, suggested) = state
            .print_page
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .copy(token)?;
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Save the map as PDF")
            .set_file_name(&suggested)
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
        print::job::publish(&pdf, &dest).map(Some)
    })
    .await
    .map_err(|e| format!("Saving the page stopped unexpectedly: {e}"))?
}

/// The library's source folders with how many photos each holds and how many are missing.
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
    window: tauri::WebviewWindow,
    root_id: i64,
) -> CmdResult<Option<relink::Relinked>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose the folder these photos moved to")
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

/// Opens the native file picker for an ASCII DXF or LandXML drawing and adds it to the library, or refreshes
/// it if it is already there. The file is only read. Returns `None` when the picker is closed.
#[tauri::command]
async fn import_drawing(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> CmdResult<Option<drawing_import::Imported>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose a drawing")
            .add_filter("Drawing (ASCII DXF or LandXML)", drawing_import::EXTENSIONS)
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let file = picked.into_path().map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        let _ops = state.file_ops.lock().unwrap_or_else(|e| e.into_inner());
        drawing_import::import(&state.store, &file).map(Some)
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
                Ok::<_, String>((dir, isolated, library_lock, restored, store))
            })();
            let (dir, isolated, library_lock, restored, store) = match started_up {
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
            let consent = tiles::Consent::new(store.online_maps().unwrap_or(false));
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
                _lock: library_lock,
                dir: dir.clone(),
                restored,
                backup: AtomicBool::new(false),
                thumbs_dir: dir.join("thumbs"),
                file_ops: Mutex::new(()),
                tiles: Mutex::new([None, None, None, None]),
                custom: Mutex::new(load_custom(&dir)),
                consent,
                tiles_root: dir.clone(),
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
            let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            if isolated {
                window = window.data_directory(dir.join("webview"));
                // WKWebView has no data directory: a per-profile data store keeps an isolated run's
                // web storage apart from the normal one (macOS 14+; older versions use the default).
                #[cfg(target_os = "macos")]
                {
                    window = window.profile_identifier(profile::webview_store_id(&dir));
                }
            }
            window.build()?;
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
            online_maps,
            set_online_maps,
            online_tile,
            clear_tile_cache,
            custom_imagery,
            set_custom_imagery,
            remove_custom_imagery,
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
            save_print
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
    fn the_saved_own_source_is_read_back_only_while_it_still_passes_every_check() {
        let dir = Scratch::new("custom-source");
        assert!(load_custom(dir.path()).is_none());
        let src = tiles::CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg?k=1", "Credit")
            .unwrap();
        let json = serde_json::to_vec(&src).unwrap();
        std::fs::write(dir.path().join(CUSTOM_FILE), &json).unwrap();
        // A folder of some other configuration (an interrupted replacement) is removed on load.
        let stale = dir.path().join(tiles::custom_dir_name(&"0".repeat(32)));
        std::fs::create_dir_all(&stale).unwrap();
        assert_eq!(load_custom(dir.path()), Some(src));
        assert!(!stale.exists());
        // A file edited by hand to something the checks refuse is ignored, as is a damaged one.
        let bad = String::from_utf8(json)
            .unwrap()
            .replace("https://t.example.com", "http://127.0.0.1");
        std::fs::write(dir.path().join(CUSTOM_FILE), bad).unwrap();
        assert!(load_custom(dir.path()).is_none());
        std::fs::write(dir.path().join(CUSTOM_FILE), b"{").unwrap();
        assert!(load_custom(dir.path()).is_none());
    }

    /// The renderer can call only commands that are in `build.rs`'s list and granted by the
    /// default capability. Unit tests call functions directly and would not notice a command
    /// missing from either, so this checks that all three lists agree.
    #[test]
    fn every_registered_command_is_declared_and_granted_to_the_window() {
        let quoted = |text: &str| -> Vec<String> {
            text.split('"')
                .skip(1)
                .step_by(2)
                .map(String::from)
                .collect()
        };
        let build = include_str!("../build.rs");
        let list = &build[build.find("const COMMANDS").unwrap()..];
        let declared = quoted(&list[..list.find("];").unwrap()]);
        let capability = include_str!("../capabilities/default.json");
        let source = include_str!("lib.rs");
        let handler =
            &source[source.find("generate_handler![").unwrap() + "generate_handler![".len()..];
        let registered: Vec<String> = handler[..handler.find(']').unwrap()]
            .split(',')
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        assert!(registered.len() > 40);
        for name in &registered {
            assert!(
                declared.contains(name),
                "{name} is not in build.rs COMMANDS"
            );
        }
        for name in &declared {
            assert!(
                registered.contains(name),
                "{name} is declared but not registered"
            );
            let permission = format!("\"allow-{}\"", name.replace('_', "-"));
            assert!(
                capability.contains(&permission),
                "{permission} is not granted"
            );
        }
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
            summary: print::Summary {
                photos: 0,
                paths: 0,
                map_box: [0.0; 4],
                scale_bar_m: 1.0,
            },
            suggested_name: "map.pdf".into(),
        }
    }

    #[test]
    fn only_the_newest_previewed_page_can_be_saved() {
        let mut slot = PrintSlot::default();
        assert!(slot.copy(1).is_err(), "nothing prepared yet");
        let first = slot.keep(prepared("page 1"));
        let second = slot.keep(prepared("page 2"));
        assert!(second > first);
        assert_eq!(
            slot.copy(second).unwrap(),
            (b"page 2".to_vec(), "map.pdf".to_string())
        );
        assert!(slot.copy(first).is_err());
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
