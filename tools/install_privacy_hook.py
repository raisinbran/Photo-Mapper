"""Install a reviewed hook outside the working tree, preserving other hooks."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def git(*args, optional=False):
    result = subprocess.run(["git", *args], capture_output=True, text=True)
    if optional and result.returncode == 1:
        return None
    if result.returncode:
        raise RuntimeError("Git configuration unavailable")
    return result.stdout.strip()


def replace(path, data, mode):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as temp:
        name = Path(temp.name)
        temp.write(data)
    try:
        name.chmod(mode)
        os.replace(name, path)
    finally:
        name.unlink(missing_ok=True)


def main():
    try:
        root = Path(git("rev-parse", "--show-toplevel"))
        os.chdir(root)
        hooks = (Path(git("rev-parse", "--git-common-dir")) / "hooks").resolve()
        configured = git("config", "--get", "core.hooksPath", optional=True)
        if configured is not None and Path(configured).expanduser().resolve() != hooks:
            raise RuntimeError("Existing custom hooks path; integrate the gate without replacing existing hooks")
        source = Path(__file__).resolve().parents[1]
        hook = (source / ".githooks/pre-push").read_bytes()
        scanner = (source / "tools/privacy_gate.py").read_bytes()
        hooks.mkdir(parents=True, exist_ok=True)
        target = hooks / "pre-push"
        if target.is_symlink() or (target.exists() and target.read_bytes() != hook):
            raise RuntimeError("Existing pre-push hook; integrate the gate without overwriting it")
        replace(hooks / "pm_privacy_gate.py", scanner, 0o644)
        replace(target, hook, 0o755)
        git("config", "--local", "core.hooksPath", str(hooks))
        print("Privacy hook installed; full private-term configuration is required for pushes")
        return 0
    except (OSError, RuntimeError):
        print("Hook installation blocked; inspect existing hooks and Git configuration", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
