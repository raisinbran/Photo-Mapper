# Windows native checks for #143 and #159

Windows 11 26H2 build 26300.10253, Intel Core i7-14700K, 31.72 GiB usable RAM.
Windows current source `eca64f8ac73b9d0b278912c11176d45c6a671967`, schema 10 baseline `75904d4e824bfe7870d16f58eb776db663b89d35`.
Windows · Release builds via npm ci and npx tauri build --no-bundle. Current 0.8.1 SHA-256 `F506C91E9AEA28824B8E514FFBD25FF69C9F59E7EBDC53D8CA4B29FA22827E05`. Baseline 0.7.1 built separately from a git archive under <temp>.
Windows · Synthetic 96×80 JPEGs generated outside the repo. Timings include desktop automation and polling latency. Isolated <profile> only.

Windows · C PASS — Select all in <photos> and press Enter. All 20,000 added and listed by 12.8 s. Progress advanced throughout. Three models and two years of EXIF dates.
Windows · C PASS — Search b012 returned 100 by 0.31 s. Escape cleared it. All 20,000 sorted by oldest 0.37 s, newest 0.40 s, name ascending 0.35 s, descending 0.36 s, camera 0.37 s and added 0.37 s. List order changed and controls remained responsive.
Windows · C PASS — Fable-1 returned 6,666 by 0.30 s. From 1 Jan 2025 reduced this to 3,293 by 0.30 s after the last digit, matching SQLite. Alt+F4 with date focus opened the calendar. Dismissed it and used Close.
Windows · D PASS — Schema 10 imported 20,000 in 13.6 s. After quit, seeded three tags, three projects, 18 links and four flags in the closed test catalog. Current build showed 20,000 at 1.24 s from process start. Schema 11 quick_check passed and ordered photo, group and link row digests matched before and after.

Windows · B PASS — Center s00, zoom out until both clusters of three appear, pan across 180° and select Use map view as area. Exactly 6 of 60 shown, s00–s05 at ±179.50°, ±179.75° and ±179.99°. Zero distant matches.
Windows · E PASS — Import five JPEGs and one ASCII DXF together, save two-point placement, quit, move the folder and relink after restart. “Relinked. 5 photos and 1 drawing found with identical content.” Preview loaded, Zoom to drawing showed the line and registration remained stored.
Windows · A NOT RUN — Layout and keyboard checks pending. All 60 imported, 50 located, three cameras, three folders and two years. Seeded 40 tags and eight projects with 144 links in the closed catalog.
