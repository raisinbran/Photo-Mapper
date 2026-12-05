mod catalog;
mod db;
// Wired into the import command in the next slice (B2c).
#[cfg_attr(not(test), expect(dead_code, reason = "used by folder import in B2c"))]
mod metadata;
mod profile;
#[cfg(test)]
mod test_support;

use serde::{Deserialize, Serialize};
use std::path::Path;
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
            report_metrics
        ])
        .run(tauri::generate_context!())
        .expect("error while running Photo Mapper");
}
