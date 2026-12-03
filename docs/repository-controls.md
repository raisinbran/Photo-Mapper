# Repository publication controls

Install the reviewed hook on every clone, before pushing any work. Use only the repository's public-safe GitHub identity. These controls apply to documentation, source, all refs, and agent-created publications; no bypass is authorized.

## Local installation

From a reviewed checkout, using Python 3.9 or later and Git:

```sh
python3 tools/install_privacy_hook.py
```

On Windows use `python` if that is the installed Python command. The installer preserves the default hooks directory and installs an executable pre-push hook plus a copy of the scanner there, outside the working tree. An existing custom hooks path or unrelated pre-push hook causes installation to fail rather than replacing other controls. Resolve such conflicts explicitly and verify the combined hook. Install again from a reviewed revision when the scanner changes.

Configure private terms and topic expressions using an owner-controlled local JSON file **outside** the repository. Set `PM_PRIVACY_CONFIG` to its absolute path, or supply the existing `PRIVATE_TERMS` and `PRIVATE_PATTERNS` values as newline-separated environment variables through the trusted local configuration mechanism. The JSON keys are `terms` and `patterns`, each a nonempty list of strings; patterns are regular expressions. Never commit, print, upload, or paste real configuration values. A missing, empty or invalid configuration blocks pushes. The hook does not accept baseline-only mode.

The scanner inspects every newly reachable commit for each pushed ref, including new branches, forced updates, merge results and annotated tags. It checks raw author/committer/tagger identities, messages, filenames and complete file blobs, with a conservative public-safe address allowlist, conventional attribution-trailer and selected credential rules, plus configured terms and patterns. It blocks shallow history, missing objects, unsupported tree entries and blobs above the inspection size limit. Fetch sufficient history if necessary. Diagnostics report only rule categories. This is not a comprehensive secret detector, binary decoder, or substitute for reviewing content for confidential information. The existing full PDE scan remains required where configured.

Run the local test suite using fabricated values only:

```sh
python3 -m unittest discover -s tools -p 'test_privacy_gate.py' -v
```

## API publication and remote checks

GitHub API writes do not execute local Git hooks. Before creating or advancing a remote ref, an agent must run equivalent automated inspection of every newly reachable commit, including identities, messages, paths and contents, and the proposed PR text. Use the full configured scanner on a trusted local copy where possible. Do not publish if a required check is unavailable; do not consider a remote CI check a replacement for pre-publication inspection. The initial bootstrap itself requires review and owner-controlled full private-term verification before merge.

The public GitHub Actions workflow uses standard hosted Ubuntu runners, no private terms, no uploaded artifacts or paid services. It checks the exact PR head against its base, runs the installed-hook regression suite and runs the core synthetic feasibility scripts when present. After bootstrap, the baseline scan also uses the reviewed base scanner. A missing feasibility directory is not evidence of application acceptance. The optional native DGN trial remains separate. The pinned feasibility versions match the initial Linux trial; wheel availability and hosted-runner results must be confirmed. Re-evaluate runner cost eligibility before changing repository visibility or runner class.

**Owner activation required:** after independent review and successful checks, configure the main-branch protection or ruleset to require `privacy-baseline` and `feasibility`, require PR review and prevent bypass/direct updates. This repository-only change cannot activate GitHub administration settings or install hooks on other machines. Baseline CI cannot inspect real private-term configuration and may be changed in a proposed workflow; do not expose the term list to untrusted candidate code or logs. Full configured remote enforcement requires a separately approved trusted execution/configuration design; until then obtain full configured local scan evidence and retain the merge hold. No claim of complete remote enforcement or a full PDE scan is made by this bootstrap.
