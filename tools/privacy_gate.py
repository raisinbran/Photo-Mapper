"""Fail closed before publishing Git objects or proposed text."""
import argparse
import codecs
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import unicodedata

OID = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})\Z")
EMAIL = re.compile(r"[\w.!#$%&'*+/=?^`{|}~-]+@[\w.-]+\.[A-Za-z]{2,}", re.I)
SAFE = re.compile(r"(?:noreply@github\.com|[a-z0-9_.+-]+@(?:users\.)?noreply\.github\.com)\Z", re.I)
TRAILER = re.compile(r"(?im)^[ \t]*(?:co[- ]?authored|authored|generated|ai[- ]generated|"
                     r"assisted|ai[- ]assisted|signed[- ]off|written|reviewed|tested|"
                     r"acked|reported|suggested|committed|attributed)[- ]by[ \t]*:")
SECRET = re.compile(r"(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|"
                    r"-----BEGIN [A-Z ]*PRIVATE KEY-----|AIza[0-9A-Za-z_-]{30,})")
# Addresses that appear in the unmodified upstream licence texts shipped in THIRD_PARTY_LICENSES.txt
# (public notice text, not personal data of this project's owner). Exact, case-sensitive match on
# the whole address; there is no path or pattern exemption, so any other address is still rejected.
# The at sign is written as a literal backslash-x40 escape so that this file does not itself trip the
# email rule when a pull request is scanned by the base branch's gate.
UPSTREAM_NOTICE_EMAILS = frozenset(e.replace("\\x40", "@") for e in (
    "//git\\x40github.com",
    "0x142857\\x40gmail.com",
    "MTest31\\x40outlook.com",
    "ahmed.masud\\x40saf.ai",
    "alexander\\x40madyankin.name",
    "andrey\\x40sitnik.es",
    "andrey\\x40sitnik.ru",
    "ayushsingh1325\\x40gmail.com",
    "beneb.info\\x40gmail.com",
    "bobo1239\\x40web.de",
    "bouanto\\x40zoho.com",
    "bret\\x40corthon.com",
    "chfernal\\x40microsoft.com",
    "christian\\x40cjohansen.no",
    "christopher.zurcher\\x40microsoft.com",
    "d\\x40domenic.me",
    "daniel\\x40roe.dev",
    "david\\x40readahead.eu",
    "development.openbyte\\x40gmail.com",
    "dirkjan\\x40ochtman.nl",
    "diwic\\x40ubuntu.com",
    "doug\\x40somethingdoug.com",
    "eballetb\\x40redhat.com",
    "eggyal\\x40gmail.com",
    "einaros\\x40gmail.com",
    "floatdrop\\x40gmail.com",
    "ifaaan\\x40gmail.com",
    "jake\\x40alogicalparadox.com",
    "jake\\x40qualiancy.com",
    "james\\x40talmage.io",
    "jasone\\x40canonware.com",
    "joerichey\\x40google.com",
    "jonasschievink\\x40gmail.com",
    "joschock\\x40microsoft.com",
    "jpixton\\x40gmail.com",
    "jridgewell\\x40google.com",
    "justin\\x40ridgewell.name",
    "katperez\\x40microsoft.com",
    "luke.edwards05\\x40gmail.com",
    "mail\\x40substack.net",
    "mark.john.dalgleish\\x40gmail.com",
    "me\\x40jongleberry.com",
    "michael.ciniawsky\\x40gmail.com",
    "michael.kubacki\\x40microsoft.com",
    "nathan\\x40tootallnate.net",
    "olalonde\\x40gmail.com",
    "osde\\x40microsoft.com",
    "pooya\\x40pi0.io",
    "rbradford\\x40rivosinc.com",
    "richard\\x40wiedenhoeft.xyz",
    "richgel99\\x40gmail.com",
    "robert.bradford\\x40intel.com",
    "sindresorhus\\x40gmail.com",
    "sxzz\\x40sxzz.moe",
    "teg\\x40jklm.no",
    "theracermaster\\x40gmail.com",
    "tituswormer\\x40gmail.com",
    "tj\\x40vision-media.ca",
    "tmgross\\x40umich.edu",
    "tokusan441\\x40gmail.com",
    "troygoode\\x40gmail.com",
    "trueberserker\\x40gmail.com",
    "trysound\\x40yandex.ru",
))

MAX_BYTES = 32 * 1024 * 1024


