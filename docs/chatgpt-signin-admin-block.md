# Sign in with ChatGPT can be blocked by a workspace admin (2026-12-06)

Photo Mapper has no feature that uses Sign in with ChatGPT today and none is approved. This note records a constraint found in a sibling project so that any future feature does not rediscover it.

## What happened

A sign-in proof from an open-source app, using a Business-type ChatGPT workspace, failed with:

- Error code: `3p_delegated_access_policy_denied`
- Message: "Your organization restricts access to this open-source app. Ask your admin to review Global Admin Console → External access → All Open Source Software (OSS) → Use ChatGPT plan. Plan, workspace, and individual app restrictions also apply."

## What it means

- A workspace admin must enable the open-source **Use ChatGPT plan** toggle (External access → All Open Source Software) before members can sign in from such an app. While it is off, sign-in is refused before the app receives anything.
- Plan, workspace and per-app restrictions also apply, so the toggle alone may not be enough.
- Only the workspace owner or an admin can change it, in their own admin console. Agents must not attempt it. The owner has decided to plan on it staying off: treat this as a standing constraint, and write no plan that expects it to change.

## Value of the route

The block happens because the repo owner is not the workspace admin, and the admin is not expected to approve third-party access to the business account. Personal accounts may not hit it, but few users are expected to have one, so Sign in with ChatGPT is a low-value route and should not be a planned feature.

## Rules for any future feature

1. A feature that depends on Sign in with ChatGPT needs a fallback: the local Codex CLI route, a local model, or the feature stays off.
2. On this error, show a clear message that the workspace refused the sign-in and which admin setting to review, and state that nothing was sent. Do not retry in a loop or fall back silently to another cloud service.
3. The no-telemetry and local-first rules still apply: no photo, location or path data goes to any account service without an approved plan.
4. Do not claim Business, Team or Enterprise workspaces are supported until proven with the setting on.
