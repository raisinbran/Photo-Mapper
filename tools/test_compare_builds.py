"""Checks the rebuild comparison: identical builds pass, a stamp-sized change is located."""

import io
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest import mock

sys.path.insert(0, os.path.dirname(__file__))
import compare_builds  # noqa: E402


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


class CompareBuilds(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.a = os.path.join(self.tmp.name, "a")
        self.b = os.path.join(self.tmp.name, "b")
        body = bytes(range(256)) * 5000  # about 1.2 MiB, so reads cross a chunk boundary
        for root in (self.a, self.b):
            write(os.path.join(root, "app.exe"), body)
            write(os.path.join(root, "sub", "notes.txt"), b"same text")

    def tearDown(self):
        self.tmp.cleanup()

    def run_main(self, *args):
        buf = io.StringIO()
        with redirect_stdout(buf):
            code = compare_builds.main(list(args))
        return code, buf.getvalue()

    def test_identical_folders_pass(self):
        code, out = self.run_main(self.a, self.b)
        self.assertEqual(code, 0)
        self.assertIn("RESULT: identical", out)

    def test_a_three_byte_stamp_is_located_across_a_chunk_boundary(self):
        path = os.path.join(self.b, "app.exe")
        data = bytearray(open(path, "rb").read())
        at = compare_builds.CHUNK - 1
        for i in range(3):
            data[at + i] ^= 0xFF
        write(path, bytes(data))
        code, out = self.run_main(self.a, self.b)
        self.assertEqual(code, 1)
        self.assertIn("DIFFERENT app.exe", out)
        self.assertIn("3 byte(s) differ in 1 range(s)", out)
        self.assertIn(f"at offset {at} ", out)
        self.assertIn("same      sub/notes.txt", out)

    def test_a_file_on_one_side_only_fails(self):
        write(os.path.join(self.b, "extra.dll"), b"x")
        code, out = self.run_main(self.a, self.b)
        self.assertEqual(code, 1)
        self.assertIn("ONLY SECOND extra.dll", out)

    def test_different_sizes_are_reported_without_ranges(self):
        write(os.path.join(self.b, "sub", "notes.txt"), b"same text, longer")
        code, out = self.run_main(self.a, self.b)
        self.assertEqual(code, 1)
        self.assertIn("sizes differ", out)

    def test_two_single_files(self):
        code, _ = self.run_main(os.path.join(self.a, "app.exe"), os.path.join(self.b, "app.exe"))
        self.assertEqual(code, 0)

    def test_hash_mode_lists_every_file(self):
        code, out = self.run_main("--hash", self.a)
        self.assertEqual(code, 0)
        self.assertEqual(len(out.strip().splitlines()), 2)

    def test_a_folder_that_cannot_be_opened_is_an_error_not_a_match(self):
        real = os.scandir

        def refuse_sub(path="."):
            if os.path.basename(os.fspath(path)) == "sub":
                raise PermissionError(13, "Permission denied", os.fspath(path))
            return real(path)

        with mock.patch("os.scandir", refuse_sub), redirect_stderr(io.StringIO()) as err:
            code, out = self.run_main(self.a, self.b)
            hashed, _ = self.run_main("--hash", self.a)
        self.assertEqual(code, 2)
        self.assertNotIn("RESULT", out)
        self.assertEqual(hashed, 2)
        self.assertIn("Permission denied", err.getvalue())

    def test_a_missing_path_is_a_usage_error(self):
        code, _ = self.run_main(self.a, os.path.join(self.tmp.name, "nope"))
        self.assertEqual(code, 2)


if __name__ == "__main__":
    unittest.main()