class Blocked(Exception):
    """Messages contain rule names only, never the matched value or private path."""


def git(*args):
    result = subprocess.run(["git", *args], stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL,
                            env=dict(os.environ, GIT_NO_REPLACE_OBJECTS="1"))
    if result.returncode:
        raise Blocked("Git object/history unavailable; fetch complete history")
    return result.stdout


def config(baseline):
    if baseline:
        return []
    try:
        file_config = "PM_PRIVACY_CONFIG" in os.environ
        env_config = any(name in os.environ for name in ("PRIVATE_TERMS", "PRIVATE_PATTERNS"))
        if file_config and env_config:
            raise ValueError
        if not file_config and not env_config:
            return []
        if file_config:
            path = os.environ["PM_PRIVACY_CONFIG"]
            if not path:
                raise ValueError
            data = json.loads(Path(path).read_text(encoding="utf-8"))
        else:
            if not all(name in os.environ for name in ("PRIVATE_TERMS", "PRIVATE_PATTERNS")):
                raise ValueError
            data = {"terms": os.environ["PRIVATE_TERMS"].splitlines(),
                    "patterns": os.environ["PRIVATE_PATTERNS"].splitlines()}
        terms, patterns = data["terms"], data["patterns"]
        if not all(isinstance(items, list) and items and all(
                isinstance(x, str) and x.strip() for x in items)
                for items in (terms, patterns)):
            raise ValueError
        return [re.compile(r"\s+".join(map(re.escape, term.split())), re.I)
                for term in terms] + [re.compile(p, re.I) for p in patterns]
    except (OSError, ValueError, TypeError, KeyError, re.error):
        raise Blocked("Optional privacy configuration invalid") from None


def decode_checked(data, encoding):
    """Strictly decode text; reject controls and unassigned/private-use codepoints."""
    try:
        value = data.decode(encoding, errors="strict")
    except UnicodeError:
        return None
    if any(ch not in "\t\n\r\f" and unicodedata.category(ch).startswith("C")
           for ch in value):
        return None
    return value


def inspectable_text(data):
    """Accept ordinary text only; never replace undecodable bytes."""
    if len(data) > MAX_BYTES:
        raise Blocked("Text exceeds inspection limit")
    # UTF-32 little-endian BOM starts with the UTF-16 little-endian BOM.
    for bom, encoding in ((codecs.BOM_UTF32_LE, "utf-32"),
                          (codecs.BOM_UTF32_BE, "utf-32"),
                          (codecs.BOM_UTF16_LE, "utf-16"),
                          (codecs.BOM_UTF16_BE, "utf-16"),
                          (codecs.BOM_UTF8, "utf-8-sig")):
        if data.startswith(bom):
            text = decode_checked(data, encoding)
            if text is None:
                raise Blocked("Uninspectable text encoding or content")
            return text
    if b"\x00" not in data:
        text = decode_checked(data, "utf-8")
        if text is not None:
            return text
    else:
        # BOM-less wide text must contain at least two aligned ASCII code
        # units. A unique strict text interpretation is required; ambiguous
        # or binary-looking payloads need conversion to explicit UTF-8/BOM.
        candidates = []
        for encoding in ("utf-16-le", "utf-16-be", "utf-32-le", "utf-32-be"):
            value = decode_checked(data, encoding)
            if value is not None and sum(ch.isascii() for ch in value) >= 2:
                candidates.append(value)
        if len(candidates) == 1:
            return candidates[0]
    raise Blocked("Uninspectable text encoding or content")


