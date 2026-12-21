# Rebuild comparison and candidate hashes

A rebuild is reproducible when two builds of the same commit are byte for byte the same. This page
says how to check that with `tools/compare_builds.py` and keeps the SHA-256 record of each V1
candidate build. Build steps are in [Build and install](build-and-install.md).

## Run the comparison

On one computer, for the candidate commit:

1. Clone the repository twice, into two different folders, and check out the same commit in both.
2. In each, follow [Build and install](build-and-install.md) for that system (`npm ci`, then the
   Windows or macOS build command). Build the second one after the first has finished.
3. Compare the two outputs:

   ```sh
   python3 tools/compare_builds.py <first clone>/src-tauri/target/release/photo-mapper.exe <second clone>/src-tauri/target/release/photo-mapper.exe
   python3 tools/compare_builds.py "<first clone>/src-tauri/target/release/bundle/macos/Photo Mapper.app" "<second clone>/src-tauri/target/release/bundle/macos/Photo Mapper.app"
   ```

   Use the first line on Windows and the second on macOS. Add the installers (`bundle/nsis`,
   `bundle/msi`, `bundle/dmg`) the same way if they are built.
4. Record the result below: `RESULT: identical`, or the files and byte ranges that differ.
5. `python3 tools/compare_builds.py --hash <path>` prints the SHA-256 and size of each file for
   the record.

The tool exits with 0 when everything matches and 1 when anything differs. It exits with 2, and reports nothing as matching, when a file or folder cannot be read. A difference of a few
bytes at the same place in each rebuild usually means a value stamped in at build time; name it if
it can be found, and do not call the build reproducible until it is accounted for. The two folders
have different paths, so a path compiled into the binary also shows up as a difference.

## Record

Not run yet. The final Windows and macOS desktop runs fill this in for the V1 candidate commit.

| System | Commit | File | SHA-256 (first build) | Rebuild result |
| --- | --- | --- | --- | --- |
| Windows x64 | `9777935` | `photo-mapper.exe` | `a6e5f22d1fa9418ddb40e8c0d9a736513f178ce7d9c422d4c5c4afe3ecdb0f2e` | RESULT: different; the differing bytes are only the link TimeDateStamp (PE header and debug entries) and the PDB GUID (see the Windows final checks record) |
| macOS arm64 | | `Photo Mapper.app` (all files) | | |

Earlier hashes in the results documents come from different commits and machines and were never
compared with a rebuild.

