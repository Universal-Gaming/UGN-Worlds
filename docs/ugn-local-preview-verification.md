# UGN Worlds local-preview verification

Verified 2026-12-15. The account-free local single-player test path is implemented in the existing launcher. It uses the existing installed preview and prepared licensed resources; it does not establish production readiness, independent assets, game ownership or online entitlement.

## Delivered source and binary

- Corresponding launcher/package source: [`d125acaed7f490dff53bc9232331855d3de16074`](https://github.com/Universal-Gaming/UGN-Worlds/tree/d125acaed7f490dff53bc9232331855d3de16074). This verification document is a subsequent documentation-only commit.
- Windows x64 executable SHA-256: `145e903ee0cffbe7f14d9f0dae4f59ab4063e5693c2a84e6e8d76e524edb8857`.
- Local ZIP: `dist/local-preview-windows-x64-20261215/UGN-Worlds-Local-Preview-Windows-x64.zip`.
- ZIP SHA-256: `5c0ac58b3cd9a5de6e2f754080e0a8a9900aca1f56ca12abd6ad5b5cee78258c`.
- Package: 1235 files, 641 dependency-notice entries, original licenses retained, every inventoried checksum and ZIP CRC validated. Only Windows system DLL imports. Unsigned development executable.
- Existing native game SHA-256: `494b124f7dc7a4200616d878b69296c7b93536428885361b3c776f5a013b86ac`; its actual `--launch-api` advertises `--developer-single-player`.

The local installation contains the complete update in a new child folder of the existing Preview 1 installation, with a new **UGN Worlds Local Preview** desktop shortcut supplying `--local-preview`. Original installed files, user worlds and credentials were not overwritten. The installed executable's checksum and automatic ancestor-based game discovery were verified without an environment override. No application window was closed or foregrounded by the installer.

## Checks

| Check | Observed outcome |
| --- | --- |
| Windows build | Passed with static CRT; Rust 1.100.1, Visual Studio 18 BuildTools, x64 MSVC. |
| Formatting and strict all-target compiler/Clippy warning gate | Passed. |
| Explicit local-preview policy | 1 passed; no implicit opt-in, exact bundled release/provenance, existing resources before account/probe, and local/remote server-start refusal before filesystem/network effects. |
| Existing developer single-player restrictions | 6 passed. |
| Microsoft identity regression | 15 passed, including unique-key real Windows Credential Manager restore and Sign Out. |
| Chinese translation completeness | 1 passed. |
| Complete headless launcher UI/CLI binary suite | 240 passed, 0 failed, 1 pre-existing interactive-desktop test ignored. |
| Public tree, repository hygiene and changed-source Health ratchet | Passed. |
| Staged implementation scan | 20 changed/new blobs, no credential/token/private-key-material findings. No workflow changes. |

The previous broad repository/library failures remain recorded in [the authentication verification report](ugn-microsoft-auth-verification.md). They are not relabeled as passing, and no complete broad-suite pass is claimed by these targeted results.

## Actual game check through the launcher

The rebuilt launcher, rather than a direct game invocation, started every tested game with `--local-preview play`. All profiles, worlds, logs, control endpoints and saves were fresh isolated temporary paths. No Microsoft credentials or ordinary user saves were read. Rendering used the actual native game offscreen; screenshots were visually inspected and retained privately.

The successful run completed in **18.21 seconds**:

- All **11 startup refusal cases** passed: ordinary/argument server targets, quick multiplayer, friend invite, compatibility account, jar-download opt-in, another installed release, dedicated role, session stdin/file, and top-level server command. A loopback sentinel received no connection.
- Actual UGN title rendered, then a fresh creative world loaded.
- The player moved approximately **3.1833 blocks** and placed stone through the game controls.
- Saving, exiting and reopening retained the placed stone, **16 stone inventory items**, and creative mode. The saved `level.dat` was present.
- An external join was acknowledged as a queued control request, then refused by the actual engine. Verification required a new game diagnostic, the actual title error UI, and no sentinel connection.
- The running game refused LAN hosting, reported LAN closed and left the requested port exclusively rebindable.
- All three launcher/game exits were **0**.

Evidence remains under a private short temporary directory, with pointer `.local/ugn-auth/preview-gameplay-r7-pointer.json`. Screenshots and raw control descriptors are not committed or packaged.

Earlier attempts are retained as fixture/adapter failures, not successful playthroughs: a noninstalled-version fixture could not exercise local eligibility until made an isolated installed fixture; a 262-character staged executable path failed Windows process creation; a control acknowledgement was initially mistaken for synchronous join approval; the installed client's error UI shape required its actual mode/message contract; control commands needed bounded retry of the exact pre-dispatch `a world save is in progress` transient; and the first synthetic player name exceeded the protocol's 16-character limit. The successful run used short temporary paths, a valid synthetic name and the real deferred UI/error contract. Assertions still required actual loaded gameplay, saved state and network refusal. Production Rust source did not change during these adapter corrections. Arbitrarily long launcher-data paths are not verified by this delivery.

## Build and use

The executable build used:

```bat
set "CARGO_BUILD_JOBS=2"
set "RUSTFLAGS=-C target-feature=+crt-static -C debuginfo=0"
cargo build --release --locked --target x86_64-pc-windows-msvc --manifest-path launcher\Cargo.toml --config profile.release.package.horizon-launcher.opt-level=1
```

Tests retained optimized dependencies and used package optimization 0 for the launcher, with debug assertions enabled for `horizon-launcher`, `gpui-fast` and `gpui-fast-macros`, plus `RUST_MIN_STACK=16777216` for native test threads. Fresh unit executables were compiled once, then the named library groups and complete main suite were run with one test thread. The game executable and assets were not rebuilt or distributed in the update.

See [local-preview instructions](ugn-local-preview.md). Normal GUI use is **Home > native UGN Worlds Preview 1 > Play local preview**. The labeled click opts in; opening the launcher or Microsoft sign-in does not. The desktop shortcut explicitly opts in at startup. Other releases and Java instances keep their ordinary checks outside this mode. Microsoft identity stays independent and grants no service entitlement. Native mods and hooks are not an OS sandbox. No workflow definitions, main/preview branch, public game release, or website deployment were changed.
