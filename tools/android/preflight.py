#!/usr/bin/env python3
"""Read-only Android build prerequisite checks; never produce a placeholder APK."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[2]
TARGET = "aarch64-linux-android"


def run(command: list[str]) -> tuple[int, str]:
    try:
        result = subprocess.run(
            command,
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=15,
            check=False,
        )
        return result.returncode, result.stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        return 1, ""


def directory_candidates(names: tuple[str, ...], defaults: list[Path]) -> list[Path]:
    paths = [Path(os.environ[name]) for name in names if os.environ.get(name)]
    return list(dict.fromkeys(paths + defaults))


def latest_child(parent: Path, prefix: str = "") -> Path | None:
    try:
        children = [p for p in parent.iterdir() if p.is_dir() and p.name.startswith(prefix)]
    except OSError:
        return None

    def key(path: Path) -> tuple[int, ...]:
        return tuple(int(number) for number in re.findall(r"\d+", path.name))

    return max(children, key=key, default=None)


def executable(parent: Path | None, name: str) -> Path | None:
    if parent is None:
        return None
    for suffix in (".exe", ".bat", "") if os.name == "nt" else ("",):
        path = parent / (name + suffix)
        if path.is_file():
            return path
    return None


def inspect(project: Path) -> dict:
    checks: list[dict] = []

    def record(name: str, passed: bool, detail: str, action: str = "") -> None:
        checks.append({"check": name, "passed": bool(passed), "detail": detail, "action": action})

    version_file = ROOT / "packaging" / "ugn-worlds-version.txt"
    try:
        version = version_file.read_text(encoding="utf-8").strip()
    except OSError:
        version = "unavailable"
    record(
        "shared_release_version",
        bool(re.fullmatch(r"\d+\.\d+\.\d+-preview\.\d+", version)),
        version,
        "Provide packaging/ugn-worlds-version.txt; Android versionName must read the same file as Windows.",
    )

    rustup = shutil.which("rustup")
    status, targets = run([rustup, "target", "list", "--installed"]) if rustup else (1, "")
    record(
        "rust_arm64_target",
        status == 0 and TARGET in targets.splitlines(),
        TARGET,
        "Run rustup target add aarch64-linux-android.",
    )
    for command in ("cargo", "java", "javac"):
        record(command, bool(shutil.which(command)), "Available on PATH" if shutil.which(command) else "Missing", "Install Rust and a supported JDK for the pinned Android build tools.")

    sdk_defaults = [Path.home() / "Android" / "Sdk", Path.home() / "Library" / "Android" / "sdk"]
    if os.environ.get("LOCALAPPDATA"):
        sdk_defaults.insert(0, Path(os.environ["LOCALAPPDATA"]) / "Android" / "Sdk")
    sdks = directory_candidates(("ANDROID_SDK_ROOT", "ANDROID_HOME"), sdk_defaults)
    sdk = next((p for p in sdks if p.is_dir()), None)
    record("android_sdk", sdk is not None, "Found" if sdk else "Missing", "Install Android command-line tools and set ANDROID_HOME to the SDK root.")

    platform = latest_child(sdk / "platforms", "android-") if sdk else None
    record("android_platform", bool(platform and (platform / "android.jar").is_file()), platform.name if platform else "Missing", "Install the Android SDK platform pinned by the eventual Android Gradle project.")
    build_tools = latest_child(sdk / "build-tools") if sdk else None
    for name in ("aapt2", "apksigner", "zipalign"):
        record(name, bool(executable(build_tools, name)), build_tools.name if build_tools else "Missing", "Install the Android SDK build-tools version pinned by the Android project.")
    adb = executable(sdk / "platform-tools", "adb") if sdk else None
    record("adb", bool(adb or shutil.which("adb")), "Found" if adb or shutil.which("adb") else "Missing", "Install SDK platform-tools, then connect an authorized device or start an emulator for runtime tests.")

    ndk_defaults = [latest_child(sdk / "ndk")] if sdk else []
    ndks = directory_candidates(("ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"), [p for p in ndk_defaults if p])
    ndk = next((p for p in ndks if (p / "source.properties").is_file() and (p / "toolchains" / "llvm" / "prebuilt").is_dir()), None)
    record("android_ndk", ndk is not None, "Found" if ndk else "Missing", "Install a supported pinned Android NDK and set ANDROID_NDK_HOME; Rust Android uses its Clang toolchain.")

    for name, relative, action in (
        ("gradle_settings", "settings.gradle.kts", "Create the Android project with a pinned Android Gradle plugin and wrapper."),
        ("app_build", "app/build.gradle.kts", "Wire the real ARM64 native game library, shared version and app-specific assets into the Android app."),
        ("android_manifest", "app/src/main/AndroidManifest.xml", "Provide the real activity, app identity and minimal permissions."),
        ("android_native_entry", "native/src/lib.rs", "Implement android_main(AndroidApp) and pass the app into the game's winit event-loop builder."),
    ):
        record(name, (project / relative).is_file(), f"android/{relative}", action)
    record("gradle_wrapper", (project / "gradlew").is_file() and (project / "gradle/wrapper/gradle-wrapper.properties").is_file(), "Pinned project wrapper", "Add a checked-in Gradle wrapper configuration; verify the distribution checksum.")

    cargo_manifest = project / "native/Cargo.toml"
    try:
        native = tomllib.loads(cargo_manifest.read_text(encoding="utf-8"))
        cdylib = "cdylib" in native.get("lib", {}).get("crate-type", [])
    except (OSError, tomllib.TOMLDecodeError):
        cdylib = False
    record("android_native_library", cdylib, "android/native/Cargo.toml", "Provide a cdylib crate linked to the existing UGN game/platform; a Windows EXE cannot run in an APK.")

    return {
        "schema": 1,
        "product": "UGN Worlds",
        "version": version,
        "target": TARGET,
        "passed": all(check["passed"] for check in checks),
        "checks": checks,
        "runtime_verified": False,
        "note": "Prerequisite checks only. Passing does not verify authentication, licensed resources, graphics, input, gameplay or multiplayer on Android.",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true", help="Print machine-readable prerequisite results.")
    parser.add_argument("--project", type=Path, default=ROOT / "android", help="Android project root; defaults to android/ in this repository.")
    args = parser.parse_args()
    report = inspect(args.project)
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(f"UGN Worlds {report['version']} Android build preflight")
        for check in report["checks"]:
            print(f"{'PASS' if check['passed'] else 'BLOCKED'} {check['check']}: {check['detail']}")
            if not check["passed"]:
                print(f"  {check['action']}")
        print(report["note"])
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
