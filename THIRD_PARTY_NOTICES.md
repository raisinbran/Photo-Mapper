# Third-party notices

Photo Mapper bundles or links these components. Exact versions are pinned in `package-lock.json`
and `src-tauri/Cargo.lock`.

| Component | Licence | Use |
| --- | --- | --- |
| [MapLibre GL JS](https://github.com/maplibre/maplibre-gl-js) | BSD-3-Clause | Map rendering, bundled in the app |
| [Tauri](https://github.com/tauri-apps/tauri) and `@tauri-apps/api` | MIT or Apache-2.0 | Desktop shell |
| [tauri-plugin-dialog](https://github.com/tauri-apps/plugins-workspace) and [rfd](https://github.com/PolyMeilex/rfd) | MIT or Apache-2.0 / MIT | Native photo picker, opened from Rust |
| [Svelte](https://github.com/sveltejs/svelte) | MIT | User interface |
| [rusqlite](https://github.com/rusqlite/rusqlite) | MIT | SQLite access |
| [SQLite](https://sqlite.org/copyright.html) | Public domain | Library database, compiled in |
| [serde](https://github.com/serde-rs/serde), serde_json | MIT or Apache-2.0 | Serialization |
| [kamadak-exif](https://github.com/kamadak/exif-rs) | BSD-2-Clause | Reading photo EXIF metadata |
| [imagesize](https://github.com/Roughsketch/imagesize) | MIT | Reading image dimensions from headers |
| [image](https://github.com/image-rs/image) with zune-jpeg and png | MIT or Apache-2.0 | Confirming photos decode at import; decoding and encoding cached previews |
| [RustCrypto sha2](https://github.com/RustCrypto/hashes) | MIT or Apache-2.0 | SHA-256 content fingerprint for duplicate detection |
| [ureq](https://github.com/algesten/ureq), [rustls](https://github.com/rustls/rustls) and [ring](https://github.com/briansmith/ring) | MIT or Apache-2.0 / Apache-2.0 and ISC-style | Native tile requests to the one approved map host (B3 online basemap) |
| [webpki-roots](https://github.com/rustls/webpki-roots) | CDLA-Permissive-2.0 | Bundled Mozilla root certificates for those requests |
| [windows-sys](https://github.com/microsoft/windows-rs) (Windows only) | MIT or Apache-2.0 | Reading a file's change time for the startup file check |

The Rust dependency tree (468 packages, test-only ones included) is permissively licensed (MIT, Apache-2.0, BSD, ISC,
Zlib, Unicode-3.0, Unlicense, CC0, CDLA-Permissive-2.0) apart from five MPL-2.0 packages, which are file-level copyleft
and used unmodified. A complete generated notice file is a packaging (B4) task.

The design tokens adapt the Scribe design guide by the same owner.
