//! Prints what an isolated test profile's library holds after the native B2 import check:
//! `cargo run --example b2_check -- <profile folder>`. Read-only; it never opens a real library
//! unless given its folder, so pass only the temporary profile used for the check.

use rusqlite::{Connection, OpenFlags};
use std::path::Path;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: b2_check <profile folder>");
    let dir = Path::new(&dir);
    let db = Connection::open_with_flags(
        dir.join("library.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("open library read-only");
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    println!("schema version: {version}");
    let mut stmt = db
        .prepare(
            "SELECT rel_path, gps_state, file_state, lat, lon, orientation, width, height,
                    captured_utc, flagged
             FROM photo ORDER BY rel_path",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
            Ok(format!(
                "{:<24} gps={:<8} file={:<8} lat={:?} lon={:?} orient={:?} size={:?}x{:?} utc={:?} flag={}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<f64>>(3)?,
                r.get::<_, Option<f64>>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, bool>(9)?,
            ))
        })
        .unwrap();
    let mut n = 0;
    for row in rows {
        println!("{}", row.unwrap());
        n += 1;
    }
    println!("photos: {n}");

    let mut previews = 0;
    let mut with_exif = 0;
    if let Ok(dirs) = std::fs::read_dir(dir.join("thumbs")) {
        for sub in dirs.flatten() {
            for f in std::fs::read_dir(sub.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let bytes = std::fs::read(f.path()).unwrap_or_default();
                previews += 1;
                if bytes.windows(4).any(|w| w == b"Exif") {
                    with_exif += 1;
                }
            }
        }
    }
    println!("cached previews: {previews}, containing EXIF: {with_exif}");
}