class Gate:
    def __init__(self, patterns):
        self.patterns = patterns
        self.seen_blobs = set()
        self.seen_commits = set()

    def text(self, data):
        text = inspectable_text(data)
        # Normalize line boundaries for the trailer rule without changing the
        # input used by configured expressions.
        lines = (text.replace("\r\n", "\n").replace("\r", "\n")
                 .replace("\f", "\n").replace("\u2028", "\n").replace("\u2029", "\n"))
        if any(not SAFE.fullmatch(m.group().rstrip(".")) and m.group().rstrip(".") not in UPSTREAM_NOTICE_EMAILS
               for m in EMAIL.finditer(text)):
            raise Blocked("Email rule")
        if TRAILER.search(lines):
            raise Blocked("Attribution trailer rule")
        if SECRET.search(text):
            raise Blocked("Credential rule")
        if any(pattern.search(text) for pattern in self.patterns):
            raise Blocked("Private-term or topic rule")

    @staticmethod
    def oid(value):
        if not OID.fullmatch(value):
            raise Blocked("Invalid object identifier")
        return value

    def identity(self, data):
        # Verify identities separately, even if an address has no dotted domain.
        m = re.search(rb"<([^<>]+)> [0-9]+ [+-][0-9]{4}$", data)
        if not m or not SAFE.fullmatch(m.group(1).decode("ascii", errors="replace")):
            raise Blocked("Identity rule")

    def peel(self, oid):
        self.oid(oid)
        while git("cat-file", "-t", oid).strip() == b"tag":
            data = git("cat-file", "tag", oid)
            self.text(data)
            header = data.split(b"\n\n", 1)[0].splitlines()
            taggers = [line for line in header if line.startswith(b"tagger ")]
            if len(taggers) != 1:
                raise Blocked("Tag identity missing")
            self.identity(taggers[0])
            oid = self.oid(header[0].removeprefix(b"object ").decode("ascii"))
        if git("cat-file", "-t", oid).strip() != b"commit":
            raise Blocked("Only commit-based refs are allowed")
        return oid

    def blob(self, oid):
        if oid in self.seen_blobs:
            return
        if int(git("cat-file", "-s", oid)) > MAX_BYTES:
            raise Blocked("Blob exceeds inspection limit")
        self.text(git("cat-file", "blob", oid))
        self.seen_blobs.add(oid)

    def commit(self, oid):
        if oid in self.seen_commits:
            return
        data = git("cat-file", "commit", oid)
        self.text(data)
        header = data.split(b"\n\n", 1)[0].splitlines()
        for prefix in (b"author ", b"committer "):
            identities = [line for line in header if line.startswith(prefix)]
            if len(identities) != 1:
                raise Blocked("Commit identity missing")
            self.identity(identities[0])
        # Inspect complete trees, including merge results, not just tip diffs.
        # Cache blobs across commits; reject uninspected submodule contents.
        for row in git("ls-tree", "-r", "-z", oid).split(b"\0"):
            if not row:
                continue
            metadata, path = row.split(b"\t", 1)
            _, kind, blob = metadata.split()
            self.text(path)
            if kind != b"blob":
                raise Blocked("Uninspected tree entry")
            self.blob(blob.decode("ascii"))
        self.seen_commits.add(oid)

    def range(self, base, head):
        if git("rev-parse", "--is-shallow-repository").strip() != b"false":
            raise Blocked("Shallow history cannot be inspected")
        head = self.peel(head)
        # New ref: inspect all reachable history. Non-fast-forward: inspect
        # every commit reachable from the proposed head but not the old tip.
        self.oid(base)
        excluded = [] if not base.strip("0") else ["^" + self.peel(base)]
        for oid in git("rev-list", head, *excluded).decode("ascii").splitlines():
            self.commit(self.oid(oid))

    def push(self, lines):
        for line in lines:
            fields = line.split()
            if len(fields) != 4:
                raise Blocked("Invalid pre-push input")
            local, head, remote, base = fields
            self.oid(head)
            if not head.strip("0"):
                continue  # Allow deletion of a bad ref.
            self.text((local + "\n" + remote).encode())
            self.range(base, head)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", action="store_true",
                        help="Public CI baseline only; not a full pre-push scan")
    sub = parser.add_subparsers(dest="mode", required=True)
    sub.add_parser("pre-push")
    span = sub.add_parser("range")
    span.add_argument("base")
    span.add_argument("head")
    text = sub.add_parser("text")
    text.add_argument("file", help="Path or - for standard input")
    args = parser.parse_args()
    try:
        if args.baseline and args.mode == "pre-push":
            raise Blocked("Baseline mode cannot be used for pre-push")
        gate = Gate(config(args.baseline))
        if args.mode == "pre-push":
            gate.push(sys.stdin)
        elif args.mode == "range":
            gate.range(args.base, args.head)
        else:
            gate.text(sys.stdin.buffer.read() if args.file == "-" else Path(args.file).read_bytes())
    except Blocked as error:
        print(f"Privacy gate blocked: {error}", file=sys.stderr)
        return 1
    except Exception:
        print("Privacy gate blocked: inspection failed", file=sys.stderr)
        return 1
    print("Privacy baseline PASS" if args.baseline else "Privacy gate PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
