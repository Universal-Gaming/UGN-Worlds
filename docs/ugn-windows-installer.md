# UGN Worlds Windows installer

`UGN-Worlds-Setup-Windows-x64.exe` is a self-contained, per-user Windows x64
development installer. It opens the existing UGN setup wizard, installs every
checksum-verified public runtime file, creates Start menu and optional desktop
shortcuts, and registers an uninstall entry. The game installs per user. If the
required Microsoft Visual C++ runtime is missing or older, setup runs the included
Microsoft-signed runtime installer; Windows can request administrator approval
for that prerequisite. Existing unowned or modified files are preserved. Close
the game before updating.

The installer contains the UGN launcher, native UGN game, preparer, control and
server helpers, graphics runtime, original compiled resource exporters, unchanged
Horizon 0.2.110 compatibility provider, and license notices. It does not contain
Mojang game data, prepared licensed resources, credentials, account stores, worlds
or one particular user's paths. Internet access is needed for first-run setup.
This remains an unsigned development preview.

## First run

1. Open **UGN Worlds Launcher** from the Start menu or desktop.
2. Choose **Set up UGN Worlds**. Sign in through the unchanged compatibility
   provider using an account that owns Minecraft: Java Edition, then close that
   provider window. The inherited compatible runtime requires this separate
   account; UGN's own Microsoft profile is not an ownership entitlement.
3. Existing compatible game files are detected automatically. **Detect game files**
   checks again; **Browse game folder** selects a custom location. The status shows
   what was found and whether files are incomplete. Finding files does not prove
   ownership. Compatible prepared UGN resources and hash-verified Minecraft Java
   26.3 files can be reused; other versions are not treated as ready.
4. Choose **Finish online setup**. The provider validates ownership, reuses verified
   local files, obtains missing resources and any required managed Java runtime,
   and prepares the pinned UGN game. Downloads can take time; failures can be retried.
5. Choose **Play UGN Worlds** to open the normal title with Singleplayer and
   Multiplayer. **Join UGN server** connects directly to `play.universalgaming.us`.

**Play local preview** remains a separate, optional single-player development
path. It deliberately disables Multiplayer. Save and quit a running local
preview before opening the online game. A nonzero online-game/provider exit is
reported by sanitized exit code; it is not automatically classified as an
expired sign-in. Provider output and authentication tokens are never logged by
this integration.

The provider handles normal Microsoft account sign-in, refresh and ownership
checks. No provider application ID or credentials are copied into UGN. UGN's
independent Microsoft PKCE identity remains separate. No game-server access
controls are weakened or changed.

Detection reads known installation locations and validated custom folders. It
does not scan entire drives, run programs from discovered folders, or copy accounts
or worlds. Original installations remain unchanged. Compatible partial installs
can supply verified files while missing or damaged ones are obtained normally.
Prepared-resource reuse excludes the cache bound to an older installation path.
Only public folder-selection metadata is saved in the online profile.

For read-only diagnostics, run `horizon-launcher.exe --json game-files`.
`game-files --folder PATH` validates and remembers a custom folder. Neither
command signs in or grants online access.

## Launcher updates

Preview 4 and later check the official UGN-Launcher `downloads/windows.json`
over HTTPS in the background at startup. The status bar shows **Up to date**,
offers a newer version with **Update launcher** and **Not now**, or shows a
retryable connection error. **Check for updates** checks again. A failed check
does not stop play. **Update launcher** opens the complete Windows installer in
the default browser. Save and quit the game, close the launcher, then run setup
to update the existing installation. Existing worlds and protected sign-in data
are retained. Preview 3 and earlier need this new installer once to gain the
startup checker.

The launcher validates the release schema, semantic version, platform, installer
filename, checksum, size, source revision and exact official GitHub URLs. It does
not silently download or execute an installer, nor replace UGN with an upstream
Horizon build. The published SHA-256 is available for manual verification; merely
checking metadata does not verify downloaded installer bytes. This remains an
unsigned preview. `horizon-launcher.exe --json check-updates` (or `update --check`)
provides the same read-only check. `UGN_LAUNCHER_NO_UPDATE_CHECK=1` disables the
automatic check for isolated/offline testing; manual checking remains available.

## Publishing an update

Set the next launcher version in `packaging/ugn-worlds-version.txt`. Build, test
and commit the launcher, then package the matching full installer. Upload the
installer, corresponding tracked-source ZIP, checksums and canonical Windows
metadata to a new UGN-Launcher release before updating the website. Update
`downloads/windows.json` and the download card together only after all release
assets are publicly available and their hashes match. Keep the v1 metadata fields
stable so installed launchers can read future releases. Android must use the same
release version when a functioning, tested Android port becomes available.

## Packaging and source

Build the launcher with the existing x64 MSVC build and static CRT. Run the strict
compiler checks and targeted launcher tests, then commit the verified source.
`tools/package_ugn_windows_installer.py` stages only explicit public inventories
and verifies binary architecture, dependency names, game/provider pins, original
exporter classes, every file SHA-256 and the payload ZIP CRCs. A full 40-character
source revision and a clean tracked working tree are required.

The payload layout is `payload/` plus `UGN-Public-Payload.json`, whose schema is
`{version:1, source_revision:COMMIT, files:{RELATIVE_PATH:SHA256}}`. The installer
appends that ZIP to the launcher and adds a bounded offset/size/SHA-256 footer.
The Rust entrypoint verifies and extracts it into a fresh temporary directory,
starts the setup wizard from its bare executable prefix, forwards arguments and
returns the child's exit code. Paths, file types, size limits and inventory
hashes are checked before installation. The checksum detects corruption; this
unsigned preview does not claim publisher-signature verification.

An installed-file inventory limits uninstall to unchanged files owned by this
installation. World and account data are preserved by default. Runtime/profile
configuration is public metadata generated separately on each PC; it never
belongs in the release payload.

Publish the verified installer, checksum list, release metadata and corresponding
source archive as UGN-Launcher release assets. Keep its website's download URL,
byte count, SHA-256 and source revision synchronized with those exact artifacts.
Keep existing workflows unchanged. The unchanged provider's source and notices
remain linked in `compatibility-provider/SOURCE.txt`.
