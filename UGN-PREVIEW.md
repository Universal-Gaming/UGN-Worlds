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
The original Windows baseline is preserved. Minecraft 26.3 and JDK 25 were detected, the pinned official game inputs verified, and private resources prepared successfully. Generated-resource corruption recovery restored identical bytes. Automated baseline creative, survival, save/reload, and two-client local LAN checks pass on the actual RTX 4060 Laptop/Vulkan computer.

UGN game, launcher and server source branding, local fork selection, upstream update guards, Windows runtime staging fixes, portable packaging and Windows CI are implemented. Rebuilt binary checks are recorded separately in [the verification report](docs/ugn-preview-verification.md); baseline passes must not be substituted for those checks.

The user confirmed there is no UGN Minecraft-approved Microsoft application client ID configured yet. Sign-in and live authenticated network tests are blocked until that registration is available. Ownership verification remains enforced in the launcher. No full Preview 1 completion claim is made.
