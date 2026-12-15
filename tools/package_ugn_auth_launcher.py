#!/usr/bin/env python3
"""Package only the verified Windows launcher and public notices, never user state."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile

from check_imports import pe_imports, windows_allowed
from check_pe_arch import pe_machine

ROOT = Path(__file__).resolve().parent.parent
NAME = "UGN-Worlds-Launcher-Microsoft-Auth-Windows-x64"
LOCAL_PREVIEW_NAME = "UGN-Worlds-Local-Preview-Windows-x64"
ONLINE_PREVIEW_NAME = "UGN-Worlds-Online-Preview-Windows-x64"
SUPPLEMENTS = ROOT / "packaging/ugn-auth-licenses"
NOTICE_PREFIXES = ("license", "licence", "copying", "copyright", "notice", "authors")
SOURCE_SUFFIXES = {".rs", ".py", ".js", ".toml", ".c", ".h", ".cpp", ".sh", ".json", ".yml", ".yaml"}


def physical(path):
    path = path.resolve()
    if os.name == "nt" and not str(path).startswith("\\\\?\\"):
        return Path("\\\\?\\" + str(path))
    return path


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def license_files(package):
    directory = physical(Path(package["manifest_path"]).parent)
    found = set()
    declared = package.get("license_file")
    if declared:
        candidate = physical(Path(declared) if Path(declared).is_absolute() else directory / declared)
        if not candidate.is_relative_to(directory):
            raise ValueError(f"License path escapes package: {package['name']}")
        if candidate.is_file():
            found.add(candidate)
    for parent in [directory, directory / "licenses", directory / "license", directory / "LICENSES"]:
        if parent.is_dir():
            for candidate in parent.iterdir():
                if candidate.is_file() and candidate.name.lower().startswith(NOTICE_PREFIXES):
                    if candidate.suffix.lower() not in SOURCE_SUFFIXES:
                        found.add(candidate)
    needs_supplement = not any(file.name.lower().startswith(("license", "licence", "copying")) for file in found)
    # Keep bundled subcomponent notices as well as the crate's own grant. A
    # nested component's license alone does not cover its containing crate.
    for candidate in directory.rglob("*"):
        if candidate.is_file() and candidate.name.lower().startswith(NOTICE_PREFIXES) and candidate.suffix.lower() not in SOURCE_SUFFIXES:
            found.add(candidate)
    if needs_supplement:
        found.add(directory / "Cargo.toml")
        for candidate in directory.glob("README*"):
            if candidate.is_file():
                found.add(candidate)
    return directory, sorted(found), needs_supplement


def supplemental_files(package, directory, provenance):
    key = f"{package['name']}@{package['version']}"
    entry = provenance["packages"].get(key)
    if entry is None:
        raise ValueError(f"Missing main license grant; add a reviewed pinned supplement: {key}")
    vcs = json.loads((directory / ".cargo_vcs_info.json").read_text(encoding="utf-8"))
    if vcs["git"]["sha1"] != entry["upstream_commit"] or package.get("license") != entry["license"]:
        raise ValueError(f"License supplement does not match locked package: {key}")
    files = []
    for item in entry["files"]:
        source = physical(SUPPLEMENTS / item["path"])
        if not source.is_relative_to(physical(SUPPLEMENTS)) or not source.is_file() or sha256(source) != item["sha256"]:
            raise ValueError(f"Invalid license supplement for {key}")
        files.append(source)
    if not files:
        raise ValueError(f"Empty license supplement for {key}")
    return files


def package(binary, metadata, output, local_preview=False, online_preview=False):
    binary, output = physical(binary), physical(output)
    package_name = ONLINE_PREVIEW_NAME if online_preview else LOCAL_PREVIEW_NAME if local_preview else NAME
    data = binary.read_bytes()
    if pe_machine(data) != 0x8664:
        raise ValueError("The launcher must be an actual Windows x64 executable")
    imports = pe_imports(data)
    missing = [name for name in imports if not windows_allowed(name)]
    if missing:
        raise ValueError("Unpackaged runtime dependencies: " + ", ".join(missing))
    stage = output / package_name
    if stage.exists():
        raise ValueError("Choose a fresh output folder; existing packages are never merged or overwritten")
    stage.mkdir(parents=True)
    shutil.copyfile(binary, stage / "UGN-Worlds-Launcher.exe")
    documents = ["LICENSE", "THIRD_PARTY_NOTICES.md", "docs/ugn-microsoft-auth.md"]
    if local_preview:
        documents.append("docs/ugn-local-preview.md")
    if online_preview:
        documents.extend(["docs/ugn-local-preview.md", "docs/ugn-online-preview.md", "docs/ugn-visual-assets.md"])
    for name in documents:
        target = stage / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, target)
    for source in (ROOT / "LICENSES").rglob("*"):
        if source.is_file():
            target = stage / "LICENSES" / source.relative_to(ROOT / "LICENSES")
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
    for source in (ROOT / "crates/horizon-theme/fonts").glob("OFL-*.txt"):
        shutil.copyfile(source, stage / "LICENSES" / source.name)
    for name in ["crates/horizon-theme/icons/pixel/LICENSE-pixelarticons.txt", "crates/horizon-theme/icons/glass/LICENSE-hugeicons.txt", "crates/horizon-mod-package/HORIZON_MIXINS_LICENSE"]:
        shutil.copyfile(ROOT / name, stage / "LICENSES" / Path(name).name)
    provenance_path = SUPPLEMENTS / "provenance.json"
    provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    if provenance.get("schema") != 1:
        raise ValueError("Unsupported license supplement manifest")
    shutil.copyfile(provenance_path, stage / "LICENSE-SUPPLEMENT-PROVENANCE.json")
    packages = json.loads(metadata.read_text(encoding="utf-8-sig"))["packages"]
    notices = []
    for item in sorted(packages, key=lambda item: (item["name"], item["version"])):
        if not item.get("source"):
            continue  # Original workspace code is covered by the retained root notices.
        directory, files, needs_supplement = license_files(item)
        copied = []
        for source in files:
            if source.is_symlink() or not source.is_file():
                raise ValueError(f"Invalid license input for {item['name']}")
            relative = Path("DEPENDENCY-LICENSES") / f"{item['name']}-{item['version']}" / source.relative_to(directory)
            target = stage / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            copied.append(relative.as_posix())
        if needs_supplement:
            for source in supplemental_files(item, directory, provenance):
                relative = Path("DEPENDENCY-LICENSES") / f"{item['name']}-{item['version']}" / "UPSTREAM-LICENSES" / source.name
                target = stage / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, target)
                copied.append(relative.as_posix())
        notices.append({"name": item["name"], "version": item["version"], "license": item.get("license"), "files": copied})
    (stage / "DEPENDENCY-LICENSES.json").write_text(json.dumps(notices, indent=2) + "\n", encoding="utf-8")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    dirty = bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT))
    (stage / "SOURCE-REVISION.txt").write_text(revision + (" (working tree changes)" if dirty else "") + "\n", encoding="utf-8")
    readme = (
        "UGN Worlds Launcher - Microsoft identity integration\nUGN Studios\n\n"
        "This ZIP updates the launcher only. It does not contain game files, prepared\n"
        "resources, worlds, credentials, or a new game-service entitlement backend.\n"
        "Place the executable beside your existing UGN Worlds Preview 1 installation,\n"
        "or use the existing UGN_WORLDS_ROOT setting to locate that installation.\n"
        "Existing verification, local-runtime selection and ownership restrictions remain.\n"
        "Automatic production downloads and signed updates remain unconfigured in this preview.\n\n"
        "Microsoft sign-in uses a public client ID with PKCE and Windows Credential Manager.\n"
        "Complete docs/ugn-microsoft-auth.md before testing a personal Microsoft account.\n"
        "No client secret belongs in this launcher. Microsoft identity does not grant game\n"
        "ownership or UGN service access. The legacy compatibility account flow is separate.\n\n"
        "This development executable is unsigned; Windows code signing requires the owner's\n"
        "signing configuration. Live user login/consent/MFA requires manual verification.\n"
        f"Exact source: https://github.com/Universal-Gaming/UGN-Worlds/tree/{revision}\n"
        "Retain LICENSE, LICENSES, THIRD_PARTY_NOTICES and DEPENDENCY-LICENSES when distributing.\n")
    if local_preview:
        readme = (
            "UGN Worlds - Local preview launcher\nUGN Studios\n\n"
            "Extract the ENTIRE UGN-Worlds-Local-Preview-Windows-x64 folder INSIDE your\n"
            "complete UGN Worlds Preview 1 installation. Keep its executable, documents\n"
            "and license notices together. Open UGN-Worlds-Launcher.exe in that child\n"
            "folder, go to Home, and press Play local preview for the bundled native\n"
            "UGN Worlds Preview 1. That explicit click enables local testing. Merely\n"
            "opening the launcher or signing in does not opt in.\n\n"
            "This ZIP contains the launcher only: no game files, prepared resources,\n"
            "worlds, credentials, or game-service entitlement backend. The complete\n"
            "installation must retain its native game, research-lock.json, valid\n"
            "SOURCE-REVISION.txt and already prepared resources. See\n"
            "docs/ugn-local-preview.md for setup and optional --local-preview use.\n"
            "UGN_WORLDS_ROOT can locate a complete installation kept elsewhere.\n\n"
            "Local preview is single-player only. It does not prepare or download\n"
            "game resources or assert account ownership. The core game blocks online\n"
            "joins, LAN hosting, dedicated-server and account/session features. Native\n"
            "mods, hooks and wrappers still run with your rights and are not sandboxed.\n"
            "Normal compatibility-account and ownership checks remain separate.\n\n"
            "Microsoft sign-in uses a public client ID with PKCE and Windows Credential\n"
            "Manager. It does not grant game ownership or UGN service access. Read\n"
            "docs/ugn-microsoft-auth.md for its configuration and acceptance checks.\n"
            "Automatic production downloads and signed updates remain unconfigured.\n"
            "This development executable is unsigned; Windows signing needs the owner's\n"
            "configuration. No machine-specific shortcut is supplied in this ZIP.\n\n"
            f"Exact source: https://github.com/Universal-Gaming/UGN-Worlds/tree/{revision}\n"
            "Retain LICENSE, LICENSES, THIRD_PARTY_NOTICES and DEPENDENCY-LICENSES when distributing.\n")
    if online_preview:
        readme = (
            "UGN Worlds - Online preview launcher\nUGN Studios\n\n"
            "Keep this entire folder inside your complete UGN Worlds Preview installation.\n"
            "Open UGN-Worlds-Launcher.exe, then use Join UGN server on Home or Multiplayer.\n"
            "Online play uses the user-approved unchanged official compatibility provider,\n"
            "its legitimate account/ownership checks and a pinned imported UGN game build.\n"
            "Manage online account opens that provider with its separate isolated profile.\n"
            "Microsoft identity in UGN does not grant game ownership or server access.\n\n"
            "This ZIP contains the launcher and public license notices only. It does not\n"
            "contain the game, private provider configuration, licensed prepared resources,\n"
            "worlds, accounts or credentials. Read docs/ugn-online-preview.md to configure\n"
            "the verified provider and exact UGN game import on another computer.\n"
            "Play local preview remains an explicit single-player test action.\n\n"
            "This executable is an unsigned development build. Production downloads and\n"
            "signed automatic updates remain unconfigured. Keep all supplied notices.\n\n"
            f"Exact source: https://github.com/Universal-Gaming/UGN-Worlds/tree/{revision}\n")
    (stage / "README.txt").write_text(readme, encoding="utf-8")
    inventory = {path.relative_to(stage).as_posix(): sha256(path) for path in sorted(stage.rglob("*")) if path.is_file()}
    (stage / "SHA256SUMS.txt").write_text("".join(f"{digest}  {name}\n" for name, digest in inventory.items()), encoding="utf-8")
    archive = output / f"{package_name}.zip"
    with ZipFile(archive, "x", ZIP_DEFLATED, compresslevel=6) as target:
        for path in sorted(stage.rglob("*")):
            if path.is_file():
                target.write(path, f"{package_name}/{path.relative_to(stage).as_posix()}")
    with ZipFile(archive) as check:
        if check.testzip() is not None:
            raise ValueError("ZIP integrity validation failed")
        for name, digest in inventory.items():
            if hashlib.sha256(check.read(f"{package_name}/{name}")).hexdigest() != digest:
                raise ValueError(f"Packaged file checksum mismatch: {name}")
    result = {"archive": str(archive), "sha256": sha256(archive), "executable_sha256": sha256(stage / "UGN-Worlds-Launcher.exe"), "file_count": len(inventory) + 1, "dependency_notices": len(notices), "windows_system_imports": imports, "source_revision": revision, "working_tree_changes": dirty}
    (output / "launcher-package-report.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--metadata", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--local-preview", action="store_true", help="package the explicit local-preview launcher with its setup guide")
    mode.add_argument("--online-preview", action="store_true", help="package the explicit approved-provider integration with its setup guide")
    args = parser.parse_args()
    package(args.binary, args.metadata, args.out, local_preview=args.local_preview, online_preview=args.online_preview)
