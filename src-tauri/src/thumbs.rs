//! Small previews of imported photos, made on demand and cached in the library folder. The cache
//! holds freshly encoded JPEGs, so no EXIF (and no GPS) from the original is copied into it.

use crate::db::{Result as StoreResult, Store};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use rusqlite::OptionalExtension;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

/// Longest edge of a cached preview, in pixels.
pub const EDGE: u32 = 320;
/// Longest edge of the viewer's picture, which is made when asked for and never cached.
pub const VIEW_EDGE: u32 = 1600;
/// Bumped when the preview format changes, so older cache files are ignored.
const VERSION: u32 = 1;
/// A cached preview is a 320 px JPEG, normally well under 100 KB; anything larger is not ours.
const MAX_CACHE_BYTES: u64 = 1024 * 1024;
/// Decoder memory allowed for checking a cached preview: a 320 x 320 RGB image is 300 KiB.
const MAX_CACHE_DECODE_BYTES: u64 = 4 * 1024 * 1024;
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
    encode(&decode(bytes)?, orientation, EDGE, 80)
}

fn decode(bytes: &[u8]) -> Result<image::DynamicImage, ThumbError> {
    crate::decode::decode(bytes).map_err(|e| match e {
        crate::decode::DecodeError::TooLarge => ThumbError::TooLarge,
        _ => ThumbError::Undecodable,
    })
}

fn encode(
    img: &image::DynamicImage,
    orientation: Option<u8>,
    edge: u32,
    quality: u8,
) -> Result<Vec<u8>, ThumbError> {
    let mut thumb = img.thumbnail(edge, edge);
    if let Some(o) = orientation.and_then(Orientation::from_exif) {
        thumb.apply_orientation(o);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&thumb.to_rgb8())
        .map_err(|e| ThumbError::Io(e.to_string()))?;
    Ok(out)
}

/// The bytes of the original, only while they are still what was imported.
fn original(src: &Source) -> Result<Vec<u8>, ThumbError> {
    // Same containment rule as the file check: a link that now points outside the root counts
    // as missing. The read is capped at the import size limit.
    let path =
        crate::import::resolve_original(&src.root, &src.rel_path).ok_or(ThumbError::Missing)?;
    let bytes = read_capped(&path, crate::import::MAX_FILE_BYTES)
        .map_err(|_| ThumbError::Missing)?
        .ok_or(ThumbError::Changed)?;
    let (hash, _) = crate::metadata::content_hash(bytes.as_slice())
        .map_err(|e| ThumbError::Io(e.to_string()))?;
    if hash != src.content_hash {
        return Err(ThumbError::Changed);
    }
    Ok(bytes)
}

fn lookup(store: &Mutex<Store>, id: i64) -> Result<Source, ThumbError> {
    let store = store
        .lock()
        .map_err(|_| ThumbError::Store("library lock poisoned".into()))?;
    source(&store, id)
        .map_err(|e| ThumbError::Store(e.to_string()))?
        .ok_or(ThumbError::UnknownPhoto)
}

/// The viewer's picture of photo `id`, upright and at most `VIEW_EDGE` long. A smaller original
/// keeps its own size. Nothing is written to disk.
pub fn view(store: &Mutex<Store>, id: i64) -> Result<Vec<u8>, ThumbError> {
    let src = lookup(store, id)?;
    let _slot = Slot::take();
    let bytes = original(&src)?;
    let img = decode(&bytes)?;
    let edge = VIEW_EDGE.min(img.width().max(img.height()));
    encode(&img, src.orientation, edge, 85)
}

/// The preview for photo `id`: from the cache when present, which keeps working while the
/// original is offline, otherwise made from the original after confirming its content hash.
pub fn get(store: &Mutex<Store>, cache: &Path, id: i64) -> Result<Vec<u8>, ThumbError> {
    let src = lookup(store, id)?;
    let path = cache_path(cache, &src.content_hash).ok_or(ThumbError::UnknownPhoto)?;
    // Checking a cached preview decodes it too, so it takes a slot like making one. Holding the
    // slot also means a request that waited sees a preview another request just finished.
    let _slot = Slot::take();
    if let Some(bytes) = read_cached(cache, &path) {
        return Ok(bytes);
    }
    let bytes = original(&src)?;
    let thumb = render(&bytes, src.orientation)?;
    // A cache folder that is not the app's own (a link put in its place) is not written through;
    // the preview is still returned, just not cached.
    if cache_dir_ok(cache, &path, true) {
        write_atomic(&path, &thumb).map_err(|e| ThumbError::Io(e.to_string()))?;
    }
    Ok(thumb)
}

