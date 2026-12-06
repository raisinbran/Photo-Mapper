"""Checks that the B1 measurement harness gives up on a hung app and cleans up after it."""

import os
import stat
import sys
import tempfile
import time
import unittest

sys.path.insert(0, os.path.dirname(__file__))
import measure_b1  # noqa: E402


class HungApp(unittest.TestCase):
    def test_deadline_stops_and_cleans_up(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake = os.path.join(tmp, "hung-app")
            with open(fake, "w") as f:
                f.write("#!/bin/sh\necho starting\nsleep 600 &\nwait\n")
            os.chmod(fake, stat.S_IRWXU)
            measure_b1.DEADLINE_S = 2
            before = set(os.listdir(tempfile.gettempdir()))
            t0 = time.monotonic()
            with self.assertRaises(SystemExit):
                measure_b1.bench_run(fake)
            self.assertLess(time.monotonic() - t0, 15)
            leftovers = {n for n in set(os.listdir(tempfile.gettempdir())) - before if n.startswith("pm-measure-")}
            self.assertEqual(leftovers, set(), "temporary profile was not removed")
            out = os.popen("pgrep -f '^sleep 600$'").read().strip()
            self.assertEqual(out, "", "child process survived")


class ExpectedPoints(unittest.TestCase):
    def test_matches_what_the_app_will_seed(self):
        self.assertEqual(measure_b1.expected_points(None), 1000)
        self.assertEqual(measure_b1.expected_points("10000"), 10000)
        self.assertEqual(measure_b1.expected_points(" 250 "), 250)
        self.assertEqual(measure_b1.expected_points("+250"), 250)
        for bad in ["", "0", "\u00b2", "\u0662\u0665", "20001", "-5", "1e4", "many"]:
            self.assertEqual(measure_b1.expected_points(bad), 1000, bad)


if __name__ == "__main__":
    unittest.main()
