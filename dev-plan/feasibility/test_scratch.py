"""Regression tests for nonempty-directory refusal by every fixture writer."""
import os
from pathlib import Path
import subprocess
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch

import pyogrio

HERE = Path(__file__).resolve().parent


class ScratchProtection(unittest.TestCase):
    def test_existing_files_unchanged(self):
        targets = ("reference.dxf", "reference.gpkg", "reference.dgn",
                   "reference.xml", "overlay.dxf", "synthetic.tif", "P01.jpg",
                   "map-proof.pdf", "sentinel.txt")
        scripts = ("dxf_trial.py", "spatial_trial.py", "landxml_trial.py",
                   "legacy_dgn_trial.py", "map_print_trial.py")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            expected = {name: ("existing " + name).encode() for name in targets}
            for name, data in expected.items():
                (root / name).write_bytes(data)
            env = dict(os.environ, CAD_TRIAL_DIR=directory, PM_TRIAL_DIR=directory,
                       PROJ_NETWORK="OFF")
            for script in scripts:
                with self.subTest(script=script):
                    result = subprocess.run([sys.executable, str(HERE / script)],
                                            env=env, capture_output=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(b"Use a newly created empty scratch directory",
                                  result.stderr)
                    self.assertEqual({f.name: f.read_bytes() for f in root.iterdir()},
                                     expected)


    def test_optional_driver_absence_skips_without_write(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict(
                os.environ, CAD_TRIAL_DIR=directory), patch.object(
                    pyogrio, "list_drivers", return_value={}), patch.object(
                        pyogrio, "write_dataframe") as write:
            with self.assertRaises(SystemExit) as error:
                runpy.run_path(str(HERE / "legacy_dgn_trial.py"))
            self.assertEqual(error.exception.code, 77)
            write.assert_not_called()

    def test_supported_driver_error_is_not_a_skip(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict(
                os.environ, CAD_TRIAL_DIR=directory), patch.object(
                    pyogrio, "list_drivers", return_value={"DGN": "rw"}), patch.object(
                        pyogrio, "write_dataframe", side_effect=RuntimeError("synthetic failure")):
            with self.assertRaisesRegex(RuntimeError, "synthetic failure"):
                runpy.run_path(str(HERE / "legacy_dgn_trial.py"))


if __name__ == "__main__":
    unittest.main()
