"""Run core trials or the independent optional DGN check in isolated directories."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
CORE = ("dxf_trial.py", "spatial_trial.py", "landxml_trial.py",
        "crs_investigation_trial.py", "map_print_trial.py")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--optional-dgn", action="store_true")
    args = parser.parse_args()
    scripts = ("legacy_dgn_trial.py",) if args.optional_dgn else CORE
    failed = False
    for script in scripts:
        with tempfile.TemporaryDirectory(prefix="pm-fixture-") as directory:
            env = dict(os.environ, CAD_TRIAL_DIR=directory, PM_TRIAL_DIR=directory,
                       PROJ_NETWORK="OFF")
            result = subprocess.run([sys.executable, str(HERE / script)], env=env)
        if args.optional_dgn and result.returncode == 77:
            print("Optional DGN: SKIP (driver unavailable)", flush=True)
        else:
            print(f"{script}: exit {result.returncode}", flush=True)
            failed |= result.returncode != 0
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
