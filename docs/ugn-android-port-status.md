# UGN Worlds Android port status

Status on 2026-12-15: Android port preparation has started. There is no tested UGN
Worlds APK to download. Windows Preview 4 and its installer remain Windows builds;
renaming or wrapping that installer would not make the game run on Android.

The existing game is a native Rust client using wgpu and winit. It reads resources
prepared from the player's licensed Minecraft: Java Edition 26.3 installation.
Its Java compatibility does not mean the Windows program is an Android Java app.
The resource exporter currently runs desktop Java tools; Android's application
runtime is not a substitute for that preparation pipeline.

## Work completed

- Audited the actual game, launcher, input, preparation and identity code.
- Installed the Rust `aarch64-linux-android` standard-library target on the
  development PC.
- Compiled the actual `horizon-guest-stack` library for Android ARM64 with the
  pinned workspace dependencies, offline. This passed with an existing
  Android-only unused-constant warning; it is a library check, not a game or APK.
- Started the actual `horizon-game` Android ARM64 check with normal dependency
  downloads, the pinned lockfile, an isolated target directory and one build job.
  Android activity/JNI/NDK bindings were fetched and real dependency compilation
  progressed to the workspace's `horizon-mod-api-gen` build. This check was
  bounded to four minutes and only its own Cargo/compiler processes were stopped
  after 239 seconds. No native-toolchain error was reached within that bound;
  the complete game check, APK linking and runtime tests remain unfinished.
- Added a read-only, executable Android build preflight. It uses the shared
  `packaging/ugn-worlds-version.txt` release version and returns a failure status
  with actionable missing prerequisites. It never creates a placeholder APK.

Run from the repository root with Python 3.11 or newer:

```powershell
python tools/android/preflight.py
python tools/android/preflight.py --json
```

The preflight reads only build-tool locations and project configuration. It does
not scan game/account folders, install tools, contact authentication services,
read credentials, modify worlds or change the desktop build.

Development evidence stays outside public payloads in the ignored
`.local/ugn-auth/android-preflight.json`, `android-game-check.log` and
`android-game-check-result.json`. The final record identifies the owned Cargo
process, elapsed time and partial compilation status; it does not report a
successful Android game or APK build.

## Confirmed gaps

| Area | Evidence in this checkout | Work needed |
| --- | --- | --- |
| Native app entry | `crates/horizon-game/src/main.rs` defines a desktop `fn main`; no Android `android_main` or shared-library app crate is present. | Add a real Android activity/native-library entry that calls the existing game/platform. |
| Event loop and lifecycle | `crates/horizon-client/Cargo.toml` enables winit's `android-native-activity` feature, but `resource_loader.rs:310`, `loading_screen.rs:39` and `no_resources.rs:45` construct `EventLoop::new()` without an `AndroidApp`. | Supply the activity to every game event-loop path; handle pause/resume, surface loss, Back, keyboard and process restoration. |
| Mobile input | Portable touch, keypad, gamepad selection and layout code exists in `crates/horizon-client-render/src/touch*`, `android_gamepad.rs` and `android_runtime.rs`. | Connect Android's real input events and device IDs, text input, safe insets and controller rumble; test them on a device. Pure state support alone is not a working Android runtime. |
| Launcher UI | The pinned `gpui-fast-platform 0.1.15` platform selector has Windows, macOS, iOS, Linux/FreeBSD and web branches, with no Android branch. | Provide a mobile UI/Android platform integration using the same UGN services and branding; compiling the desktop launcher unchanged is insufficient. |
| Secure identity | `launcher/src/microsoft_identity.rs:191` implements the production `NativeStore` only for Windows. Other platforms fail closed with secure storage unavailable. | Add Android-native browser callback and Keystore-backed persistence with a registered package/signing-certificate redirect. Preserve separate sign-out and expired-session handling. |
| Online game identity | The current authorized compatibility provider is an unchanged Windows executable. | Establish a supported Android-compatible ownership/session provider. UGN Microsoft sign-in alone still does not grant compatible server access. Do not reuse another app's client ID or bypass ownership checks. |
| Game resources | `crates/horizon-prepare/src/lib.rs` prepares pinned files through Java exporters. Existing Windows file detection uses filesystem roots. | Add a validated, permission-scoped Android resource import/preparation path and app-owned storage. Do not bundle licensed jars/prepared resources or copy account stores. |
| Toolchain | The PC has JDK 21 and the Rust ARM64 target. Android SDK, NDK, platform/build tools, Gradle wrapper/project and adb were absent at audit time. | Pin and install the Android build tools, then compile and link a native ARM64 library into a real Android app. |
| Distribution and tests | No Android manifest, Gradle project, signing identity, APK, emulator/device test run or update-install test exists. | Build, sign, inspect and test the actual app before enabling a website download. |

