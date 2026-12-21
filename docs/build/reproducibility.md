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
| Windows x64 | | `photo-mapper.exe` | | |
| macOS arm64 | 9777935 | `Photo Mapper.app` (all files) | Executable `221b1919ff6047fbf174d2cc1c64711ea812b6e8b331d60f760fa95a9578d559`; Info.plist `9e6b6868dd1b4e26b1333dc42db92e9154d10fd2b1dba8628182020e84b2b29a`; CodeResources `6e5926f6de5b590af3504f3c11cec428fb2302feb0ee4014c303026f282c3ad6`; icon `941ff523c9755d3400bda080dbbdb1bcc2113c86760336516bc325f42858603f`; licences `abbdd935420261d5a7f9ab3e6e2ed12fc93aefaf18e63a9baf7572a19c5a3708`; notices `4a39c62173eb7fbdbdcbd30660305fcace137a341953767a5dd7e49c72d4fdf9` | Different: only the executable, 48 bytes in 2 ranges: `LC_UUID` (16 B) and the code-signature hash of page 0 (32 B), which covers the UUID. `.dmg` differs too. Cause of the UUID change not determined. |

Earlier hashes in the results documents come from different commits and machines and were never
compared with a rebuild.
