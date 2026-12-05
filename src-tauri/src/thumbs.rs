//! Small previews of imported photos, made on demand and cached in the library folder. The cache
//! holds freshly encoded JPEGs, so no EXIF (and no GPS) from the original is copied into it.

use crate::db::{Result as StoreResult, Store};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use rusqlite::OptionalExtension;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

/// Longest edge of a cached preview, in pixels.
pub const EDGE: u32 = 320;
/// Bumped when the preview format changes, so older cache files are ignored.
const VERSION: u32 = 1;
/// Decodes allowed at once, so scrolling or many requests cannot exhaust memory.
const MAX_PARALLEL: usize = 2;

#[derive(Debug, PartialEq)]
pub enum ThumbError {
    UnknownPhoto,
    /// The original is gone; no cached preview exists yet.
    Missing,
    /// The file at the original's path no longer has the imported content.
    Changed,
    TooLarge,
    Undecodable,
    Io(String),
    Store(String),
}

impl std::fmt::Display for ThumbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ThumbError::UnknownPhoto => "unknown photo",
            ThumbError::Missing => "the original file is missing",
            ThumbError::Changed => "the original file has changed since import",
            ThumbError::TooLarge => "the image is too large to preview",
            ThumbError::Undecodable => "the image could not be decoded",
            ThumbError::Io(e) => return write!(f, "preview cache error: {e}"),
            ThumbError::Store(e) => return write!(f, "{e}"),
        })
    }
}

struct Source {
    root: String,
    rel_path: String,
    content_hash: String,
    orientation: Option<u8>,
}

fn source(store: &Store, id: i64) -> StoreResult<Option<Source>> {
    Ok(store
        .conn()
        .query_row(
            "SELECT r.path, p.rel_path, p.content_hash, p.orientation
             FROM photo p JOIN source_root r ON r.id = p.root_id WHERE p.id = ?1",
            [id],
            |r| {
                Ok(Source {
                    root: r.get(0)?,
                    rel_path: r.get(1)?,
                    content_hash: r.get(2)?,
                    orientation: r.get(3)?,
                })
            },
        )
        .optional()?)
}

/// `<cache>/<first two hex digits>/<hash>-<edge>-v<version>.jpg`. The hash is checked to be hex
/// so a bad row can never name a path outside the cache.
pub fn cache_path(cache: &Path, hash: &str) -> Option<PathBuf> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(
        cache
            .join(&hash[..2])
            .join(format!("{hash}-{EDGE}-v{VERSION}.jpg")),
    )
}

struct Gate {
    busy: Mutex<usize>,
    freed: Condvar,
}

static GATE: Gate = Gate {
    busy: Mutex::new(0),
    freed: Condvar::new(),
};

/// Holds one of the `MAX_PARALLEL` decode slots until dropped.
struct Slot;

