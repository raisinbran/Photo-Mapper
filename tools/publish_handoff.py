"""Publish files handed off in a GitHub issue through the installed privacy gate.

A drafting agent that cannot push stages each file in an issue as a <details> block: the
repository path in <summary>, a "SHA-256: `<hex>`" line, then the file in a fence of three or
more backticks. The file's bytes are the fenced lines joined with LF, plus a final LF.

This tool is the trusted side of that handoff. It runs on a clone that has the reviewed hook
installed (tools/install_privacy_hook.py) and the public-safe Git identity configured:

  extract  check every staged block against its digest and write the files to a folder
  build    commit the allowed files onto the current main tree, refusing when the handoff's
           base is not an ancestor or a file changed on main since that base, then scan the
           commit and the proposed PR text with the gate
  publish  push that exact commit to a new non-main branch (the hook scans it again), check
           the remote branch, open the PR with the scanned title and body bytes, and check
           that the PR head is the commit

Nothing is pushed by extract or build. publish never moves an existing branch and never
merges. Fetch complete history first (git fetch --unshallow): the gate refuses shallow history.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile

BLOCK = re.compile(
    r"<summary>([^<\n]*)</summary>[ \t]*\n\s*SHA-256: `([0-9a-f]{64})`[ \t]*\n\s*\n"
    r"(`{3,})[^\n`]*\n(.*?)\n\3[ \t]*(?:\n|$)",
    re.S,
)
OID = re.compile(r"[0-9a-f]{40}\Z")
BRANCH = re.compile(r"[A-Za-z0-9][A-Za-z0-9._/-]{0,99}\Z")
MAX_TEXT = 1024 * 1024


class Refused(Exception):
    """A reason to stop before anything is published."""


def run(*args, data=None, env=None):
    result = subprocess.run(list(args), input=data, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, env=env)
    if result.returncode:
        detail = result.stderr.decode("utf-8", "replace").strip().splitlines()
        raise Refused(f"{args[0]} {args[1]} failed: {detail[-1] if detail else 'no detail'}")
    return result.stdout


def git(*args, data=None, env=None):
    return run("git", *args, data=data, env=env)


def check_path(name):
    """A plain relative path inside the repository, with no way out of it."""
    path = PurePosixPath(name)
    if (not name or name != name.strip() or "\\" in name or ":" in name or path.is_absolute()
            or any(part in ("", ".", "..", ".git") for part in name.split("/"))):
        raise Refused(f"unsafe path in handoff: {name!r}")
    return name


def blocks(text):
    """Every staged block as {path: bytes}, each checked against its digest."""
    if "\r" in text:
        raise Refused("handoff text has carriage returns; save it with LF line endings")
    found = {}
    for match in BLOCK.finditer(text):
        name, digest, _, body = match.groups()
        data = (body + "\n").encode("utf-8")
        if hashlib.sha256(data).hexdigest() != digest:
            raise Refused(f"digest mismatch for {name!r}")
        if name in found:
            raise Refused(f"{name!r} is staged twice")
        found[name] = data
    if not found:
        raise Refused("no staged blocks found")
    return found


def allowed_files(text, allow):
    staged = blocks(text)
    allow = [check_path(a) for a in allow]
    if len(set(allow)) != len(allow):
        raise Refused("a path is allowed twice")
    missing = [a for a in allow if a not in staged]
    if missing:
        raise Refused(f"allowed path not staged: {missing[0]!r}")
    return {a: staged[a] for a in allow}


def commit_oid(rev):
    oid = git("rev-parse", "--verify", "--end-of-options", rev + "^{commit}").decode().strip()
    if not OID.match(oid):
        raise Refused("unexpected object id")
    return oid


def blob_at(commit, path):
    """The blob id of `path` in `commit`, or None if absent. Refuses anything but a file."""
    out = git("ls-tree", "-z", commit, "--", path).split(b"\0")[0]
    if not out:
        return None
    meta, _ = out.split(b"\t", 1)
    mode, kind, oid = meta.decode().split()
    if kind != "blob" or mode not in ("100644", "100755"):
        raise Refused(f"{path!r} is not a regular file on the target")
    return oid


def gate(*args, data=None):
    """Run the installed scanner: the reviewed copy outside the working tree, as the hook does."""
    hooks = (Path(git("rev-parse", "--git-common-dir").decode().strip()) / "hooks").resolve()
    scanner = hooks / "pm_privacy_gate.py"
    configured = subprocess.run(["git", "config", "--get", "core.hooksPath"],
                                stdout=subprocess.PIPE).stdout.decode().strip()
    if not (scanner.is_file() and (hooks / "pre-push").is_file() and configured
            and Path(configured).expanduser().resolve() == hooks):
        raise Refused("the privacy hook is not installed; run tools/install_privacy_hook.py")
    run(sys.executable, "-I", str(scanner), *args, data=data)


def pr_title(title):
    """The title exactly as it will be sent: one line, without the file's final newline."""
    title = title[:-1] if title.endswith(b"\n") else title
    if not title.strip() or b"\n" in title or b"\r" in title:
        raise Refused("the PR title must be one non-empty line")
    return title


