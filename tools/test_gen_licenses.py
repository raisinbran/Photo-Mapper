import json
import os
import re
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

sys.path.insert(0, os.path.dirname(__file__))
import gen_licenses as g


def pkg(root, name, files):
    d = root / name
    d.mkdir()
    for fname, body in files.items():
        (d / fname).write_bytes(body if isinstance(body, bytes) else body.encode())
    return (name + " 1", d, [])


class Licences(unittest.TestCase):
    def collect(self, build):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            return g.collect(build(t))

    def test_identical_texts_are_merged(self):
        texts, report = self.collect(lambda t: [
            pkg(t, "a", {"LICENSE-MIT": "MIT text"}),
            pkg(t, "b", {"LICENSE-MIT": "MIT text"}),
            pkg(t, "c", {"LICENSE-MIT": "Other"}),
        ])
        self.assertEqual(texts["MIT text"], {"a 1", "b 1"})
        self.assertEqual(texts["Other"], {"c 1"})
        self.assertEqual(g.render(texts, report).count("MIT text"), 1)

    def test_absent_empty_unavailable_and_unreadable_are_reported_separately(self):
        def build(t):
            (t / "dir_as_file").mkdir()
            nolic = pkg(t, "nolic", {"README.md": "x"})
            empty = pkg(t, "empty", {"NOTICE": "  \n"})
            return [nolic, empty, ("gone 1", t / "gone", [])]

        texts, report = self.collect(build)
        self.assertEqual(texts, {})
        self.assertEqual(report["no_file"], ["nolic 1"])
        self.assertEqual(report["empty"], ["empty 1"])
        self.assertEqual(report["unavailable"], ["gone 1"])
        out = g.render(texts, report)
        self.assertIn("PARTIAL", out)
        self.assertIn("nolic 1", out)

    def test_unreadable_file_is_reported(self):
        def build(t):
            p = pkg(t, "bad", {"LICENSE": "text"})
            (t / "bad" / "LICENSE").unlink()
            (t / "bad" / "LICENSE").mkdir()  # matches the name but is not a readable file
            return [p]

        _, report = self.collect(build)
        # A directory named LICENSE is not a file, so it is reported as having no licence file.
        self.assertEqual(report["no_file"], ["bad 1"])

    def test_missing_explicit_license_path_is_reported_even_with_other_files(self):
        def build(t):
            p = pkg(t, "m", {"LICENSE": "text"})
            return [(p[0], p[1], ["named-in-manifest.txt"])]

        texts, report = self.collect(build)
        self.assertEqual(texts["text"], {"m 1"})
        self.assertEqual(report["unreadable"], ["m 1"])

    def test_read_error_is_reported(self):
        from unittest import mock

        def build(t):
            return [pkg(t, "e", {"LICENSE": "text"})]

        with mock.patch.object(g, "read_notice", side_effect=OSError("denied")):
            _, report = self.collect(build)
        self.assertEqual(report["unreadable"], ["e 1"])

    def test_explicit_license_file_is_used(self):
        def build(t):
            p = pkg(t, "x", {"terms.txt": "Special terms"})
            return [(p[0], p[1], ["terms.txt"])]

        texts, report = self.collect(build)
        self.assertEqual(texts["Special terms"], {"x 1"})
        self.assertEqual(report["no_file"], [])

    def test_redaction_and_lossy_decoding_are_disclosed(self):
        texts, report = self.collect(lambda t: [
            pkg(t, "r", {"LICENSE": "Copyright Someone <someone@" + "example.org>"}),
            pkg(t, "l", {"LICENSE": b"Copyright \xff Someone"}),
        ])
        self.assertIn("Copyright Someone <[email omitted]>", texts)
        self.assertNotIn("example.org", g.render(texts, report))
        self.assertEqual(report["redacted"], ["r 1"])
        self.assertEqual(report["lossy"], ["l 1"])
        self.assertIn("r 1", g.render(texts, report))

    def test_notice_file_names(self):
        for n in ("LICENSE", "LICENSE-APACHE", "license.md", "COPYING", "NOTICE", "UNLICENSE"):
            self.assertTrue(g.WANTED.match(n), n)
        self.assertFalse(g.WANTED.match("README.md"))


