#!/usr/bin/env python3
"""Build a public Windows SFX from explicit public inventories, never private data."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path, PurePosixPath
import shutil
import struct
import subprocess
from datetime import datetime
from zipfile import ZIP_DEFLATED, ZipFile

from check_imports import pe_imports, windows_allowed
from check_pe_arch import pe_machine
from package_ugn_complete_private import physical, digest, inventory, copy_verified, GAME_HASH, PROVIDER_HASH

ROOT = Path(__file__).resolve().parents[1]
MAGIC = b'UGN-WORLDS-SETUP-V1\0'
FILENAME = 'UGN-Worlds-Setup-Windows-x64.exe'
PARITY = 'mods/horizon/src/test/java/dev/horizonlab/parity'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def exporter_key(root):
    h = hashlib.sha256(b'exporters-v1 --release -proc:none -encoding UTF-8')
    h.update(physical(root / 'crates/horizon-prepare/src/exporters.rs').read_bytes().replace(b'\r', b''))
    files = sorted(physical(root / PARITY).rglob('*.java'), key=lambda p: p.as_posix())
    for path in files + [physical(root / 'research-lock.json')]:
        data = path.read_bytes().replace(b'\r', b'')
        h.update((path.relative_to(physical(root)).as_posix() + '\0' + str(len(data)) + '\0').encode())
        h.update(data)
    return h.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--launcher', type=Path, required=True)
    parser.add_argument('--public-launcher-root', type=Path, required=True)
    parser.add_argument('--runtime-root', type=Path, required=True)
    parser.add_argument('--runtime-manifest', type=Path, required=True)
    parser.add_argument('--exporters', type=Path, required=True)
    parser.add_argument('--source-revision', required=True)
    parser.add_argument('--release-tag', help='Official UGN-Launcher release tag; defaults to ugn-worlds-vVERSION')
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    version = physical(ROOT / 'packaging/ugn-worlds-version.txt').read_text(encoding='utf-8').strip()
    require(re.fullmatch(r'\d+\.\d+\.\d+(?:-preview\.\d+)?', version), 'Invalid shared UGN release version')
    release_tag = args.release_tag or 'ugn-worlds-v' + version
    dated_tag = 'ugn-worlds-preview-' + version.split('-preview.')[-1] + '-'
    require(release_tag == 'ugn-worlds-v' + version
            or (version.startswith('0.1.0-preview.') and release_tag.startswith(dated_tag)
                and re.fullmatch(r'\d{8}', release_tag[len(dated_tag):])), 'Release tag must match the UGN version')
    if release_tag != 'ugn-worlds-v' + version:
        datetime.strptime(release_tag[len(dated_tag):], '%Y%m%d')
    release_url = 'https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/' + release_tag
    download_root = 'https://github.com/Universal-Gaming/UGN-Launcher/releases/download/' + release_tag + '/'
    revision = args.source_revision
    require(len(revision) == 40 and all(c in '0123456789abcdef' for c in revision), 'Exact committed source revision required')
    require(subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip() == revision,
            'Package source must match HEAD')
    require(not subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=no'], cwd=ROOT),
            'Commit tested source before packaging')
    output = args.out.resolve()
    require(not physical(output).exists(), 'Select a fresh output directory')
    payload = output / 'stage/payload'
    physical(payload).mkdir(parents=True)
    gui = inventory(args.public_launcher_root / 'SHA256SUMS.txt')
    sdk = inventory(args.runtime_manifest)
    skip = {'UGN-Worlds-Launcher.exe', 'horizon-launcher.exe', 'README.md', 'README.txt', 'SOURCE-REVISION.txt',
            'UGN-Worlds.exe', 'horizon-client.exe', 'research-lock.json'}
    for name, checksum in gui.items():
        if name not in skip:
            copy_verified(args.public_launcher_root / name, payload / name, checksum)
    for name, checksum in sdk.items():
        if name in skip:
            continue
        # Compile helpers from the corresponding public sources, never a cached jar.
        if name.startswith(PARITY + '/') or name.startswith('crates/horizon-prepare/'):
            source = ROOT / name
            require(subprocess.run(['git', 'ls-files', '--error-unmatch', name], cwd=ROOT,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0,
                    'Exporter source is not in the public repository')
            checksum = digest(source)
        else:
            source = args.runtime_root / name
            checksum = gui.get(name, checksum)
        if physical(payload / name).exists():
            require(digest(payload / name) == checksum, 'Overlapping public inventories differ: ' + name)
        else:
            copy_verified(source, payload / name, checksum)
    copy_verified(args.launcher, payload / 'horizon-launcher.exe', digest(args.launcher))
    for name in ['UGN-Worlds.exe', 'horizon-client.exe']:
        copy_verified(args.runtime_root / name, payload / name, GAME_HASH)
    copy_verified(ROOT / 'research-lock.json', payload / 'research-lock.json', digest(ROOT / 'research-lock.json'))
    physical(payload / 'SOURCE-REVISION.txt').write_text(revision + '\n', encoding='utf-8')
    physical(payload / 'UGN-LAUNCHER-VERSION.txt').write_text(version + '\n', encoding='utf-8')
    copy_verified(ROOT / 'docs/ugn-windows-installer.md', payload / 'docs/ugn-windows-installer.md', digest(ROOT / 'docs/ugn-windows-installer.md'))
    require(os.name == 'nt', 'Verify the Microsoft runtime signature on Windows')
    vc = payload / 'prerequisites/VC_redist.x64.exe'
    vc_env = dict(os.environ, UGN_VC_PACKAGE_FILE=str(vc), UGN_LAUNCHER_FILE=str(args.launcher.resolve()))
    signature = json.loads(subprocess.check_output([
        'powershell.exe', '-NoProfile', '-NonInteractive', '-Command',
        '$s=Get-AuthenticodeSignature -LiteralPath $env:UGN_VC_PACKAGE_FILE; '
        '@{status=$s.Status.ToString();subject=$s.SignerCertificate.Subject;'
        'version=(Get-Item -LiteralPath $env:UGN_VC_PACKAGE_FILE).VersionInfo.FileVersion;'
        'launcher_version=(Get-Item -LiteralPath $env:UGN_LAUNCHER_FILE).VersionInfo.ProductVersion} | ConvertTo-Json -Compress',
    ], env=vc_env, text=True))
    require(signature['status'] == 'Valid' and 'CN=Microsoft Corporation,' in signature['subject']
            and signature['version'] == '14.51.36247.0', 'Approved Microsoft runtime installer signature/version failed')
    require(signature['launcher_version'] == version, 'Compiled launcher version does not match the release version')
    provider = args.runtime_root / 'compatibility-provider/horizon-launcher.exe'
    copy_verified(provider, payload / 'compatibility-provider/horizon-launcher.exe', PROVIDER_HASH)
    for name in ['LICENSE', 'THIRD_PARTY_NOTICES.md', 'dxcompiler.dll', 'DXC-LICENSE-MS.txt', 'DXC-LICENSE-LLVM.txt', 'DXC-NOTICE.txt']:
        copy_verified(payload / name, payload / 'compatibility-provider' / name, digest(payload / name))
    physical(payload / 'compatibility-provider/SOURCE.txt').write_text(
        'Unchanged official Horizon 0.2.110, LGPL-3.0-or-later.\n'
        'https://github.com/horizon-rust/horizon/tree/8ac3dd0a8323ec54f484df08bb8affe2a60e5b4c\n'
        'https://github.com/horizon-rust/horizon/releases/tag/launcher%400.2.110\n'
        'SHA256: ' + PROVIDER_HASH + '\n', encoding='utf-8')
    bundle = json.loads(physical(args.exporters / 'manifest.json').read_text(encoding='utf-8'))
    require(bundle['key'] == exporter_key(payload), 'Original exporter bundle source key mismatch')
    expected = {'manifest.json'}
    for name, checksum in bundle['classes'].items():
        part = PurePosixPath(name)
        require(part.as_posix() == name and '..' not in part.parts and not part.is_absolute()
                and name.endswith('.class') and (name.startswith('server/dev/horizonlab/parity/')
                                                 or name.startswith('client/dev/horizonlab/parity/')),
                'Only original Horizon exporter classes can be redistributed')
        copy_verified(args.exporters / name, payload / 'exporters' / name, checksum)
        expected.add(name)
    actual = {p.relative_to(physical(args.exporters)).as_posix() for p in physical(args.exporters).rglob('*') if p.is_file()}
    # Compiler logs may be present privately; they are never included.
    require(actual - expected <= {'server.log', 'client.log'}, 'Unexpected files in original exporter cache')
    copy_verified(args.exporters / 'manifest.json', payload / 'exporters/manifest.json', digest(args.exporters / 'manifest.json'))
    physical(payload / 'README.txt').write_text(
        'UGN Worlds - Windows ' + version + '\nDeveloped by UGN Studios\n\n'
        'Open UGN Worlds Launcher from the Start menu or desktop.\n'
        'Startup checks the official UGN release and shows Up to date or offers an update.\n'
        'Update launcher opens the full installer in your default browser; save your game\n'
        'and close the launcher before running setup. Existing worlds and sign-in are preserved.\n'
        'On a new PC, choose Set up UGN Worlds, sign in through the unchanged compatibility\n'
        'provider, close its window, then choose Finish online setup.\n'
        'Existing compatible game files are detected automatically. Use Detect game files\n'
        'or Browse game folder for custom installs. Verified local files are reused;\n'
        'the provider obtains missing files without changing the original installation.\n'
        'Minecraft: Java Edition ownership is required by the inherited compatible runtime.\n'
        'Internet access is needed for account setup and any missing files.\n'
        'Licensed resources and managed Java are obtained privately on your PC.\n'
        'Play UGN Worlds opens the normal authenticated title with Multiplayer enabled.\n'
        'Join UGN server connects to play.universalgaming.us. Local preview is separately\n'
        'restricted to single-player and needs existing local prepared resources.\n'
        'UGN Microsoft identity alone grants no game ownership or UGN service entitlement.\n'
        'Unsigned development preview; not production-ready. Windows x64 only.\n'
        'Source: https://github.com/Universal-Gaming/UGN-Worlds/tree/' + revision + '\n'
        'Unchanged native game build: 9baefb5aecdc54175063ed35007d05df8f38a7e2.\n'
        'Not an official Minecraft product. Not affiliated with Mojang or Microsoft.\n'
        'See LICENSE, LICENSES, dependency notices and compatibility-provider/SOURCE.txt.\n', encoding='utf-8')
    files = {}
    for file in physical(payload).rglob('*'):
        if not file.is_file():
            continue
        name = file.relative_to(physical(payload)).as_posix()
        require(not any(part.lower() in {'.local', '.git', 'accounts.json', 'secrets.json', 'saves', 'worlds',
                                        'ugn-online-provider.json', 'ugn-online-provider.template.json'}
                        for part in PurePosixPath(name).parts), 'Private data refused from public installer')
        if file.suffix.lower() in {'.exe', '.dll'}:
            data = file.read_bytes()
            # Microsoft's signed x64 redistributable uses an x86 bootstrapper;
            # its exact publisher/version was checked above. UGN programs stay x64.
            machines = {0x14c, 0x8664} if name == 'prerequisites/VC_redist.x64.exe' else {0x8664}
            require(pe_machine(data) in machines, 'Unexpected binary architecture: ' + name)
            vendor_system = {'rpcrt4.dll', 'cabinet.dll', 'msi.dll', 'wininet.dll', 'wintrust.dll'} if name == 'prerequisites/VC_redist.x64.exe' else set()
            require(all(windows_allowed(dep) or dep.lower() in vendor_system | {'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll'}
                        for dep in pe_imports(data)), 'Unpackaged binary dependency: ' + name)
        files[name] = digest(file)
    manifest = output / 'stage/UGN-Public-Payload.json'
    physical(manifest).write_text(json.dumps({'version': 1, 'source_revision': revision, 'files': files}, indent=2) + '\n', encoding='utf-8')
    archive = output / 'public-payload.zip'
    with ZipFile(physical(archive), 'x', ZIP_DEFLATED, compresslevel=6) as zipped:
        zipped.write(physical(manifest), 'UGN-Public-Payload.json')
        for name in sorted(files):
            zipped.write(physical(payload / name), 'payload/' + name)
    with ZipFile(physical(archive)) as zipped:
        require(zipped.testzip() is None, 'Installer ZIP CRC failed')
        require(len(zipped.infolist()) == len(files) + 1, 'Unexpected ZIP file count')
        for name, checksum in files.items():
            require(hashlib.sha256(zipped.read('payload/' + name)).hexdigest() == checksum, 'Installer ZIP SHA failed')
    setup = output / FILENAME
    with physical(setup).open('xb') as target:
        with physical(args.launcher).open('rb') as source:
            shutil.copyfileobj(source, target)
        offset = target.tell()
        with physical(archive).open('rb') as source:
            shutil.copyfileobj(source, target)
        target.write(struct.pack('<QQ', offset, physical(archive).stat().st_size))
        target.write(bytes.fromhex(digest(archive)))
        target.write(MAGIC)
    metadata = {'schema_version': 1, 'version': version, 'platform': 'windows-x64', 'filename': FILENAME,
                'download_url': download_root + FILENAME, 'release_url': release_url,
                'sha256': digest(setup), 'bytes': physical(setup).stat().st_size, 'source_revision': revision,
                'source_url': 'https://github.com/Universal-Gaming/UGN-Worlds/tree/' + revision,
                'source_download_url': download_root + 'UGN-Worlds-Source-' + revision[:10] + '.zip',
                'unsigned': True}
    physical(output / 'windows.json').write_text(json.dumps(metadata, indent=2) + '\n', encoding='utf-8')
    physical(output / 'SHA256SUMS.txt').write_text(metadata['sha256'] + '  ' + FILENAME + '\n', encoding='utf-8')
    print(json.dumps(metadata), flush=True)


if __name__ == '__main__':
    main()
