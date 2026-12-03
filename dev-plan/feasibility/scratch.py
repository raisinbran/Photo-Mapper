"""Allocate an isolated fixture directory without touching existing files."""
import os
from pathlib import Path
from tempfile import mkdtemp


def new_trial_dir(variable):
    root = Path(os.environ[variable])
    if not root.is_dir() or any(root.iterdir()):
        raise ValueError("Use a newly created empty scratch directory")
    return Path(mkdtemp(prefix="pm-trial-", dir=root))
