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

### What keeps rebuilds the same, and what never is

`src-tauri/.cargo/config.toml` gives the linker two settings (added after the 2026-12-21 runs, in
which both systems' rebuilds differed):

- **Windows:** `/Brepro`, so `link.exe` writes a hash of the output where it would write the build
  time and a random debug GUID. The Windows comparison differed at the PE header's time stamp
  (offset 0x100) and in a 16-byte range near the debug record.
- **macOS:** `-oso_prefix .`, so `ld64` records the object-file paths of its debug map relative to
  the build folder. Those paths go into the hash `ld64` uses for `LC_UUID`, the only part of the
  executable that differed (with the signature's hash of the page that holds it).

Neither setting has been checked by a rebuild comparison yet; the next run of section 9c checks
them. The installers can still differ when the app inside them is the same, because installer
formats store build times and, for the MSI, identifiers made new on every build. Compare the executable and the `.app` folder for the record, and list the installers'
result beside them.

## Record

Filled in by the final Windows and macOS desktop runs. The two `9777935` rows were measured
before the two linker settings above were added.

| System | Commit | File | SHA-256 (first build) | Rebuild result |
| --- | --- | --- | --- | --- |
| Windows x64 | `9777935` | `photo-mapper.exe` | `a6e5f22d1fa9418ddb40e8c0d9a736513f178ce7d9c422d4c5c4afe3ecdb0f2e` | RESULT: different; the differing bytes are only the link TimeDateStamp (PE header and debug entries) and the PDB GUID (see the Windows final checks record) |
| macOS arm64 | 9777935 | `Photo Mapper.app` (all files) | Executable `221b1919ff6047fbf174d2cc1c64711ea812b6e8b331d60f760fa95a9578d559`; Info.plist `9e6b6868dd1b4e26b1333dc42db92e9154d10fd2b1dba8628182020e84b2b29a`; CodeResources `6e5926f6de5b590af3504f3c11cec428fb2302feb0ee4014c303026f282c3ad6`; icon `941ff523c9755d3400bda080dbbdb1bcc2113c86760336516bc325f42858603f`; licences `abbdd935420261d5a7f9ab3e6e2ed12fc93aefaf18e63a9baf7572a19c5a3708`; notices `4a39c62173eb7fbdbdcbd30660305fcace137a341953767a5dd7e49c72d4fdf9` | Different: only the executable, 48 bytes in 2 ranges: `LC_UUID` (16 B) and the code-signature hash of page 0 (32 B), which covers the UUID. `.dmg` differs too. Cause of the UUID change not determined. |
| macOS arm64 | `5ca7098` | `Photo Mapper.app` (all files) | Executable `691b409ca4187b871e9f06676083557a783a91a91509397e070ee04b84736cf4`; Info.plist `9e6b6868dd1b4e26b1333dc42db92e9154d10fd2b1dba8628182020e84b2b29a`; CodeResources `c4900add72921f43eb0b3c4ab880eebd4e92848c2993b681aace155dc64557a6`; icon `45ca0677948122c2c2c58709e09e4e74820f6b8df81bdeb4c03f825f2cf2a453`; licences `abbdd935420261d5a7f9ab3e6e2ed12fc93aefaf18e63a9baf7572a19c5a3708`; notices `4a39c62173eb7fbdbdcbd30660305fcace137a341953767a5dd7e49c72d4fdf9` | RESULT: identical, from a clone in another folder. `.dmg` not built. |
| macOS arm64 | `5c344b6` | `Photo Mapper.app` (all files) | Executable `327da9cb85b57a5204d6a38e18fee35af057d38172cd955482ae2004cdaf12a4`; Info.plist `9e6b6868dd1b4e26b1333dc42db92e9154d10fd2b1dba8628182020e84b2b29a`; CodeResources `c4900add72921f43eb0b3c4ab880eebd4e92848c2993b681aace155dc64557a6`; icon `45ca0677948122c2c2c58709e09e4e74820f6b8df81bdeb4c03f825f2cf2a453`; licences `abbdd935420261d5a7f9ab3e6e2ed12fc93aefaf18e63a9baf7572a19c5a3708`; notices `4a39c62173eb7fbdbdcbd30660305fcace137a341953767a5dd7e49c72d4fdf9` | RESULT: identical, two clones. |
| macOS arm64 | `5c344b6` | `.dmg` | `4a2c34c3c09b49cd0d837e7cebd3c587a49e76099ab937266ee58ede7ef2f7ef` | RESULT: different (size). The app, `.DS_Store` and volume icon inside match. |
| Windows x64 | `5c344b6` | `photo-mapper.exe` | `acf3129d2c545f803552fda2db8710244e940221283ff3169f295526a3194feb` | RESULT: identical, two clones. |
| Windows x64 | `5c344b6` | setup `.exe` | `3b81f483d79b7bf52a68d3bf77e5cc47751af0ec2d8b2c737814c92405ea1cee` | RESULT: different (size). Cause not determined. |
| Windows x64 | `5c344b6` | `.msi` | `ed56383d94b460a58b7d44728c26a4f0a285591bd7813b26747a6f7b5835c646` | RESULT: different (335 bytes). The app and notice files inside match. |
| macOS arm64 | `3f09498` | `Photo Mapper.app` (all files) | Executable `5fb86a7905795d68cef379c0178d717e3ced0cd3753f0e03762df4c389062259`; Info.plist `9e6b6868dd1b4e26b1333dc42db92e9154d10fd2b1dba8628182020e84b2b29a`; CodeResources `0c64c65daa0809205e8e34122a695f95360ede34481fec460c65ba5bbe003df9`; icon `77d042f2aaa748d526fa5666ec8001603a0a9186fd090d78e74b2a78cd94ed3c`; licences `abbdd935420261d5a7f9ab3e6e2ed12fc93aefaf18e63a9baf7572a19c5a3708`; notices `4a39c62173eb7fbdbdcbd30660305fcace137a341953767a5dd7e49c72d4fdf9` | RESULT: identical, two clones. |
| macOS arm64 | `3f09498` | `.dmg` | `5257da40ab60ff607a3820a06d906f700ae48e521eb100c72e7fd7877b78d089` | RESULT: different (second build `2a0930a976a46fc343820d1654df512f6e388f101f99d03029492d9f2ce84d19`). The installed app matches the built one. |

Earlier hashes in the results documents come from different commits and machines and were never
compared with a rebuild.