/// Saves the preview of an image already decoded, so that showing it later never needs the
/// original. A failure is left for `get` to make good from the original.
pub fn store_preview(cache: &Path, hash: &str, img: &image::DynamicImage, orientation: Option<u8>) {
    let Some(path) = cache_path(cache, hash) else {
        return;
    };
    let _slot = Slot::take();
    if read_cached(cache, &path).is_some() {
        return;
    }
    if let Ok(thumb) = encode(img, orientation, EDGE, 80) {
        if cache_dir_ok(cache, &path, true) {
            let _ = write_atomic(&path, &thumb);
        }
    }
}

/// Reads a regular file of at most `cap` bytes. `Ok(None)` when it is larger: the size is checked
/// before reading, and the read itself stops one byte past the cap in case the file grows.
fn read_capped(path: &Path, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
    let file = std::fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    if meta.len() > cap {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(cap + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= cap).then_some(bytes))
}

/// Whether the cache folder and the entry's two-hex subfolder are real directories, not links,
/// so reads and writes stay inside the app's own cache. With `create`, each missing folder is
/// made in order, and only after the folder above it was confirmed real, so nothing is created
/// behind a link.
fn cache_dir_ok(cache: &Path, entry: &Path, create: bool) -> bool {
    let Some(sub) = entry.parent() else {
        return false;
    };
    if sub.parent() != Some(cache) {
        return false;
    }
    let real_dir = |p: &Path| {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    };
    let ensure = |p: &Path| {
        if create && std::fs::symlink_metadata(p).is_err() {
            // Not recursive: the parent was already checked (the library folder exists).
            let _ = std::fs::create_dir(p);
        }
        real_dir(p)
    };
    ensure(cache) && ensure(sub)
}

/// A cached preview, only if it sits in the app's own cache folders, is a small regular file,
/// ends where a JPEG ends, and decodes within preview-sized limits that the decoder enforces
/// from the header before allocating. Anything else (oversized, truncated, foreign) is ignored
/// and made again.
fn read_cached(cache: &Path, path: &Path) -> Option<Vec<u8>> {
    if !cache_dir_ok(cache, path, false) {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let bytes = read_capped(path, MAX_CACHE_BYTES).ok()??;
    // The JPEG decoder tolerates truncation, so also require the end-of-image marker we write.
    if !bytes.ends_with(&[0xff, 0xd9]) {
        return None;
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(&bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(EDGE);
    limits.max_image_height = Some(EDGE);
    limits.max_alloc = Some(MAX_CACHE_DECODE_BYTES);
    reader.limits(limits);
    reader.decode().ok().map(|_| bytes)
}

/// Writes a uniquely named, newly created temporary file beside the target and renames it, so a
/// crash never leaves a partial file under the final name and two writers never share a
/// temporary file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let names = std::iter::repeat_with(|| {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        path.with_extension(format!("tmp{}-{n}", std::process::id()))
    });
    write_via_temp(path, bytes, names)
}

