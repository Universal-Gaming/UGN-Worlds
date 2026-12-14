# UGN Worlds — Preview 1

Independent UGN Studios fork of Horizon; not affiliated with Mojang or Microsoft. Preserve LICENSE, upstream credits and third-party notices. Minecraft Java Edition 26.3 ownership and locally prepared assets remain required.

## Build and release gates
- Establish baseline with Rust 1.95 or newer (workspace manifest), JDK 25 for local asset preparation, and Windows x64 MSVC tooling.
- Build native game, preparer and dedicated server; audit launcher endpoints, update signatures, telemetry and authentication before distributing a branded launcher.
- Keep upstream main intact; isolate UGN profile and saves; never package proprietary assets or credentials.
- Verify fresh world, save/reload, survival, creative, multiplayer, resource packs and clean installation. Test on Windows hardware before calling the preview playable.
- Publish checksums and source revision with verified binaries only.

## Website
Separate responsive cosmic navy/purple/cyan site with searchable player wiki, developer and server guides, downloads, roadmap and attribution. Mark unverified features and downloads clearly.

## Status
Baseline source inspected; compilation, branding, deployment and gameplay verification pending.
