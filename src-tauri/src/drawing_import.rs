//! Importing a CAD drawing into the library: resolve the picked file, read it once, hash and parse
//! those same bytes, and store the result. The file is only read.

use std::io::Read;
use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;

use crate::cad::dxf;
use crate::db::Store;
use crate::drawing_store::NewDrawing;

pub const EXTENSIONS: &[&str] = &["dxf"];
/// Largest allowed deviation of a flattened curve from the true curve, in metres.
const CURVE_TOLERANCE_M: f64 = 0.01;

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub id: i64,
    /// False when this file was already in the library and was re-read in place.
    pub created: bool,
}

/// Imports the picked file. Errors are short messages for the person; none contain a path.
pub fn import(store: &Mutex<Store>, picked: &Path) -> Result<Imported, String> {
    let path = std::fs::canonicalize(picked).map_err(|_| "The drawing could not be opened.")?;
    let meta = std::fs::metadata(&path).map_err(|_| "The drawing could not be opened.")?;
    if !meta.is_file() {
        return Err("That is not a file.".into());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("The file name is not supported.")?
        .to_string();
    crate::catalog::check_rel_path(&name).map_err(|_| "The file name is not supported.")?;
    let ext = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !ext.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
        return Err("Only ASCII DXF drawings can be added for now.".into());
    }
    let dir = path.parent().ok_or("That is not a file.")?;
    let root = dir.to_str().ok_or("The folder name is not supported.")?;
    let label = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.to_string());

    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|f| f.take(dxf::MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "The drawing could not be read.")?;
    if bytes.len() as u64 > dxf::MAX_FILE_BYTES {
        return Err(dxf::DxfError::TooLarge.to_string());
    }
    let (hash, size) = crate::metadata::content_hash(bytes.as_slice())
        .map_err(|_| "The drawing could not be read.")?;
    let drawing = dxf::parse_bytes(&bytes, CURVE_TOLERANCE_M).map_err(|e| e.to_string())?;
    drop(bytes);

    let mut store = store.lock().map_err(|_| "The library is busy.")?;
    let root_id = store.add_root(&label, root).map_err(|e| e.to_string())?;
    let added = store
        .add_drawing(&NewDrawing {
            root_id,
            rel_path: &name,
            size_bytes: size,
            content_hash: &hash,
            drawing: &drawing,
        })
        .map_err(|e| e.to_string())?;
    Ok(Imported {
        id: added.id,
        created: added.created,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    const LINE: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nROAD\n10\n0\n20\n0\n11\n10\n21\n5\n0\nENDSEC\n0\nEOF\n";

    fn store(dir: &Scratch) -> Mutex<Store> {
        Mutex::new(Store::open(&dir.path().join("library.sqlite3")).unwrap())
    }

    fn put(dir: &Scratch, sub: &str, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let folder = dir.path().join(sub);
        std::fs::create_dir_all(&folder).unwrap();
        let p = folder.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn imports_a_drawing_and_a_second_import_refreshes_it() {
        let dir = Scratch::new("drw-import");
        let s = store(&dir);
        let file = put(&dir, "site", "plan.DXF", LINE.as_bytes());
        let first = import(&s, &file).unwrap();
        assert!(first.created);
        let list = s.lock().unwrap().drawings().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].rel_path, "plan.DXF");
        assert_eq!(list[0].feature_count, 1);
        assert_eq!(list[0].size_bytes, LINE.len() as i64);

        std::fs::write(&file, LINE.replace("11\n10", "11\n20")).unwrap();
        let second = import(&s, &file).unwrap();
        assert_eq!(
            second,
            Imported {
                id: first.id,
                created: false
            }
        );
        let g = s
            .lock()
            .unwrap()
            .drawing_geometry(first.id)
            .unwrap()
            .unwrap();
        assert_eq!(g[0].points[1], [20.0, 5.0]);
    }

    #[test]
    fn the_source_file_is_left_exactly_as_it_was() {
        let dir = Scratch::new("drw-import-ro");
        let s = store(&dir);
        let file = put(&dir, "site", "a.dxf", LINE.as_bytes());
        import(&s, &file).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), LINE.as_bytes());
        let names: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().collect();
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn refuses_other_types_binary_garbage_and_directories_without_naming_paths() {
        let dir = Scratch::new("drw-import-bad");
        let s = store(&dir);
        let cases = [
            put(&dir, "x", "photo.jpg", b"\xff\xd8"),
            put(&dir, "x", "bin.dxf", b"AutoCAD Binary DXF\r\n\x1a\x00"),
            put(&dir, "x", "junk.dxf", b"not a drawing"),
            dir.path().join("x"),
            dir.path().join("missing.dxf"),
        ];
        for c in cases {
            let err = import(&s, &c).unwrap_err();
            assert!(
                !err.contains("Pm-test") && !err.contains(dir.path().to_str().unwrap()),
                "{err}"
            );
        }
        assert!(s.lock().unwrap().drawings().unwrap().is_empty());
    }
}
