import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(__file__))
import check_bundle_crates as c


class Crates(unittest.TestCase):
    def test_paths_with_either_separator_are_found(self):
        data = (
            b"\x00/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/serde-1.0.228/src/lib.rs\x00"
            b"C:\\Users\\x\\.cargo\\registry\\src\\index.crates.io-1949cf8c6b5b557f\\objc2-app-kit-0.3.2\\src\\a.rs\x00"
            b"registry/src/index.crates.io-abc/ndk-sys-0.6.0+11769913/src/lib.rs"
        )
        self.assertEqual(c.crates_in_binary(data), {"serde 1.0.228", "objc2-app-kit 0.3.2", "ndk-sys 0.6.0+11769913"})

    def test_unrelated_bytes_give_nothing(self):
        self.assertEqual(c.crates_in_binary(b"src/main.rs and registry only"), set())

    def test_candidate_labels_and_missing(self):
        text = "x\nPackages: a 1.0.0, b 2.0.0\n\nPackages: c 3.0.0\nAfter\n"
        labels = c.labels_in_candidate(text)
        self.assertEqual(labels, {"a 1.0.0", "b 2.0.0", "c 3.0.0"})
        self.assertEqual(c.missing({"a 1.0.0", "d 4.0.0"}, labels), ["d 4.0.0"])


if __name__ == "__main__":
    unittest.main()
