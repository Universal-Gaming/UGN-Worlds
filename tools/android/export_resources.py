#!/usr/bin/env python3
"""Developer resource-transfer tool: export only the owner's prepared game data.

The output contains licensed local game resources. Never upload it to a public
repository/release/site. The Android APK is distributed separately.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import stat
from zipfile import ZIP_DEFLATED, ZipFile

ROOT_FILES = (
    'asset-index.json', 'horizon-resources.json', 'horizon-prepare.json', 'pack.png',
    'facts.json', 'block-tags.json', 'model-states.json', 'cached-collision.nbt',
    'attributes.json', 'block-behaviours.json', 'command-registries.json', 'commands.json',
    'creative-inventory.json', 'damage-catalog.json', 'damage-tags.json', 'damage-types.json',
    'datafix-tables.json', 'entity-models.json', 'entity-types.json', 'gameplay-facts.json',
    'items.json', 'landing-definitions.json', 'mob-data.json', 'movement-properties.nbt',
    'occlusion.nbt', 'player-float-ids.json', 'registries.json', 'render-definitions.json',
)
DIRECTORIES = ('assets', 'biome-parameters', 'data', 'worldgen')


def regular(path: Path) -> bool:
    return stat.S_ISREG(path.lstat().st_mode) and not path.is_symlink()


def export(source: Path, output: Path) -> dict:
    source = source.resolve(strict=True)
    output = output.resolve()
    if source == output or source in output.parents:
        raise ValueError('Export outside the source resource folder')
    for name, limit in (('horizon-resources.json', 8 * 1024 * 1024), ('horizon-prepare.json', 4096)):
        if not regular(source / name) or not 2 <= (source / name).stat().st_size <= limit:
            raise ValueError('Missing or linked resource manifest')
    manifest = json.loads((source / 'horizon-resources.json').read_text(encoding='utf8'))
    if (manifest.get('schema'), manifest.get('minecraft'), manifest.get('client_sha256'), manifest.get('server_sha256')) != (
        7, '26.3', '4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d',
        'a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6'):
        raise ValueError('Resources do not match this Android preview')
    if json.loads((source / 'horizon-prepare.json').read_text())['output_version'] != 5:
        raise ValueError('Unsupported resource output version')
    checks = [('facts.json', manifest['facts_sha256']), ('block-tags.json', manifest['block_tags_sha256']),
              ('model-states.json', manifest['model_states_sha256']), ('cached-collision.nbt', manifest['collision_sha256'])]
    for category in ('health_files_sha256', 'motion_files_sha256', 'render_files_sha256'):
        for name, checksum in manifest[category].items():
            if name not in ROOT_FILES:
                raise ValueError('Unexpected resource hash path')
            checks.append((name, checksum))
    for name, expected in checks:
        if not regular(source / name):
            raise ValueError('Linked or missing core resource')
        with (source / name).open('rb') as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != expected:
                raise ValueError('Damaged core resource')
    files = [source / name for name in ROOT_FILES]
    for name in DIRECTORIES:
        folder = source / name
        if not folder.is_dir() or folder.is_symlink() or folder.is_junction():
            raise ValueError('Linked or missing resource directory')
        for item in folder.rglob('*'):
            if item.is_symlink() or item.is_junction():
                raise ValueError('Linked resource refused')
            if item.is_file():
                files.append(item)
    if not 100 < len(files) <= 60000:
        raise ValueError('Resource count outside supported bounds')
    total = 0
    for file in files:
        if not regular(file) or not 0 <= file.stat().st_size <= 256 * 1024 * 1024:
            raise ValueError('Unsupported resource file')
        total += file.stat().st_size
    if total > 2 * 1024 * 1024 * 1024:
        raise ValueError('Resource transfer exceeds supported size')
    with ZipFile(output, 'x', ZIP_DEFLATED, compresslevel=6) as archive:
        for file in files:
            archive.write(file, 'UGN-Worlds-Resources-26.3/' + file.relative_to(source).as_posix())
    with ZipFile(output) as archive:
        if archive.testzip() is not None:
            raise ValueError('Resource ZIP verification failed')
    with output.open('rb') as stream:
        checksum = hashlib.file_digest(stream, 'sha256').hexdigest()
    return {'private_resource_transfer': True, 'minecraft': '26.3', 'files': len(files),
            'uncompressed_bytes': total, 'zip_bytes': output.stat().st_size, 'sha256': checksum,
            'accounts_copied': False, 'worlds_copied': False, 'old_root_cache_copied': False}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(export(args.source, args.out)))


if __name__ == '__main__':
    main()
