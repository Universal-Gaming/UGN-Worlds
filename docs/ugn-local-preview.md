# UGN Worlds local preview

Local preview runs the bundled UGN Worlds Preview 1 client for single-player
testing with resources already prepared on your computer. Microsoft sign-in is
separate: it does not establish game ownership or grant UGN service access, and
it does not enable local preview automatically.

## Open and play

1. Extract the **entire** `UGN-Worlds-Local-Preview-Windows-x64` folder inside
   your complete UGN Worlds Preview 1 installation. Keep its executable,
   documentation and license notices together. This launcher-only ZIP does not
   contain the game client, prepared resources or your saves.
2. Open `UGN-Worlds-Local-Preview-Windows-x64/UGN-Worlds-Launcher.exe`.
3. On **Home**, select a native UGN Worlds instance using **UGN Worlds - Preview
   1** and press **Play local preview**. That explicitly labeled click opts this
   launcher process into local testing. Choose or create a single-player world
   when the game opens.

The normal GUI exposes **Play local preview** for an eligible native preview;
you do not need a command-line flag to use that button. Merely opening the
launcher or signing in does not opt in. Close the launcher to end its process-local
opt-in. Other releases and Java instances are ineligible.

Keep the complete installation's `research-lock.json`, compatible native client,
and `SOURCE-REVISION.txt` together. The source revision must contain a full
40-character hexadecimal commit ID. The launcher rechecks existing prepared
resource readiness before starting. If resources are missing, restore the
already prepared files from your licensed local installation. This mode does
not automatically prepare, download or obtain those resources, or assert that
your Microsoft account owns them. It does not install a newer game version.

## Optional command-line use

From the complete Preview 1 installation folder:

```powershell
.\UGN-Worlds-Local-Preview-Windows-x64\UGN-Worlds-Launcher.exe --local-preview
```

The optional top-level `--local-preview` flag opts in before opening the GUI. It
can also start **Play** directly:

```powershell
.\UGN-Worlds-Local-Preview-Windows-x64\UGN-Worlds-Launcher.exe --local-preview play --world UGNLocalTest --creative
```

`--creative` applies to a newly created world. `--world` names a folder under the
selected instance's saves. For automated tests, use a fresh test world and
isolated game/launcher homes rather than your ordinary profile.

Place `--local-preview` before `play`; it is not a Play argument. With this flag,
the launcher accepts GUI startup or `play` only. Start a separate launcher
process without the flag to use other CLI commands. A shortcut may supply the
flag, but the ZIP contains no machine-specific paths or shortcuts.

If you keep the launcher outside the complete installation, set
`UGN_WORLDS_ROOT` to that installation before opening it. Moving just this
launcher folder to another computer does not supply the required game runtime
and resources.

## Local testing boundaries

Local preview is limited to the bundled native `v0.1.0-preview.1` release with
the required local provenance and prepared resources. The launcher requests the
existing game's `--developer-single-player` mode. The core client refuses
external server joins, LAN hosting, dedicated-server startup and account/session
inputs in that mode. Friend invites and compatibility-account launch options are
also unavailable. Normal compatibility-account and ownership paths retain their
independent checks outside local preview.

Native mods, launch hooks and wrappers run code with your Windows account's
rights. Local preview's core game restrictions are not an operating-system
sandbox for that code; they do not make an untrusted mod safe or prevent it from
opening its own network connections.

Use the separate [Microsoft identity guide](ugn-microsoft-auth.md) for sign-in
and local Sign Out. No UGN ownership or entitlement backend is included. Local
testing does not enable production download hosting, automatic signed updates,
multiplayer entitlement or Windows code signing. Preserve the project license,
upstream credits and all distributed third-party notices.

Builds, automated checks and actual game QA outcomes are recorded separately;
these instructions alone are not a claim of a completed playthrough or
production readiness.