The native input code credits its upstream contributors. Preserve those notices,
the UGN branding and all project/third-party licensing during the port.

## Next executable port task

Create an Android app project in `android/` with a pinned Gradle wrapper and a
native `cdylib` crate in `android/native/`. Its `android_main(AndroidApp)` must
enter the existing UGN game, and the existing renderer's startup paths must build
their event loop with that same app. Use winit's re-exported activity API so its
`android-activity` version remains consistent. The first milestone is the actual
UGN title rendering and responding to touch, pause/resume and surface recreation
on an ARM64 device, with a validated resource import. A disconnected splash
screen or website wrapper does not satisfy this milestone.

The checked-in preflight describes these project paths and fails until their
build inputs exist. Once the native bridge and Android SDK/NDK are present, repeat
the genuine game cross-check in an isolated target directory:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'ugn-worlds-android-target'
cargo check -p horizon-game --bin horizon-client --target aarch64-linux-android --no-default-features --locked
```

That command checks code, not APK linking or runtime. An NDK Clang linker must be
configured for the later native shared-library build, and audio/controller
features must be added and exercised before claiming full compatibility.

After the native milestone, finish secure Android identity and separate game
ownership/session authentication, resource recovery/download, multiplayer joining
`play.universalgaming.us`, save/load, audio and controls. Verify interrupted
network operations and an upgrade preserving app data. Only then build the
release APK with the stable app signing identity and publish its version, ABI,
minimum OS, size, checksum and source commit alongside Windows metadata.

`versionName` must read `packaging/ugn-worlds-version.txt`, matching the Windows
release only when the Android build actually passes its release checks.
`versionCode` must increase monotonically. Keep private signing keys/passwords
and authentication tokens outside Git and public build payloads. Future Android
updates require the same application identity and compatible signing identity;
Windows Credential Manager data and executable files cannot be reused there.

## Platform references verified during this audit

- [Rust Android target requirements](https://doc.rust-lang.org/rustc/platform-support/android.html):
  cross-compilation uses the Android NDK and produces native ELF code.
- [Android NDK introduction](https://developer.android.com/ndk/guides):
  native libraries and activity integration are packaged into an Android app.
- [winit 0.30.13 Android implementation](https://github.com/rust-windowing/winit/blob/v0.30.13/src/platform/android.rs):
  the native app needs a `cdylib`, `android_main` and the matching `AndroidApp`
  passed into the event-loop builder.
- [Android Storage Access Framework](https://developer.android.com/training/data-storage/shared/documents-files):
  a system picker gives access to user-selected files/directories without
  unrestricted filesystem access.
- [Microsoft's Android identity overview](https://learn.microsoft.com/en-us/entra/msal/android/):
  Android registration uses the application's package and signing-certificate
  redirect, rather than reusing a desktop callback configuration.
- [Android Keystore](https://developer.android.com/privacy-and-security/keystore):
  protects keys used by app-specific encrypted credential storage.
- [Android app signing](https://developer.android.com/studio/publish/app-signing):
  installable and updated APKs require signing; retain the release signing
  identity for future player updates.
