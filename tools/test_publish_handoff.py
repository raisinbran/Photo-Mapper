"""Exercise the handoff publisher against a disposable repository and local remote."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import publish_handoff

SOURCE = Path(__file__).resolve().parents[1]
TOOL = SOURCE / "tools/publish_handoff.py"
SAFE = "fixture" + "@" + "users.noreply.github.com"
UNSAFE = "fictional" + "@" + "example.invalid"

# A stand-in for the GitHub CLI: it records the request and answers like the pulls API.
FAKE_GH = """import json, os, sys
request = sys.stdin.buffer.read()
open(os.environ["FAKE_GH_LOG"], "wb").write(request)
print(json.dumps({"number": 7, "html_url": "https://example.invalid/pull/7",
                  "head": {"sha": os.environ["FAKE_GH_SHA"]}}))
"""


def block(path, content, fence="`````"):
    data = content.encode("utf-8")
    assert content.endswith("\n")
    digest = hashlib.sha256(data).hexdigest()
    return (f"<details><summary>{path}</summary>\n\nSHA-256: `{digest}`\n\n"
            f"{fence}text\n{content}{fence}\n\n</details>\n\n")


class PublishHandoffTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.repo = self.root / "repo"
        # The publisher only pushes to the repository it opens the PR in: owner/name.
        self.remote = self.root / "owner" / "name.git"
        self.repo.mkdir()
        bin_dir = self.root / "bin"
        bin_dir.mkdir()
        fake = bin_dir / "gh"
        fake.write_text(f"#!{sys.executable}\n" + FAKE_GH, encoding="utf-8")
        fake.chmod(0o755)
        self.log = self.root / "gh-request.json"
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        for name in ("PM_PRIVACY_CONFIG", "PRIVATE_TERMS", "PRIVATE_PATTERNS"):
            self.env.pop(name, None)
        self.env["PATH"] = f"{bin_dir}{os.pathsep}{self.env.get('PATH', '')}"
        self.env["FAKE_GH_LOG"] = str(self.log)
        # Lets a local remote stand in for GitHub; the PR request then goes to the fake.
        self.env["PM_HANDOFF_TEST_GH"] = str(fake)
        self.git("init", "-b", "main")
        self.git("config", "user.name", "Synthetic Tester")
        self.git("config", "user.email", SAFE)
        self.git("config", "commit.gpgsign", "false")
        self.remote.parent.mkdir()
        self.git("init", "--bare", str(self.remote))
        self.git("remote", "add", "origin", str(self.remote))
        for path in (".githooks/pre-push", "tools/privacy_gate.py", "tools/install_privacy_hook.py"):
            dest = self.repo / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(SOURCE / path, dest)
        self.run_cmd(sys.executable, "tools/install_privacy_hook.py")
        self.write("docs/guide.md", "Old guide\n")
        self.write("docs/other.md", "Other notes\n")
        self.commit("synthetic base")
        self.base = self.git("rev-parse", "HEAD")
        self.write("docs/unrelated.md", "Later work on main\n")
        self.commit("later work on main")
        self.git("push", "origin", "main")
        self.write_text("message", "Publish the guide handoff\n")
        self.write_text("title", "Update the guide\n")
        self.write_text("body", "Before: old guide.\n\nAfter: new guide.\n")

    def run_cmd(self, *args, ok=True):
        result = subprocess.run(args, cwd=self.repo, env=self.env, capture_output=True,
                                text=True, timeout=60)
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
        return result

    def git(self, *args):
        return self.run_cmd("git", *args).stdout.strip()

    def write(self, path, content):
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-m", message)

    def write_text(self, name, content):
        (self.root / name).write_bytes(content.encode("utf-8"))

    def handoff(self, text):
        path = self.root / "handoff.md"
        path.write_bytes(text.encode("utf-8"))
        return str(path)

    def tool(self, *args, ok=True):
        return self.run_cmd(sys.executable, "-I", str(TOOL), *args, ok=ok)

    def build(self, text, *allow, ok=True, base=None):
        args = ["build", self.handoff(text), "--base", base or self.base, "--onto", "main",
                "--message-file", str(self.root / "message"),
                "--title-file", str(self.root / "title"), "--body-file", str(self.root / "body")]
        for path in allow:
            args += ["--allow", path]
        return self.tool(*args, ok=ok)

    def refused(self, result, reason):
        self.assertIn("Handoff refused", result.stderr)
        self.assertIn(reason, result.stderr)

    def test_extract_checks_digests_and_writes_files(self):
        text = "Intro\n\n" + block("docs/guide.md", "New guide\n") + block(
            "Proposed PR title and body", "Update the guide\n")
        out = self.root / "out"
        result = self.tool("extract", self.handoff(text), "--out", str(out))
        self.assertEqual((out / "docs/guide.md").read_text(encoding="utf-8"), "New guide\n")
        self.assertTrue((out / "Proposed-PR-title-and-body.txt").is_file())
        self.assertIn(hashlib.sha256(b"New guide\n").hexdigest(), result.stdout)
        refused = self.tool("extract", self.handoff(text), "--out", str(out), ok=False)
        self.refused(refused, "File exists")

    def test_extract_refuses_bad_blocks(self):
        good = block("docs/guide.md", "New guide\n")
        cases = {
            "digest mismatch": good.replace("New guide", "Edited guide"),
            "carriage returns": good.replace("\n", "\r\n"),
            "unsafe path": block("../escape.md", "x\n"),
            "staged twice": good + good,
            "no staged blocks": "Nothing staged here\n",
        }
        for index, (reason, text) in enumerate(cases.items()):
            with self.subTest(reason=reason):
                out = self.root / f"bad{index}"
                self.refused(self.tool("extract", self.handoff(text), "--out", str(out), ok=False),
                             reason)
                self.assertFalse((self.root / "escape.md").exists())

    def test_build_commits_only_allowed_files_onto_target(self):
        text = block("docs/guide.md", "New guide\n") + block("docs/other.md", "Not allowed\n")
        head = self.build(text, "docs/guide.md").stdout.strip()
        self.assertEqual(self.git("rev-parse", head + "^"), self.git("rev-parse", "main"))
        self.assertEqual(self.git("show", head + ":docs/guide.md"), "New guide")
        self.assertEqual(self.git("show", head + ":docs/other.md"), "Other notes")
        self.assertEqual(self.git("show", head + ":docs/unrelated.md"), "Later work on main")
        changed = self.git("diff", "--name-only", "main", head).split()
        self.assertEqual(changed, ["docs/guide.md"])
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_build_refuses_stale_or_unsafe_handoffs(self):
        text = block("docs/guide.md", "New guide\n")
        self.refused(self.build(text, "docs/missing.md", ok=False), "allowed path not staged")
        self.write("docs/guide.md", "Guide edited on main\n")
        self.commit("guide changed on main")
        self.refused(self.build(text, "docs/guide.md", ok=False), "changed on the target")
        self.git("checkout", "-q", "--orphan", "elsewhere")
        self.commit("unrelated history")
        stray = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "main")
        self.refused(self.build(text, "docs/guide.md", base=stray, ok=False),
                     "not in the target's history")

    def test_build_refuses_private_content_and_bad_text(self):
        result = self.build(block("docs/new.md", f"Contact {UNSAFE}\n"), "docs/new.md", ok=False)
        self.assertIn("Privacy gate blocked", result.stderr)
        self.assertNotIn(UNSAFE, result.stdout + result.stderr)
        self.write_text("title", "Two\nlines\n")
        self.refused(self.build(block("docs/new.md", "Safe\n"), "docs/new.md", ok=False),
                     "one non-empty line")
        self.write_text("title", "Update the guide\n")
        self.write_text("body", f"Ask {UNSAFE}\n")
        result = self.build(block("docs/new.md", "Safe\n"), "docs/new.md", ok=False)
        self.assertIn("Privacy gate blocked", result.stderr)

    def hooks(self):
        hooks = Path(self.git("rev-parse", "--git-common-dir"))
        return ((hooks if hooks.is_absolute() else self.repo / hooks) / "hooks").resolve()

    def test_build_needs_the_reviewed_hook_installed_and_executable(self):
        hooks = self.hooks()
        text = block("docs/new.md", "Safe\n")
        self.build(text, "docs/new.md")
        scanner = (hooks / "pm_privacy_gate.py").read_bytes()
        breakages = (
            lambda: self.git("config", "--unset", "core.hooksPath"),
            lambda: (hooks / "pre-push").chmod(0o644),
            lambda: (hooks / "pm_privacy_gate.py").write_bytes(scanner + b"\n# edited\n"),
            lambda: (hooks / "pm_privacy_gate.py").unlink(),
        )
        for breakage in breakages:
            with self.subTest():
                breakage()
                self.refused(self.build(text, "docs/new.md", ok=False),
                             "reviewed privacy hook is not installed")
                self.run_cmd(sys.executable, "tools/install_privacy_hook.py")

    def test_build_compares_modes_and_keeps_an_executable_file_executable(self):
        self.write("tools/run.sh", "echo old\n")
        (self.repo / "tools/run.sh").chmod(0o755)
        self.commit("add a script")
        base = self.git("rev-parse", "HEAD")
        head = self.build(block("tools/run.sh", "echo new\n"), "tools/run.sh",
                          base=base).stdout.strip()
        self.assertTrue(self.git("ls-tree", head, "--", "tools/run.sh").startswith("100755 "))
        # Only the mode changes on main: the handoff is stale all the same.
        (self.repo / "tools/run.sh").chmod(0o644)
        self.commit("script no longer executable")
        self.refused(self.build(block("tools/run.sh", "echo new\n"), "tools/run.sh", base=base,
                                ok=False), "changed on the target")

    def test_extract_refuses_two_blocks_that_become_one_file(self):
        text = block("Proposed PR", "a\n") + block("Proposed  PR", "b\n")
        self.refused(self.tool("extract", self.handoff(text), "--out", str(self.root / "o"),
                               ok=False), "would both be written")
        text = block("docs/A.md", "a\n") + block("docs/a.md", "b\n")
        self.refused(self.tool("extract", self.handoff(text), "--out", str(self.root / "p"),
                               ok=False), "would both be written")

    def publish(self, head, branch, ok=True):
        return self.tool("publish", head, "--branch", branch, "--repo", "owner/name",
                         "--title-file", str(self.root / "title"),
                         "--body-file", str(self.root / "body"), ok=ok)

    def test_publish_pushes_exact_commit_and_opens_pr(self):
        head = self.build(block("docs/guide.md", "New guide\n"), "docs/guide.md").stdout.strip()
        self.env["FAKE_GH_SHA"] = head
        result = self.publish(head, "handoff/guide")
        self.assertIn("PR 7", result.stdout)
        remote = self.git("--git-dir", str(self.remote), "rev-parse", "refs/heads/handoff/guide")
        self.assertEqual(remote, head)
        request = json.loads(self.log.read_bytes())
        self.assertEqual(request, {"title": "Update the guide", "head": "handoff/guide",
                                   "base": "main",
                                   "body": "Before: old guide.\n\nAfter: new guide.\n"})
        self.log.unlink()
        self.refused(self.publish(head, "handoff/guide", ok=False), "already exists")
        self.refused(self.publish(head, "main", ok=False), "non-main branch")
        self.assertFalse(self.log.exists())

    def remote_ref(self, branch):
        result = subprocess.run(["git", "--git-dir", str(self.remote), "rev-parse", "--verify",
                                 "-q", "refs/heads/" + branch], capture_output=True, text=True)
        return result.stdout.strip() or None

    def candidate(self, path, content):
        """A commit on main made without the publisher, as a caller could pass to publish."""
        self.write(path, content)
        self.commit("candidate")
        oid = self.git("rev-parse", "HEAD")
        self.git("reset", "-q", "--hard", "HEAD~1")
        return oid

    def test_publish_scans_a_commit_it_did_not_build_before_any_ref_moves(self):
        oid = self.candidate("docs/new.md", f"Contact {UNSAFE}\n")
        self.env["FAKE_GH_SHA"] = oid
        result = self.publish(oid, "handoff/unsafe", ok=False)
        self.assertIn("Privacy gate blocked", result.stderr)
        self.assertNotIn(UNSAFE, result.stdout + result.stderr)
        self.assertIsNone(self.remote_ref("handoff/unsafe"))
        self.assertFalse(self.log.exists())

    def test_publish_refuses_without_a_usable_hook_or_the_right_remote(self):
        oid = self.candidate("docs/new.md", "Safe\n")
        self.env["FAKE_GH_SHA"] = oid
        (self.hooks() / "pre-push").chmod(0o644)
        self.refused(self.publish(oid, "handoff/a", ok=False), "not installed and executable")
        self.run_cmd(sys.executable, "tools/install_privacy_hook.py")
        self.git("remote", "set-url", "origin", str(self.root / "other" / "name.git"))
        self.refused(self.publish(oid, "handoff/a", ok=False), "push remote is not the repository")
        self.git("remote", "set-url", "origin", str(self.remote))
        stray = self.git("commit-tree", self.git("rev-parse", "main^{tree}"), "-m", "no parent")
        self.refused(self.publish(stray, "handoff/a", ok=False), "not built on origin/main")
        self.assertIsNone(self.remote_ref("handoff/a"))
        self.assertFalse(self.log.exists())

    def test_publish_needs_one_remote_url_for_fetch_and_push(self):
        oid = self.candidate("docs/new.md", "Safe\n")
        self.env["FAKE_GH_SHA"] = oid
        # A second repository whose path also ends in owner/name.git.
        mirror = self.root / "mirror" / "owner" / "name.git"
        mirror.parent.mkdir(parents=True)
        self.git("init", "--bare", str(mirror))
        self.git("remote", "set-url", "--add", "--push", "origin", str(self.remote))
        self.git("remote", "set-url", "--add", "--push", "origin", str(mirror))
        self.refused(self.publish(oid, "handoff/two", ok=False), "exactly one URL")
        self.git("config", "--unset-all", "remote.origin.pushurl")
        self.git("remote", "set-url", "--push", "origin", str(mirror))
        self.refused(self.publish(oid, "handoff/two", ok=False), "exactly one URL")
        self.assertIsNone(self.remote_ref("handoff/two"))
        moved = subprocess.run(["git", "--git-dir", str(mirror), "rev-parse", "--verify", "-q",
                                "refs/heads/handoff/two"], capture_output=True, text=True)
        self.assertEqual(moved.stdout.strip(), "")
        self.assertFalse(self.log.exists())

    def test_publish_reads_the_target_from_the_remote(self):
        oid = self.candidate("docs/new.md", "Safe\n")
        self.env["FAKE_GH_SHA"] = oid
        bare = ["git", "--git-dir", str(self.remote)]
        tree = subprocess.run(bare + ["rev-parse", "main^{tree}"], capture_output=True,
                              text=True, check=True).stdout.strip()
        newer = subprocess.run(bare + ["commit-tree", tree, "-p", "main", "-m", "newer main"],
                               capture_output=True, text=True, check=True,
                               env=dict(self.env, GIT_AUTHOR_NAME="Synthetic Tester",
                                        GIT_AUTHOR_EMAIL=SAFE,
                                        GIT_COMMITTER_NAME="Synthetic Tester",
                                        GIT_COMMITTER_EMAIL=SAFE)).stdout
        subprocess.run(bare + ["update-ref", "refs/heads/main", newer.strip()], check=True)
        # The local tracking ref still names the old main, which the commit is built on.
        self.refused(self.publish(oid, "handoff/stale", ok=False), "has moved; fetch")
        self.git("fetch", "-q", "origin")
        self.refused(self.publish(oid, "handoff/stale", ok=False), "not built on origin/main")
        self.assertIsNone(self.remote_ref("handoff/stale"))
        self.assertFalse(self.log.exists())

    def test_a_local_remote_needs_the_offline_stand_in(self):
        oid = self.candidate("docs/new.md", "Safe\n")
        del self.env["PM_HANDOFF_TEST_GH"]
        self.refused(self.publish(oid, "handoff/real", ok=False),
                     "push remote is not the repository")
        self.assertIsNone(self.remote_ref("handoff/real"))

    def test_a_branch_created_after_the_check_is_not_moved(self):
        oid = self.candidate("docs/new.md", "Safe\n")
        other = self.candidate("docs/other.md", "Someone else's work\n")
        self.git("push", "origin", f"{other}:refs/heads/handoff/race")
        # The absence check runs, then the branch appears before the push: the lease refuses.
        os.chdir(self.repo)
        self.addCleanup(os.chdir, SOURCE)
        env = dict(self.env, FAKE_GH_SHA=oid)
        title, body = (self.root / "title").read_bytes(), (self.root / "body").read_bytes()
        with mock.patch.dict(os.environ, env, clear=True), \
                mock.patch.object(publish_handoff, "remote_absent", return_value=True), \
                contextlib.redirect_stderr(io.StringIO()):
            # Refused by the push itself (the lease), not by an earlier check.
            with self.assertRaisesRegex(publish_handoff.Refused, "git push failed"):
                publish_handoff.publish(oid, "handoff/race", "main", title, body, "owner/name")
        self.assertEqual(self.remote_ref("handoff/race"), other)
        self.assertFalse(self.log.exists())

    def test_publish_reports_a_pr_head_that_is_not_the_commit(self):
        head = self.build(block("docs/guide.md", "New guide\n"), "docs/guide.md").stdout.strip()
        self.env["FAKE_GH_SHA"] = "0" * 40
        self.refused(self.publish(head, "handoff/check", ok=False), "is not the checked commit")


if __name__ == "__main__":
    unittest.main()
