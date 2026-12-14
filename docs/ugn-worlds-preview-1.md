# UGN Worlds Preview 1

Windows x64 is the first delivery target. Both single-player and multiplayer must be verified before calling this preview playable. Preserve upstream attribution, LGPL/MIT notices and legitimate Minecraft Java Edition 26.3 ownership and resource import.

## Build and installation

- Build `cargo build --locked --release -p horizon-game --bin horizon-client` and `cargo build --locked --release -p horizon-prepare` with Rust 1.95 or later.
- Package the fork's own client, not an upstream download. The upstream launcher supports importing an unsigned local build; this is a useful interim test route before a branded launcher is ready.
- Use Java 25 and the player's owned 26.3 installation for resource preparation. Never distribute prepared resources or account credentials.
- Keep UGN Worlds saves separate from upstream profiles. Include instructions, license notices, build SHA and archive checksum.

## Required gameplay tests

- [ ] Launch to title screen and create survival and creative worlds.
- [ ] Render terrain, move, jump, mine, place blocks, use inventory and craft.
- [ ] Save, exit and reopen; confirm blocks and inventory persist.
- [ ] Authenticate using a legitimate account and connect to a compatible Java 26.3 server.
- [ ] Verify movement, block updates, chat, disconnect and reconnect with a second player; verify LAN separately.
- [ ] Test Universal Gaming's Velocity endpoint only after confirming protocol and plugin compatibility.
- [ ] Verify Windows archive on a clean machine; capture screenshots and logs, record hardware and test results.
- [ ] Apply UGN Worlds branding without removing required upstream attribution or silently replacing the fork with upstream binaries.

Compilation alone is not gameplay verification. Do not publish a qualifying Preview 1 release until both gameplay modes and the packaged launch have passed. Keep unverified artifacts labeled development builds.
