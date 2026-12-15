# UGN Worlds Android

This app integrates the existing Rust UGN Worlds game with a branded Android
launcher. Read the [current port status](../docs/ugn-android-port-status.md) before
treating a build as tested. Native linking, signed APK inspection, Android runtime
testing and website publication are still pending for the first Android build.

The release app ID is `com.ugnstudios.worlds`, ARM64 ABI `arm64-v8a`, minimum
Android API 26, target/compile API 36. Its version comes from
`packaging/ugn-worlds-version.txt`, shared with Windows. The current
`0.1.0-preview.4` maps to Android versionCode 10004; later updates must increase
versionCode and retain the signing identity.

## Build and test on Windows

Use JDK 21, Rust/rustup and Python 3.12 or later. The private resource exporter
also uses Python's Windows junction detection. Set `ANDROID_SDK_ROOT` to your
installed SDK folder. Install the pinned components with the official SDK
manager; accept its terms interactively if required. Current command-line tools
use [Android CLI](https://developer.android.com/tools/agents/android-cli/commands/sdk):

```powershell
& "$env:ANDROID_SDK_ROOT\cmdline-tools\latest\bin\android.exe" --sdk="$env:ANDROID_SDK_ROOT" sdk install platforms/android-36 build-tools/35.0.0 ndk/28.2.13676358 platform-tools
rustup target add aarch64-linux-android
python tools/android/preflight.py
```

Older command-line tools instead use `sdkmanager.bat` with individually quoted
semicolon package IDs, for example `"platforms;android-36"`. The current
deprecated Windows shim can split these package IDs; use `android.exe` directly
with current tools.

Run all commands from the repository root. The checked-in bootstrap downloads
Gradle 8.13 and verifies its pinned SHA-256; the project pins AGP 8.13.2. Keep
generated output in ignored folders and allow enough disk space for the native
dependency build. The native script uses one job and 16-KiB load alignment:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/android/build_native.ps1 -Abi arm64-v8a -Profile fast -SdkRoot "$env:ANDROID_SDK_ROOT" -TargetDirectory .local/android-target
New-Item -ItemType Directory -Force android/app/src/main/jniLibs/arm64-v8a | Out-Null
Copy-Item -LiteralPath .local/android-target/aarch64-linux-android/fast/libugn_worlds.so -Destination android/app/src/main/jniLibs/arm64-v8a/libugn_worlds.so
.\android\gradlew.bat --no-daemon --max-workers=1 :app:testReleaseUnitTest :app:writeAndroidLicenseInputs
python tools/android/collect_notices.py --maven-input .local/ugn-auth/android-maven-license-inputs.json
.\android\gradlew.bat --no-daemon --max-workers=1 :app:assembleRelease
```

`fast` is the bounded development/preview native profile. Use `-Profile release`
and copy the library from the corresponding `release` directory when building
with the optimized release profile. A successful Java test run does not complete
the native build. Packaging refuses a missing or wrong-ABI game library.
`UGN_ANDROID_BUILD_ROOT`, if set, relocates Gradle's generated build directories;
the following examples assume the default `android/app/build` location.

## Sign and inspect the APK

Supply private access to the existing UGN release identity through your signing
process. No keystore, signing password or private key is in this repository.
For a privately managed keystore, `UGN_ANDROID_KEYSTORE` and
`UGN_ANDROID_KEY_ALIAS` below identify that existing key; let the signer prompt
for its password instead of placing passwords in commands or source:

```powershell
New-Item -ItemType Directory -Force .local/android-release | Out-Null
& "$env:ANDROID_SDK_ROOT\build-tools\35.0.0\zipalign.exe" -P 16 -f 4 android/app/build/outputs/apk/release/app-release-unsigned.apk .local/android-release/aligned.apk
& "$env:ANDROID_SDK_ROOT\build-tools\35.0.0\apksigner.bat" sign --ks "$env:UGN_ANDROID_KEYSTORE" --ks-key-alias "$env:UGN_ANDROID_KEY_ALIAS" --out .local/android-release/UGN-Worlds-Android-arm64-v8a.apk .local/android-release/aligned.apk
$TaskAndroidRevision = git rev-parse HEAD
python tools/android/verify_apk.py --apk .local/android-release/UGN-Worlds-Android-arm64-v8a.apk --sdk-root "$env:ANDROID_SDK_ROOT" --source-revision $TaskAndroidRevision --out .local/android-release/verification.json
```

Commit the reviewed source before recording that exact source revision. Keep
verification evidence rather than overwriting an earlier result. The verifier
requires the release certificate SHA-256
`fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2`.
It checks signatures, version/app identity, minimal permissions, private game
Activities, actual native entry/JNI symbols, ABI/dependencies, 16-KiB alignment,
private/licensed-file exclusion and complete dependency notices. This is package
inspection; device gameplay and authentication tests remain separate.

See [Microsoft configuration](../docs/ugn-android-microsoft-auth.md) for the exact
Entra Android package/signature callback:
`msauth://com.ugnstudios.worlds/6pYyWbbK7ie3JweGLhOeU73d6yw%3D`.
Use UGN's own public client ID; no client secret is needed. Profile sign-in and
the separate Xbox/game-ownership flow have different purposes. Only a freshly
verified game-service session enables online play. Required external service
approval and real consent/server tests cannot be established by a build.

## Transfer the player's game resources privately

Prepare the compatible 26.3 resources with the existing desktop preparation
pipeline, then export only that prepared resource directory. The following
placeholders refer to the owner's private files, outside public downloads:

```powershell
python tools/android/export_resources.py --source "$env:UGN_PREPARED_RESOURCES" --out "$env:UGN_PRIVATE_RESOURCE_ZIP"
```

Copy that ZIP to the Android device and choose **Import game resources** in the
app's system file picker. The app validates the pinned manifests, core checksums
and archive bounds before replacing its resource folder; saves and account
storage are separate. Do not upload the ZIP, licensed jars/prepared assets,
worlds or account files to GitHub, UGN-Launcher or a public release. The public
APK contains the native game and launcher, not the player's licensed resources.

Before publication, test actual import, title/world rendering, save/reload,
touch/text/controller input, audio, lifecycle, real account ownership/server
join and a same-certificate update that preserves app data. Publish only the
inspected APK and its matching checksum/version/source metadata. The app's
update checker opens the offered download only after the player's explicit
action; it requests no self-install or unrestricted storage permission.