/// Tries up to eight temporary names. A name already taken by someone else's file is skipped
/// and that file left alone; only a temporary file this call created is removed on failure.
fn write_via_temp(
    path: &Path,
    bytes: &[u8],
    names: impl IntoIterator<Item = PathBuf>,
) -> std::io::Result<()> {
    for tmp in names.into_iter().take(8) {
        let mut f = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = (|| {
            std::io::Write::write_all(&mut f, bytes)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        return result;
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no free temporary name for the preview cache",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Gps, NewPhoto};
    use crate::test_support::Scratch;
    use image::{DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage};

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
    fn the_viewer_picture_keeps_a_small_original_at_its_size_and_is_not_cached() {
        let lib = Scratch::new("view-lib");
        let src = Scratch::new("view-src");
        let (store, id) = imported(&lib, &src, &source_png());
        let picture = decode(&view(&store, id).unwrap());
        assert_eq!(picture.dimensions(), (640, 480));
        assert!(!lib.path().join("thumbs").exists());
        std::fs::remove_file(src.path().join("p.png")).unwrap();
        assert_eq!(view(&store, id), Err(ThumbError::Missing));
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
        let real = std::fs::canonicalize(src.path()).unwrap();
        let root = store.add_root("src", real.to_str().unwrap()).unwrap();
        let photo = NewPhoto {
            rel_path: "p.png".into(),
            size_bytes: size,
            content_hash: hash,
            stamp: None,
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

    #[test]
    fn an_original_replaced_by_an_oversized_file_is_refused_without_reading_it() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        // Sparse, so the test itself stays small on disk.
        let f = std::fs::File::create(src.path().join("p.png")).unwrap();
        f.set_len(crate::import::MAX_FILE_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(get(&store, &cache, id), Err(ThumbError::Changed));
    }

    #[test]
    fn a_malformed_or_oversized_cache_file_is_made_again() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        let good = get(&store, &cache, id).unwrap();
        let hash = store.lock().unwrap().photo_files().unwrap()[0]
            .content_hash
            .clone();
        let path = cache_path(&cache, &hash).unwrap();
        for bad in [b"not a jpeg".to_vec(), good[..good.len() / 2].to_vec()] {
            std::fs::write(&path, &bad).unwrap();
            assert_eq!(get(&store, &cache, id).unwrap(), good);
        }
        let f = std::fs::File::create(&path).unwrap();
        f.set_len(MAX_CACHE_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(get(&store, &cache, id).unwrap(), good);
        assert_eq!(std::fs::read(&path).unwrap(), good);
    }

    /// A cached preview is an ordinary file that can itself be imported as an original, so
    /// removing a photo never deletes its preview: here that would delete another photo's original.
    #[test]
    fn removing_a_photo_leaves_its_preview_which_may_be_another_photos_original() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, a) = imported(&lib, &src, &source_png());
        let preview = get(&store, &cache, a).unwrap();
        let hash = store.lock().unwrap().photo_files().unwrap()[0]
            .content_hash
            .clone();
        let path = cache_path(&cache, &hash).unwrap();
        let report = crate::import::run(
            &store,
            std::slice::from_ref(&path),
            &std::sync::atomic::AtomicBool::new(false),
            &lib.path().join("import-previews"),
            |_| {},
        );
        assert_eq!(report.added, 1, "the preview file imports as photo B");
        store.lock().unwrap().remove_photos(&[a]).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            preview,
            "B's original is untouched"
        );
        assert!(
            src.path().join("p.png").exists(),
            "A's original is untouched"
        );
        assert_eq!(get(&store, &cache, a), Err(ThumbError::UnknownPhoto));
        let b = store.lock().unwrap().photo_files().unwrap()[0].id;
        assert!(get(&store, &cache, b).is_ok());
    }

    #[test]
    fn concurrent_requests_for_one_uncached_photo_agree_and_leave_one_valid_file() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        let results: Vec<_> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..6)
                .map(|_| s.spawn(|| get(&store, &cache, id).unwrap()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(results.windows(2).all(|w| w[0] == w[1]));
        let hash = store.lock().unwrap().photo_files().unwrap()[0]
            .content_hash
            .clone();
        let path = cache_path(&cache, &hash).unwrap();
        assert_eq!(
            decode(&std::fs::read(&path).unwrap()).dimensions(),
            (320, 240)
        );
        let leftovers = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(leftovers, 1, "no temporary files are left behind");
    }

    #[test]
    fn a_reimported_photo_keeps_its_id_and_gets_a_new_revision_and_preview() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        let before_rev = store.lock().unwrap().all_photos().unwrap()[0]
            .content_hash
            .clone();
        let before = get(&store, &cache, id).unwrap();
        // Same path, new content: the import updates the row in place.
        let img = RgbImage::from_fn(640, 480, |_, _| Rgb([0, 255, 0]));
        let mut green = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut green), ImageFormat::Png)
            .unwrap();
        std::fs::write(src.path().join("p.png"), &green).unwrap();
        let (hash, size) = crate::metadata::content_hash(green.as_slice()).unwrap();
        {
            let mut s = store.lock().unwrap();
            let real = std::fs::canonicalize(src.path()).unwrap();
            let root = s.add_root("src", real.to_str().unwrap()).unwrap();
            let photo = NewPhoto {
                rel_path: "p.png".into(),
                size_bytes: size,
                content_hash: hash.clone(),
                stamp: None,
                gps: Gps::Absent,
                captured: None,
                make: None,
                model: None,
                orientation: None,
                width: Some(640),
                height: Some(480),
            };
            s.import_batch(root, &[photo]).unwrap();
        }
        let after = store.lock().unwrap().all_photos().unwrap();
        assert_eq!((after.len(), after[0].id), (1, id));
        assert_ne!(after[0].content_hash, before_rev);
        assert_eq!(after[0].content_hash, hash);
        assert_ne!(get(&store, &cache, id).unwrap(), before);
    }

    /// Sets a baseline JPEG's frame size in its SOF0 header, leaving the file small.
    fn claim_size(jpeg: &mut [u8], w: u16, h: u16) {
        let sof = jpeg.windows(2).position(|m| m == [0xff, 0xc0]).unwrap();
        jpeg[sof + 5..sof + 7].copy_from_slice(&h.to_be_bytes());
        jpeg[sof + 7..sof + 9].copy_from_slice(&w.to_be_bytes());
    }

    #[test]
    fn a_small_cache_file_claiming_huge_dimensions_is_refused_before_decoding() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        let good = get(&store, &cache, id).unwrap();
        let hash = store.lock().unwrap().photo_files().unwrap()[0]
            .content_hash
            .clone();
        let path = cache_path(&cache, &hash).unwrap();
        let mut huge = good.clone();
        claim_size(&mut huge, 20_000, 20_000);
        assert!(huge.len() < 100_000);
        std::fs::write(&path, &huge).unwrap();
        assert_eq!(read_cached(&cache, &path), None);
        assert_eq!(get(&store, &cache, id).unwrap(), good);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_cache_subfolder_is_neither_read_nor_written() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let outside = Scratch::new("thumb-outside");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        let hash = store.lock().unwrap().photo_files().unwrap()[0]
            .content_hash
            .clone();
        let path = cache_path(&cache, &hash).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        std::os::unix::fs::symlink(outside.path(), path.parent().unwrap()).unwrap();
        let preview = get(&store, &cache, id).unwrap();
        assert_eq!(decode(&preview).dimensions(), (320, 240));
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
        // A valid preview planted behind the link is not served either.
        std::fs::write(outside.path().join(path.file_name().unwrap()), &preview).unwrap();
        assert_eq!(read_cached(&cache, &path), None);
    }

    #[test]
    fn a_taken_temporary_name_is_skipped_and_left_alone() {
        let dir = Scratch::new("thumb-tmp");
        let target = dir.path().join("t.jpg");
        let taken = dir.path().join("t.tmp-a");
        let free = dir.path().join("t.tmp-b");
        std::fs::write(&taken, b"someone else's").unwrap();
        write_via_temp(&target, b"preview", [taken.clone(), free.clone()]).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"preview");
        assert_eq!(std::fs::read(&taken).unwrap(), b"someone else's");
        assert!(!free.exists());
        // With every name taken, nothing is written and nothing is removed.
        let err = write_via_temp(&dir.path().join("u.jpg"), b"x", [taken.clone()]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(taken.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_cache_folder_gets_nothing_created_behind_it() {
        let lib = Scratch::new("thumb-lib");
        let src = Scratch::new("thumb-src");
        let outside = Scratch::new("thumb-outside");
        let cache = lib.path().join("thumbs");
        let (store, id) = imported(&lib, &src, &source_png());
        std::os::unix::fs::symlink(outside.path(), &cache).unwrap();
        let preview = get(&store, &cache, id).unwrap();
        assert_eq!(decode(&preview).dimensions(), (320, 240));
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }
}
