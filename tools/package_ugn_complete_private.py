#!/usr/bin/env python3
"""Build a LOCAL-ONLY complete bundle from this owner's verified installation.

Never publishes, uploads, copies account stores or packages user worlds.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import stat
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[1]
NAME = 'UGN-Worlds-Complete-PC'
PROVIDER_HASH = '4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c'
GAME_HASH = 'fc85cdfdfab359dd836ecd71ed589429e08de36426b981960219bbc28b600517'
GUI_HASH = '10852f73b5d5df916f7a5f28c9bc1e3fdfaeb3ce7f6e632b4b1fcc16cd80b456'
CONFIG_KEYS = set('version provider provider_sha256 launcher_home game_home location_file xdg_data_home xdg_config_home xdg_cache_home trash clipboard desktop imported_tag instance game_sha256 base_tag'.split())


def physical(path):
    value = str(Path(path).resolve())
    return Path('\\\\?\\' + value) if os.name == 'nt' and not value.startswith('\\\\?\\') else Path(value)


def digest(path):
    with physical(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def relative(value):
    path = PurePosixPath(value)
    if path.is_absolute() or '\\' in value or ':' in value or any(p in ('..', '.') for p in path.parts) or path.as_posix() != value:
        raise ValueError('Unsafe inventory path')
    return path


def inventory(path):
    result = {}
    for line in physical(path).read_text(encoding='utf-8-sig').splitlines():
        checksum, name = line.split('  ', 1)
        relative(name)
        if len(checksum) != 64 or any(c not in '0123456789abcdefABCDEF' for c in checksum) or name in result:
            raise ValueError('Invalid checksum inventory')
        result[name] = checksum.lower()
    return result


def tree(root):
    base = physical(root)
    for directory, folders, names in os.walk(base):
        for name in folders + names:
            child = Path(directory) / name
            if child.is_symlink() or (hasattr(child, 'is_junction') and child.is_junction()):
                raise ValueError('Linked package input refused')
        for name in names:
            item = Path(directory) / name
            yield item.relative_to(base).as_posix(), item


def copy_verified(source, target, expected):
    source = physical(source)
    target = physical(target)
    if source.is_symlink() or digest(source) != expected:
        raise ValueError('Package input checksum mismatch: ' + source.name)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)
    if digest(target) != expected:
        raise ValueError('Package copy checksum mismatch: ' + target.name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--installation', type=Path, required=True)
    parser.add_argument('--runtime-manifest', type=Path, required=True)
    parser.add_argument('--provider-config', type=Path, required=True)
    parser.add_argument('--entrypoint', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--repair-thin', type=Path)
    args = parser.parse_args()
    source = args.installation.resolve()
    stage = args.out.resolve() / NAME
    if physical(stage).exists():
        raise ValueError('Choose a fresh output folder')
    gui_files = inventory(source / 'SHA256SUMS.txt')
    runtime_files = inventory(args.runtime_manifest)
    if digest(source / 'UGN-Worlds-Launcher.exe') != GUI_HASH:
        raise ValueError('Unexpected GUI executable')
    for alias in ['UGN-Worlds.exe', 'horizon-client.exe']:
        if digest(source / alias) != GAME_HASH:
            raise ValueError('Unexpected native UGN game')
    config = json.loads(physical(args.provider_config).read_text(encoding='utf-8-sig'))
    if set(config) != CONFIG_KEYS or config['version'] != 1 or config['provider_sha256'] != PROVIDER_HASH or config['game_sha256'] != GAME_HASH:
        raise ValueError('Only the metadata-only approved provider description is accepted')
    provider = Path(config['provider'])
    if digest(provider) != PROVIDER_HASH:
        raise ValueError('The approved unchanged provider failed verification')
    revision = physical(source / 'SOURCE-REVISION.txt').read_text().strip()
    if len(revision) != 40 or any(c not in '0123456789abcdefABCDEF' for c in revision):
        raise ValueError('Exact source provenance is required')
    resources = source / '.local/horizon-client/26.3'
    if json.loads(physical(resources / 'horizon-resources.json').read_text())['minecraft'] != '26.3':
        raise ValueError('Prepared resources do not match this game')
    physical(stage).mkdir(parents=True)
    print('Copying verified launcher and native runtime', flush=True)
    for name, checksum in gui_files.items():
        copy_verified(source / name, stage / 'launcher' / name, checksum)
    copy_verified(source / 'SHA256SUMS.txt', stage / 'launcher/PUBLIC-LAUNCHER-SHA256SUMS.txt', digest(source / 'SHA256SUMS.txt'))
    replaced = {'UGN-Worlds-Launcher.exe', 'horizon-client.exe', 'UGN-Worlds.exe', 'research-lock.json', 'SOURCE-REVISION.txt', 'README.txt', 'README.md'}
    copied_runtime = {}
    for name, checksum in runtime_files.items():
        if name in replaced:
            continue
        if name in gui_files:
            checksum = gui_files[name]
        copy_verified(source / name, stage / name, checksum)
        copied_runtime[name] = checksum
    for name in ['UGN-Worlds.exe', 'horizon-client.exe', 'research-lock.json', 'SOURCE-REVISION.txt']:
        checksum = digest(source / name)
        copy_verified(source / name, stage / name, checksum)
        copied_runtime[name] = checksum
    copy_verified(args.entrypoint, stage / 'UGN-Worlds-Launcher.exe', digest(args.entrypoint))
    copy_verified(provider, stage / 'compatibility-provider/horizon-launcher.exe', PROVIDER_HASH)
    for name in ['LICENSE', 'THIRD_PARTY_NOTICES.md']:
        copy_verified(source / name, stage / 'compatibility-provider' / name, digest(source / name))
    physical(stage / 'compatibility-provider/SOURCE.txt').write_text(
        'Unchanged official Horizon launcher 0.2.110.\n'
        'https://github.com/horizon-rust/horizon/releases/tag/launcher%400.2.110\n'
        'https://github.com/horizon-rust/horizon/tree/8ac3dd0a8323ec54f484df08bb8affe2a60e5b4c\n'
        'SHA256: ' + PROVIDER_HASH + '\n', encoding='utf-8')
    template = dict(config, provider='@BUNDLE_PROVIDER@')
    physical(stage / 'UGN-Online-Provider.template.json').write_text(json.dumps(template, indent=2) + '\n', encoding='utf-8')
    physical(stage / 'README.txt').write_text((ROOT / 'docs/ugn-complete-local-bundle.md').read_text(encoding='utf-8'), encoding='utf-8')
    physical(stage / '.installed').write_bytes(b'')
    print('Copying licensed resources for this PC only', flush=True)
    resource_files = {}
    for name, item in tree(resources):
        if name == 'horizon-data.bin':
            continue
        checksum = digest(item)
        copy_verified(item, stage / '.local/horizon-client/26.3' / name, checksum)
        resource_files[name] = checksum
    if args.repair_thin:
        # This is the exact old launcher-only folder the user is running.
        # Preserve its in-use executable and existing public package files.
        target = args.repair_thin.resolve()
        if digest(target / 'UGN-Worlds-Launcher.exe') != GUI_HASH:
            raise ValueError('The selected thin folder is not the verified GUI package')
        print('Repairing the existing launcher-only folder without replacing its running executable', flush=True)
        for name, checksum in copied_runtime.items():
            destination = target / name
            if physical(destination).exists() and digest(destination) != checksum:
                raise ValueError('Existing thin-folder file differs; preserving it: ' + name)
            if not physical(destination).exists():
                copy_verified(stage / name, destination, checksum)
        for name, checksum in resource_files.items():
            destination = target / '.local/horizon-client/26.3' / name
            if physical(destination).exists() and digest(destination) != checksum:
                raise ValueError('Existing resource differs; preserving it')
            if not physical(destination).exists():
                copy_verified(stage / '.local/horizon-client/26.3' / name, destination, checksum)
        copy_verified(provider, target / 'compatibility-provider/horizon-launcher.exe', PROVIDER_HASH)
        repaired = dict(config, provider=str(target / 'compatibility-provider/horizon-launcher.exe'))
        if physical(target / 'UGN-Online-Provider.json').exists():
            raise ValueError('Existing provider config preserved; inspect before replacing')
        physical(target / 'UGN-Online-Provider.json').write_text(json.dumps(repaired, indent=2) + '\n', encoding='utf-8')
    manifest = {name: digest(path) for name, path in tree(stage)}
    physical(stage / 'SHA256SUMS.txt').write_text(''.join(checksum + '  ' + name + '\n' for name, checksum in sorted(manifest.items())), encoding='utf-8')
    archive = args.out.resolve() / (NAME + '.zip')
    print('Creating and verifying complete private ZIP', flush=True)
    with ZipFile(physical(archive), 'x', ZIP_DEFLATED, compresslevel=3) as zipped:
        for name, item in tree(stage):
            zipped.write(item, NAME + '/' + name)
    with ZipFile(physical(archive)) as zipped:
        if zipped.testzip() is not None:
            raise ValueError('ZIP CRC check failed')
        for name, checksum in manifest.items():
            if hashlib.sha256(zipped.read(NAME + '/' + name)).hexdigest() != checksum:
                raise ValueError('ZIP checksum mismatch: ' + name)
        names = [PurePosixPath(name).name.lower() for name in zipped.namelist()]
        if any(name in {'accounts.json', 'secrets.json', 'account-session.lock'} for name in names):
            raise ValueError('Personal account data cannot enter this archive')
    report = {'archive': str(archive), 'archive_sha256': digest(archive), 'stage': str(stage),
              'file_count': len(manifest) + 1, 'prepared_resource_files': len(resource_files),
              'launcher_sha256': GUI_HASH, 'game_sha256': GAME_HASH, 'provider_sha256': PROVIDER_HASH,
              'entrypoint_sha256': digest(args.entrypoint), 'local_private_only': True,
              'credentials_or_worlds_packaged': False, 'repaired_thin_folder': str(args.repair_thin) if args.repair_thin else None}
    physical(args.out / 'complete-package-report.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(report), flush=True)


if __name__ == '__main__':
    main()
