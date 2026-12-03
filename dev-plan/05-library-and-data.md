# Photo library and data model

## Storage recommendation

Keep referenced originals by default: this avoids duplicating hundreds of large photos and preserves existing file organization. Offer a separately chosen managed-copy library for users who need a self-contained portable collection. The latter is proposed, not a silent copy on import.

A library is a user-selected folder containing the SQLite database, thumbnail cache, optional managed originals, drawing references or copies, derived CAD cache, a library manifest and optional local map references. It can live outside the installed application. An example with 1,000 originals averaging 5 MB is about 5 GB before caches, so copying everything is a meaningful storage decision. Show source versus managed storage clearly and estimate available disk space before copying.

For references inside the library or a registered root, use a normalized relative path with a root ID. For files elsewhere, store a root mapping and normalized relative location (absolute root path only in local configuration). Do not serialize arbitrary absolute paths as portable links. Moving a library or changing drive letters/mount points should prompt the user to relink a root once rather than every file. A referenced library does not make its originals portable: a moved library works fully only when the original roots are accessible or relinked. Offer managed mode for moving the entire collection. Never assume external paths exist on another OS.

Keep the reference library offline-capable even if some sources disconnect: metadata and cached thumbnails remain; mark missing originals, disable full-size view/export for those items and allow relink. A cache is not a backup. Never silently replace a missing original with a same-named file; confirm content identity.

## Proposed catalog

| Entity | Important fields and rules |
| --- | --- |
| Photo | Stable UUID, SHA-256 content fingerprint, byte length, media type, filename, import time, availability, storage mode, source root ID and relative path, original metadata provenance. |
| Metadata | Photo ID, latitude/longitude in WGS84, GPS altitude/direction/accuracy if present, original capture date text, normalized instant when offset known, local wall time, timezone confidence, make/model, lens, focal length, orientation, dimensions. Missing values remain null. |
| Source root | ID, display label, local base path mapping, availability and portability policy. |
| Project | Stable ID, unique name within library, optional description, created/modified time. |
| Project membership | Photo ID + project ID, unique pair, indexed both ways. |
| Tag and photo tag | Unique normalized tag label and many-to-many relationships; preserve user-visible spelling. |
| Thumbnail | Photo ID, size variant, local relative cache path, source fingerprint, generation state and version. |
| Settings / schema | Library ID and version, schema version, approved map mode, provider/layer and local user preferences; credentials outside DB. |

Use transactions, foreign keys and versioned migrations. Index capture date, camera, import date, normalized filename, project/tag memberships and GPS spatial range. Distinguish exact duplicate content from two different images captured at the same time or location. In the proposed baseline, identical bytes map to one logical photo with possible source references and multiple project memberships; display duplicates and do not import a second original without an explicit choice. Hash collisions or uncertain identity must be handled without overwriting an unrelated file.

## Import

1. Validate the user's file selection and file types; do not follow directory symlinks or arbitrary paths outside approved roots without explicit permission. Use native path APIs, protect against traversal, case collisions, and Unicode normalization issues.
2. Read metadata in a bounded worker and validate finite coordinates and ranges, EXIF hemisphere references, missing or malformed values, orientation, date and offset. Accept real zero latitude/longitude; do not treat null or missing as zero. Store raw source/provenance for normalized fields. If metadata sources disagree, flag conflicts and use a documented priority, not silent guessing.
3. Check the content fingerprint for duplicate handling. For managed copies, write into a temporary file, verify bytes/hash, then atomically rename on the same volume. Only commit a catalog record when referenced or managed data are valid enough to open; malformed GPS alone does not reject a usable image.
4. Generate small markers and larger previews locally with metadata-stripped cache images; use lazy generation, a bounded queue and cache limits. Handle very large images and corrupt input with decoder size/time limits.
5. Commit batches safely and provide incremental progress, cancellation and a per-file summary. A crash or cancel may leave completed imports intact but must not create dangling committed copies; clean orphan temporary files on recovery.

Initial recommended formats: JPEG and PNG with tested metadata support; HEIC/HEIF is important for modern phones and should be included in V1 if local decoding and packaging work across target OSes. TIFF and WebP are next candidates. RAW families need an explicit support decision. Display supported combinations of metadata reading, thumbnailing and full-size decoding honestly. Preserve all original bytes; do not write EXIF or XMP in the initial design. Date taken uses capture metadata, not filesystem timestamps, unless explicitly labeled as a fallback. Unzoned dates are shown as local recorded time, not fabricated UTC.

## Export and removal

Batch export copies the chosen originals to a chosen destination without modification; preserve filenames when possible. Preview filename conflicts and offer skip, rename or explicitly authorized replacement. Use atomic per-file writes where possible, progress, cancellation, checksum validation and a per-file result; never leave partial files under their final name. Warn that originals may contain sensitive GPS and device information. A separate opt-in sanitized export or project manifest is proposed for approval, not enabled by default.

Removing a photo removes library references, associations and app-owned cache; never delete a referenced original. Managed originals are removed only via a separate explicit confirmation explaining the effect. Deleting projects removes project membership, not photos. Relinking verifies fingerprint; replacing or refreshing metadata requires a deliberate workflow.

## Portability and durability

Provide per-platform packages (portable Windows build and Linux AppImage candidate; macOS app bundle with signing/notarization assessment), not one binary for all OSes. A portable library is OS-neutral at the data level. Use an exclusive writer lock, SQLite backup API/checkpoint for a consistent copy, migration backup and transactional upgrade; no active multi-writer or network-drive sync assumption. Close the library before copying if no verified backup workflow exists. Reopen the copy on another OS, relink sources or load managed files, and check counts, hashes, metadata, projects and thumbnails. Cache can be rebuilt locally. Treat credentials as machine-specific; do not put them in the portable manifest.

## CAD catalog and print state

Store stable drawing ID, fingerprint, file format/version, root-relative source or managed copy, selected model/layers, source CRS/units, registration parameters and validation status, unsupported-entity counts, project-drawing membership and local derived geometry keyed by source hash, model, transform and parser version. Keep entity IDs, styles, source provenance and spatial bounds. Unresolved CRS remains unplotted. Reimport explicitly and atomically; retain last good overlay on failure with a stale warning. Relink by fingerprint; removing an overlay does not delete the source. Backups preserve drawing provenance/cache or rebuild instructions, not prohibited map content.

Persist right-hand list scope and sort separately from shared filters. Freeze print extent, matching photo IDs, drawing visibility, provider/style and layout in a job snapshot; re-preview before changing them. Protect temporary files and PDF destinations, avoid retaining sensitive print history.

## Installed-host extraction and portable imagery

Store read-only overlay cache schema/version, source file hash and format, importer/version, available entity/layer identifiers and style, source CRS/units, exported transformation information if present, candidate evidence, selected CRS/operation/grid provenance and control residuals. Distinguish unresolved, approximate and verified registration. Preserve the original input; do not require native civil-object metadata or a custom Autodesk package. Save confirmed project CRS as a suggestion requiring confirmation on subsequent drawings. Cache and source interchange files must remain usable without the CAD host. Do not store credentials or original absolute paths in exported packages. Record local aerial/satellite basemap asset source, rights/attribution, acquisition date, ground resolution, CRS and extent, with path references or separately authorized copies. Do not embed unauthorized imagery in portable backups. Keep all geometry, imagery, coordinates and investigation records local.
