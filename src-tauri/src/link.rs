//! Opens the web pages the app links to: the OpenStreetMap copyright page and, for its credit,
//! MapTiler's home page.
//!
//! Each address is a constant. No caller can supply a URL, so the renderer cannot make the app
//! open anything else.

use std::process::{Command, Stdio};

pub const OSM_COPYRIGHT_URL: &str = "https://www.openstreetmap.org/copyright";
/// MapTiler's Free plan asks for its logo on the map, linking here.
pub const MAPTILER_URL: &str = "https://www.maptiler.com/";

/// The program and arguments that hand `url` to the system's default browser, without a shell.
fn opener(url: &str) -> (String, Vec<String>) {
    if cfg!(target_os = "windows") {
        // The system copy by full path, so a look-alike earlier in the search path is not used.
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        (
            format!(r"{root}\System32\rundll32.exe"),
            vec!["url.dll,FileProtocolHandler".into(), url.into()],
        )
    } else if cfg!(target_os = "macos") {
        ("open".into(), vec![url.into()])
    } else {
        ("xdg-open".into(), vec![url.into()])
    }
}

/// Opens the OpenStreetMap copyright page in the default browser.
pub fn open_osm_copyright() -> Result<(), String> {
    open(OSM_COPYRIGHT_URL)
}

/// Opens MapTiler's home page in the default browser.
pub fn open_maptiler() -> Result<(), String> {
    open(MAPTILER_URL)
}

fn open(url: &str) -> Result<(), String> {
    let (program, args) = opener(url);
    let mut child = Command::new(&program)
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
        assert_eq!(MAPTILER_URL, "https://www.maptiler.com/");
    }

    #[test]
    fn the_url_is_one_plain_argument_with_no_shell() {
        let (program, args) = opener(OSM_COPYRIGHT_URL);
        assert!(!["sh", "bash", "cmd", "powershell"].contains(&program.as_str()));
        assert_eq!(args.last().map(String::as_str), Some(OSM_COPYRIGHT_URL));
    }
}
