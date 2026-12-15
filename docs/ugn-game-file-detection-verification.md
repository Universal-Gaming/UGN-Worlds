# Existing game-file detection verification

Verified on Windows x64 on 2026-12-15. UGN Worlds now detects compatible local
game files automatically, offers **Detect game files** and **Browse game folder**,
and reuses verified data during setup. Detection is separate from account
ownership. Normal authenticated Play and Multiplayer remain unchanged.

## Source and artifacts

- Runtime and packaging source: `4a81cd698ff475186f13dabb8084fc5839ec8035`.
- Installer: `UGN-Worlds-Setup-Windows-x64.exe`, 328,958,759 bytes.
- Installer SHA-256: `08fa7f4ea995adb8b062b0cf1d444c91ad2e90cf727cf37e5c9c64bb2dff7b1f`.
- Source ZIP: `UGN-Worlds-Source-4a81cd698f.zip`, 81,323,417 bytes.
- Source ZIP SHA-256: `e3691fd46023af41454262317b24c987e4a09a465f1e39462a17e59089653f55`.
- Website source: `6307dd112e50e5abe9a3e424a113d97a4e01ec14`.
- Release: [Windows Preview 3](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-3-20261215).

The public payload remains 1,770 program/support files. No licensed prepared
resources, game JARs, account stores, credentials or worlds are published. Native
game and provider bytes retain their previously verified pins. Corresponding
source, checksums and release metadata accompany the installer.

## Behavior

Known launcher folders, previous UGN installations and the provider's public
version metadata supply bounded candidate locations. A custom root can be
selected. Relocated roots are resolved; linked or special child files are
rejected before parsing or hashing. Detection never executes a discovered
program, signs in, downloads files, scans whole drives or changes donor data.

Raw Minecraft Java 26.3 clients are checked against the bundled version pin.
Libraries and asset metadata are checked, and compatible partial installations
remain available for incremental repair. Prepared UGN resources additionally
require matching pinned client/server digest mappings, current schema/output,
core files and recorded content hashes. A version label alone is insufficient.

The unchanged provider prefers its own store for a signed-in owner, even with a
local-folder argument. Setup therefore seeds only verified matching local files
into its separate cache before normal preparation. It can reuse objects from a
trusted accepted asset-index variant while allowing the provider to obtain its
requested small index. Existing cache files and original installations are
preserved; the provider verifies and repairs its own missing or damaged data.

Compatible prepared resources are copied into a fresh staged cache and validated
before publication. Existing valid caches are kept. The cache bound to the old
root, process logs and private account/world files are excluded. Finding files
does not enable online play without the provider's normal account checks.

## Observed checks

| Check | Result |
| --- | --- |
| Windows formatting and strict all-target compiler checks | Passed. |
| Complete headless launcher UI/CLI tests | 248 passed, one existing interactive test ignored. |
| Focused detection, reuse, provider, identity, installer and translation tests | 46 passed. |
| Automatic detection with real installed data | Found five compatible sources, selected compatible prepared UGN resources and reported `ownership_verified: false`. |
| Custom selection | Valid existing resources accepted and saved as public path metadata. |
| Invalid folder | Refused; previous selection and donor manifest remained unchanged. |
| Actual prepared-resource reuse | Copied into a fresh temporary game cache and passed validation; donor manifest unchanged; no worlds, old process logs or root-bound cache copied. |
| Updated single-file installer | Extraction/child CLI, corrupt-file refusal and actual installed update all passed. |
| Installed file checks | All 1,770 file hashes, game/preparer APIs and installed automatic detection passed. |
| Windows account continuity | Existing protected profile preserved; no credential stores or worlds read/copied by the update. |
| Public source hygiene | Public-tree, repository-hygiene, source-health and secret-pattern checks passed; workflows unchanged. |
| Website desktop/mobile checks | Passed at 1365x1000 and 390x844; final URLs, size, checksum, source links, detection instructions, tabs and clipboard worked without overflow or browser errors. |

The actual installed launcher and Downloads installer were updated after the
user closed the running launcher. The previous Downloads installer was retained
as a Preview 2 backup. Test homes, selections and reused resources remained in
fresh temporary locations; no test world or account was substituted for the user.

Actual-data evidence is in the ignored `detection-runtime-report.json`,
`actual-resource-reuse-report.json` and `detection-installer-verification.json`.
The development probe compiled the production reuse implementation directly;
it was excluded from source/release payloads and removed from the working tree.

Fresh-player interactive consent, a complete first-time licensed-resource
download and a Microsoft runtime installation requiring UAC remain player-driven
steps. These checks do not establish production readiness or compatibility with
unpinned game versions. This remains an unsigned development preview.

## Published delivery

The Preview 3 release is public in `Universal-Gaming/UGN-Launcher` at tag
`ugn-worlds-preview-3-20261215`. All four uploaded release assets matched their
local hashes and sizes. The installer is 328,958,759 bytes with SHA-256
`08fa7f4ea995adb8b062b0cf1d444c91ad2e90cf727cf37e5c9c64bb2dff7b1f`.
The tracked-source archive points to launcher commit
`4a81cd698ff475186f13dabb8084fc5839ec8035`.

The authorized website update is commit
`6307dd112e50e5abe9a3e424a113d97a4e01ec14` on `UGN-Launcher/main`.
GitHub Pages reported this commit built successfully. The live download metadata
reported Preview 3 and the matching installer and source archive. Headless
desktop and mobile functional checks against the live website both passed with
no browser errors. Local evidence is in the ignored
`artifacts/ugn-launcher-site-v3-live-evidence/report.json` in the parent workspace.
