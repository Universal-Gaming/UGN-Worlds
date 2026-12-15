#!/usr/bin/env python3
"""Inspect the real signed UGN Android package; does not claim device compatibility."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import struct
import subprocess
from zipfile import ZIP_STORED, ZipFile

ROOT = Path(__file__).resolve().parents[2]
APP_ID = "com.ugnstudios.worlds"
CERTIFICATE_SHA256 = "fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2"
LIBRARY = "libugn_worlds.so"
SYSTEM_LIBRARIES = {"libc.so", "libdl.so", "libm.so", "liblog.so", "libandroid.so",
                    "libvulkan.so", "libaaudio.so", "libOpenSLES.so", "libEGL.so",
                    "libGLESv2.so", "libGLESv3.so", "libz.so", "libmediandk.so",
                    "libnativewindow.so", "libjnigraphics.so"}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def run(arguments: list[str]) -> str:
    completed = subprocess.run(arguments, capture_output=True, text=True, timeout=180,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    require(completed.returncode == 0, f"Android inspection tool failed: {Path(arguments[0]).name}")
    return completed.stdout


def elf(data: bytes, machine: int) -> dict:
    require(len(data) >= 64 and data[:7] == b"\x7fELF\x02\x01\x01", "Native library is not ELF64 little-endian")
    require(struct.unpack_from("<HH", data, 16) == (3, machine), "Native library ABI or shared-library type differs")
    phoff = struct.unpack_from("<Q", data, 32)[0]
    phsize, count = struct.unpack_from("<HH", data, 54)
    require(phsize >= 56 and 0 < count <= 1024 and phoff + phsize * count <= len(data), "Invalid ELF program table")
    segments = [struct.unpack_from("<IIQQQQQQ", data, phoff + i * phsize) for i in range(count)]
    loads = [part for part in segments if part[0] == 1]
    require(loads, "Native library has no load segments")
    for _, flags, offset, address, _, size, _, alignment in loads:
        require(offset + size <= len(data) and alignment >= 16384
                and offset % 16384 == address % 16384, "Native library does not support 16 KiB pages")
        require(flags & 3 != 3, "Native library has a writable executable load segment")
    require(not any(part[0] == 0x6474E551 and part[1] & 1 for part in segments), "Executable stack refused")
    dependencies = []
    dynamic = next((part for part in segments if part[0] == 2), None)
    if dynamic:
        require(dynamic[2] + dynamic[5] <= len(data), "Invalid ELF dynamic section")
        entries = [struct.unpack_from("<qQ", data, position)
                   for position in range(dynamic[2], dynamic[2] + dynamic[5] - 15, 16)]
        address = next((value for tag, value in entries if tag == 5), None)
        string_size = next((value for tag, value in entries if tag == 10), None)
        require(address is not None and string_size and string_size <= len(data), "Invalid ELF string table")
        segment = next((part for part in loads if part[3] <= address < part[3] + part[5]), None)
        require(segment is not None, "Unmapped ELF string table")
        start = segment[2] + address - segment[3]
        require(start + string_size <= len(data), "ELF string table exceeds file")
        strings = data[start:start + string_size]
        for tag, value in entries:
            if tag == 1:
                require(value < len(strings), "Invalid ELF dependency string")
                end = strings.find(b"\0", value)
                require(end >= value, "Unterminated ELF dependency")
                dependencies.append(strings[value:end].decode("ascii"))
    shoff = struct.unpack_from("<Q", data, 40)[0]
    shsize, shcount = struct.unpack_from("<HH", data, 58)
    require(shsize >= 64 and 0 < shcount <= 65535 and shoff + shsize * shcount <= len(data),
            "Invalid ELF section table")
    sections = [struct.unpack_from("<IIQQQQIIQQ", data, shoff + i * shsize) for i in range(shcount)]
    exported = set()
    for section in sections:
        if section[1] != 11:
            continue
        require(section[6] < len(sections) and section[9] >= 24
                and section[4] + section[5] <= len(data), "Invalid dynamic symbols")
        strings = sections[section[6]]
        require(strings[4] + strings[5] <= len(data), "Invalid dynamic symbol names")
        names = data[strings[4]:strings[4] + strings[5]]
        for offset in range(section[4], section[4] + section[5] - 23, section[9]):
            name, info, visibility, index, _, _ = struct.unpack_from("<IBBHQQ", data, offset)
            if index and info >> 4 in (1, 2) and visibility & 3 in (0, 3):
                require(name < len(names), "Invalid exported symbol name")
                end = names.find(b"\0", name)
                require(end >= name, "Unterminated exported symbol")
                exported.add(names[name:end].decode("ascii"))
    return {"machine": machine, "load_segments": len(loads), "page_alignment": 16384,
            "needed": dependencies, "activity_entry": "ANativeActivity_onCreate" in exported,
            "game_entry": "android_main" in exported,
            "online_session_entry": "Java_com_ugnstudios_worlds_GameActivity_nativeSetOnlineSession" in exported}


def manifest_elements(tree: str) -> list[dict]:
    elements = []
    current = None
    for line in tree.splitlines():
        element = re.match(r"\s*E: ([^\s(]+)", line)
        if element:
            current = {"element": element.group(1), "attributes": {}}
            elements.append(current)
            continue
        attribute = re.match(r"\s*A: (?:android:|http://schemas\.android\.com/apk/res/android:)([\w]+)(?:\([^)]*\))?=(.*)", line)
        if attribute and current is not None:
            raw = attribute.group(2).strip()
            quoted = re.match(r'"([^"]*)"', raw)
            current["attributes"][attribute.group(1)] = quoted.group(1) if quoted else raw
    return elements


def false_attribute(attributes: dict, key: str) -> bool:
    return attributes.get(key) in {"false", "(type 0x12)0x0"}


def verify(apk: Path, sdk: Path, abi: str, source_revision: str) -> dict:
    version = (ROOT / "packaging/ugn-worlds-version.txt").read_text(encoding="utf8").strip()
    require(re.fullmatch(r"[a-f0-9]{40}", source_revision), "An exact source revision is required")
    require(apk.is_file() and 0 < apk.stat().st_size <= 512 * 1024 * 1024, "Missing or oversized APK")
    tool = lambda name: str(sdk / "build-tools/35.0.0" / (name + (".exe" if os.name == "nt" else "")))
    java = shutil.which("java")
    require(java is not None, "A Java runtime is required for signature verification")
    signature = run([java, "-Xmx512m", "-jar", str(sdk / "build-tools/35.0.0/lib/apksigner.jar"),
                     "verify", "--verbose", "--print-certs", str(apk)])
    certificates = re.findall(r"certificate SHA-256 digest:\s*([a-fA-F0-9:]+)", signature)
    require(len(certificates) == 1 and certificates[0].replace(":", "").lower() == CERTIFICATE_SHA256,
            "APK was not signed with the UGN release identity")
    require("Android Debug" not in signature, "Debug signing identity refused")
    require(re.search(r"Verified using v[23].*:\s*true", signature), "APK needs a verified v2 or v3 signature")
    run([tool("zipalign"), "-c", "-P", "16", "-v", "4", str(apk)])
    badging = run([tool("aapt2"), "dump", "badging", str(apk)])
    package = re.search(r"package: name='([^']+)' versionCode='([^']+)' versionName='([^']+)'", badging)
    require(package and package.group(1) == APP_ID and package.group(3) == version, "APK identity/version differs from Windows release")
    require(package.group(2).isdigit() and int(package.group(2)) > 0, "Invalid version code")
    require("application-debuggable" not in badging, "Debuggable APK refused")
    require(re.search(r"^(?:minSdkVersion|sdkVersion):'26'[ \t]*$", badging, re.MULTILINE), "Unexpected minimum Android SDK")
    require(re.search(r"^targetSdkVersion:'36'[ \t]*$", badging, re.MULTILINE), "Unexpected target Android SDK")
    permissions = set(re.findall(r"uses-permission(?:-sdk-\d+)?: name='([^']+)'", badging))
    require(permissions <= {"android.permission.INTERNET", "android.permission.ACCESS_NETWORK_STATE"}, "Unexpected Android permission")
    tree = run([tool("aapt2"), "dump", "xmltree", str(apk), "--file", "AndroidManifest.xml"])
    elements = manifest_elements(tree)
    application = next((part["attributes"] for part in elements if part["element"] == "application"), {})
    require(false_attribute(application, "allowBackup") and false_attribute(application, "usesCleartextTraffic"),
            "Backup and cleartext networking must be disabled")
    game = next((part["attributes"] for part in elements if part["element"] == "activity"
                 and part["attributes"].get("name", "").endswith(".GameActivity")), {})
    require(false_attribute(game, "exported") and game.get("process") == ":game", "Native game activity must remain private")
    online = next((part["attributes"] for part in elements if part["element"] == "activity"
                   and part["attributes"].get("name", "").endswith(".OnlineGameLaunchActivity")), {})
    require(false_attribute(online, "exported") and online.get("process") == ":game", "Online session launch activity must remain private")
    libraries = {}
    with ZipFile(apk) as archive:
        entries = archive.infolist()
        names = [entry.filename for entry in entries]
        require(len(names) == len(set(names)), "Duplicate APK paths refused")
        require(sum(entry.file_size for entry in entries) <= 2 * 1024 * 1024 * 1024, "APK contents exceed bound")
        for entry in entries:
            name = entry.filename
            path = PurePosixPath(name.rstrip("/"))
            require(name and "\\" not in name and ":" not in name and not path.is_absolute()
                    and ".." not in path.parts and path.as_posix() == name.rstrip("/"), "Unsafe APK path")
            lower = name.lower()
            require(not any(part in {"accounts.json", "secrets.json", "ugn-online-provider.json", "saves", "worlds", ".git", ".local"}
                            for part in (part.lower() for part in path.parts)), "Account/world/private state in APK")
            require(path.suffix.lower() not in {".jks", ".keystore", ".p12", ".pfx", ".pk8", ".jar", ".exe", ".dll"}, "Private key or non-Android runtime in APK")
            require(not lower.startswith("assets/minecraft/") and ".mcassetsroot" not in lower, "Licensed game resources must be imported privately")
            if name.startswith("lib/") and name.endswith(".so"):
                require(len(path.parts) == 3 and path.parts[1] == abi and entry.compress_type == ZIP_STORED,
                        "Unexpected ABI or compressed native library")
                data = archive.read(entry)
                libraries[path.name] = elf(data, 183 if abi == "arm64-v8a" else 62)
                if path.name == LIBRARY:
                    require(libraries[path.name]["activity_entry"] and libraries[path.name]["game_entry"],
                            "Actual Android native game entry points are missing")
                    require(libraries[path.name]["online_session_entry"], "Verified online-session JNI handoff is missing")
        require(LIBRARY in libraries, "The actual UGN native game library is missing")
        for native in libraries.values():
            require(all(name in SYSTEM_LIBRARIES or name in libraries for name in native["needed"]),
                    "Unpackaged native runtime dependency")
        require("assets/MSAL-NOTICE.txt" in names and "assets/LICENSES.txt" in names,
                "Preserved UGN/Horizon and Microsoft SDK licensing notices missing")
        notice_manifest = "assets/third-party-notices/manifest.json"
        require(notice_manifest in names and archive.getinfo(notice_manifest).file_size <= 2 * 1024 * 1024,
                "Resolved Android dependency license manifest missing or oversized")
        notices = json.loads(archive.read(notice_manifest))
        require(notices.get("schema") == 1 and notices.get("version") == version and notices.get("missing") == [],
                "Incomplete or stale dependency license manifest")
        require(notices.get("cargo_lock_sha256") == hashlib.sha256((ROOT / "Cargo.lock").read_bytes()).hexdigest(),
                "Dependency notices do not cover the current pinned Cargo graph")
        referenced_texts = set()
        for ecosystem in ("cargo", "maven"):
            items = notices.get(ecosystem)
            require(isinstance(items, list) and items, "Resolved dependency license coverage missing")
            for item in items:
                texts = item.get("notice_files")
                require(isinstance(texts, list) and (texts or item.get("notice_reference")),
                        "Resolved dependency has no license text or preserved root notice")
                for name in texts:
                    require(isinstance(name, str) and re.fullmatch(r"LICENSE-[a-f0-9]{64}\.txt", name), "Unsafe dependency notice name")
                    path = "assets/third-party-notices/" + name
                    require(path in names and archive.getinfo(path).file_size <= 2 * 1024 * 1024, "Dependency license text missing or oversized")
                    data = archive.read(path)
                    require(hashlib.sha256(data).hexdigest() == name[8:-4], "Dependency license text checksum differs")
                    data.decode("utf8")
                    referenced_texts.add(name)
        require("classes.dex" in names and "AndroidManifest.xml" in names, "Android application code is missing")
    with apk.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"passed": True, "platform": "android-" + abi, "version": version,
            "version_code": int(package.group(2)), "application_id": APP_ID,
            "certificate_sha256": CERTIFICATE_SHA256, "sha256": digest, "bytes": apk.stat().st_size,
            "source_revision": source_revision, "libraries": libraries,
            "license_coverage": {"cargo_packages": len(notices["cargo"]), "maven_artifacts": len(notices["maven"]),
                                 "unique_license_texts": len(referenced_texts), "missing": []},
            "runtime_verified": False, "note": "Package verification only; device gameplay/authentication tests are separate."}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--sdk-root", type=Path, required=True)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--abi", choices=["arm64-v8a", "x86_64"], default="arm64-v8a")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = verify(args.apk.resolve(), args.sdk_root.resolve(), args.abi, args.source_revision)
    if args.out:
        require(not args.out.exists(), "Preserve existing verification evidence")
        args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
    print(json.dumps(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