impl Slot {
    fn take() -> Slot {
        let mut busy = GATE.busy.lock().unwrap_or_else(|e| e.into_inner());
        while *busy >= MAX_PARALLEL {
            busy = GATE.freed.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        *busy += 1;
        Slot
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *GATE.busy.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        GATE.freed.notify_one();
    }
}

/// Decodes with the shared bounded decoder (the same one import uses), shrinks and rotates
/// upright, then encodes a JPEG.
pub fn render(bytes: &[u8], orientation: Option<u8>) -> Result<Vec<u8>, ThumbError> {
    let img = crate::decode::decode(bytes).map_err(|e| match e {
        crate::decode::DecodeError::TooLarge => ThumbError::TooLarge,
        _ => ThumbError::Undecodable,
    })?;
    let mut thumb = img.thumbnail(EDGE, EDGE);
    if let Some(o) = orientation.and_then(Orientation::from_exif) {
        thumb.apply_orientation(o);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&thumb.to_rgb8())
        .map_err(|e| ThumbError::Io(e.to_string()))?;
    Ok(out)
}

/// The preview for photo `id`: from the cache when present, which keeps working while the
/// original is offline, otherwise made from the original after confirming its content hash.
pub fn get(store: &Mutex<Store>, cache: &Path, id: i64) -> Result<Vec<u8>, ThumbError> {
    let src = {
        let store = store
            .lock()
            .map_err(|_| ThumbError::Store("library lock poisoned".into()))?;
        source(&store, id).map_err(|e| ThumbError::Store(e.to_string()))?
    }
    .ok_or(ThumbError::UnknownPhoto)?;
    let path = cache_path(cache, &src.content_hash).ok_or(ThumbError::UnknownPhoto)?;
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let _slot = Slot::take();
    // Same containment rule as the file check: a link that now points outside the root counts
    // as missing. The read is capped at the import size limit.
    let original =
        crate::import::resolve_original(&src.root, &src.rel_path).ok_or(ThumbError::Missing)?;
    let mut bytes = Vec::new();
    std::fs::File::open(&original)
        .and_then(|f| {
            f.take(crate::import::MAX_FILE_BYTES + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|_| ThumbError::Missing)?;
    if bytes.len() as u64 > crate::import::MAX_FILE_BYTES {
        return Err(ThumbError::Changed);
    }
    let (hash, _) = crate::metadata::content_hash(bytes.as_slice())
        .map_err(|e| ThumbError::Io(e.to_string()))?;
    if hash != src.content_hash {
        return Err(ThumbError::Changed);
    }
    let thumb = render(&bytes, src.orientation)?;
    write_atomic(&path, &thumb).map_err(|e| ThumbError::Io(e.to_string()))?;
    Ok(thumb)
}

/// Writes beside the target and renames, so a crash never leaves a partial file under the final
/// name. A failed write leaves only the temporary file, which the next write replaces.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Gps, NewPhoto};
    use crate::test_support::Scratch;
    use image::{DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;

    /// 640x480, red in the top-left quarter, so rotation direction is visible.
    fn source_png() -> Vec<u8> {
        let img = RgbImage::from_fn(640, 480, |x, y| {
            if x < 320 && y < 240 {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            }
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }

    fn decode(bytes: &[u8]) -> DynamicImage {
        image::load_from_memory_with_format(bytes, ImageFormat::Jpeg).unwrap()
    }

    fn is_red(img: &DynamicImage, x: u32, y: u32) -> bool {
        let p = img.get_pixel(x, y);
        p[0] > 200 && p[2] < 60
    }

    #[test]
    fn shrinks_and_turns_upright() {
        let plain = decode(&render(&source_png(), None).unwrap());
        assert_eq!(plain.dimensions(), (320, 240));
        assert!(is_red(&plain, 10, 10));
        // Orientation 6: the camera was turned clockwise, so the preview is rotated 90° clockwise
        // and the red corner moves to the top right.
        let turned = decode(&render(&source_png(), Some(6)).unwrap());
        assert_eq!(turned.dimensions(), (240, 320));
        assert!(is_red(&turned, 230, 10));
        assert!(!is_red(&turned, 10, 10));
    }

    #[test]
    fn refuses_corrupt_and_oversized_images() {
        assert_eq!(render(b"not an image", None), Err(ThumbError::Undecodable));
        // A PNG header, with a correct checksum, claiming 40,000 x 40,000 pixels.
        let mut huge = source_png();
        huge[16..20].copy_from_slice(&40_000u32.to_be_bytes());
        huge[20..24].copy_from_slice(&40_000u32.to_be_bytes());
        let crc = crc32(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(render(&huge, None), Err(ThumbError::TooLarge));
    }

    #[test]
    fn cache_paths_stay_inside_the_cache() {
        let cache = Path::new("cache");
        let hash = "ab".repeat(32);
        assert_eq!(
            cache_path(cache, &hash).unwrap(),
            cache
                .join("ab")
                .join(format!("{hash}-{EDGE}-v{VERSION}.jpg"))
        );
        assert_eq!(cache_path(cache, "../../etc/passwd"), None);
        assert_eq!(cache_path(cache, &"zz".repeat(32)), None);
    }

    fn imported(lib: &Scratch, src: &Scratch, bytes: &[u8]) -> (Mutex<Store>, i64) {
        let original = src.path().join("p.png");
        std::fs::write(&original, bytes).unwrap();
        let (hash, size) = crate::metadata::content_hash(bytes).unwrap();
        let mut store = Store::open(&lib.path().join("library.sqlite3")).unwrap();
        let root = store.add_root("src", src.path().to_str().unwrap()).unwrap();
        let photo = NewPhoto {
            rel_path: "p.png".into(),
            size_bytes: size,
            content_hash: hash,
            mtime_ns: None,
            gps: Gps::Absent,
            captured: None,
            make: None,
            model: None,
            orientation: None,
            width: Some(640),
            height: Some(480),
        };
        store.import_batch(root, &[photo]).unwrap();
        let id = store.photo_files().unwrap()[0].id;
        (Mutex::new(store), id)
    }

    #[test]
    fn caches_previews_and_serves_them_while_the_original_is_offline() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        let first = get(&store, &cache, id).unwrap();
        std::fs::remove_file(src.path().join("p.png")).unwrap();
        assert_eq!(get(&store, &cache, id).unwrap(), first);
        assert_eq!(get(&store, &cache, id + 1), Err(ThumbError::UnknownPhoto));
    }

    #[test]
    fn missing_or_replaced_originals_get_no_preview() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        std::fs::write(src.path().join("p.png"), b"someone else's file").unwrap();
        assert_eq!(get(&store, &cache, id), Err(ThumbError::Changed));
        std::fs::remove_file(src.path().join("p.png")).unwrap();
        assert_eq!(get(&store, &cache, id), Err(ThumbError::Missing));
        assert!(
            !cache.exists(),
            "nothing is cached for content that was not verified"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_original_replaced_by_a_link_outside_its_folder_gets_no_preview() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let outside = Scratch::new("thumb-outside");
        let cache = lib.path().join("thumbs");
        let bytes = source_png();
        let (store, id) = imported(&lib, &src, &bytes);
        // Same content, so only the containment rule can refuse it.
        std::fs::write(outside.path().join("p.png"), &bytes).unwrap();
        std::fs::remove_file(src.path().join("p.png")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("p.png"), src.path().join("p.png")).unwrap();
        assert_eq!(get(&store, &cache, id), Err(ThumbError::Missing));
    }
}
