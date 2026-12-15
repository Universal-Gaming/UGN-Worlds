# UGN Worlds online preview verification

Verified on Windows x64 on 2026-12-15. The existing UGN launcher now has an explicit
**Join UGN server** action using the separately approved, unchanged compatibility
provider. The native game has the UGN cosmic title, responsive controls and preserved
credits. This remains an unsigned development preview.

The launcher-only ZIP listed below needs an existing complete runtime. The
subsequent [complete private bundle verification](ugn-complete-bundle-verification.md)
documents the packaging fix for the missing-client error, the complete local ZIP
and testing through its bundled provider. That private PC artifact includes
licensed resources and is excluded from public distribution and Git.

## Corresponding source and delivered files

- Production source: [`9baefb5aecdc54175063ed35007d05df8f38a7e2`](https://github.com/Universal-Gaming/UGN-Worlds/tree/9baefb5aecdc54175063ed35007d05df8f38a7e2).
  The subsequent verification commit updates only test expectations and this report;
  it does not change production code or require another game build.
- Windows launcher SHA-256: `10852f73b5d5df916f7a5f28c9bc1e3fdfaeb3ce7f6e632b4b1fcc16cd80b456`.
- Final native UGN game SHA-256: `fc85cdfdfab359dd836ecd71ed589429e08de36426b981960219bbc28b600517`.
- Launcher-only ZIP: `dist/online-preview-windows-x64-20261215/UGN-Worlds-Online-Preview-Windows-x64.zip`.
- ZIP SHA-256: `3b91a5b7ea9c28b887cc13a1d927034e6673c3e896c78d7312a969de773ccf8b`.
- Package: 1237 files, 641 dependency-notice entries, original notices retained,
  all inventory hashes and ZIP CRCs verified. Only Windows system DLL imports.
  No private provider configuration, account data, worlds or licensed prepared
  game resources enter the ZIP or Git repository.

The local installation is a fresh `UGN-Worlds-Online-Preview-Windows-x64` child of
the existing Preview 1 installation. Its new **UGN Worlds Online Preview** desktop
shortcut has no command-line arguments. The complete local child contains both
verified native game aliases, 446 checksum-verified public runtime/support files,
28181 verified private prepared-resource files and the metadata-only provider
description. Original installed programs, shortcuts, worlds and source edits were
preserved. No existing application window was closed or foregrounded.

## Automated checks

| Check | Observed result |
| --- | --- |
| Windows launcher build | Passed; x64 MSVC, static CRT, Rust 1.100.1 / Visual Studio 18 BuildTools. |
| Native UGN game build | Passed with the existing optimized `fast` profile. |
| Launcher formatting and strict all-target compiler/Clippy gate | Passed. |
| Complete headless launcher UI/CLI suite | 244 passed, 0 failed, 1 existing interactive test ignored. |
| Focused provider, Microsoft identity, local-preview and translation suites | 31 passed, 0 failed. |
| Native title suite (`horizon-client-lib`, `title::`) | 155 passed, 0 failed, 1 existing test ignored. |
| Actual title rendering and menu actions | Both 960x540 and 1280x720 passed on the final game. |
| Installed launcher/runtime/resource checks | Version discovery, native `--launch-api` and preparer `--check` all exited 0. |
| Installed local gameplay | Creation, movement, placement, save/reopen and all three clean exits passed. |
| Local-preview restrictions | 11 startup refusals, external-join refusal before any sentinel connection, and LAN refusal passed. |
| Public tree, repository hygiene, changed-source Health ratchet | Passed without weakening baselines. |
| Implementation-source secret scan | 37 staged blobs reviewed; no findings and no workflow changes. |

The native title's three obsolete Minecraft-menu expectations were replaced with
UGN artwork/aspect/viewport checks, fallback-aware text navigation and sound checks,
and resolver-dependent Friends visibility/routing checks. Production code remained
identical to the delivered source. These tests live in `horizon-client-lib`, although
their files are under `crates/horizon-client/src/`; selecting the facade crate alone
does not run them.

The full repository's unrelated suites were not relabeled as passing. Prior broad
suite limitations remain in the [Microsoft authentication verification](ugn-microsoft-auth-verification.md).

## Actual multiplayer test

The unchanged official Horizon 0.2.110 executable remained SHA-256
`4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c`.
Its supported account interface reported an existing selected account ready for
online play and owning Minecraft Java. UGN did not inspect or copy credential
stores, embed the provider's client ID, or turn its own OIDC identity into a game
session. The provider's normal account, ownership and session handoff ran.

The provider launched `imported-2026-12-15-fc85cdf`, with both the import record and
the actual provider-owned staged process matching the final UGN game hash above.
The client joined **play.universalgaming.us**, accepted its required ordinary UGN
resource pack, and loaded the remote overworld with 84 chunks. The server reported
`joined: true`, `loaded: true`, game mode 2, with no terrain-loading state. The
stability check advanced client ticks from 92 to 132 while the connection remained
loaded. No chat or server commands were sent, and no server configuration changed.

The client then disconnected normally. The test waited through the ordinary
server-pack unload/reload, used the server list's Back control, and verified the
redesigned Home screen with **Multiplayer enabled** and no inherited Realms action.
Return navigation took 2.22 seconds; the game and provider exited cleanly with 0.
Rendering used the actual Vulkan client, and local screenshots were inspected.

## Provider safeguards and update handling

Each launch rechecks provider bytes, imported game bytes and public import metadata,
instance pin, empty mod/hook/environment settings and disabled automatic installs
and pruning. A saved server display-name alias cannot redirect the requested host.
Cached UI readiness never bypasses those checks. Join and account management stay
separate from UGN Microsoft identity and the explicit local-only preview.

The official provider GUI can automatically reuse resources and warm installed
clients. **Manage online account** therefore refuses any installed game besides
the exact pinned UGN import. The temporary upstream base was removed through the
provider's supported CLI; `imported.json.base` remains provenance, not a runtime
dependency. No upstream game executable was used as the UGN game.

For the final incremental build, only the private prepared-resource cache was
temporarily isolated outside installed-version folders. With no prepared donor,
the provider's normal signed-base install stayed unprepared and its warm-up guard
returned before game execution. The new UGN executable was imported with the
documented `horizon-client` filename prefix, both native instances were pinned, and
the unused import/base were removed through supported commands. Verified resources
were restored without the root-bound `horizon-data.bin` cache, then checked again.
The backup, original installation and original provider profile were preserved.
UGN did not modify the provider binary or validation rules, or directly read/copy
credential stores. Normal credential access and cache renewal stayed inside the
unchanged provider.

## Practical limits

The live check establishes joining, loading, a short stable connection, disconnect
and title navigation. It does not establish complete server gameplay, secure-chat
configuration, physical-controller testing or production readiness. The native
client's existing chat-verification warning was retained. Local title tests used
the public virtual-controller path; the control API's world-only `key` command
cannot inject title-screen keyboard input. User worlds were never used for QA.

The local installed-launcher test moved 3.3107 blocks, placed a block, and reopened
its new creative save with the stone and 16-item inventory intact. All game homes,
profiles and saves in that check were fresh temporary locations. Its controller
text-overlap correction was verified in actual renderer captures.

Use **Join UGN server** for the online route. **Play local preview** deliberately
remains single-player only. UGN Microsoft Sign Out clears UGN credentials; the
separate provider manages its own sign-out and any future interactive renewal.
First-party UGN service entitlements and production signed updates remain separate,
unconfigured work, as documented in the [setup guide](ugn-online-preview.md).
