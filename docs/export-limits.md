# Export: known limits

- An export never replaces a file. A name is created with a hard link, which fails if the name exists, so another program cannot make us overwrite its file between a check and the write.
- The destination file system must support hard links. NTFS, APFS, HFS+ and the common Linux file systems do. FAT, exFAT (many removable drives and SD cards) and some network shares do not: an export there fails per file with "could not be written" and leaves nothing under a final name. There is deliberately no fallback to check-then-rename.
- Not yet verified on a real Windows or macOS machine: destination behaviour on those file systems, and cleanup of temporary files (`.pm-export-*.part`) after cancel or failure. Linux CI covers the logic only.
- A copy whose temporary name could not be removed is listed as copied with a note.
- Replacing existing files, and previewing name conflicts before copying, are not implemented.
