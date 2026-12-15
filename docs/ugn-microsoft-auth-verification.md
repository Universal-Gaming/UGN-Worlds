# UGN Worlds Microsoft sign-in verification

Verified on 2026-12-15. This delivery adds Microsoft identity to the existing Rust/GPUI launcher; it is a development integration with the manual acceptance steps below.

## Source and deliverable

Corresponding executable source: [`8016819cb2df96c3f5325ec86a586524cf99c094`](https://github.com/Universal-Gaming/UGN-Worlds/tree/8016819cb2df96c3f5325ec86a586524cf99c094), based on preview commit `2d6b9c148b381fcc5583dba23c2878ab5b081079`. Feature branch: `codex/ugn-worlds-microsoft-auth-20261215`.

The package was created from that clean source checkpoint. This verification document is a subsequent documentation-only commit. Main, the preview branch, workflow definitions and the GTA/Original City project were not changed or deployed.

- Local ZIP: `dist/auth-windows-x64-20261215/UGN-Worlds-Launcher-Microsoft-Auth-Windows-x64.zip`.
- ZIP SHA-256: `8e69584b2222a3eb693fbda9c103b4528c1a79c49dd6dacbb532aa09343ecdaa`.
- `UGN-Worlds-Launcher.exe` SHA-256: `4da3c27714e748d3693cd115d280cd120613ea18565ac939f2b6d062ca33c25b`.
- Windows PE x64; UGN Worlds / UGN Studios version resources retained; unsigned development executable.
- 1234 packaged files and 641 dependency-notice entries. ZIP CRC, every inventoried file hash, exact source revision and Windows system DLL imports were checked.

The ZIP contains the launcher, instructions and notices. Use the complete existing UGN Preview runtime as described in its README; game binaries, resources, worlds, credentials and caches are not distributed in this launcher-only package.

## Final checks

| Check | Result |
| --- | --- |
| Windows release build | Passed, Rust 1.100.1 / Visual Studio 18 BuildTools / MSVC x64. |
| Rust formatting | Passed. |
| Existing strict Clippy/compiler-warning gate, all launcher targets | Passed, zero workspace warning records. |
| Authentication backend | 15 passed, 0 failed, 0 ignored. Includes the real Windows Credential Manager roundtrip, protected restore/refresh and Sign Out test using a unique QA key. |
| Account UI | 3 passed: Sign In/Cancel/Sign Out clicks, narrow profile/error layout, and interactive-success focus behavior. |
| Complete headless launcher UI/CLI binary suite | 238 passed, 0 failed, 1 existing interactive-desktop test ignored. Includes the first-start ownership-overlay regression. |
| Chinese translation completeness | Passed. Added 75 translations, retaining placeholders, brand names and all prior values; no human-review marks added. |
| Final executable CLI smoke | Help, version, installed-version listing and local-only update check passed. `install latest` returned the expected refusal because this preview has no production release download. |
| Public tree, repository hygiene, Layers, Health and Addresses | Passed. |
| Staged implementation source scan | 41 changed/new blobs checked; no token, credential or private-key-material findings. Public application ID is intentional configuration. No workflow changes. |

The authentication tests use a signed local mock OIDC provider and actual loopback sockets. They exercise RFC 7636 PKCE, state/nonce/signature/issuer/audience/time rejection, refresh rotation, cancellation and timeout cleanup, stalled browser-handler cancellation, storage/network errors, orphaned credential pieces, and late-write/sign-out/renewal races. Mock signing keys are generated in memory; no private PEM fixture was committed. The native vault test cleans its own random namespace and does not access the production cache key.

The final public Microsoft preflight reached the consumer sign-in service without cookies or credentials. It verifies provider reachability, not completed user authentication or app consent. No interactive Microsoft login was performed.

## Broader regression results

The full library run completed with **1,228 passed, 7 failed and 33 ignored**. Its Chinese coverage failure was corrected and the final targeted check passed. The other six failures are inherited preview/test expectation mismatches; their backend/settings/desktop/server-list/link sources are unchanged from the preview base:

- `links_fall_back_to_the_built_in_ones`: upstream Discord expected; preview supplies UGN Discord.
- `manual_install_changes_only_the_instance_selected_when_it_started`: fixture expects pruning without enabling the preview's opt-in pruning setting.
- `exec_paths_are_quoted`: fixture identifies `Name=Horizon`; the preview owns `Name=UGN Worlds` entries.
- Three server-list tests expect an upstream official server/migration; the preview intentionally configures no official server.

The broader Python tooling suite ran **2,849 tests in 546.533 seconds: 12 failures, 96 error reports and 214 skips**. Repeated subtests affect 55 distinct failing/error methods; these counts do not establish an exact passed-method total. Windows shell/executable availability accounts for 89 error reports; other reports concern filesystem privileges, fixture cleanup, missing files and existing helper expectations. After materializing omitted `roadmap/` documents, **26 targeted follow-up tests passed**, resolving two roadmap errors and one README-link failure. The whole Python suite was not rerun. Remaining source assertions concern unchanged preview workflows/scripts and platform-specific fixtures, not the new authentication or packaging code.

These broad suites have documented failures. Only the final checks listed as passed above should be described as successful.

## Build and repeat checks

The verification host was Windows NT 10.0.26300.0, x64, with `rustc 1.100.1 (20ddd0171 2026-11-25)`. Initialize the x64 Visual Studio developer environment. From the repository root:

```bat
set "CARGO_BUILD_JOBS=2"
set "RUSTFLAGS=-C target-feature=+crt-static -C debuginfo=0"
cargo build --release --locked --target x86_64-pc-windows-msvc --manifest-path launcher\Cargo.toml
```

Test/Clippy commands used the same target/flags, with release-package debug assertions enabled for `horizon-launcher`, `gpui-fast` and `gpui-fast-macros` so the real headless GPUI tests run. Relevant commands:

```bat
cargo fmt --manifest-path launcher\Cargo.toml --check
cargo test --locked --release --target x86_64-pc-windows-msvc --manifest-path launcher\Cargo.toml --config profile.release.package.horizon-launcher.debug-assertions=true --config profile.release.package.gpui-fast.debug-assertions=true --config profile.release.package.gpui-fast-macros.debug-assertions=true --lib --bins microsoft_identity -- --test-threads=1
```

The Chinese check used the same profile options with `--lib i18n::tests::chinese_translations_are_complete -- --exact --test-threads=1`. The complete native UI/CLI suite was invoked from the freshly compiled main test binary with `--test-threads=1`. Clippy ran through `tools/ci/check_warnings.py cargo clippy --keep-going` with those profile options and `--all-targets`.

All runs isolated game/launcher/location/XDG/clipboard/trash/desktop paths in temporary directories, disabled audio and self-update, and disabled production keychain access. The dedicated unique-key vault test intentionally uses real Credential Manager. Compilation targets, test logs and capture data remain outside tracked source.

The lockfile audit retained every existing package version/checksum and added 67 packages. Packaging retains existing project, font, icon and nested dependency notices. Twenty-two pinned license supplements cover 18 dependency packages; staged bytes match their provenance hashes. Seahash's manifest-declared MIT terms are explicitly documented where its upstream revision omits a standalone license file. Packaging rejects missing or mismatched supplemental grants. See `packaging/ugn-auth-licenses/provenance.json`.

## Manual acceptance and product boundaries

Follow [Microsoft Entra setup and acceptance steps](ugn-microsoft-auth.md) for client ID `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`, personal Microsoft accounts, native redirect `http://localhost/ugn-worlds/microsoft/callback`, and only `openid profile email offline_access`. No desktop client secret is required or permitted.

The registration owner still needs to verify Entra settings and complete real default-browser login, consent/MFA, callback return, profile display, restart/renewal, cancellation, offline recovery and local Sign Out. Local Sign Out clears the UGN identity credential cache; Microsoft browser cookies can remain.

Microsoft identity grants no UGN service ownership, purchase, multiplayer role or entitlement. No UGN account/entitlement backend was supplied or implemented; future restricted APIs need separate trusted server validation. The new flow neither invokes Minecraft/Xbox/Mojang authentication nor populates legacy compatibility accounts. The inherited preview runtime still has its existing licensed-resource/ownership requirements; this authentication change does not convert its game/assets into an independent implementation.

The owner must also exercise the complete permitted game download/preparation, verification and launch paths with their existing runtime/resources. Automatic production downloads, signed update hosting and Windows code signing remain unconfigured in this preview. This delivery is not a public release, a live deployment, a completed real-account login, or proof of an end-to-end playable game session.
