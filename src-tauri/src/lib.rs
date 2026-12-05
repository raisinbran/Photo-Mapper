mod catalog;
mod db;
mod decode;
mod import;
mod metadata;
mod profile;
#[cfg(test)]
mod test_support;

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
    /// Held for a whole import or file check, so a check's earlier view of the files can never
    /// overwrite the state a concurrent import just wrote, or the reverse.
    file_ops: Mutex<()>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    app_version: String,
    sqlite_version: String,
    schema_version: i64,
    fixture_only: bool,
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
        fixture_only: true,
        isolated_profile: state.isolated_profile,
        bench: state.bench,
        backend_ready_ms: state.started.elapsed().as_millis(),
    })
}

#[tauri::command]
fn list_anchors(state: tauri::State<'_, AppState>) -> CmdResult<Vec<Anchor>> {
    // Fixture points belong to test profiles; a real library seeded by a B1 build keeps its rows
    // (nothing is deleted) but does not show them.
    if !state.isolated_profile {
        return Ok(Vec::new());
    }
    lock(&state)?.anchors().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_flag(state: tauri::State<'_, AppState>, id: i64, flagged: bool) -> CmdResult<()> {
    lock(&state)?
        .set_flag(id, flagged)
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
            "[pm-metrics] launch_to_map_ms={:.0} page_ready_ms={:.0} frames={} p50_ms={:.1} p95_ms={:.1} max_ms={:.1} webgl2={} rendered={}",
            launch_to_map_ms,
            metrics.ready_ms,
            metrics.frames,
            metrics.p50_ms,
            metrics.p95_ms,
            metrics.max_ms,
            metrics.webgl2,
            metrics.rendered
        );
    }
}

/// Synthetic fixture points are seeded only into isolated test profiles, never a real library.
fn open_library(dir: &Path, seed_fixture: bool) -> Result<Store, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let mut store = Store::open(&dir.join("library.sqlite3")).map_err(|e| e.to_string())?;
    if seed_fixture {
        store.seed_fixture().map_err(|e| e.to_string())?;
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
            let (dir, isolated) = match &isolated_dir {
                Some(dir) => (dir.clone(), true),
                None => (app.path().app_data_dir()?, false),
            };
            let store = open_library(&dir, isolated)?;
            app.manage(AppState {
                store: Mutex::new(store),
                started,
                bench: isolated && std::env::var_os("PHOTO_MAPPER_BENCH").is_some(),
                isolated_profile: isolated,
                import: Mutex::new(None),
                file_ops: Mutex::new(()),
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
            }
            window.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_anchors,
            set_flag,
            report_metrics,
            import_photos,
            cancel_import,
            check_files
        ])
        .run(tauri::generate_context!())
        .expect("error while running Photo Mapper");
}
