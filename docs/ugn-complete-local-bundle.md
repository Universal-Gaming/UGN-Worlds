# Complete private Windows bundle

This complete development bundle is for the account owner's Windows PC. It
contains privately prepared licensed resources and must stay local. Do not upload
the ZIP to GitHub or share it as a public game release. UGN Studios branding,
upstream notices and dependency licenses remain included.

Extract the entire ZIP into one ordinary writable folder before opening
**UGN-Worlds-Launcher.exe** at its root. Keep the `launcher`,
`compatibility-provider` and `.local` folders together with the game executables,
`research-lock.json`, source revision and notices. Running an executable directly
inside a ZIP or copying only the launcher will leave required files unavailable.

Choose **Join UGN server** for `play.universalgaming.us`. **Play local preview** is
single-player only. The existing protected compatibility account profile remains
on this PC; its account provider handles any required Microsoft reauthentication.
UGN's Microsoft profile identifies the UGN user and grants no separate game
ownership or server entitlement.

The root executable starts the unchanged launcher under `launcher/`, locates the
game in this extracted folder and selects the bundled unchanged provider. It
sets those paths for that child process only. It writes public provider path
metadata under `%LOCALAPPDATA%\UGN Worlds\BundleConfig`; it does not copy,
inspect or write credentials, account stores, tokens or user worlds. Other
provider profile paths refer to this PC's existing protected installation.

This is an unsigned development build for this PC. A different PC requires its own licensed resources and
normal provider account setup. Existing worlds remain in their original data
folders.

For automated preflight, run `UGN-Worlds-Launcher.exe --verify-bundle` and check
its exit code. Zero means the required entrypoint files, source revision and
public provider configuration are available; the command does not open the
launcher or perform account login. Complete file checksums, actual gameplay and
server connectivity are verified separately during package delivery.
