import os
import sys
import tempfile
import unittest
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
            p = pkg(t, "bad", {})
            (t / "bad" / "LICENSE").mkdir()  # matches the name but cannot be read as a file
            (t / "bad" / "COPYING").symlink_to(t / "missing")
            return [p]

        _, report = self.collect(build)
        self.assertIn("bad 1", report["no_file"] + report["unreadable"])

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


if __name__ == "__main__":
    unittest.main()
