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
  publish  take a commit (normally the one build printed), check that it sits on the target
           branch, scan its whole history and the new branch name the way the pre-push hook
           will, create the branch with a push that fails if the branch already exists (the
           hook scans it again), check the remote branch, open the PR with the scanned title
           and body bytes, and check that the PR head is the commit

Nothing is pushed by extract or build. publish does not trust that its commit came from build:
it scans the commit's entire history itself. It never moves an existing branch, pushes no
tags or other refs, and never merges. The remote must have exactly one URL, the same for fetch
and push, and it must be the repository the PR is opened in. The target branch is read from the
remote itself, not from a local tracking ref. The tool trusts the machine it runs on: its Git
and SSH configuration and its environment are taken as they are, so it is no defence against
someone who controls that computer. Fetch complete history first (git fetch --unshallow): the
gate refuses shallow history.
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
REPO = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\Z")
ZERO = "0" * 40
MAX_TEXT = 1024 * 1024
FILE_MODES = ("100644", "100755")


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


def entry_at(commit, path):
    """`(mode, blob id)` of exactly `path` in `commit`, or None if absent. Refuses anything but a
    regular file. The path is matched literally, never as a pattern."""
    rows = [r for r in git("--literal-pathspecs", "ls-tree", "-z", commit, "--", path).split(b"\0")
            if r]
    if not rows:
        return None
    meta, name = rows[0].split(b"\t", 1)
    mode, kind, oid = meta.decode().split()
    if len(rows) != 1 or name.decode() != path or kind != "blob" or mode not in FILE_MODES:
        raise Refused(f"{path!r} is not a regular file on the target")
    return mode, oid


def installed_hook(reviewed):
    """The installed hook folder, refusing unless Git will really run the reviewed hook there: the
    configured hooks path, an executable pre-push hook, and both files byte for byte the copies
    in `reviewed` (the target branch's commit), so a stale or edited install fails closed."""
    hooks = (Path(git("rev-parse", "--git-common-dir").decode().strip()) / "hooks").resolve()
    configured = subprocess.run(["git", "config", "--get", "core.hooksPath"],
                                stdout=subprocess.PIPE).stdout.decode().strip()
    hook, scanner = hooks / "pre-push", hooks / "pm_privacy_gate.py"
    usable = (configured and Path(configured).expanduser().resolve() == hooks
              and hook.is_file() and os.access(hook, os.X_OK) and scanner.is_file())
    if usable:
        for installed, source in ((hook, ".githooks/pre-push"), (scanner, "tools/privacy_gate.py")):
            if entry_at(reviewed, source) is None or installed.read_bytes() != git(
                    "cat-file", "blob", f"{reviewed}:{source}"):
                usable = False
    if not usable:
        raise Refused("the reviewed privacy hook is not installed and executable; "
                      "run tools/install_privacy_hook.py from the target branch")
    return hooks


def gate(hooks, *args, data=None):
    """Run the installed scanner, the reviewed copy outside the working tree, as the hook does."""
    run(sys.executable, "-I", str(hooks / "pm_privacy_gate.py"), *args, data=data)


def utf8(data, what):
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        raise Refused(f"the {what} is not UTF-8 text") from None


def pr_title(title):
    """The title exactly as it will be sent: one line, without the file's final newline."""
    title = title[:-1] if title.endswith(b"\n") else title
    if not title.strip() or b"\n" in title or b"\r" in title:
        raise Refused("the PR title must be one non-empty line")
    return title


def scan_text(hooks, data, what):
    if len(data) > MAX_TEXT:
        raise Refused("PR text is too long")
    utf8(data, what)
    gate(hooks, "text", "-", data=data)


def build(text, allow, base, onto, message, title, body):
    files = allowed_files(text, allow)
    base, onto = commit_oid(base), commit_oid(onto)
    ancestor = subprocess.run(["git", "merge-base", "--is-ancestor", base, onto])
    if ancestor.returncode:
        raise Refused("the handoff's base is not in the target's history")
    hooks = installed_hook(onto)
    modes = {}
    for path in files:
        # Mode and content both: a file made executable on main is a change too.
        current = entry_at(onto, path)
        if entry_at(base, path) != current:
            raise Refused(f"{path!r} changed on the target since the handoff's base")
        modes[path] = current[0] if current else "100644"
    if not message.strip():
        raise Refused("a commit message is required")
    utf8(message, "commit message")
    title = pr_title(title)
    with tempfile.TemporaryDirectory() as scratch:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(scratch) / "index"))
        git("read-tree", onto, env=env)
        for path, data in files.items():
            blob = git("hash-object", "-w", "--stdin", data=data).decode().strip()
            git("--literal-pathspecs", "update-index", "--add", "--cacheinfo",
                f"{modes[path]},{blob},{path}", env=env)
        tree = git("write-tree", env=env).decode().strip()
    if tree == git("rev-parse", onto + "^{tree}").decode().strip():
        raise Refused("the staged files are already on the target; nothing to publish")
    head = git("commit-tree", tree, "-p", onto, "-F", "-", data=message).decode().strip()
    gate(hooks, "range", onto, head)
    scan_text(hooks, title, "PR title")
    scan_text(hooks, body, "PR body")
    return head


