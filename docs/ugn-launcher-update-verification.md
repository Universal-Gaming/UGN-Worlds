# Launcher update checks verification

Verified on Windows x64 on 2026-12-15 for launcher `0.1.0-preview.4`.

The existing launcher checks UGN-Launcher's public Windows release metadata
asynchronously at startup. It shows **Up to date**, a newer-version offer with
**Update launcher** / **Not now**, or a recoverable network error with retry.
Deferred updates can be reviewed again. Checking does not block Play. Update
opens the validated complete installer URL in the default browser after the
player chooses it; setup is then run by the player after closing the game and
launcher. Preview 3 and older need Preview 4 installed once to gain this feature.

`packaging/ugn-worlds-version.txt` supplies the launcher checker, About/footer,
CLI, Windows executable properties, installer registration and package metadata.
The packager refuses a compiled launcher with a different product version.
The compatible native game and unchanged account provider retain their existing
verified pins. No inherited upstream self-update is enabled.

## Observed checks

| Check | Result |
| --- | --- |
| Windows formatting and strict all-target Clippy checks | Passed. |
| Complete headless launcher UI/CLI tests | 250 passed; one existing interactive test ignored. |
| Selected library regression tests | 53 passed, including update validation, existing sign-in, provider, game-file detection/reuse, installer and translation checks. |
| Update state behavior | Newer previews, stable versions, equal/older releases, unsupported schemas, invalid URLs/metadata and recoverable network failures covered. |
| Update UI | Explicit consent, Not now, Review update, retry and continuing Play passed at narrow layout width. Tests make no real authentication or update requests. |
| CLI reference | Regenerated from the command parser; reference consistency test passed. |
| Public source tree and repository hygiene | Passed; no workflows changed. |

The update client accepts only the fixed HTTPS metadata source, rejects redirects,
bounds metadata to 16 KiB and uses a 12-second request timeout. Release and source
URLs must refer to the exact official repositories and match the version/tag,
installer name and source revision. Checksums and sizes are validated as metadata;
no claim is made that merely reading a checksum verifies downloaded file bytes.
The current public installer remains an unsigned development preview.

Android preparation and actual cross-compilation evidence are documented in
[Android port status](ugn-android-port-status.md). No tested APK exists. A Windows
installer or its Java resources cannot replace the missing Android runtime,
secure account integration and device testing.
