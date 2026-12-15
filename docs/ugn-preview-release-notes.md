# UGN Worlds 0.1.0 - Preview 1 development build

Developed by UGN Studios from Horizon, under LGPL-3.0-or-later. Original upstream credits, MIT grants and third-party notices are retained.

This is a development preview. Release readiness requires physical gameplay and legitimate Microsoft account testing in addition to successful compilation.

The pinned game is Minecraft Java Edition **26.3**, native protocol **777**, with **Java 25** for resource preparation. The renderer remains the existing native Rust/wgpu renderer. The official Minecraft client, libraries, assets and matching server JAR are checksum verified by the existing preparer; none are included in the public package.

The UGN launcher selects the locally compiled fork. Its automatic upstream launcher and game updates are disabled. Microsoft ownership verification remains required. A UGN-owned Minecraft-approved Azure application client ID must be configured as `HORIZON_MSA_CLIENT_ID` at build time or in the environment before Microsoft sign-in is available. Never enter a password or token in developer chat.

Portable installation: extract the entire ZIP to a writable folder and open **UGN-Worlds-Launcher.exe**. Keep the included research lock and original Java exporter sources beside the executables. The launcher prepares private resources locally, with progress, and starts the included native client. Its settings, worlds and accounts use UGN directories. Existing Minecraft and Horizon installations are not migrated or deleted.

Controls: WASD move, mouse look, Space jump, Left Control sprint, Left Shift sneak, left click mine, right click place/use, E inventory, 1-9 hotbar, Escape pause, F3 diagnostics. Use Singleplayer to create a world or Multiplayer to manage servers. Java mod JARs are not native Rust mods.

Older protocol adapters are present for Java 1.20.2 through 26.2. Their presence does not establish full gameplay compatibility. Compatibility with `play.universalgaming.us`, Microsoft login, multi-client synchronization, and live Velocity/Paper gameplay must be demonstrated before being advertised as supported.

WASM code mods require an additional generated standard-library artifact that is not included in this development package. No complete mod compatibility claim is made.

No UGN Worlds installer is included. This package does not claim verified production readiness, completed manual gameplay checks, or published GitHub releases. See the local verification report generated during development for measured results.

Local development binaries use the dynamic Microsoft Visual C++ runtime. Their package includes Microsoft's signed x64 runtime prerequisite installer when required; install that prerequisite if Windows reports missing VCRUNTIME DLLs. The computer used for development already runs the baseline binaries with this runtime. CI builds link the runtime statically and validate their imports. A complete clean-computer installation test remains outstanding.

Source: https://github.com/Universal-Gaming/UGN-Worlds/tree/development/preview-1

UGN: https://universalgaming.us

Upstream attribution: https://github.com/horizon-rust/horizon

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.
