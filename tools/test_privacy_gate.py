"""Exercise the installed hook against a disposable local Git remote."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parents[1]
SAFE = "fixture" + "@" + "users.noreply.github.com"
UNSAFE = "fictional" + "@" + "example.invalid"
TRAILER = "co" + "-authored" + "-by: " + "Fictional Person"
TERM = "fabricated" + " confidential token"
PATTERN = "fabricated" + r"-project-[0-9]+"


class HookTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.repo = self.root / "repo"
        self.remote = self.root / "remote.git"
        self.repo.mkdir()
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.pop("PM_PRIVACY_CONFIG", None)
        self.env.update(PRIVATE_TERMS=TERM, PRIVATE_PATTERNS=PATTERN)
        self.git("init", "-b", "main")
        self.git("config", "user.name", "Synthetic Tester")
        self.git("config", "user.email", SAFE)
        self.git("init", "--bare", str(self.remote))
        self.git("remote", "add", "origin", str(self.remote))
        self.git("config", "commit.gpgsign", "false")
        self.git("config", "tag.gpgsign", "false")
        for path in (".githooks/pre-push", "tools/privacy_gate.py", "tools/install_privacy_hook.py"):
            dest = self.repo / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(SOURCE / path, dest)
        self.run_cmd(sys.executable, "tools/install_privacy_hook.py")
        self.write("sample.txt", "Synthetic safe fixture\n")
        self.commit("initial safe fixture")
        self.git("push", "origin", "main")
        self.original = self.tip("main")

    def run_cmd(self, *args, ok=True, env=None):
        result = subprocess.run(args, cwd=self.repo, env=self.env if env is None else env,
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
        return result

    def git(self, *args, **kwargs):
        return self.run_cmd("git", *args, **kwargs).stdout.strip()

    def write(self, path, content):
        (self.repo / path).write_text(content, encoding="utf-8")

    def commit(self, message, **kwargs):
        self.git("add", "-A")
        self.git("commit", "--allow-empty", "-m", message, **kwargs)

    def tip(self, name):
        return self.git("--git-dir", str(self.remote), "rev-parse", "refs/heads/" + name)

    def blocked(self, *refs, env=None):
        result = self.run_cmd("git", "push", "origin", *refs, ok=False, env=env)
        self.assertIn("Privacy gate blocked", result.stderr)
        for private in (UNSAFE, TERM, "fabricated-project-123"):
            self.assertNotIn(private, result.stdout + result.stderr)
        self.assertEqual(self.tip("main"), self.original)

    def test_safe_push_and_installed_copy_survives_checkout(self):
        (self.repo / "tools/privacy_gate.py").unlink()
        (self.repo / ".githooks/pre-push").unlink()
        self.commit("safe update")
        self.git("push", "origin", "main")
        self.assertNotEqual(self.tip("main"), self.original)
        self.write("sample.txt", UNSAFE)
        self.commit("unsafe update")
        self.original = self.tip("main")
        self.blocked("main")

    def test_private_author_and_committer(self):
        for role in ("AUTHOR", "COMMITTER"):
            with self.subTest(role=role):
                self.git("reset", "--hard", self.original)
                env = dict(self.env, **{"GIT_" + role + "_EMAIL": UNSAFE})
                self.commit("unsafe identity", env=env)
                self.blocked("main")

    def test_hidden_middle_commit(self):
        self.write("sample.txt", UNSAFE)
        self.commit("unsafe middle commit")
        self.write("sample.txt", "safe again")
        self.commit("remove fixture")
        self.blocked("main")

    def test_attribution_trailer(self):
        for trailer in (TRAILER, "Generated" + "-by: Fixture", "Reviewed" + "-by: Fixture"):
            with self.subTest(trailer=trailer):
                self.git("reset", "--hard", self.original)
                self.commit("synthetic message\n\n" + trailer)
                self.blocked("main")

    def test_private_path_and_credential(self):
        for path, value in ((TERM + ".txt", "safe"), ("sample.txt", "gh" + "p_" + "x" * 36)):
            with self.subTest(path=path):
                self.git("reset", "--hard", self.original)
                self.write(path, value)
                self.commit("synthetic fixture")
                self.blocked("main")

    def test_merge_resolution_content(self):
        self.git("switch", "-c", "side")
        self.write("side.txt", "safe side")
        self.commit("safe side")
        self.git("switch", "main")
        self.commit("safe main")
        self.git("merge", "--no-ff", "--no-commit", "side")
        self.write("sample.txt", UNSAFE)
        self.commit("unsafe merge resolution")
        self.blocked("main")

    def test_configured_term_and_pattern(self):
        for value in (TERM, "fabricated-project-123"):
            with self.subTest(value=value):
                self.git("reset", "--hard", self.original)
                self.write("sample.txt", value)
                self.commit("synthetic blocked content")
                self.blocked("main")

    def test_missing_configuration_fails_closed(self):
        self.commit("safe update")
        env = dict(self.env)
        env.pop("PRIVATE_TERMS")
        self.blocked("main", env=env)

    def test_new_branch_and_multiple_refs(self):
        self.git("switch", "-c", "unsafe-branch")
        self.write("sample.txt", UNSAFE)
        self.commit("unsafe branch")
        self.git("switch", "main")
        self.commit("safe main update")
        self.blocked("main", "unsafe-branch")
        self.git("--git-dir", str(self.remote), "show-ref", "--verify",
                 "refs/heads/unsafe-branch", ok=False)

    def test_non_fast_forward(self):
        self.commit("safe history")
        self.git("push", "origin", "main")
        previous = self.original
        self.original = self.tip("main")
        self.git("reset", "--hard", previous)
        self.write("sample.txt", UNSAFE)
        self.commit("unsafe rewritten history")
        self.blocked("+main")

    def test_annotated_tag(self):
        self.git("tag", "-a", "bad-tag", "-m", "synthetic\n\n" + TRAILER)
        self.blocked("bad-tag")
        self.git("--git-dir", str(self.remote), "show-ref", "--verify",
                 "refs/tags/bad-tag", ok=False)

    def test_existing_custom_hook_not_overwritten(self):
        hook = self.repo / ".git/hooks/pre-push"
        sentinel = b"#!/bin/sh\nexit 0\n"
        hook.write_bytes(sentinel)
        self.run_cmd(sys.executable, "tools/install_privacy_hook.py", ok=False)
        self.assertEqual(hook.read_bytes(), sentinel)


if __name__ == "__main__":
    unittest.main()
