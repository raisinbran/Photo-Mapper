import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(__file__))
import gen_licenses as g


class Licences(unittest.TestCase):
    def test_identical_texts_are_merged_and_missing_packages_listed(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            for name, body in (("a", "MIT text"), ("b", "MIT text"), ("c", "Other")):
                (t / name).mkdir()
                (t / name / "LICENSE-MIT").write_text(body)
            (t / "d").mkdir()
            (t / "d" / "README.md").write_text("not a licence")
            texts, missing = g.collect([(n + " 1", t / n) for n in "abcd"])
        self.assertEqual(texts["MIT text"], {"a 1", "b 1"})
        self.assertEqual(texts["Other"], {"c 1"})
        self.assertEqual(missing, ["d 1"])
        out = g.render(texts, missing)
        self.assertEqual(out.count("MIT text"), 1)
        self.assertIn("d 1", out)

    def test_notice_file_names(self):
        for n in ("LICENSE", "LICENSE-APACHE", "license.md", "COPYING", "NOTICE", "UNLICENSE"):
            self.assertTrue(g.WANTED.match(n), n)
        self.assertFalse(g.WANTED.match("README.md"))


if __name__ == "__main__":
    unittest.main()
