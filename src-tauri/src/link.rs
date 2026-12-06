//! Opens the one web page the app links to: the OpenStreetMap copyright page.
//!
//! The address is a constant. No caller can supply a URL, so the renderer cannot make the app
//! open anything else.

use std::process::{Command, Stdio};

pub const OSM_COPYRIGHT_URL: &str = "https://www.openstreetmap.org/copyright";

/// The program and arguments that hand `url` to the system's default browser, without a shell.
fn opener(url: &str) -> (&'static str, Vec<String>) {
    if cfg!(target_os = "windows") {
        (
            "rundll32",
            vec!["url.dll,FileProtocolHandler".into(), url.into()],
        )
    } else if cfg!(target_os = "macos") {
        ("open", vec![url.into()])
    } else {
        ("xdg-open", vec![url.into()])
    }
}

/// Opens the OpenStreetMap copyright page in the default browser.
pub fn open_osm_copyright() -> Result<(), String> {
    let (program, args) = opener(OSM_COPYRIGHT_URL);
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not open the web browser.".to_string())?;
    // Reap the helper so it does not linger as a zombie; its exit does not matter to the app.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_the_https_osm_copyright_page() {
        assert_eq!(OSM_COPYRIGHT_URL, "https://www.openstreetmap.org/copyright");
    }

    #[test]
    fn the_url_is_one_plain_argument_with_no_shell() {
        let (program, args) = opener(OSM_COPYRIGHT_URL);
        assert!(!["sh", "bash", "cmd", "powershell"].contains(&program));
        assert_eq!(args.last().map(String::as_str), Some(OSM_COPYRIGHT_URL));
    }
}
