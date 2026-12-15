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

## Installer delivery

The actual complete Preview 4 installer was installed over the existing per-user
installation after confirming the launcher/game were closed. All 1,771 installed
file hashes matched the public payload inventory. The installed CLI and public
version file reported `0.1.0-preview.4`; native game/preparer API discovery and
existing game-file detection passed. The real HTTPS update check reported
`up_to_date`. The existing public online-profile metadata remained byte-identical;
no credential store or world was copied. A damaged installer was refused before
any installation directory was created. The prior Preview 3 Downloads installer
was retained as a backup and the current Downloads installer was updated.

- Runtime/packaging source: `bc71cb6d40a50dfc771f8c91b190cedaab5922f6`.
- Installer size: 329,130,266 bytes.
- Installer SHA-256: `ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22`.
- Source ZIP: `UGN-Worlds-Source-bc71cb6d40.zip`, 81,346,532 bytes.
- Source ZIP SHA-256: `5d43d322bdf2f64e02d7bba9958b480674720081a237190869efc67e4b84e6f3`.

Actual installed-update evidence remains in the ignored
`.local/ugn-auth/updates-installer-verification.json`. Public-source credential
pattern checks found no matches in the 20 changed source files. The code-health
comparison against the previous source checkpoint passed. The full legacy
baseline still reports pre-existing drift in untouched files; it was not raised
or weakened. Existing workflow definitions remain unchanged.

## Public release and website

[Preview 4](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-4-20261215)
was published with all four public artifacts. GitHub's uploaded SHA-256 digests
and sizes matched the local installer, source ZIP, checksums and Windows metadata.
The direct installer download returned HTTP 200 with the expected byte count.

The live website is commit `fd3fe7394758b9929090fdfbcb78322242bb9670` in
`Universal-Gaming/UGN-Launcher`. New logo/social metadata commits through
`93af80e` were merged and preserved before publication. GitHub Pages reported
the exact final commit built successfully. Live desktop/mobile browser checks
passed with no console/page errors, failed asset requests or layout overflow.
The live metadata matched Preview 4, its source revision and exact artifact
details. The Android card explicitly has no APK download and links the real
port status. Browser evidence remains in the parent workspace's ignored
`artifacts/ugn-launcher-site-v4-live-evidence/report.json`.
