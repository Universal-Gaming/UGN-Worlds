#!/usr/bin/env python3
"""Stage a public Windows preview using an explicit allowlist, never local game data."""
import argparse
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from check_imports import pe_imports, windows_allowed
from check_pe_arch import pe_machine

ROOT = Path(__file__).resolve().parent.parent
NAME = "UGN-Worlds-0.1.0-Preview-1-Windows-x64"
PARITY = Path("mods/horizon/src/test/java/dev/horizonlab/parity")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game-build", type=Path, default=ROOT / "target/fast")
    parser.add_argument("--launcher-build", type=Path, default=ROOT / "launcher/target/release")
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--vc-redist", type=Path, help="Microsoft-signed x64 VC runtime installer for local builds using the dynamic CRT")
    args = parser.parse_args()
    # Refuse to merge into an old staging directory: no stale personal data can enter a release.
    stage = args.out.resolve() / NAME
    if stage.exists():
        raise SystemExit(f"Staging folder already exists; choose a fresh --out: {stage}")
    inputs = {
        "horizon-client.exe": args.game_build / "horizon-client.exe",
        "UGN-Worlds.exe": args.game_build / "horizon-client.exe",
        "horizon-prepare.exe": args.game_build / "horizon-prepare.exe",
        "horizon-server.exe": args.game_build / "horizon-server.exe",
        "horizon-ctl.exe": args.game_build / "horizon-ctl.exe",
        "UGN-Worlds-Launcher.exe": args.launcher_build / "horizon-launcher.exe",
    }
    for name in ["dxcompiler.dll", "DXC-LICENSE-MS.txt", "DXC-LICENSE-LLVM.txt", "DXC-NOTICE.txt"]:
        inputs[name] = args.game_build / name
    for relative in ["LICENSE", "THIRD_PARTY_NOTICES.md", "research-lock.json", "README.md",
                     "docs/ugn-preview-release-notes.md", "docs/ugn-preview-verification.md", "docs/forking.md"]:
        inputs[relative] = ROOT / relative
    for folder, pattern in [(Path("LICENSES"), "*"), (PARITY, "*.java"),
                            (Path("crates/horizon-prepare"), "*.rs")]:
        for path in (ROOT / folder).rglob(pattern):
            if path.is_file():
                inputs[path.relative_to(ROOT).as_posix()] = path
    for relative in ["crates/horizon-prepare/Cargo.toml", "packaging/icons/ugn-worlds.ico"]:
        inputs[relative] = ROOT / relative
    for path in (ROOT / "crates/horizon-theme/fonts").glob("OFL-*.txt"):
        inputs[f"LICENSES/{path.name}"] = path
    for name, source in inputs.items():
        if not source.is_file():
            raise SystemExit(f"Required package input missing: {source}")
        if source.is_symlink():
            raise SystemExit(f"Symlink package input refused: {source}")
    runtime_required = False
    for name, source in inputs.items():
        if source.suffix.lower() not in {".exe", ".dll"}:
            continue
        binary = source.read_bytes()
        if pe_machine(binary) != 0x8664:
            raise SystemExit(f"Expected a Windows x64 binary: {name}")
        for dependency in pe_imports(binary):
            if windows_allowed(dependency):
                continue
            if dependency.lower() in {"vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"}:
                runtime_required = True
            else:
                raise SystemExit(f"Unpackaged Windows dependency: {name} imports {dependency}")
    if runtime_required:
        if args.vc_redist is None or not args.vc_redist.is_file() or os.name != "nt":
            raise SystemExit("These local binaries require the Microsoft VC runtime. Supply --vc-redist with its signed x64 installer, or rebuild with RUSTFLAGS=-C target-feature=+crt-static.")
        environment = dict(os.environ, UGN_VC_REDIST=str(args.vc_redist.resolve()))
        signature = json.loads(subprocess.check_output([
            "powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            "$s=Get-AuthenticodeSignature -LiteralPath $env:UGN_VC_REDIST; @{status=$s.Status.ToString();subject=$s.SignerCertificate.Subject} | ConvertTo-Json -Compress",
        ], env=environment, text=True))
        if signature["status"] != "Valid" or "CN=Microsoft Corporation," not in signature["subject"]:
            raise SystemExit("VC runtime installer does not have a valid Microsoft signature")
        inputs["prerequisites/VC_redist.x64.exe"] = args.vc_redist
    stage.mkdir(parents=True)
    for name, source in inputs.items():
        destination = stage / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    dirty = bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT))
    (stage / "SOURCE-REVISION.txt").write_text(revision + (" (working tree changes)" if dirty else "") + "\n")
    runtime_note = (
        "This local build requires Microsoft's Visual C++ x64 runtime. If it is missing, run\n"
        "prerequisites/VC_redist.x64.exe (the included Microsoft-signed prerequisite installer).\n"
        if runtime_required else "The Microsoft C/C++ runtime is linked statically in these executables.\n"
    )
    (stage / "README.txt").write_text(
        "UGN Worlds - Preview 1, v0.1.0\nDeveloped by UGN Studios\n\n"
        "Open UGN-Worlds-Launcher.exe. Microsoft sign-in and Minecraft Java ownership are required.\n"
        "This fork needs its own Minecraft-approved Azure public client ID configured as\n"
        "HORIZON_MSA_CLIENT_ID at build time or in the environment. Never supply a password or token.\n"
        "The launcher uses the client compiled in this package, never an upstream download.\n"
        "Minecraft 26.3 files are prepared locally from your licensed installation.\n"
        "JDK 25 is needed to compile the included original resource exporters.\n"
        f"{runtime_note}"
        "Minecraft files, Java, worlds and account information are not included in this archive.\n"
        "See docs/ugn-preview-release-notes.md for actual verification and remaining limitations.\n"
        "Source: https://github.com/Universal-Gaming/UGN-Worlds/tree/development/preview-1\n"
        "Upstream: Horizon contributors, LGPL-3.0-or-later; see LICENSE, LICENSES and THIRD_PARTY_NOTICES.md.\n"
        "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.\n",
        encoding="utf-8")
    manifest = {p.relative_to(stage).as_posix(): sha256(p) for p in sorted(stage.rglob("*")) if p.is_file()}
    (stage / "SHA256SUMS.txt").write_text("".join(f"{value}  {key}\n" for key, value in manifest.items()))
    archive = args.out.resolve() / (NAME + ".zip")
    with ZipFile(archive, "w", ZIP_DEFLATED, compresslevel=6) as package:
        for path in sorted(stage.rglob("*")):
            if path.is_file():
                package.write(path, f"{NAME}/{path.relative_to(stage).as_posix()}")
    # Verify bytes after archive creation, and expose the inventory to CI/review.
    with ZipFile(archive) as package:
        if package.testzip() is not None:
            raise SystemExit("Package ZIP integrity check failed")
        for name in package.namelist():
            relative = name.split("/", 1)[1]
            if relative != "SHA256SUMS.txt" and relative not in manifest:
                raise SystemExit(f"Unexpected package entry: {name}")
    (args.out / (archive.name + ".sha256")).write_text(f"{sha256(archive)}  {archive.name}\n")
    (args.out / "package-inventory.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(archive)


if __name__ == "__main__":
    main()
