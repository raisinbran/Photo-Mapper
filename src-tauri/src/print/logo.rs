//! The person's logos for the foot of a page, up to [`MAX_LOGOS`]. The app keeps its own copy of
//! each, a JPEG on white, in the library folder, so a page never depends on the file it was chosen
//! from. They are not part of a library backup.

use super::imagery::encode;
use super::Jpeg;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};
use std::fs::OpenOptions;
use std::io::{Cursor, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Each logo's file. The first keeps the name the single logo had, so it stays chosen.
const FILES: [&str; 3] = ["print-logo.jpg", "print-logo-2.jpg", "print-logo-3.jpg"];
/// Most logos on a page: a firm's, a client's and one more, which still fit a Letter page.
pub const MAX_LOGOS: usize = FILES.len();
/// Largest file a logo is read from.
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// Largest side of a picture read as a logo, in pixels.
const MAX_SOURCE_SIDE: u32 = 12_000;
/// The stored copy's largest side: sharp at any size a page prints it.
const MAX_SIDE: u32 = 900;

fn refused() -> String {
    "That file could not be read as a logo. Choose a PNG or JPEG under 20 MB.".into()
}

/// The picture as the page holds it: upright, on white, and no larger than needed.
fn flatten(bytes: &[u8]) -> Result<Jpeg, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| refused())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| refused())?;
    let turn = decoder.orientation().map_err(|_| refused())?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| refused())?;
    picture.apply_orientation(turn);
    if picture.width().max(picture.height()) > MAX_SIDE {
        picture = picture.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    let rgba = picture.to_rgba8();
    let mut flat = RgbImage::new(rgba.width(), rgba.height());
    for (to, from) in flat.pixels_mut().zip(rgba.pixels()) {
        let a = u32::from(from[3]);
        let on_white = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        *to = Rgb([on_white(from[0]), on_white(from[1]), on_white(from[2])]);
    }
    encode(&flat)
}

fn file(slot: usize) -> Result<&'static str, String> {
    FILES
        .get(slot)
        .copied()
        .ok_or_else(|| "There is no such logo.".into())
}

/// Makes `source` the logo in `slot`. The old one stays if the new file cannot be read or written.
pub fn choose(dir: &Path, slot: usize, source: &Path) -> Result<Jpeg, String> {
    let size = std::fs::metadata(source).map_err(|_| refused())?.len();
    if size > MAX_FILE_BYTES {
        return Err(refused());
    }
    let logo = flatten(&std::fs::read(source).map_err(|_| refused())?)?;
    let failed = |e: std::io::Error| format!("The logo could not be kept: {e}");
    let name = file(slot)?;
    write_through_new_file(dir, name, &logo.bytes).map_err(failed)?;
    Ok(logo)
}

/// Replaces `name` by way of a file this call creates, so nothing already there under a temporary
/// name is written over or removed.
fn write_through_new_file(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temp = dir.join(format!("{name}.{}-{stamp}.new", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let kept = written.and_then(|()| std::fs::rename(&temp, dir.join(name)));
    if kept.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    kept
}

/// The logo kept in `slot`, or `None` when none was chosen.
pub fn load(dir: &Path, slot: usize) -> Result<Option<Jpeg>, String> {
    let bytes = match std::fs::read(dir.join(file(slot)?)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("The logo could not be read: {e}")),
    };
    let (width, height) = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .ok_or("The kept logo is damaged. Choose it again.")?;
    Ok(Some(Jpeg {
        bytes,
        width,
        height,
    }))
}

pub fn remove(dir: &Path, slot: usize) -> Result<(), String> {
    match std::fs::remove_file(dir.join(file(slot)?)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("The logo could not be removed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;
    use image::{ImageFormat, Rgba, RgbaImage};

    #[test]
    fn a_logo_is_kept_on_white_and_shrunk_and_a_bad_file_leaves_it() {
        let dir = Scratch::new("logo");
        let folder: &Path = dir.path();
        assert_eq!(load(folder, 0), Ok(None));
        let source = folder.join("mine.png");
        RgbaImage::from_pixel(1800, 600, Rgba([200, 0, 0, 0]))
            .save_with_format(&source, ImageFormat::Png)
            .unwrap();
        let kept = choose(folder, 0, &source).unwrap();
        assert_eq!((kept.width, kept.height), (900, 300));
        // Fully see-through pixels print white.
        let seen = image::load_from_memory(&kept.bytes).unwrap().to_rgb8();
        assert!(seen.get_pixel(5, 5).0.iter().all(|&c| c > 250));
        std::fs::write(&source, b"not a picture").unwrap();
        assert!(choose(folder, 0, &source).is_err());
        assert_eq!(load(folder, 0), Ok(Some(kept)));
        // A file under the old temporary name is not the app's to write over.
        let other = folder.join("print-logo-2.jpg.new");
        std::fs::write(&other, b"someone else's").unwrap();
        // A second logo stands apart from the first.
        std::fs::write(
            &source,
            std::fs::read(folder.join("print-logo.jpg")).unwrap(),
        )
        .unwrap();
        choose(folder, 1, &source).unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"someone else's");
        assert!(choose(folder, MAX_LOGOS, &source).is_err());
        remove(folder, 0).unwrap();
        remove(folder, 0).unwrap();
        assert!(load(folder, 1).unwrap().is_some());
        assert_eq!(load(folder, 0), Ok(None));
    }
}
