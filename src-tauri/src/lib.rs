mod db;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::Manager;

pub use db::{fixture_anchors, Anchor, Store, StoreError, FIXTURE_COUNT, SCHEMA_VERSION};

struct AppState {
    store: Mutex<Store>,
    started: Instant,
    bench: bool,
    isolated_profile: bool,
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
    lock(&state)?.anchors().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_flag(state: tauri::State<'_, AppState>, id: i64, flagged: bool) -> CmdResult<()> {
    lock(&state)?
        .set_flag(id, flagged)
        .map_err(|e| e.to_string())
}

/// Bench runs only: prints the renderer's timings for the measurement script to read.
#[tauri::command]
fn report_metrics(state: tauri::State<'_, AppState>, metrics: Metrics) {
    if state.bench {
        let since_ready_ms = (metrics.sent_ms - metrics.ready_ms).max(0.0);
        let launch_to_map_ms = state.started.elapsed().as_secs_f64() * 1000.0 - since_ready_ms;
        println!(
            "[pm-metrics] launch_to_map_ms={:.0} page_ready_ms={:.0} frames={} p50_ms={:.1} p95_ms={:.1} max_ms={:.1} webgl2={}",
            launch_to_map_ms,
            metrics.ready_ms,
            metrics.frames,
            metrics.p50_ms,
            metrics.p95_ms,
            metrics.max_ms,
            metrics.webgl2
        );
    }
}

/// PHOTO_MAPPER_PROFILE selects an isolated profile for tests and measurements. It is honoured
/// only inside the OS temporary directory so it can never point the app at a real library.
fn isolated_profile_dir() -> Option<PathBuf> {
    let requested = PathBuf::from(std::env::var_os("PHOTO_MAPPER_PROFILE")?);
    std::fs::create_dir_all(&requested).ok()?;
    let requested = requested.canonicalize().ok()?;
    let temp = std::env::temp_dir().canonicalize().ok()?;
    (requested.starts_with(&temp) && requested != temp).then_some(requested)
}

fn open_library(dir: &Path) -> Result<Store, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let mut store = Store::open(&dir.join("library.sqlite3")).map_err(|e| e.to_string())?;
    store.seed_fixture().map_err(|e| e.to_string())?;
    Ok(store)
}

pub fn run() {
    let started = Instant::now();
    tauri::Builder::default()
        .setup(move |app| {
            let isolated = isolated_profile_dir();
            let dir = match &isolated {
                Some(dir) => dir.clone(),
                None => app.path().app_data_dir()?,
            };
            let store = open_library(&dir)?;
            app.manage(AppState {
                store: Mutex::new(store),
                started,
                bench: isolated.is_some() && std::env::var_os("PHOTO_MAPPER_BENCH").is_some(),
                isolated_profile: isolated.is_some(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_anchors,
            set_flag,
            report_metrics
        ])
        .run(tauri::generate_context!())
        .expect("error while running Photo Mapper");
}
