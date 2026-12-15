# UGN Worlds Android port status

Status on 2026-12-15: the Android launcher, native entry, secure authentication,
resource import and update integration are implemented in this checkout. The
current Android Java source compiles and all 13 host tests pass. The full ARM64
native build is still running; no linked game library, signed APK, Android
gameplay test or public Android download has been verified yet.

The Android app uses the existing UGN Worlds Rust game and its wgpu/winit
renderer. This preview retains the Minecraft-compatible 26.3 runtime and requires
resources prepared from the player's licensed installation. Android's Java
application runtime does not replace the desktop resource preparation pipeline
or establish game ownership.

## Implemented architecture

| Area | Current implementation | Validation still required |
| --- | --- | --- |
| Native game entry | `android/native` builds the actual game as `libugn_worlds.so`; `android_main(AndroidApp)` enters the existing game. Android startup paths receive the same activity through winit. | Complete ARM64 compilation/linking and inspect the real ELF/APK. |
| Activity and lifecycle | The branded launcher is `MainActivity`; a private `GameActivity` runs the native engine in the `:game` process. A private launch Activity validates online tickets before native startup. The launcher resumes an existing game rather than starting a second world. | Exercise pause/resume, surface recreation, fold/unfold, process exit and a second game launch on Android. |
| Input and graphics | Native Android events connect to existing touch controls, menu hit testing, keypad/gamepad state and Back handling. Surface availability gates startup; audio uses the existing CPAL/AAudio path. | Test rendered title/world, touch and text input, controllers, audio, safe areas and GPU compatibility on a device. A custom touch-layout editor is not enabled. |
| UGN profile | MSAL Android 8.7.1 uses UGN's own public client ID, consumers authority, external browser/PKCE callback and SDK Keystore-backed cache. Profile sign-in requests only identity scopes. | Observe a real personal-account sign-in, cancellation, restoration and sign-out on Android. The administrator confirmed that the exact Android package/signature platform was saved in Entra. |
| Online game identity | A separate explicit Xbox consent action uses UGN's own client ID. Xbox Live/XSTS identity checks, Minecraft Services token exchange, Java entitlement and profile verification precede readiness. Cache restore and each online launch recheck ownership and the same profile. | Confirm any required Minecraft Services approval for UGN's application, then test a real owning account and server connection. Service refusal never grants access. |
| Credential handoff | Verified game sessions use AES-256-GCM with an Android Keystore key in private no-backup storage. Random ticket IDs cross Activities; encrypted ticket payloads are one-use, expire after 120 seconds and reject near-expiry sessions. The native session crosses only a bounded memory JNI handoff. Sign-out serializes cache/ticket/key deletion before SDK account removal. | Exercise Keystore persistence, actual encrypted ticket consumption, logout races and interrupted sign-out on Android. An online request without a valid native handoff fails closed. |
| Game resources | A system file picker imports a private resource ZIP into app-owned storage. Export/import validate the pinned 26.3 manifests, core SHA-256 checksums, entry paths and size/count limits. Import replacement/recovery preserves game saves and other app data. | Import the player's actual exported archive on Android, interrupt/retry import, and launch/save/reload a world. Resources, jars, account stores and worlds are excluded from the APK/public source. |
| Updates | Startup and manual checks use a fixed HTTPS Android release manifest, bounded requests and strict version/source/download/certificate metadata. The user explicitly opens an offered APK download in the browser. Missing metadata remains a nonfatal state. | Publish metadata only for the inspected APK; test a real update offer and installation preserving app data with the same release signing identity. |
| Licensing | Existing UGN/Horizon notices, MSAL's notice and the resolved runtime dependency notices are bundled and viewable in the app. The audit covers 332 Cargo packages and 80 Maven artifacts with 199 full license/NOTICE texts and no unresolved entries. | Re-run the audit if the pinned dependency graph changes; inspect those exact notices in the final APK. |

The Surface Duo-specific unlicensed `display-mask` SDK stub is excluded from the
runtime graph. Its use in the pinned Microsoft SDK is feature-gated; ordinary
Android MSAL initialization still needs a device/emulator check. No alternative
client ID or Windows account/provider cache is embedded in the Android app.

## Build configuration and completed checks

The app ID is `com.ugnstudios.worlds`. Android `versionName` reads the same
`packaging/ugn-worlds-version.txt` as Windows: currently `0.1.0-preview.4`, mapped
to increasing Android `versionCode` 10004. The public build targets ARM64,
Android 8.0/API 26 or later, compile/target SDK 36 and 16-KiB native page
alignment. These are build settings, not a claim that every device is compatible.

The project pins Android Gradle Plugin 8.13.2, Gradle 8.13 with a distribution
SHA-256, build-tools 35.0.0 and NDK r28c (`28.2.13676358`). SDK/NDK, JDK 21,
Gradle and the Rust ARM64 target are installed in the development environment.
`tools/android/build_native.ps1` uses one build job, an isolated target folder,
the pinned lockfile and the NDK API-26 linker. The vendored `android-activity`
0.6.1 preserves its original licenses and records the single game-thread stack
reservation patch in `third_party/android-activity/UGN-PATCH.md`.

Completed validation in this checkout:

- Actual current Android launcher/MSAL Java compilation succeeded.
- All 13 host tests passed: seven service identity/ticket/error tests, three
  updater tests and three resource import/recovery tests. Service tests use
  controlled fixtures; they are not interactive Microsoft or server tests.
- The resolved dependency notice audit passed with no missing licenses. A
  simulated upstream-fetch failure left the complete notice assets unchanged,
  and all hash-named license files matched their exact SHA-256 bytes.
- APK inspection tooling is implemented for release signatures, certificate,
  app/version/permissions, private activities, native ABI/entries/dependencies,
  16-KiB alignment, licensed/private file exclusion and full notice coverage.
  It has not inspected a completed UGN APK yet.

Evidence stays in the ignored `.local/ugn-auth` build area, including
`android-shell-tests.json`, `android-license-report.json` and
`android-notice-fail-closed-test.json`. These records are excluded from public
source and do not establish device gameplay or release publication.

## Remaining release work

1. Finish the actual ARM64 native build, resolve confirmed compiler/linker
   errors, and package the real library in the release app.
2. Sign with the existing UGN release identity and run
   `tools/android/verify_apk.py` against the resulting APK and exact source
   revision. Do not publish an unsigned, placeholder or wrong-ABI package.
3. Run Android smoke tests for launcher/MSAL initialization, resource import,
   rendered title/world, lifecycle, input, save/load, audio and failure recovery.
   A real player's consent/ownership and multiplayer test remains interactive.
4. Verify a same-certificate upgrade preserves resources, saves and settings.
5. Publish the inspected APK, checksum, ABI/OS/version/source metadata and
   matching source archive to UGN-Launcher; then verify the live site download
   and update manifest. Publication and runtime checks are pending.

See [Android build and packaging instructions](../android/README.md) and
[Microsoft Android configuration and credential design](ugn-android-microsoft-auth.md)
for the exact public callback and signing-certificate identifiers. Private keys,
passwords, tokens and the player's licensed resource archive remain outside
Git, website downloads and public release payloads.