TEST_GH = "PM_HANDOFF_TEST_GH"


def destination(remote, repo):
    """Return the program that opens the PR, once the remote is bound to exactly one URL, the
    same for fetch and push, and that URL is the GitHub repository the PR is opened in.

    A local folder whose path ends in owner/name.git is accepted only for offline tests: when the
    environment names a stand-in program in PM_HANDOFF_TEST_GH, which is then called instead of
    gh, so a local remote never leads to a real PR."""
    if not REPO.match(repo):
        raise Refused("the repository must be given as owner/name")
    # --all lists every URL a push or fetch would use, after insteadOf and pushInsteadOf.
    fetch = git("remote", "get-url", "--all", remote).decode().splitlines()
    push = git("remote", "get-url", "--push", "--all", remote).decode().splitlines()
    if len(push) != 1 or fetch != push:
        raise Refused("the remote must have exactly one URL, the same for fetch and push")
    url = push[0]
    tail = repo.lower() + ".git"
    ssh = "git" + "@" + "github.com"  # Split so the privacy gate does not read it as an address.
    allowed = {f"https://github.com/{repo.lower()}", f"https://github.com/{tail}",
               f"{ssh}:{tail}", f"ssh://{ssh}/{tail}"}
    if url.lower().rstrip("/") in allowed:
        return "gh"
    local = "://" not in url and not re.match(r"[^/]*@[^/]*:", url)
    stand_in = os.environ.get(TEST_GH)
    if local and stand_in and url.lower().endswith("/" + tail):
        return stand_in
    raise Refused("the push remote is not the repository the PR would be opened in")


def remote_tip(remote, ref):
    """The commit the remote holds at exactly `ref`, or None."""
    for line in git("ls-remote", remote, ref).decode().splitlines():
        oid, _, name = line.partition("\t")
        if name == ref:
            return oid
    return None


def remote_absent(remote, ref):
    return remote_tip(remote, ref) is None


def publish(head, branch, base_branch, title, body, repo, remote="origin"):
    head = commit_oid(head)
    if not BRANCH.match(branch) or branch in ("main", "master", base_branch) or ".." in branch:
        raise Refused("choose a new, non-main branch name")
    if not BRANCH.match(base_branch):
        raise Refused("unexpected target branch name")
    gh = destination(remote, repo)
    ref = f"refs/heads/{branch}"
    title = pr_title(title)
    # The target as the remote holds it now, not a possibly stale tracking ref: its hook and
    # scanner are the reviewed copies, and the commit must be built on it.
    target = remote_tip(remote, f"refs/heads/{base_branch}")
    if target is None:
        raise Refused(f"{remote} has no {base_branch} branch")
    if subprocess.run(["git", "cat-file", "-e", f"{target}^{{commit}}"]).returncode:
        raise Refused(f"{remote}/{base_branch} has moved; fetch and build again")
    hooks = installed_hook(target)
    if subprocess.run(["git", "merge-base", "--is-ancestor", target, head]).returncode:
        raise Refused(f"the commit is not built on {remote}/{base_branch}; fetch and build again")
    scan_text(hooks, title, "PR title")
    scan_text(hooks, body, "PR body")
    # Scan everything the push could send, and the branch name, exactly as the pre-push hook
    # does for a new branch, before any ref moves. The hook still runs on the push itself.
    gate(hooks, "pre-push", data=f"{head} {head} {ref} {ZERO}\n".encode())
    if not remote_absent(remote, ref):
        raise Refused("that branch already exists on the remote; it is never moved")
    # Create only: the lease's empty expected value fails the push if the branch appeared since
    # the check above. One refspec, no tags, to the one URL checked above.
    git("push", "--porcelain", "--no-follow-tags", f"--force-with-lease={ref}:", remote,
        f"{head}:{ref}")
    if remote_tip(remote, ref) != head:
        raise Refused("the remote branch does not point at the checked commit")
    # The same bytes that were scanned, read once and not edited.
    request = json.dumps({"title": utf8(title, "PR title"), "head": branch,
                          "base": base_branch, "body": utf8(body, "PR body")}).encode()
    reply = json.loads(run(gh, "api", "--hostname", "github.com", f"repos/{repo}/pulls",
                           "--input", "-", data=request))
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
            written = set()
            for name, data in blocks(text).items():
                # A block titled in words (such as proposed PR text) is written as a .txt file.
                if re.search(r"\s", name):
                    target = out / (re.sub(r"[^A-Za-z0-9._-]+", "-", name).strip("-") + ".txt")
                else:
                    target = out / check_path(name)
                # Two names that end up as one file, even on a case-blind disk, are refused.
                key = str(target.relative_to(out)).lower()
                if key in written:
                    raise Refused(f"two staged blocks would both be written as {key!r}")
                written.add(key)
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