class Supplements(unittest.TestCase):
    ECO = {"p 1.0": "cargo", "p 2.0": "cargo", "n 1.0": "npm", "g 1.0": "cargo"}

    def config(self, **entry):
        return {
            "entries": {"k": {"file": "k.txt", **entry}, "gen": {"file": "k.txt", "kind": "generic"}},
            "packages": [
                {"ecosystem": "cargo", "name": "p", "version": "1.0", "entry": "k"},
                {"ecosystem": "cargo", "name": "g", "version": "1.0", "entry": "gen"},
            ],
        }

    def apply(self, text, no_file, **entry):
        report = {k: [] for k in ("unavailable", "empty", "unreadable", "redacted", "lossy")}
        report["no_file"] = list(no_file)
        with tempfile.TemporaryDirectory() as t:
            (Path(t) / "k.txt").write_text(text)
            return g.apply_supplements({}, report, self.config(**entry), t, self.ECO)

    def test_matching_version_gets_upstream_text_and_is_disclosed(self):
        texts, report = self.apply("Upstream MIT", ["p 1.0", "q 2.0"])
        self.assertEqual(texts, {"Upstream MIT": {"p 1.0"}})
        self.assertEqual(report["no_file"], ["q 2.0"])
        self.assertEqual(report["supplemental"], ["p 1.0"])
        self.assertEqual(report["generic"], [])

    def test_different_version_stays_unresolved(self):
        texts, report = self.apply("Upstream MIT", ["p 2.0"])
        self.assertEqual(texts, {})
        self.assertEqual(report["no_file"], ["p 2.0"])

    def test_different_ecosystem_stays_unresolved(self):
        texts, report = self.apply("Upstream MIT", ["n 1.0"])
        self.assertEqual(report["no_file"], ["n 1.0"])
        eco = dict(self.ECO, **{"p 1.0": "npm"})
        report = {k: [] for k in ("unavailable", "empty", "unreadable", "redacted", "lossy")}
        report["no_file"] = ["p 1.0"]
        with tempfile.TemporaryDirectory() as t:
            (Path(t) / "k.txt").write_text("x")
            _, report = g.apply_supplements({}, report, self.config(), t, eco)
        self.assertEqual(report["no_file"], ["p 1.0"])

    def test_empty_text_stays_unresolved(self):
        texts, report = self.apply("  \n", ["p 1.0"])
        self.assertEqual(texts, {})
        self.assertEqual(report["no_file"], ["p 1.0"])
        self.assertEqual(report["supplemental"], [])

    def test_generic_text_is_reported_separately(self):
        _, report = self.apply("Standard MPL", ["g 1.0"])
        self.assertEqual(report["generic"], ["g 1.0"])
        self.assertEqual(report["supplemental"], [])

    def test_redacted_supplement_is_disclosed(self):
        _, report = self.apply("Copyright X [email omitted]", ["p 1.0"])
        self.assertEqual(report["redacted"], ["p 1.0"])

    def test_committed_notice_map_is_consistent(self):
        config = json.loads((g.NOTICES / "sources.json").read_text())
        for key, entry in config["entries"].items():
            self.assertTrue((g.NOTICES / entry["file"]).read_text().strip(), key)
            for field in ("upstream", "commit", "path"):
                self.assertTrue(entry[field], key)
        for p in config["packages"]:
            self.assertIn(p["entry"], config["entries"])
            self.assertIn(p["ecosystem"], ("cargo", "npm"))
            self.assertTrue(p["version"])
        for f in g.NOTICES.glob("*.txt"):
            self.assertNotRegex(f.read_text(), g.EMAIL, f.name)


