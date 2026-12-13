# Native workflow checkpoint for issue #149

Windows 11 x64, Photo Mapper 0.4.0 at 14ff7295163c8164ff23690887f9e9d8b545423b. Reused the locked release executable and verified SHA-256 348B396C9A4AC537366C8CCA1F7D3C053D93D4DB1C421758A464BAE09FE3CCCA.

| Step | Result | Evidence |
| --- | --- | --- |
| Launch | PASS | Fresh temporary profile, offline map, online maps left off throughout. |
| Mixed import | PASS | Two added from three selected. Synthetic 320 × 240 JPEG with GPS and PNG without GPS retained. Broken JPEG named as unreadable. |
| Preview | PASS | JPEG displayed the expected orange circle on blue. |
| Filter and pan | PASS | Current view showed one of two, then zero after dragging the point outside the view. All restored both. |
| Export | PASS | Two of two copied into an empty folder. Both SHA-256 hashes matched the originals. |
| CAD | PASS | Synthetic ASCII DXF imported as one line without a declared unit. |
| PDF preparation and save | NOT RUN | Opened print settings and canceled before preview. |
| Backup, restore, restart and relink | NOT RUN | Pending. |
| Quit without staged restore | PASS | Alt+F4 closed the window. Subsequent check found the process gone and successfully locked the first byte of library.lock. |
| Timed shutdown matrix | NOT RUN | Measure exit and lock release for title-bar mouse close and Alt+F4, each with and without a staged restore. |
| Originals | PASS | All four source hashes matched after exit. Temporary profile and fixtures deleted. |
| macOS workflow | NOT RUN | No Mac available in this session. |

Resume on the same build with fresh synthetic fixtures. Recreate the library, prepare and save a PDF, back up, stage restore, restart, relink and check hashes. Complete the timed matrix before requesting independent review. This checkpoint does not establish full acceptance.
