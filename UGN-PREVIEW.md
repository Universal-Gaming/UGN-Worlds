# UGN Worlds — Preview 1

Independent UGN Studios fork of Horizon; not affiliated with Mojang or Microsoft. Preserve LICENSE, upstream credits and third-party notices. Normal Java, upstream-release and online compatibility paths retain their Minecraft Java Edition ownership checks. The explicit [local preview testing mode](docs/ugn-local-preview.md) allows account-free single-player testing of the bundled native preview using already locally prepared, licensed resources; the game blocks external joins, LAN hosting and dedicated-server use in that mode. This exception does not supply independent game assets or grant online UGN access.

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

UGN Worlds identity sign-in uses the separate public Microsoft application ID
`0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`, authorization code with PKCE, and protected
Windows credentials. Its [configuration and acceptance guide](docs/ugn-microsoft-auth.md)
records the required Entra settings and remaining interactive checks. Live
personal-account consent/MFA, app-registration configuration and authenticated
UGN service access are not established by automated tests.

This identity registration is not a Minecraft Services approval and is not
assigned to the legacy `HORIZON_MSA_CLIENT_ID` flow. Existing Horizon compatibility
ownership/resource gates remain enforced independently. No UGN entitlement
backend, production update signing, or full Preview 1 completion is implied.