def scan_text(data):
    if len(data) > MAX_TEXT:
        raise Refused("PR text is too long")
    gate("text", "-", data=data)


def build(text, allow, base, onto, message, title, body):
    files = allowed_files(text, allow)
    base, onto = commit_oid(base), commit_oid(onto)
    ancestor = subprocess.run(["git", "merge-base", "--is-ancestor", base, onto])
    if ancestor.returncode:
        raise Refused("the handoff's base is not in the target's history")
    for path in files:
        if blob_at(base, path) != blob_at(onto, path):
            raise Refused(f"{path!r} changed on the target since the handoff's base")
    if not message.strip():
        raise Refused("a commit message is required")
    title = pr_title(title)
    with tempfile.TemporaryDirectory() as scratch:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(scratch) / "index"))
        git("read-tree", onto, env=env)
        for path, data in files.items():
            blob = git("hash-object", "-w", "--stdin", data=data).decode().strip()
            git("update-index", "--add", "--cacheinfo", f"100644,{blob},{path}", env=env)
        tree = git("write-tree", env=env).decode().strip()
    if tree == git("rev-parse", onto + "^{tree}").decode().strip():
        raise Refused("the staged files are already on the target; nothing to publish")
    head = git("commit-tree", tree, "-p", onto, "-F", "-", data=message).decode().strip()
    gate("range", onto, head)
    scan_text(title)
    scan_text(body)
    return head


def publish(head, branch, base_branch, title, body, repo, remote="origin"):
    head = commit_oid(head)
    if not BRANCH.match(branch) or branch in ("main", "master", base_branch) or ".." in branch:
        raise Refused("choose a new, non-main branch name")
    if git("ls-remote", "--heads", remote, f"refs/heads/{branch}").strip():
        raise Refused("that branch already exists on the remote; it is never moved")
    title = pr_title(title)
    scan_text(title)
    scan_text(body)
    # The pre-push hook scans exactly this object before anything is transferred.
    git("push", remote, f"{head}:refs/heads/{branch}")
    remote_head = git("ls-remote", "--heads", remote, f"refs/heads/{branch}").split()[:1]
    if remote_head != [head.encode()]:
        raise Refused("the remote branch does not point at the checked commit")
    # The same bytes that were scanned, read once and not edited.
    request = json.dumps({"title": title.decode("utf-8"), "head": branch,
                          "base": base_branch, "body": body.decode("utf-8")}).encode()
    reply = json.loads(run("gh", "api", f"repos/{repo}/pulls", "--input", "-", data=request))
    if reply.get("head", {}).get("sha") != head:
        raise Refused(f"PR {reply.get('number')} head is not the checked commit; inspect it")
    return reply["number"], reply["html_url"]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="mode", required=True)
    ex = sub.add_parser("extract", help="check digests and write staged files to a folder")
    ex.add_argument("handoff", help="issue body saved as a UTF-8 file")
    ex.add_argument("--out", required=True)
    bd = sub.add_parser("build", help="commit allowed files onto the target and scan it")
    bd.add_argument("handoff")
    bd.add_argument("--allow", action="append", required=True, help="repository path; repeat")
    bd.add_argument("--base", required=True, help="commit the handoff was written against")
    bd.add_argument("--onto", default="origin/main")
    bd.add_argument("--message-file", required=True)
    bd.add_argument("--title-file", required=True)
    bd.add_argument("--body-file", required=True)
    pb = sub.add_parser("publish", help="push a built commit to a new branch and open its PR")
    pb.add_argument("head", help="commit id printed by build")
    pb.add_argument("--branch", required=True)
    pb.add_argument("--base-branch", default="main")
    pb.add_argument("--repo", required=True, help="owner/name")
    pb.add_argument("--title-file", required=True)
    pb.add_argument("--body-file", required=True)
    args = parser.parse_args(argv)
    try:
        if args.mode == "extract":
            text = Path(args.handoff).read_bytes().decode("utf-8")
            out = Path(args.out)
            out.mkdir(parents=True)  # A new folder, so nothing already there is overwritten.
            for name, data in blocks(text).items():
                # A block titled in words (such as proposed PR text) is written as a .txt file.
                if re.search(r"\s", name):
                    target = out / (re.sub(r"[^A-Za-z0-9._-]+", "-", name).strip("-") + ".txt")
                else:
                    target = out / check_path(name)
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
                print(f"{hashlib.sha256(data).hexdigest()}  {name}")
        elif args.mode == "build":
            print(build(Path(args.handoff).read_bytes().decode("utf-8"), args.allow, args.base,
                        args.onto, Path(args.message_file).read_bytes(),
                        Path(args.title_file).read_bytes(), Path(args.body_file).read_bytes()))
        else:
            number, url = publish(args.head, args.branch, args.base_branch,
                                  Path(args.title_file).read_bytes(),
                                  Path(args.body_file).read_bytes(), args.repo)
            print(f"PR {number}: {url}")
    except (Refused, UnicodeDecodeError, OSError) as error:
        print(f"Handoff refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