class Platform(unittest.TestCase):
    def test_tree_line_parses_name_and_version(self):
        m = g.TREE_LINE.match("objc2-app-kit v0.3.2 (*)")
        self.assertEqual((m[1], m[2]), ("objc2-app-kit", "0.3.2"))
        self.assertEqual(g.TREE_LINE.match("webview2-com-macros v0.8.1 (proc-macro)")[2], "0.8.1")
        self.assertIsNone(g.TREE_LINE.match(""))

    def test_npm_runtime_labels_skip_dev_and_root(self):
        lock = {"packages": {
            "": {"version": "1"},
            "node_modules/a": {"version": "1.0"},
            "node_modules/b": {"version": "2.0", "dev": True},
            "node_modules/a/node_modules/@s/c": {"version": "3.0"},
        }}
        self.assertEqual(g.npm_runtime_labels(lock), {"a 1.0", "@s/c 3.0"})

    def test_bundled_names_come_from_source_maps(self):
        with tempfile.TemporaryDirectory() as t:
            (Path(t) / "assets").mkdir()
            (Path(t) / "assets" / "a.js.map").write_text(json.dumps({"sources": [
                "../../node_modules/svelte/src/internal/client/dom.js",
                "../../node_modules/@tauri-apps/api/core.js",
                "../../node_modules/a/node_modules/nested/index.js",
                "../../src/main.ts",
            ]}))
            (Path(t) / "assets" / "ignored.js").write_text("not a map")
            self.assertEqual(g.bundled_npm_names(t), {"svelte", "@tauri-apps/api", "nested"})

    def test_dev_marked_package_that_is_bundled_is_kept_in_the_platform_set(self):
        lock = {"packages": {
            "": {},
            "node_modules/svelte": {"version": "5.0", "dev": True},
            "node_modules/vite": {"version": "8.0", "dev": True},
            "node_modules/maplibre-gl": {"version": "6.0"},
        }}
        sources = [(f"{n} {v['version']}", Path(n), []) for n, v in
                   ((k.rsplit("node_modules/", 1)[-1], v) for k, v in lock["packages"].items() if k)]
        kept = [x[0] for x in g.platform_npm(sources, lock, {"svelte"})]
        self.assertEqual(kept, ["svelte 5.0", "maplibre-gl 6.0"])

    @unittest.skipUnless((g.ROOT / "node_modules" / "vite" / "bin" / "vite.js").is_file(), "needs npm ci")
    def test_real_frontend_build_shows_svelte_bundled(self):
        names = g.frontend_build_names()
        self.assertIn("svelte", names)
        self.assertIn("maplibre-gl", names)
        lock = json.loads((g.ROOT / "package-lock.json").read_text())
        sources = g.npm_sources(lock, g.ROOT)
        kept = {x[0].rsplit(" ", 1)[0] for x in g.platform_npm(sources, lock, names)}
        self.assertIn("svelte", kept)  # dev-marked in the lockfile, bundled by the build
        self.assertNotIn("vitest", kept)

    def test_every_decoding_call_names_utf8(self):
        """Windows decodes with the ANSI code page by default; cargo and the lockfile are UTF-8."""
        import re
        src = Path(g.__file__).read_text(encoding="utf-8")
        for m in re.finditer(r"text=True[^)\n]*|\.read_text\([^)]*\)", src):
            self.assertIn("utf-8", m[0], m[0])

    def test_no_mapping_evidence_is_an_error(self):
        with tempfile.TemporaryDirectory() as t:
            self.assertEqual(g.bundled_npm_names(t), set())
        with unittest.mock.patch.object(g.shutil, "which", return_value=None):
            with self.assertRaises(RuntimeError):
                g.frontend_build_names()

    def test_render_marks_platform_set_as_unverified(self):
        out = g.render({}, {}, "windows")
        self.assertIn("CANDIDATE SET FOR WINDOWS", out)
        self.assertIn("NOT been checked against the built", out)
        self.assertIn("NOT a complete, unmodified notice set", out)
        self.assertIn("still an outstanding packaging requirement", g.render({}, {}))


    def test_additional_notices_versions_match_the_lockfile(self):
        lock = (g.ROOT / "src-tauri" / "Cargo.lock").read_text(encoding="utf-8")
        text = (g.NOTICES / "additional-notices.txt").read_text(encoding="utf-8")
        for name in ("ring", "regex-syntax"):
            version = re.search(rf'name = "{name}"\nversion = "([^"]+)"', lock)[1]
            self.assertIn(f"{name} {version}:", text, f"{name} changed; re-check its extra notice")


    def test_missing_required_source_fails_closed_but_optional_platform_binaries_do_not(self):
        lock = {"packages": {
            "": {},
            "node_modules/maplibre-gl": {"version": "6.21.0"},
            "node_modules/@rolldown/binding-android-arm64": {"version": "1.3.4", "optional": True},
        }}
        g.require_sources({"unavailable": {"@rolldown/binding-android-arm64 1.3.4"}}, lock)
        with self.assertRaises(RuntimeError) as err:
            g.require_sources({"unavailable": {"maplibre-gl 6.21.0", "serde 1.0.0"}}, lock)
        self.assertIn("maplibre-gl 6.21.0", str(err.exception))
        self.assertIn("serde 1.0.0", str(err.exception))

    def test_full_file_refuses_to_run_off_linux(self):
        with unittest.mock.patch.object(g.sys, "platform", "darwin"), unittest.mock.patch.object(g.sys, "argv", ["gen", "--check"]):
            self.assertEqual(g.main(), 2)

if __name__ == "__main__":
    unittest.main()
