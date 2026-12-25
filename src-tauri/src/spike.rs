//! Throwaway trial, never to be merged: can Google's embedded map be pictured in a second window
//! that the person does not see? Set PM_CAPTURE_SPIKE to an output folder; the app runs the trial,
//! writes pictures and `result.txt` there, and quits.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

const PLACES: [&str; 2] = [
    "https://www.google.com/maps?ll=40.689200,-74.044500&z=17&t=k&output=embed",
    "https://www.google.com/maps?ll=48.858400,2.294500&z=17&t=k&output=embed",
];
const LOAD: Duration = Duration::from_secs(10);

pub fn run(app: AppHandle, out: PathBuf) {
    std::thread::spawn(move || {
        let mut log = String::new();
        if let Err(e) = trial(&app, &out, &mut log) {
            let _ = writeln!(log, "trial stopped: {e}");
        }
        let _ = std::fs::write(out.join("result.txt"), &log);
        print!("{log}");
        app.exit(0);
    });
}

fn trial(app: &AppHandle, out: &std::path::Path, log: &mut String) -> Result<(), String> {
    let text = |e: tauri::Error| e.to_string();
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let main = app.get_webview_window("main").ok_or("no main window")?;
    main.set_position(LogicalPosition::new(60.0, 60.0)).map_err(text)?;
    main.set_size(LogicalSize::new(1200.0, 760.0)).map_err(text)?;
    for case in ["front", "covered", "offscreen", "hidden"] {
        let mut builder = WebviewWindowBuilder::new(app, format!("spike-{case}"), WebviewUrl::App("spike.html".into()))
            .title("Capture trial")
            .inner_size(900.0, 620.0)
            .focused(case == "front");
        builder = match case {
            "offscreen" => builder.position(-20000.0, -20000.0),
            "hidden" => builder.position(100.0, 100.0).visible(false),
            _ => builder.position(100.0, 100.0),
        };
        let window = builder.build().map_err(text)?;
        if case == "covered" {
            std::thread::sleep(Duration::from_secs(1));
            main.set_focus().map_err(text)?;
        }
        std::thread::sleep(Duration::from_secs(2));
        let mut pictures = Vec::new();
        for (i, url) in PLACES.iter().enumerate() {
            window
                .eval(format!("document.querySelector('iframe').src = '{url}'"))
                .map_err(text)?;
            std::thread::sleep(LOAD);
            match tauri::async_runtime::block_on(crate::snapshot::take(window.as_ref())) {
                Ok(img) => {
                    img.save(out.join(format!("{case}-{i}.png"))).map_err(|e| e.to_string())?;
                    let _ = writeln!(
                        log,
                        "{case} place {i}: {}x{}, commonest colour {:.0}%, window at {:?}",
                        img.width(),
                        img.height(),
                        commonest(&img) * 100.0,
                        window.outer_position().ok(),
                    );
                    pictures.push(img);
                }
                Err(e) => {
                    let _ = writeln!(log, "{case} place {i}: capture failed: {e}");
                }
            }
        }
        if let [a, b] = &pictures[..] {
            let changed = a.pixels().zip(b.pixels()).filter(|(x, y)| x != y).count();
            let _ = writeln!(
                log,
                "{case}: {:.0}% of pixels changed between the two places",
                changed as f64 * 100.0 / f64::from(a.width() * a.height())
            );
        }
        window.close().map_err(text)?;
    }
    Ok(())
}

/// Share of pixels in the most common colour, coarsely: near 1 means a blank picture.
fn commonest(img: &image::RgbImage) -> f64 {
    let mut counts = std::collections::HashMap::new();
    for p in img.pixels() {
        *counts.entry([p[0] >> 3, p[1] >> 3, p[2] >> 3]).or_insert(0usize) += 1;
    }
    counts.values().copied().max().unwrap_or(0) as f64 / f64::from(img.width() * img.height())
}
