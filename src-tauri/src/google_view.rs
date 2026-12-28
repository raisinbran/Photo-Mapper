//! The view Google's map is pictured in for a print: a second web view in the app's window, placed
//! past the window's edge. It is drawn like anything on screen, so it can be pictured
//! (`crate::snapshot`), while nobody sees it and the app stays usable. A hidden or covered window
//! is not drawn on macOS, and Windows pulls an off-screen window back. It has no permissions:
//! capabilities name the main web view, and native code only tells it what to show.

use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};

const LABEL: &str = "google-view";
/// Points past the window's left edge, farther than any window is wide.
const OUTSIDE: f64 = 20_000.0;
/// The view's top. On macOS a view reaching under the title bar (32 points) is laid out that
/// much short, leaving a blank strip where Google's credit is looked for.
const TOP: f64 = if cfg!(target_os = "macos") { 32.0 } else { 0.0 };
/// How long the view may take to answer one question.
const ANSWER: Duration = Duration::from_secs(5);

/// Opens the view at `size` in CSS pixels, in place of one left open. `profile` is an isolated
/// profile's folder, whose web storage this view shares with the window.
pub fn open(app: &AppHandle, size: [f64; 2], profile: Option<&Path>) -> Result<(), String> {
    close(app);
    let fail = |e: tauri::Error| format!("The view for Google's map could not be opened ({e}).");
    let window = app
        .get_window("main")
        .ok_or("The app's window was not found.")?;
    let mut view =
        tauri::webview::WebviewBuilder::new(LABEL, WebviewUrl::App("google-view.html".into()))
            .initialization_script(include_str!("../freeze-main-frame.js"))
            .focused(false);
    if let Some(dir) = profile {
        view = view.data_directory(dir.join("webview"));
        #[cfg(target_os = "macos")]
        {
            view = view.data_store_identifier(crate::profile::webview_store_id(dir));
        }
    }
    window
        .add_child(
            view,
            LogicalPosition::new(OUTSIDE, TOP),
            LogicalSize::new(size[0], size[1]),
        )
        .map_err(fail)?;
    Ok(())
}

pub fn get(app: &AppHandle) -> Result<Webview, String> {
    app.get_webview(LABEL)
        .ok_or_else(|| "The view for Google's map was closed. Make the pages again.".to_string())
}

pub fn close(app: &AppHandle) {
    if let Some(view) = app.get_webview(LABEL) {
        // A view that cannot close is left where nobody sees it.
        let _ = view.close();
    }
}

/// What the view says when asked to show a picture.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Shown {
    /// The picture can be taken.
    Ready,
    /// Google's page is still loading or drawing.
    Waiting,
    /// The window is covered or minimized, so the view draws nothing.
    Hidden,
}

/// Asks the view to show the pictures `shots` (JSON) of `map`. Blocks, so never call it on the
/// main thread.
pub fn show(view: &Webview, map: &str, shots: &str) -> Result<Shown, String> {
    let map = serde_json::to_string(map).map_err(|e| e.to_string())?;
    let answer = ask(
        view,
        format!("window.pmShow ? window.pmShow({map}, {shots}) : false"),
    )?;
    Ok(match answer.as_str() {
        "true" => Shown::Ready,
        "\"hidden\"" => Shown::Hidden,
        _ => Shown::Waiting,
    })
}

/// Whether the picture shown has stayed on screen, so a picture just taken of it can be used.
/// Blocks, so never call it on the main thread.
pub fn steady(view: &Webview) -> Result<bool, String> {
    Ok(ask(view, "window.pmSteady()".to_string())? == "true")
}

/// The view's answer to `script` as JSON; empty when it did not answer in time.
fn ask(view: &Webview, script: String) -> Result<String, String> {
    let (tx, rx) = channel();
    view.eval_with_callback(script, move |answer| {
        let _ = tx.send(answer);
    })
    .map_err(|e| format!("The view for Google's map did not answer ({e})."))?;
    Ok(rx.recv_timeout(ANSWER).unwrap_or_default())
}
