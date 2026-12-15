#!/usr/bin/env python3
"""Run real Preview 1 smoke checks in fresh, retained game homes.

This developer tool never uses the player's Minecraft saves or account files.
The survival interaction sequence is the existing upstream agent-control E2E
scenario: create a world through its menus, mine a tree, collect a log, craft
planks in the inventory, place one, and drop an item. Screenshots are actual
renderer captures. These checks do not establish a complete human playthrough.

    python tools/ugn_preview_smoke.py --game ../horizon-client.exe
    python tools/ugn_preview_smoke.py --game target/fast/horizon-client.exe --scenario lan
    python tools/ugn_preview_smoke.py --status-only --status-host play.universalgaming.us
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import math
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import time
import traceback

import agent_control_e2e as upstream

ROOT = Path(__file__).resolve().parents[1]


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def varint(number):
    number &= 0xffffffff
    data = bytearray()
    while True:
        part = number & 0x7f
        number >>= 7
        data.append(part | (0x80 if number else 0))
        if not number:
            return bytes(data)


def read_exact(stream, length):
    data = bytearray()
    while len(data) < length:
        part = stream.recv(length - len(data))
        if not part:
            raise EOFError('server closed the status connection')
        data.extend(part)
    return bytes(data)


def read_varint(stream):
    value = 0
    for shift in range(0, 35, 7):
        byte = read_exact(stream, 1)[0]
        value |= (byte & 0x7f) << shift
        if byte < 0x80:
            return value
    raise ValueError('invalid status VarInt')


def status_ping(host, port=25565):
    """Only the public status handshake/request; never login or authenticate."""
    started = time.monotonic()
    address = host.encode('utf-8')
    handshake = varint(0) + varint(777) + varint(len(address)) + address + struct.pack('>H', port) + varint(1)
    with socket.create_connection((host, port), timeout=12) as stream:
        stream.settimeout(12)
        peer = stream.getpeername()[0]
        stream.sendall(varint(len(handshake)) + handshake + b'\x01\x00')
        length = read_varint(stream)
        require(0 < length <= 2 * 1024 * 1024, f'implausible status packet size: {length}')
        packet = read_exact(stream, length)
        # Decode the packet ID and JSON string length without a second socket.
        offset = 0

        def take_varint():
            nonlocal offset
            value = 0
            for shift in range(0, 35, 7):
                byte = packet[offset]
                offset += 1
                value |= (byte & 0x7f) << shift
                if byte < 0x80:
                    return value
            raise ValueError('invalid packet VarInt')

        require(take_varint() == 0, 'unexpected status packet ID')
        size = take_varint()
        require(offset + size <= len(packet), 'truncated status JSON')
        status = json.loads(packet[offset:offset + size].decode('utf-8'))
    return {'host': host, 'port': port, 'peer': peer, 'status_elapsed_ms': round((time.monotonic() - started) * 1000, 2),
            'version': status.get('version'), 'players': {key: status.get('players', {}).get(key) for key in ('online', 'max')},
            'description': status.get('description'), 'enforcesSecureChat': status.get('enforcesSecureChat'),
            'scope': 'Public status only. No login, join, chat, or gameplay compatibility test.'}


class Game:
    """Direct client of the existing authenticated localhost control transport."""
    def __init__(self, game, resources, work, extra_args=(), distance=6):
        self.game, self.resources, self.cwd = game, resources, work
        self.extra_args = list(extra_args)
        self.distance = distance
        self.launch_count = 0
        self.launches = []
        self.name = work.name
        self.endpoint = work / 'control.json'
        self.process = None
        self.log = None
        self.history = []
        work.mkdir(parents=True, exist_ok=False)
        (work / 'options.txt').write_text(f'onboardAccessibility:false\nlang:en_us\nrenderDistance:{distance}\nmaxFps:60\n', encoding='utf-8')
        self.env = os.environ.copy()
        self.env.update({
            'HORIZON_HOME': str(work / 'home'), 'HORIZON_LAUNCHER_HOME': str(work / 'launcher-home'),
            'XDG_DATA_HOME': str(work / 'xdg-data'), 'XDG_CONFIG_HOME': str(work / 'xdg-config'),
            'XDG_CACHE_HOME': str(work / 'xdg-cache'), 'HORIZON_LAUNCHER_NO_SELF_UPDATE': '1',
            'HORIZON_NO_AUDIO': '1', 'HORIZON_PLAYER_NAME': 'UGNPreviewQA',
            'HORIZON_LAUNCHER_TRASH': str(work / 'trash'),
            'HORIZON_LAUNCHER_CLIPBOARD': str(work / 'clipboard'),
            'HORIZON_LAUNCHER_DESKTOP': str(work / 'desktop'),
        })

    def start(self, world=None, creative=False, distance_override=True):
        require(self.process is None, 'game already running')
        # A clean exit removes this descriptor. Keep a stale one from an earlier
        # crash private and let the client replace it under its own lock.
        suffix = '' if self.launch_count == 0 else f'-reload-{self.launch_count}'
        self.launch_count += 1
        args = [str(self.game), '--resources', str(self.resources), '--game-dir', str(self.cwd),
                '--home', str(self.cwd / 'home'), '--control-socket', str(self.endpoint),
                '--offscreen', '--no-pause', '--width', '960', '--height', '540',
                '--smoke-report', str(self.cwd / f'smoke{suffix}.json')]
        if distance_override:
            args += ['--render-distance', str(self.distance)]
        if world:
            args += ['--world', world, '--seed', '5']
        if creative:
            args.append('--creative')
        args += self.extra_args
        self.log = (self.cwd / f'game{suffix}.log').open('w', encoding='utf-8')
        self.process = subprocess.Popen(args, cwd=self.cwd, env=self.env, stdout=self.log, stderr=subprocess.STDOUT)
        started = time.monotonic()
        deadline = started + 400
        last_error = None
        while time.monotonic() < deadline:
            if self.process.poll() is not None:
                raise RuntimeError(f'client exited with {self.process.returncode}; inspect {self.log.name}')
            try:
                reply = self.raw('hello')
                self.start_seconds = round(time.monotonic() - started, 2)
                self.launches.append({'world': world, 'creative_argument': creative,
                                      'control_ready_seconds': self.start_seconds, 'hello': reply})
                return reply
            except (OSError, ValueError, EOFError) as error:
                last_error = str(error)
                time.sleep(0.25)
        raise TimeoutError(f'control endpoint unavailable after 400 s: {last_error}')

    def raw(self, line, timeout=420):
        descriptor = json.loads(self.endpoint.read_text(encoding='utf-8'))
        require(descriptor.get('transport') == 'tcp', 'this runner needs the Windows TCP control transport')
        started = time.monotonic()
        with socket.create_connection(('127.0.0.1', descriptor['port']), timeout=10) as stream:
            stream.settimeout(timeout)
            with stream.makefile('rwb') as wire:
                wire.write(('auth ' + descriptor['token'] + '\n').encode())
                wire.flush()
                auth = json.loads(wire.readline())
                require(auth.get('ok'), 'localhost control authentication failed')
                wire.write((line + '\n').encode('utf-8'))
                wire.flush()
                data = wire.readline()
                if not data:
                    raise EOFError(f'control connection closed for {line.split()[0]}')
                reply = json.loads(data)
        self.history.append({'command': line, 'seconds': round(time.monotonic() - started, 3), 'reply': reply})
        (self.cwd / 'transcript.json').write_text(json.dumps(self.history, indent=2), encoding='utf-8')
        if 'error' in reply or reply.get('ok') is False:
            raise upstream.Failed(f'{line}: {reply}')
        return reply

    def __call__(self, tool, **args):
        if tool == 'wait_ready':
            self.raw(f'wait-for loaded --timeout {args.get("seconds", 400)}')
            return self.raw('status')
        command = {'look_at_block': 'look-at block', 'look_at_entity': 'look-at entity'}.get(tool, tool.replace('_', '-'))
        positional = [str(args.pop(key)) for key in upstream.POSITIONAL.get(tool, []) if key in args]
        flags = []
        for key, value in args.items():
            if value is True:
                flags.append(key if key in upstream.BARE.get(tool, []) else '--' + key.replace('_', '-'))
            elif value is not False and value is not None:
                flags += ['--' + key.replace('_', '-'), str(value)]
        words = [command] + (flags + positional if tool in ('type', 'command') else positional + flags)
        if tool == 'screenshot':
            words = ['screenshot', str(args.get('path', self.cwd / 'view.png'))]
        return self.raw(' '.join(words))

    def stop(self):
        if self.process is None:
            return
        process = self.process
        try:
            if process.poll() is None:
                self.raw('quit')
                process.wait(timeout=90)
            require(process.returncode == 0, f'client exit code {process.returncode}')
        finally:
            try:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=30)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=10)
            finally:
                self.process = None
                self.log.close()


def reload_check(game, folder, target, expected, inventory):
    game('save')
    game.stop()
    level = game.cwd / 'saves' / folder / 'level.dat'
    require(level.is_file() and level.stat().st_size > 0, f'missing saved level.dat at {level}')
    game.start(world=folder)
    game('wait_ready', seconds=400)
    block = game('block', x=target[0], y=target[1], z=target[2])
    require(block['block'] == expected, f'placed block lost after reload: {block}')
    after = game('inventory')['counts']
    for item, count in inventory.items():
        require(after.get(item, 0) == count, f'inventory changed after reload for {item}: {count} -> {after.get(item, 0)}')
    game('screenshot', path=str(game.cwd / 'reloaded.png'))
    return {'level_dat_bytes': level.stat().st_size, 'block': block, 'inventory': after}


def survival(game):
    game.start()
    game('screenshot', path=str(game.cwd / 'title.png'))
    try:
        result = upstream.scenario(game, game.cwd)
    except upstream.Failed as error:
        # Retain the original failure. The upstream seed's dense vegetation can
        # leave none of its eight candidate placement spots free. Mining and UI
        # crafting have already completed when this precise failure is raised.
        if not str(error).startswith('no free spot beside '):
            raise
        inventory = game('inventory')['counts']
        planks = next((item for item, count in inventory.items() if item.endswith('_planks') and count >= 4), None)
        require(planks is not None, f'no crafted planks after terrain fixture failure: {inventory}')
        x, y, z = game('state')['player']['block_pos']
        setup = [f'fill {x-1} {y-1} {z-1} {x+3} {y-1} {z+1} minecraft:stone',
                 f'fill {x-1} {y} {z-1} {x+3} {y+3} {z+1} minecraft:air']
        for command in setup:
            game('command', command=command)
        game('wait', ticks=5)
        target = [x+2, y, z]
        placed = game('place', x=target[0], y=target[1], z=target[2], item=planks)
        require(placed.get('changed'), placed)
        game('wait', ticks=5)
        require(game('inventory')['counts'].get(planks, 0) == inventory[planks] - 1, 'survival placement did not consume one crafted plank')
        require(game('block', x=target[0], y=target[1], z=target[2])['block'] == planks, 'crafted plank placement missing')
        game('screenshot', path=str(game.cwd / 'survival.png'))
        mining = next(entry for entry in game.history if entry['command'].startswith('break ') and entry['reply'].get('drops'))
        result = {'upstream_terrain_fixture_error': str(error), 'explicit_scratch_fixture_commands': setup,
                  'mining': mining, 'crafted_planks': planks, 'placement': placed, 'placed': target,
                  'scope': 'Mining, pickup and inventory UI crafting used upstream scenario; placement used an explicitly cleared scratch-world fixture.'}
    worlds = game('worlds')['worlds']
    folder = next(world['folder'] for world in worlds if world.get('name') == 'Agent World')
    state = game('state')
    require(state['gamemode'] == 'survival', state)
    inventory = game('inventory')['counts']
    target = result['placed']
    block = game('block', x=target[0], y=target[1], z=target[2])['block']
    result['reload'] = reload_check(game, folder, target, block, inventory)
    result['status'] = game('status')
    result['stats'] = game.raw('bench 5')
    return result


def creative(game):
    game.start(world='UGNPreviewCreative', creative=True)
    game('wait_ready', seconds=400)
    state = game('state')
    require(state['gamemode'] == 'creative', state)
    x, y, z = state['player']['block_pos']
    # Controlled scratch-world fixture, followed by actual input-driven actions.
    game('command', command=f'fill {x-6} {y-1} {z-6} {x+6} {y-1} {z+6} minecraft:stone')
    game('command', command=f'fill {x-6} {y} {z-6} {x+6} {y+5} {z+6} minecraft:air')
    game('command', command='gamerule spawn_mobs false')
    game('command', command='time set day')
    before = game('state')['player']['position']
    movement = game.raw('move forward 0.6 --sprint')
    after = game('state')['player']['position']
    distance = math.dist(before, after)
    require(distance > 0.1, f'player did not move: {before} -> {after}')
    jump = game.raw('jump')
    game.raw(f'tp {x+0.5} {y} {z+0.5}')
    game('give', item='minecraft:stone', count=16)
    game('wait', ticks=5)
    target = [x+2, y, z]
    placed = game('place', x=target[0], y=target[1], z=target[2], item='minecraft:stone')
    require(placed.get('changed'), placed)
    require(game('block', x=target[0], y=target[1], z=target[2])['block'] == 'minecraft:stone', 'stone placement missing')
    broken = game('break', x=target[0], y=target[1], z=target[2])
    require(game('block', x=target[0], y=target[1], z=target[2])['block'] == 'minecraft:air', 'creative mining did not remove stone')
    game('place', x=target[0], y=target[1], z=target[2], item='minecraft:stone')
    game('screenshot', path=str(game.cwd / 'creative.png'))
    inventory = game('inventory')['counts']
    reload = reload_check(game, 'UGNPreviewCreative', target, 'minecraft:stone', inventory)
    require(game('state')['gamemode'] == 'creative', 'creative mode lost after reload')
    return {'movement': movement, 'moved_blocks': distance, 'jump': jump, 'placed': placed, 'broken': broken,
            'reload': reload, 'status': game('status'), 'stats': game.raw('bench 5')}


def settings(game):
    """Exercise real title widgets, credits navigation, sliders, and persistence."""
    game.start()
    title = {widget['id']: widget for widget in game('ui')['widgets']}
    require(all(name in title for name in ('singleplayer', 'multiplayer', 'options', 'quit-game')), title)
    about = next((widget for widget in title.values() if widget.get('label') == 'About & Credits'), None)
    require(about is not None and about.get('enabled'), 'enabled About & Credits title widget missing')
    game('screenshot', path=str(game.cwd / 'title.png'))
    game('click', id=about['id'])
    # Startup-menu options remain inside the title container, so state.screen
    # intentionally stays "title". ui waits for the click's next rendered frame
    # and its actual widgets establish which page is open.
    credits_widgets = game('ui')['widgets']
    game('screenshot', path=str(game.cwd / 'about-credits.png'))
    require(any(widget.get('label', '').lower() == 'credits' for widget in credits_widgets),
            f'About & Credits did not render its credits action: {credits_widgets}')
    done = next((widget for widget in credits_widgets if widget['id'] == 'done'), None)
    if done:
        game('click', id=done['id'])
    else:
        game.raw('key esc tap')
    game('wait_for', condition='widget', value='options', timeout=30)
    game('click', id='options')
    options_widgets = {widget['id']: widget for widget in game('ui')['widgets']}
    require(options_widgets.get('fov', {}).get('kind') == 'slider', 'FOV slider missing from settings')
    game('set', id='fov', value=0.75)
    moved = {widget['id']: widget for widget in game('ui')['widgets']}['fov']
    changed = game('options_get', keys='fov')['options']['fov']['value']
    require(changed == 90, f'FOV slider did not apply 90 degrees: {changed}')
    require(abs(moved['value'] - 0.75) < 0.01, f'FOV slider did not retain its position: {moved}')
    for key, value in [('renderDistance', '4'), ('renderClouds', 'fast')]:
        game('options_set', key=key, value=value)
    keys = 'fov renderDistance renderClouds'
    wanted = {'fov': 90, 'renderDistance': 4, 'renderClouds': 'fast'}
    applied = game('options_get', keys=keys)['options']
    require({key: applied[key]['value'] for key in wanted} == wanted, applied)
    game('screenshot', path=str(game.cwd / 'settings.png'))
    game.raw('options graphics')
    graphics_widgets = game('ui')['widgets']
    require(graphics_widgets, 'graphics settings screen has no registered widgets')
    game('screenshot', path=str(game.cwd / 'graphics-settings.png'))
    game.stop()
    # Do not override render distance on this launch: persistence must come from
    # the saved options, rather than from another command-line assignment.
    game.start(distance_override=False)
    persisted = game('options_get', keys=keys)['options']
    require({key: persisted[key]['value'] for key in wanted} == wanted, f'settings lost after restart: {persisted}')
    game('click', id='options')
    restored = {widget['id']: widget for widget in game('ui')['widgets']}['fov']
    require(abs(restored['value'] - 0.75) < 0.01, f'restored FOV is not reflected in its slider: {restored}')
    game('screenshot', path=str(game.cwd / 'settings-reopened.png'))
    return {'title_widgets': list(title.values()), 'about_widget': about, 'credits_widgets': credits_widgets,
            'fov_slider': moved, 'graphics_widgets': graphics_widgets,
            'applied': applied, 'persisted_after_restart': persisted,
            'scope': 'Registered menu widgets, FOV slider, render-distance and cloud settings; no fullscreen or backend switch.'}


def lan(host):
    """Two native clients and the built-in LAN server, in isolated offline QA homes."""
    host.start(world='UGNPreviewLAN', creative=True)
    host('wait_ready', seconds=400)
    x, y, z = host('state')['player']['block_pos']
    setup = [f'fill {x-6} {y-1} {z-6} {x+6} {y-1} {z+6} minecraft:stone',
             f'fill {x-6} {y} {z-6} {x+6} {y+5} {z+6} minecraft:air',
             'gamerule spawn_mobs false', 'defaultgamemode creative', 'time set day']
    for command in setup:
        host('command', command=command)
    opened = host.raw('lan open 0 commands')
    port = opened['port']
    guest = Game(host.game, host.resources, host.cwd / 'guest', host.extra_args, distance=2)
    guest.env['HORIZON_PLAYER_NAME'] = 'UGNPreviewGuest'
    try:
        guest.start()
        guest.raw(f'connect 127.0.0.1:{port} UGNPreviewGuest')
        guest('wait_ready', seconds=400)
        guest('command', command=f'tp @s {x+3.5} {y} {z+0.5}')
        guest('wait', ticks=20)
        joined = guest('status')['server']
        require(len(joined['players']) == 2, f'expected two players in tab list: {joined["players"]}')
        host('give', item='minecraft:stone', count=16)
        host('wait', ticks=5)
        target = [x+2, y, z+2]
        placed = host('place', x=target[0], y=target[1], z=target[2], item='minecraft:stone')
        require(placed.get('changed'), placed)
        guest('wait', ticks=10)
        require(guest('block', x=target[0], y=target[1], z=target[2])['block'] == 'minecraft:stone', 'guest did not receive host placement')
        broken = guest('break', x=target[0], y=target[1], z=target[2])
        host('wait', ticks=10)
        require(host('block', x=target[0], y=target[1], z=target[2])['block'] == 'minecraft:air', 'host did not receive guest mining')
        guest('command', command='give @s minecraft:diamond 7')
        guest('wait', ticks=10)
        require(guest('inventory')['counts'].get('minecraft:diamond') == 7, 'authoritative guest inventory update missing')
        message = 'UGN Preview local multiplayer synchronization'
        guest.raw('chat ' + message)
        host.raw('wait-for chat ' + message + ' --timeout 20 --since 0')
        host('command', command=f'summon minecraft:pig {x+2.5} {y} {z-2.5}')
        guest('wait', ticks=10)
        entities = guest('entities', radius=32, type='pig')['entities']
        require(entities, 'guest did not receive the spawned pig')
        host('screenshot', path=str(host.cwd / 'host.png'))
        guest('screenshot', path=str(host.cwd / 'guest.png'))
        guest.raw('disconnect')
        guest('wait_for', condition='screen', value='title', timeout=30)
        guest.raw(f'connect 127.0.0.1:{port} UGNPreviewGuest')
        guest('wait_ready', seconds=400)
        guest('wait', ticks=10)
        inventory = guest('inventory')['counts']
        require(inventory.get('minecraft:diamond') == 7, 'guest inventory did not survive disconnect/reconnect')
        require(guest('block', x=target[0], y=target[1], z=target[2])['block'] == 'minecraft:air', 'mined block returned after reconnect')
        guest('screenshot', path=str(host.cwd / 'guest-reconnected.png'))
        return {'scope': 'Intentionally offline local LAN test; does not verify Microsoft authentication or public Velocity/Paper compatibility.',
                'fixture_commands': setup, 'port': port, 'joined_players': joined['players'], 'host_placement': placed,
                'guest_mining': broken, 'guest_inventory_after_reconnect': inventory, 'chat': message,
                'guest_pig_entities': entities, 'host_status': host('status'), 'guest_status': guest('status')}
    finally:
        # Retain a scenario's failure if shutdown also fails; the transcript and
        # explicit cleanup error still make an unclean exit visible to the caller.
        failed = sys.exc_info()[0] is not None
        try:
            guest.stop()
        except Exception as error:
            (host.cwd / 'guest-cleanup-error.txt').write_text(repr(error), encoding='utf-8')
            if not failed:
                raise


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--game', type=Path)
    parser.add_argument('--resources', type=Path, default=ROOT / '.local/horizon-client/26.3')
    parser.add_argument('--out', type=Path, default=ROOT / '.local/ugn-qa')
    parser.add_argument('--scenario', choices=['survival', 'creative', 'lan', 'settings'], action='append')
    parser.add_argument('--extra-arg', action='append', default=[])
    parser.add_argument('--status-host')
    parser.add_argument('--status-port', type=int, default=25565)
    parser.add_argument('--status-only', action='store_true')
    args = parser.parse_args()
    stamp = dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%S.%fZ')
    out = args.out.resolve() / stamp
    out.mkdir(parents=True, exist_ok=False)
    report = {'started_utc': stamp, 'output': str(out), 'checks': {},
              'limitations': ['Automated smoke checks only; physical gameplay and legitimate online-mode authentication require separate verification.',
                              'Audio disabled for isolated agent runs.']}
    scenarios = args.scenario or ['survival', 'creative']
    if not args.status_only:
        report['limitations'].append(
            'Multiplayer coverage is two intentionally offline local LAN clients; public-server login and gameplay remain unverified.'
            if 'lan' in scenarios else 'No multiplayer gameplay scenario selected.')
    (out / 'report.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    if args.status_host:
        try:
            report['status_ping'] = {'pass': True, 'detail': status_ping(args.status_host, args.status_port)}
        except Exception as error:
            report['status_ping'] = {'pass': False, 'error': repr(error)}
    if not args.status_only:
        if args.game is None:
            parser.error('--game is required unless --status-only is used')
        resources = args.resources.resolve()
        try:
            require(args.game.is_file(), f'game executable missing: {args.game}')
            require((resources / 'horizon-resources.json').is_file(), f'prepared resources missing: {resources}')
            with args.game.open('rb') as executable:
                digest = hashlib.file_digest(executable, 'sha256').hexdigest()
            revision = subprocess.run(['git', 'rev-parse', 'HEAD'], cwd=ROOT, capture_output=True, text=True, check=False)
            report['provenance'] = {'game': str(args.game.resolve()), 'game_sha256': digest,
                                    'game_bytes': args.game.stat().st_size, 'resources': str(resources),
                                    'source_head': revision.stdout.strip() if revision.returncode == 0 else None}
        except Exception as error:
            report['preflight'] = {'pass': False, 'error': repr(error)}
            (out / 'report.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
            print(f'Preflight failed: {error}\nReport: {out / "report.json"}')
            return 1
        for name in scenarios:
            game = Game(args.game.resolve(), resources, out / name, args.extra_arg, distance=2 if name == 'lan' else 6)
            started = time.monotonic()
            try:
                detail = {'survival': survival, 'creative': creative, 'lan': lan, 'settings': settings}[name](game)
                game.stop()
                report['checks'][name] = {'pass': True, 'seconds': round(time.monotonic() - started, 2), 'detail': detail}
            except Exception as error:
                report['checks'][name] = {'pass': False, 'seconds': round(time.monotonic() - started, 2),
                                         'error': repr(error), 'traceback': traceback.format_exc()}
            finally:
                try:
                    game.stop()
                except Exception as error:
                    report['checks'][name]['cleanup_error'] = repr(error)
                    report['checks'][name]['pass'] = False
                report['checks'][name]['launches'] = game.launches
                (out / 'report.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
            print(f'{name}: {"PASS" if report["checks"][name]["pass"] else "FAIL"}', flush=True)
    (out / 'report.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(f'Report: {out / "report.json"}')
    if 'status_ping' in report:
        print(json.dumps(report['status_ping']))
    checks = list(report['checks'].values())
    if 'status_ping' in report:
        checks.append(report['status_ping'])
    return 0 if checks and all(check['pass'] for check in checks) else 1


if __name__ == '__main__':
    sys.exit(main())
