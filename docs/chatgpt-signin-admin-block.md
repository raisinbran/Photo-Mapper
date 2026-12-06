# Sign in with ChatGPT can be blocked by a workspace admin (2026-12-06)

Photo Mapper has no feature that uses Sign in with ChatGPT today and none is approved. This note records a constraint found in a sibling project so that any future feature does not rediscover it.

## What happened

A sign-in proof from an open-source app, using a Business-type ChatGPT workspace, failed with:

- Error code: `3p_delegated_access_policy_denied`
- Message: "Your organization restricts access to this open-source app. Ask your admin to review Global Admin Console → External access → All Open Source Software (OSS) → Use ChatGPT plan. Plan, workspace, and individual app restrictions also apply."

## What it means

- For this error, the message names one admin setting to review: the open-source **Use ChatGPT plan** toggle (External access → All Open Source Software). This guidance is specific to the observed error; other restrictions can produce different errors. Authorization was denied; this note does not establish what was or was not exchanged during the sign-in attempt.
- Plan, workspace and per-app restrictions also apply, so the toggle alone may not be enough.
- Only the workspace owner or an admin can change it, in their own admin console. Agents must not attempt it. The owner has decided to plan on it staying off: treat this as a standing constraint, and write no plan that expects it to change.

## Value of the route

The block happens because the repo owner is not the workspace admin, and the admin is not expected to approve third-party access to the business account. Personal accounts may not hit it, but this is not measured, and an app aimed at work use will often meet workspace accounts. The owner decided Sign in with ChatGPT is not a planned feature.

## Rules for any future feature

1. A feature that depends on Sign in with ChatGPT needs an approved alternative or stays off. A locally launched Codex CLI is not local inference: its remote data handling must be independently approved before it counts as a fallback. The approved alternatives are an approved local model, or leaving the feature off.
2. Any external fallback needs explicit user opt-in and an approved data-flow plan. No silent fallback to another cloud service, and no retry loop.
3. On this error, show a clear message that the workspace denied authorization and which admin setting to review. Make a "nothing was sent" statement only where it has been verified.
4. The no-telemetry and local-first rules still apply: no photo, location or path data goes to any account service without an approved plan.
5. Do not claim Business, Team or Enterprise workspaces are supported until proven with the setting on.
