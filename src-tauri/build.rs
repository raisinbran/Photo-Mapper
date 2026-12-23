//! Writes the app icons from code (no binary assets in Git), then runs the Tauri build step with
//! an app manifest so each command needs an explicit capability permission.

use std::path::Path;

const COMMANDS: &[&str] = &[
    "app_info",
    "list_points",
    "set_flag",
    "report_metrics",
    "import_photos",
    "cancel_import",
    "export_preview",
    "export_photos",
    "cancel_export",
    "check_files",
    "thumbnail",
    "online_maps",
    "set_online_maps",
    "online_tile",
    "clear_tile_cache",
    "custom_imagery",
    "set_custom_imagery",
    "remove_custom_imagery",
    "map_keys",
    "set_map_key",
    "remove_map_key",
    "clear_map_key_tiles",
    "maptiler_logo",
    "open_maptiler",
    "backup_library",
    "restore_state",
    "stage_restore",
    "discard_restore",
    "list_roots",
    "relink_root",
    "open_osm_copyright",
    "import_drawing",
    "list_drawings",
    "drawing_geometry",
    "set_drawing_visible",
    "set_drawing_opacity",
    "set_drawing_layer_visible",
    "remove_drawing",
    "preview_registration",
    "register_drawing",
    "set_drawing_unit",
    "clear_drawing_registration",
    "drawing_map_geometry",
    "list_known_crs",
    "suggest_known_crs",
    "suggest_crs_for_drawing",
    "place_drawing_with_crs",
    "prepare_print",
    "save_print",
    "list_print_sets",
    "create_print_set",
    "rename_print_set",
    "delete_print_set",
    "add_print_area",
    "update_print_area",
    "delete_print_area",
    "duplicate_print_area",
    "reorder_print_areas",
    "prepare_publish",
    "print_page_preview",
    "plan_google_print",
    "capture_google_view",
    "list_groups",
    "create_group",
    "rename_group",
    "delete_group",
    "set_group_members",
    "remove_photos",
];

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    std::fs::create_dir_all(&dir).expect("create icons dir");
    let p32 = icon_png(32);
    let p128 = icon_png(128);
    write_if_changed(&dir.join("32x32.png"), &p32);
    write_if_changed(&dir.join("128x128.png"), &p128);
    write_if_changed(&dir.join("icon.png"), &p128);
    write_if_changed(&dir.join("icon.ico"), &ico(&[(32, &p32), (128, &p128)]));
    write_if_changed(&dir.join("icon.icns"), &icns(&p128));
    println!("cargo:rerun-if-changed=build.rs");

    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri build step");
}

fn write_if_changed(path: &Path, bytes: &[u8]) {
    if std::fs::read(path).ok().as_deref() != Some(bytes) {
        std::fs::write(path, bytes).expect("write icon");
    }
}

/// A rounded blue tile (the light theme's `--color-accent`) with a white map pin dot, drawn per pixel.
fn icon_png(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut raw = Vec::with_capacity((size * (size * 4 + 1)) as usize);
    for y in 0..size {
        raw.push(0); // PNG filter type: none
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = s * 0.2;
            let cx = px.clamp(r, s - r);
            let cy = py.clamp(r, s - r);
            let in_tile = (px - cx).powi(2) + (py - cy).powi(2) <= r * r;
            let in_dot = (px - s / 2.0).powi(2) + (py - s * 0.45).powi(2) <= (s * 0.18).powi(2);
            let rgba = match (in_tile, in_dot) {
                (true, true) => [255, 255, 255, 255],
                (true, false) => [0x20, 0xb8, 0xf0, 255],
                _ => [0, 0, 0, 0],
            };
            raw.extend_from_slice(&rgba);
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// zlib stream of uncompressed deflate blocks; the icons are tiny, so no compressor is needed.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        out.push((i == blocks.len() - 1) as u8);
        let len = block.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// ICO container holding PNG images (supported since Windows Vista).
fn ico(images: &[(u32, &[u8])]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        out.extend_from_slice(&[*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    out
}

/// ICNS container with one 128x128 PNG entry ("ic07").
fn icns(png128: &[u8]) -> Vec<u8> {
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(16 + png128.len() as u32).to_be_bytes());
    out.extend_from_slice(b"ic07");
    out.extend_from_slice(&(8 + png128.len() as u32).to_be_bytes());
    out.extend_from_slice(png128);
    out
}
