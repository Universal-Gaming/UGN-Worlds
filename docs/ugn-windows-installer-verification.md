# Windows installer and normal Multiplayer verification

Verified on Windows x64 on 2026-12-15. The reported disabled Multiplayer button
was in an explicit local-only game launched by the main Play button. The main
button now starts the approved provider's normal authenticated game without a
server argument. Local preview is a separate option and retains its restrictions.
A running local session blocks a conflicting online launch with save/quit guidance.
Nonzero provider/game exits display a sanitized code rather than automatically
claiming that sign-in expired.

## Delivered artifact and source

- Installer: `UGN-Worlds-Setup-Windows-x64.exe`, 328,709,144 bytes.
- Installer SHA-256: `ea271c722e97d89ea36feb4846b338358c851c713d66e72c0e7b986c9896cbd5`.
- Corresponding source ZIP: `UGN-Worlds-Source-49e78a6900.zip`, 81,302,132 bytes.
- Source ZIP SHA-256: `685dced0f63640557af08206d7418aa560a0aeb97427d811592a5cb530814191`.
- GUI build source: `4881584a3aaabed396d227a260a18a09941d58ce`.
- Final package/source archive: `49e78a6900e1e2019131d8938087b43249b24776`.
  The latter changes only packaging validation for Microsoft's signed x86
  bootstrapper that installs the x64 runtime; Rust production code is unchanged.
- Native game remains the verified FC85 build from
  `9baefb5aecdc54175063ed35007d05df8f38a7e2`, SHA-256
  `fc85cdfdfab359dd836ecd71ed589429e08de36426b981960219bbc28b600517`.
- The unchanged Horizon 0.2.110 provider remains SHA-256
  `4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c`.

The public installer has 1,770 runtime/support files, including original compiled
exporters and preserved license notices. It contains no prepared licensed
resources, account/profile stores, credentials, tokens or user worlds. Each
player obtains licensed resources through the provider's normal ownership-gated
setup. See the [installer guide](ugn-windows-installer.md).

## Checks performed

| Check | Observed result |
| --- | --- |
| Windows formatting and strict all-target compiler/Clippy checks | Passed. |
| Full headless launcher UI/CLI suite | 247 passed; one existing interactive test ignored. |
| Focused provider, setup, installer, identity, local-preview and translation tests | 39 passed. |
| Release launcher build | Passed, x64 MSVC with static CRT. |
| Public inventory, dependencies, original exporter classes, ZIP CRCs and SHA-256 | Passed. |
| Microsoft runtime prerequisite | Included 14.51.36247.0 redistributable has a valid Microsoft signature; the installed adequate runtime was detected and skipped. |
| Corrupted single-file installer | Refused before creating an installation. |
| Actual single-file installation | Passed; all 1,770 installed file hashes verified independently. |
| Cold public installation | Bundled native game discovered before resources existed; native and preparer Launch APIs exited 0. No private resources or personal configuration appeared in the payload. |
| Existing account continuity on this PC | Only public provider-path metadata was rebased to the new installed provider; credential stores and worlds were not read or copied. |
| Public-tree, repository hygiene, source health and secret-pattern scan | Passed; 18 initial source blobs had no findings; existing workflows were unchanged. |
| Website desktop/mobile browser checks | Passed at 1365x1000 and 390x844: final URLs, metadata, checksums, source links, tabs, clipboard and no horizontal overflow; zero page, console, request or HTTP errors. |

The installed application has normal Start menu/desktop shortcuts and a per-user
Windows uninstall entry. The new installer is also copied to Downloads. Previous
programs, shortcuts, user worlds and protected account profiles were preserved.

## Actual normal-title multiplayer

The approved provider was invoked without a server argument. The real native
title exposed an enabled Multiplayer button, which was clicked before connecting
to `play.universalgaming.us`. The installed provider's staged native process
matched FC85. The remote overworld loaded 134 chunks with `joined: true`,
`loaded: true`, and no terrain-loading state. Client ticks advanced from 139 to
179 during the short stability check.

The game disconnected normally, returned through the server list's Back control
in 1.89 seconds, and reached the title with Multiplayer enabled. Game/provider
exit code was 0; total check time was 20.15 seconds. No chat/server commands were
sent and no server configuration changed. Test game windows were offscreen.

## Website and practical limits

UGN-Launcher website commit: `bd51246263d8353a97380cf7bd8447c2e74050ba`.
The release is
[Windows Preview 2](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-2-20261215).
The site keeps the original branding, interactive background and visitor counter.
Its confirmed missing favicon was fixed with a small original UGN-themed SVG.
GitHub Pages completed that exact website commit successfully. The public
installer URL returned HTTP 200 and the expected 328,709,144-byte length; GitHub's
uploaded installer/source digests matched the local SHA-256 values. The live
website served matching release metadata and passed the same desktop/mobile
functional browser checks with no page, console, request or HTTP errors.

Fresh-player interactive Microsoft sign-in, UAC approval when the Microsoft
runtime is absent, and a complete new-PC resource download still require the
player's normal consent. Protocol shapes were checked against the exact unchanged
provider source, with refusal/retry paths tested without credential fixtures.
These checks establish installation and a working normal Multiplayer entry, a
short server connection and clean exit; they do not establish complete server
gameplay or production readiness. This remains an unsigned development preview.
