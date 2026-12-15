# UGN Worlds online preview

UGN Worlds Microsoft identity and the inherited runtime's game-service account are separate.
The purple Microsoft profile button identifies a UGN user; it does not grant game ownership
or authenticate a Java-compatible server connection. The **Join UGN server** action delegates
that connection to the separately installed, unchanged official Horizon compatibility provider,
using its normal signed-in account, ownership checks and read-once game session handoff.
The user explicitly authorized this temporary provider integration. No provider application ID,
credential, access token or refresh token is copied into UGN source or configuration.

The default destination is `play.universalgaming.us`. Its public status advertised protocol 777
and Minecraft 26.3 compatibility when checked on 2026-12-15; a status response alone does not
prove successful authenticated gameplay. See the verification report for actual connection results.
No server authentication, forwarding, whitelist or anticheat configuration is changed.

## Installation and checks

1. Keep the UGN launcher and its notices together. Keep the existing full preview installation
   and its privately prepared resources. This is an unsigned development build.
2. Install the unchanged official provider from its signed release metadata. This integration
   accepts version 0.2.110, executable SHA-256
   `4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c`.
   UGN never downloads or substitutes a different provider automatically.
3. Use an isolated provider profile and its ordinary Microsoft account sign-in. The provider
   must report a valid account that owns Minecraft Java. UGN's independent OIDC login does
   not satisfy that requirement. Complete any browser consent or reauthentication yourself.
4. Install the matching base `nightly-2026-12-13-7ec3f5b` using the provider's supported CLI.
   Import the actual compiled UGN executable with
   `import-build PATH --version nightly-2026-12-13-7ec3f5b --trust-unsigned --json`.
   Use its byte-identical `horizon-client.exe` alias: the provider requires that filename
   prefix for a plain executable as well as its embedded game identity and platform format.
   Pin the returned `imported-...` version on a fresh native instance. Prepare only that UGN
   import from the account owner's licensed resources. The upstream base is not the UGN game.
   After verifying the complete self-contained UGN import, use the provider's supported
   `remove nightly-2026-12-13-7ec3f5b` command in this isolated profile. Keep only the pinned
   UGN import installed before using **Manage online account**: the provider GUI automatically
   reuses resources and warms installed clients, including an otherwise unprepared base.
5. Keep automatic version installation and pruning off. Leave native mods, launch wrappers,
   hooks, extra game arguments and instance environment overrides empty for this integration.
6. Put a private `UGN-Online-Provider.json` beside the UGN launcher, or point the process-only
   `UGN_ONLINE_PROVIDER_CONFIG` variable at its absolute path. This configuration has local
   paths and public integrity pins only. Never add credentials to it or commit a real profile.
7. Open Home or Multiplayer in the UGN launcher and choose **Join UGN server**. Provider
   startup is reported separately from successful connection. A provider failure gives a
   sanitized error and leaves local preview and Microsoft identity available.

The configuration uses schema `version: 1`. Absolute path fields are `provider`, `launcher_home`,
`game_home`, `location_file`, `xdg_data_home`, `xdg_config_home`, `xdg_cache_home`, `trash`,
`clipboard` and `desktop`. Integrity/selection fields are `provider_sha256`, `game_sha256`,
`imported_tag`, `base_tag` and `instance`. Unknown keys are refused. Paths are kept separate
from the main UGN identity cache and from existing user worlds. Use the provider's supported
data relocation tool if a short Windows path is needed; do not manually copy account stores.

Before launching, UGN verifies the provider pin and file bytes, imported game bytes and public
import record, instance selection and compatible clean settings. It passes arguments directly
without a command shell and removes inherited game/authentication overrides. Token caching,
ownership checks, renewal and the session handoff remain inside the unchanged provider.
Join also checks the provider's public saved-server list: a display-name alias cannot redirect
the requested hostname to another destination. Account management remains available to repair
the account through the normal provider UI. It refuses if any other installed game version
could be warmed automatically; it never opens a profile with an unpinned game in that set.
Sign Out in the UGN profile clears only UGN credentials; the compatibility provider manages
its own account sign-out. Future first-party UGN entitlements still require a separate backend.

## Title screen and local preview

The updated native title uses UGN's cosmic artwork, responsive controls and direct access to
worlds, Multiplayer, Settings, Resource Packs and About/Credits. Existing notices are preserved.
See [visual asset provenance](ugn-visual-assets.md) for the artwork and its hashes.

**Play local preview** remains an explicit single-player test path. Its actual game invocation
disables external connections, LAN hosting and online account/session behavior. The title
explains this restriction and disables Multiplayer in that mode. Use the separate online
action to start a normally authenticated game through the approved provider.

Provider import and Play arguments follow its
[documented commands](https://github.com/horizon-rust/horizon/blob/8ac3dd0a8323ec54f484df08bb8affe2a60e5b4c/docs/launcher-commands.md).
Microsoft identity remains [a public desktop PKCE flow](ugn-microsoft-auth.md), with no secret.
