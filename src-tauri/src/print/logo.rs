//! The person's logo for the foot of a page. The app keeps its own copy, a JPEG on white, in the
//! library folder, so a page never depends on the file it was chosen from. It is not part of a
//! library backup.

use super::imagery::encode;
use super::Jpeg;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};
use std::io::Cursor;
use std::path::Path;

const FILE: &str = "print-logo.jpg";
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

/// Makes `source` the logo. The old one stays if the new file cannot be read or written.
pub fn choose(dir: &Path, source: &Path) -> Result<Jpeg, String> {
    let size = std::fs::metadata(source).map_err(|_| refused())?.len();
    if size > MAX_FILE_BYTES {
        return Err(refused());
    }
    let logo = flatten(&std::fs::read(source).map_err(|_| refused())?)?;
    let failed = |e: std::io::Error| format!("The logo could not be kept: {e}");
    let temp = dir.join(format!("{FILE}.new"));
    std::fs::write(&temp, &logo.bytes).map_err(failed)?;
    std::fs::rename(&temp, dir.join(FILE)).map_err(failed)?;
    Ok(logo)
}

/// The kept logo, or `None` when none was chosen.
pub fn load(dir: &Path) -> Result<Option<Jpeg>, String> {
    let bytes = match std::fs::read(dir.join(FILE)) {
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

pub fn remove(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(FILE)) {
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
        assert_eq!(load(folder), Ok(None));
        let source = folder.join("mine.png");
        RgbaImage::from_pixel(1800, 600, Rgba([200, 0, 0, 0]))
            .save_with_format(&source, ImageFormat::Png)
            .unwrap();
        let kept = choose(folder, &source).unwrap();
        assert_eq!((kept.width, kept.height), (900, 300));
        // Fully see-through pixels print white.
        let seen = image::load_from_memory(&kept.bytes).unwrap().to_rgb8();
        assert!(seen.get_pixel(5, 5).0.iter().all(|&c| c > 250));
        std::fs::write(&source, b"not a picture").unwrap();
        assert!(choose(folder, &source).is_err());
        assert_eq!(load(folder), Ok(Some(kept)));
        remove(folder).unwrap();
        remove(folder).unwrap();
        assert_eq!(load(folder), Ok(None));
    }
}
