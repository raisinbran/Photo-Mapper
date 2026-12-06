"""Exercise the installed hook against a disposable local Git remote."""
import codecs
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from privacy_gate import Blocked, Gate

SOURCE = Path(__file__).resolve().parents[1]
SAFE = "fixture" + "@" + "users.noreply.github.com"
UNSAFE = "fictional" + "@" + "example.invalid"
TRAILER = "co" + "-authored" + "-by: " + "Fictional Person"
TERM = "fabricated" + " confidential token"
PATTERN = "fabricated" + r"-project-[0-9]+"


SAFE_TEXT = "Safe geometry notes: metre, café, 東京\r\n"
ENCODERS = (
    lambda text: text.encode("utf-8"),
    lambda text: text.encode("utf-8-sig"),
    lambda text: codecs.BOM_UTF16_LE + text.encode("utf-16-le"),
    lambda text: codecs.BOM_UTF16_BE + text.encode("utf-16-be"),
    lambda text: text.encode("utf-16-le"),
    lambda text: text.encode("utf-16-be"),
    lambda text: codecs.BOM_UTF32_LE + text.encode("utf-32-le"),
    lambda text: codecs.BOM_UTF32_BE + text.encode("utf-32-be"),
    lambda text: text.encode("utf-32-le"),
    lambda text: text.encode("utf-32-be"),
)


class EncodingTest(unittest.TestCase):
    def setUp(self):
        self.gate = Gate([re.compile(re.escape(TERM), re.I), re.compile(PATTERN, re.I)])

    def test_supported_text_and_rule_matrix(self):
        payloads = ((UNSAFE, "Email rule"), ("safe heading\r" + TRAILER, "Attribution trailer rule"),
                    (TERM, "Private-term or topic rule"),
                    ("fabricated-project-123", "Private-term or topic rule"),
                    ("gh" + "p_" + "x" * 36, "Credential rule"))
        for index, encode in enumerate(ENCODERS):
            self.gate.text(encode(SAFE_TEXT))
            for payload, rule in payloads:
                with self.subTest(encoding=index, rule=rule):
                    with self.assertRaisesRegex(Blocked, rule):
                        self.gate.text(encode(payload))

    def test_unsupported_text_is_refused(self):
        for payload in (b"\xff\x81\x80", b"ordinary\x01text",
                        codecs.BOM_UTF16_LE + b"\x00", b"\x00\x01\x02\x03",
                        b"\x41\x00\x42\x00\x00\x43\x00\x44",
                        "café".encode("cp1252")):
            with self.subTest():
                with self.assertRaisesRegex(Blocked, "Uninspectable text encoding or content"):
                    self.gate.text(payload)


class HookTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.repo = self.root / "repo"
        self.remote = self.root / "remote.git"
        self.repo.mkdir()
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        for name in ("PM_PRIVACY_CONFIG", "PRIVATE_TERMS", "PRIVATE_PATTERNS"):
            self.env.pop(name, None)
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

    def test_private_email_content_without_configuration(self):
        self.write("sample.txt", UNSAFE)
        self.commit("synthetic email fixture")
        self.blocked("main")

    def test_email_allowed_in_the_licence_file(self):
        self.write("THIRD_PARTY_LICENSES.txt", "Copyright (c) Someone " + UNSAFE)
        self.commit("licence texts with an upstream address")
        self.git("push", "-q", "origin", "main")
        self.assertEqual(self.tip("main"), self.git("rev-parse", "HEAD"))

    def test_same_email_in_the_licence_file_and_elsewhere_is_blocked(self):
        self.write("THIRD_PARTY_LICENSES.txt", "Copyright (c) Someone " + UNSAFE)
        self.write("sample.txt", "Copyright (c) Someone " + UNSAFE)
        self.commit("same text in two files")
        self.blocked("main")

    def test_attribution_trailer(self):
        for trailer in (TRAILER, "Generated" + "-by: Fixture", "Reviewed" + "-by: Fixture"):
            with self.subTest(trailer=trailer):
                self.git("reset", "--hard", self.original)
                self.commit("synthetic message\n\n" + trailer)
                self.blocked("main")

    def test_credential_pattern_without_configuration(self):
        self.write("sample.txt", "gh" + "p_" + "x" * 36)
        self.commit("synthetic credential fixture")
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

    def test_optional_term_and_pattern_block_when_present(self):
        configured = dict(self.env, PRIVATE_TERMS=TERM, PRIVATE_PATTERNS=PATTERN)
        for value in (TERM, "fabricated-project-123"):
            with self.subTest(value=value):
                self.git("reset", "--hard", self.original)
                self.write("sample.txt", value)
                self.commit("synthetic blocked content")
                self.blocked("main", env=configured)

    def test_optional_term_in_path_with_configuration(self):
        configured = dict(self.env, PRIVATE_TERMS=TERM, PRIVATE_PATTERNS=PATTERN)
        self.write(TERM + ".txt", "safe fixture")
        self.commit("synthetic private path fixture")
        self.blocked("main", env=configured)

    def test_invalid_optional_configuration_fails_closed(self):
        self.commit("safe update")
        incomplete = dict(self.env, PRIVATE_TERMS=TERM)
        self.blocked("main", env=incomplete)

        empty = dict(self.env, PRIVATE_TERMS="", PRIVATE_PATTERNS=PATTERN)
        self.blocked("main", env=empty)

        missing_file = dict(self.env, PM_PRIVACY_CONFIG=str(self.root / "missing.json"))
        self.blocked("main", env=missing_file)

        invalid_path = self.root / "invalid.json"
        invalid_path.write_text("{not json", encoding="utf-8")
        invalid_file = dict(self.env, PM_PRIVACY_CONFIG=str(invalid_path))
        self.blocked("main", env=invalid_file)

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

    def test_encoded_private_content_blocks_real_push(self):
        fixtures = (("utf-16", UNSAFE), ("utf-16-le", "safe heading\r" + TRAILER),
                    ("utf-16-be", UNSAFE), ("utf-32-be", "gh" + "p_" + "x" * 36))
        for encoding, payload in fixtures:
            with self.subTest(encoding=encoding):
                self.git("reset", "--hard", self.original)
                (self.repo / "sample.txt").write_bytes(payload.encode(encoding))
                self.commit("encoded synthetic fixture")
                self.blocked("main")

    def test_safe_wide_text_can_be_pushed(self):
        for index, encode in enumerate(ENCODERS):
            (self.repo / f"sample-{index}.txt").write_bytes(encode(SAFE_TEXT))
        self.commit("safe encoded fixtures")
        self.git("push", "origin", "main")
        self.assertNotEqual(self.tip("main"), self.original)

    def test_unsupported_content_blocks_real_push(self):
        (self.repo / "sample.txt").write_bytes(b"\xff\x81\x80")
        self.commit("unsupported synthetic fixture")
        result = self.run_cmd("git", "push", "origin", "main", ok=False)
        self.assertIn("Uninspectable text encoding or content", result.stderr)
        self.assertEqual(self.tip("main"), self.original)

    def test_existing_custom_hook_not_overwritten(self):
        hook = self.repo / ".git/hooks/pre-push"
        sentinel = b"#!/bin/sh\nexit 0\n"
        hook.write_bytes(sentinel)
        self.run_cmd(sys.executable, "tools/install_privacy_hook.py", ok=False)
        self.assertEqual(hook.read_bytes(), sentinel)


if __name__ == "__main__":
    unittest.main()
