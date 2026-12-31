//! Writes the app icons from text drawings (no binary assets in Git), then runs the Tauri build step
//! with an app manifest so each command needs an explicit capability permission.

use std::path::Path;

mod icon;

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
    "photo_view",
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
    "choose_print_logo",
    "print_logo",
    "remove_print_logo",
    "list_print_sets",
    "create_print_set",
    "rename_print_set",
    "delete_print_set",
    "set_print_set_project",
    "save_print_set_view",
    "add_print_area",
    "update_print_area",
    "delete_print_area",
    "duplicate_print_area",
    "reorder_print_areas",
    "prepare_publish",
    "print_page_preview",
    "plan_google_print",
    "show_google_view",
    "capture_google_view",
    "end_google_print",
    "list_groups",
    "create_group",
    "rename_group",
    "delete_group",
    "set_group_members",
    "set_project_drawings",
    "remove_photos",
];

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    std::fs::create_dir_all(&dir).expect("create icons dir");
    let p128 = icon::png(128);
    write_if_changed(&dir.join("32x32.png"), &icon::png(32));
    write_if_changed(&dir.join("128x128.png"), &p128);
    write_if_changed(&dir.join("icon.png"), &p128);
    write_if_changed(&dir.join("icon.ico"), &icon::ico());
    write_if_changed(&dir.join("icon.icns"), &icon::icns());
    for input in ["build.rs", "icon.rs", "icon-src"] {
        println!("cargo:rerun-if-changed={input}");
    }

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
