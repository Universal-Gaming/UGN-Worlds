# Complete private UGN Worlds bundle verification

Verified on Windows x64 on 2026-12-15. The earlier online-preview ZIP contained
only the launcher. Opening that copy without a complete runtime produced the
reported **UGN Worlds client is missing** error. This packaging checkpoint adds
a complete private bundle containing the native game, runtime support, prepared
resources, unchanged compatibility provider and an extraction-aware entrypoint.

The bundle is for the account owner's existing Windows PC. Its licensed prepared
resources stay local; the ZIP is excluded from Git and must not become a GitHub
release or public download. Account stores, credentials, tokens and user worlds
are excluded. Online play continues to use the existing protected provider
profile outside the archive. A different PC needs its own licensed resources and
normal account setup. See the [run guide](ugn-complete-local-bundle.md).

## Artifact and source

- Private artifact: `dist/private-complete-windows-x64-20261215/UGN-Worlds-Complete-PC.zip`.
- ZIP size: 659,103,318 bytes; 29,884 files; 1,228,816,050 uncompressed bytes.
- Prepared resources: 28,181 files, copied only from the selected resource subtree.
- Native game and unchanged inner GUI production source:
  [`9baefb5aecdc54175063ed35007d05df8f38a7e2`](https://github.com/Universal-Gaming/UGN-Worlds/tree/9baefb5aecdc54175063ed35007d05df8f38a7e2).
- The packaging tool and small Rust entrypoint are added in this checkpoint.
  The bundle's `SOURCE-REVISION.txt` records the native runtime source above.

| Artifact | SHA-256 |
| --- | --- |
| Complete private ZIP | `1ea5fb75e6334c5da73f9f78096a0b25dc107032d6d2131a6396d27609ee9905` |
| Root bundle entrypoint | `7a098a128f20284597412a771e36d1609a720dfe071e9b4b85e5dfd5cf09df4e` |
| Unchanged inner UGN launcher | `10852f73b5d5df916f7a5f28c9bc1e3fdfaeb3ce7f6e632b4b1fcc16cd80b456` |
| Both native game aliases | `fc85cdfdfab359dd836ecd71ed589429e08de36426b981960219bbc28b600517` |
| Unchanged official Horizon provider 0.2.110 | `4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c` |

All ZIP CRCs and every inventory SHA-256 were checked after packaging. A first
fresh extraction independently checked its file set and every extracted checksum.
The root `.installed` marker is present and empty. Existing notices, dependency
licenses, preparation/export support and DXCompiler notices remain included.
The root-bound generated `horizon-data.bin` cache is excluded.

The longest relative file path is 166 characters. Extracting directly into the
account owner's Downloads folder gives a maximum path of 214 characters. The
packager uses Windows verbatim paths for the deeper staging and source trees.

## Entrypoint behavior and checks

Open the root **UGN-Worlds-Launcher.exe** after extracting the entire archive.
It invokes the unchanged GUI under `launcher/`, sets process-only runtime and
provider configuration overrides, and points the provider at the unchanged
bundled executable. All other arguments and environment settings are preserved;
the child's exit code is propagated.

The entrypoint writes only public path metadata beneath
`%LOCALAPPDATA%\UGN Worlds\BundleConfig`. Its bounded provider template contains
local paths and public integrity pins. Exactly one provider placeholder is
replaced with the escaped absolute bundled-provider path; existing protected
profile paths remain unchanged. No account store or token is read or copied by
this entrypoint. Metadata replacement is atomic. `--verify-bundle` performs
preflight and metadata setup without opening the GUI or signing in.

| Check | Observed result |
| --- | --- |
| Standalone Rust entrypoint unit tests | 2 passed: Unicode/Windows-path JSON escaping and exact placeholder handling. |
| Rust formatting and Python compilation | Passed. |
| Independent source review | No material packaging or entrypoint issue found. |
| ZIP CRCs, inventory and first extracted file hashes | Passed. |
| Second fresh extraction and isolated outer-entrypoint gameplay | Passed: all 29,884 file hashes, override rebasing, version discovery, Launch API, resource checks, 11 startup refusals and three game launches. |
| Stable installation | Every extracted checksum, root preflight, installed-version discovery and prepared-resource checks passed. |
| Repaired original launcher folder | Installed-version discovery and prepared-resource checks passed without changing its running GUI. |
| Source checks | Public-tree, repository-hygiene and changed-source health checks passed; no workflow changes. |

The second check uses a fresh short temporary extraction folder and isolated
game, launcher, AppData and XDG homes, with keychain use, audio and self-update
disabled. It intentionally supplies missing runtime/provider path overrides to
verify that the root entrypoint replaces them for its child. Its scope includes
installed-version discovery, native Launch API, prepared-resource verification,
all 11 local-preview startup restrictions and actual movement, block placement,
save/reopen and clean exits through the exact extracted root entrypoint.
The gameplay portion passed in 64.0 seconds; complete extraction and verification
took 203.56 seconds. Evidence is `complete-private-verification-final.json` in
the ignored verification directory. No existing game, account store or save was
used by that local gameplay check.

## Actual bundled-provider server test

The provider executable from the first fresh extraction launched the exact
pinned UGN import `imported-2026-12-15-fc85cdf` through its normal account and
ownership flow. The actual staged native executable matched the game SHA-256
above. No account stores were inspected or copied by the test.

The offscreen client joined **play.universalgaming.us**, reached the overworld
with 125 loaded chunks, and reported `joined: true`, `loaded: true` with no
terrain-loading state. Its short stability check advanced ticks from 166 to 207.
No chat or server commands were sent, and server configuration was unchanged.

The client disconnected normally, returned through the server list's Back
control in 4.97 seconds, and reached the UGN title with Multiplayer enabled.
Game/provider exit code was 0; total test time was 59.64 seconds. The local
metadata-only evidence is `complete-bundled-provider-join-report.json` under the
ignored verification directory. Private provider logs and credentials are not
part of this source report.

## Installation and limits

The existing launcher-only folder was repaired with the missing runtime,
resources and bundled provider without replacing its running GUI executable.
Original installations, user worlds and account profiles were preserved.

The verified ZIP was extracted into a fresh
`%LOCALAPPDATA%\Programs\UGN-Worlds-Complete-PC` installation. Every installed
file checksum was verified before root preflight, version discovery and resource
checks all exited 0. The root entrypoint also wrote its public path metadata for
the actual Windows user without opening a window or performing account login.
A new **UGN Worlds Complete** desktop shortcut targets that root entrypoint.
The ZIP was copied to `Downloads\UGN-Worlds-Complete-PC.zip` and its SHA-256
checked again. No existing shortcut or application was replaced. Local installation
evidence is `complete-private-installation.json` in the ignored verification folder.

These checks establish package completeness for this PC, local gameplay and a
short authenticated server connection. They do not establish complete server
gameplay or production readiness. This remains an unsigned development preview.
**Join UGN server** uses the normal compatibility account; **Play local preview**
remains single-player only. UGN Microsoft identity still grants no separate game
ownership or first-party service entitlement. Earlier title, identity and
gameplay checks remain documented in the
[online preview verification](ugn-online-preview-verification.md).
