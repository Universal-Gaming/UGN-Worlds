# UGN Worlds Android port status

Current runtime finding: the initial signed APK below is **withdrawn**. Actual
Android 16/16-KiB emulator tests passed launcher startup, real resource import,
picker cancellation, invalid-archive preservation, browser handoff/cancellation
and narrow-screen layout. Native startup then failed on `--distance: unknown
option`; process teardown caused a restart loop. The source fixes use the actual
`--render-distance` parser contract and normal NativeActivity teardown. The
parser oracle and all 13 Java tests pass, but rebuilt native libraries and real
gameplay retesting remain required. Nothing has been published for Android.

Status on 2026-12-15: the real ARM64 game library has compiled and linked, and
the signed Android APK passes package inspection. Java compilation, full Android
lint and all 13 host tests pass. **Android runtime verification remains pending**:
the emulator has not booted, the separate x86_64 QA build is compiling, and no
Android gameplay, interactive login, server join or physical Galaxy Z Fold7 test
has been observed. The website download has not been verified or published yet.

## Built artifact and source

| Property | Verified value |
| --- | --- |
| APK | `dist/android-preview4/UGN-Worlds-Android-arm64-v8a.apk` |
| Version / Android code | `0.1.0-preview.4` / `10004`, shared version file with Windows |
| Application / ABI | `com.ugnstudios.worlds` / `arm64-v8a` |
| Minimum / target SDK | API 26 (Android 8.0) / API 36 |
| APK bytes | `152387504` |
| APK SHA-256 | `4e3f78fbebd5ed86a792fa04f71410bf9f2e4f9355c55d90e8b85fd30774dc4d` |
| Signing-certificate SHA-256 | `fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2` |

Source is pushed to `Universal-Gaming/UGN-Worlds`, branch
`codex/ugn-worlds-android-20261215`, at
[`fa5041b618d53920ccd5e0931afbcb982d3e4678`](https://github.com/Universal-Gaming/UGN-Worlds/tree/fa5041b618d53920ccd5e0931afbcb982d3e4678).
Build provenance: native engine `16a8142fd8e678829f283665925bfcd78d6dd964`,
JNI `aad4504dd158f61087bf1c5726ced9409f7421c6`, app
`ea602a0b4b543eb59a2f8810cc7bdb40d9d907bf`, verifier
`fa5041b618d53920ccd5e0931afbcb982d3e4678`. The verifier-only checkpoint changed
no program files. Later documentation metadata may use a newer source revision;
the inspected artifact is identified by its exact SHA-256 above.

## Implemented behavior and completed checks

The app enters the existing Rust game and wgpu/winit renderer through
`android_main(AndroidApp)`. A branded Android launcher owns resources, accounts
and updates; its private `:game` process runs the native activity. Touch, menu,
keypad/gamepad, Back, surface/lifecycle and CPAL/AAudio integration are wired.
Actual device behavior remains untested. The custom touch-layout editor is not
enabled.

UGN profile sign-in uses MSAL Android 8.7.1, the UGN-owned public client ID,
personal accounts, browser/PKCE and Keystore-backed caching. A separate explicit
Xbox consent action requires genuine Xbox Live/XSTS, Minecraft Services
entitlement and profile verification before online readiness. Restore and launch
recheck ownership; a one-use encrypted ticket passes the verified session to JNI
only in memory. Profile sign-in alone grants no compatible server access.
Required external Minecraft Services approval and actual login remain unverified.

The preview retains the Minecraft-compatible 26.3 runtime. Its private resource
export/import tools validate pinned manifests, core SHA-256 values, paths and
archive bounds. The owner can export prepared resources, copy the ZIP privately
to Android **Downloads**, then select it through **Import game files**.
Resources, worlds and account files are excluded from public source and the APK.
See the [transfer steps](../android/README.md#transfer-the-players-game-resources-privately).
Physical transfer/import and game launch have not been tested.

Completed evidence:

- ARM64 ELF inspection: AArch64 shared library; four 16-KiB-aligned load
  segments; required activity/game/online-session/Back JNI exports; no writable
  executable segment or executable stack; Android system dependencies only.
- Signed APK inspection: exact release certificate, app/version/ABI, signatures,
  ZIP/native alignment, private game Activities, native handoff and licensed/
  private-file exclusion passed. `runtime_verified=false` remains recorded.
- Compiled manifest: only `INTERNET` and `ACCESS_NETWORK_STATE` permissions;
  backup/cleartext disabled. Linked compiled extraction rules exclude all nine
  storage domains from both cloud backup and device transfer, with no includes.
- Full Android lint: **0 errors, 11 reviewed warnings**. All **13 host tests**
  passed: seven identity/ticket/error, three updater and three resource/recovery
  tests. Controlled protocol fixtures do not establish a real service login.
- Source boundary tests and public-tree/range scans passed. The staged-source
  audit found no real credentials, private keys, compiled payloads or token logs.
- APK notices cover **332 Cargo packages and 80 Maven artifacts**, with **199**
  full license/NOTICE texts and no unresolved licenses. Original UGN/Horizon and
  MSAL notices remain bundled. A failed fetch preserves complete notice assets.

Build inputs are pinned: AGP 8.13.2, Gradle 8.13 with SHA-256, build-tools 35.0.0,
NDK r28c `28.2.13676358`, API-26 native linking, shared release version and locked
dependencies. The licensed `android-activity` stack-reservation patch is recorded
in `third_party/android-activity/UGN-PATCH.md`. The optional unlicensed Surface
Duo stub is excluded; MSAL initialization on ordinary Android still needs testing.

Ignored evidence includes `android-arm64-apk-verification-fa5041b618.json`,
`android-arm64-apk-backup-permissions-verification.json`,
`android-arm64-elf-verification.json`, `android-shell-tests.json` and license/
source-audit records under `.local/ugn-auth`. No private evidence is published.

## Still pending

1. Finish the x86_64 QA build, boot the emulator, and test launcher/MSAL startup,
   real resource import, title/world rendering, lifecycle, input, audio,
   save/reload and failure recovery. Test the physical Galaxy Z Fold7 separately.
2. Complete real personal-account consent, any required game-service approval,
   verified ownership and a connection to `play.universalgaming.us`.
3. Test a same-certificate update preserving resources, saves and settings.
4. Publish the inspected APK with matching checksum/version/source metadata and
   source archive to UGN-Launcher; verify the live download and update manifest.

See [build/sign/verify instructions](../android/README.md) and
[exact Entra callback and credential design](ugn-android-microsoft-auth.md).
Private signing material, passwords, tokens and licensed resource archives stay
outside Git and all public downloads.
