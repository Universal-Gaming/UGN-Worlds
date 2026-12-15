# UGN Worlds Preview 1 verification

Recorded December 14, 2026 (Pacific time). Local evidence directory names use UTC, so these runs begin with `20261215`.

## Build under test

The baseline gameplay checks below used the original Windows client, before the UGN-branded rebuild. Its recorded source revision is `43df41fcc4f2041720bd842bb0e2a62b50089b5c`. Results for the final rebuilt UGN client are recorded separately below.

The baseline `horizon-client.exe` SHA-256 was independently calculated and matches the supplied checksum file:

```text
88ad55d490e3f43462e6669fb4e24977eec8d2b364697486dbbeab02698c848d
```

The first UGN-branded client build completed in 26 minutes 46 seconds and the first launcher release build in 21 minutes 45 seconds on this computer. Windows metadata reports UGN Worlds / UGN Worlds Launcher, UGN Studios, and Preview 1 version 0.1.0. The native client, preparer, control tool and dedicated-server supervisor are Windows x64. The final native incremental rebuild completed in 7 minutes 6 seconds after review corrections; its actual regression results are recorded below separately.

## Actual Windows test environment

| Component | Observed value |
| --- | --- |
| OS | Windows NT kernel 10.0.26300; display version 26H2 |
| CPU | Intel Core i7-13620H, 16 logical processors |
| Physical RAM | 15.71 GiB usable |
| GPU | NVIDIA GeForce RTX 4060 Laptop GPU |
| GPU memory / driver | 8,188 MiB / NVIDIA 610.78 |
| Graphics backend | Vulkan, discrete NVIDIA device |
| Display reported by client | 3440 × 1440, 100 Hz |
| Rust / Cargo | 1.100.1, stable x86_64-pc-windows-msvc |
| Windows compiler tools | Visual Studio Build Tools 2026; MSVC 14.51.36231 |
| Windows SDK | 10.0.26100.0 |
| Resource preparation JDK | Java 25.0.4.1 |
| Default PATH Java | Java 21; preparation explicitly selects Java 25 |

These are measurements from the test computer, not minimum specifications or recommended settings for other machines.

## Game resources

The installed official Java Edition **26.3** version metadata and the repository pin both require **Java 25**. The native game protocol is **777**; the saved-data version is **5023**.

The installed client JAR's SHA-1 was verified as `e877b6a07acd633fb3bb475002175cec036e7b87`, matching its version metadata. The matching server JAR pin is `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c`. All 5,147 files referenced by the installed asset index `34` existed, including its 4,961 sound objects.

The existing resource preparer completed, copied 4,962 sound files (377.3 MB), and its resource check exited successfully. The private prepared resources are under `.local/horizon-client/26.3/`. Gameplay then reached generated worlds instead of the original missing-resource screen. No game assets or account data are included in the public source or release package.

A backed-up private `render-definitions.json` was replaced with an empty object. The existing preparer detected the changed output, regenerated face-visibility definitions, and restored its exact original SHA-256, `8e4c1287d5391b68f5ea908b56881164bf7eeb5d52fbbe25a27c4d4f59ed75fa`. The repair run completed preparation in 17.3 seconds, reused imported game files and unchanged exports, and copied/verified sounds. Evidence: `.local/ugn-recovery/repair-report.json`. Official Minecraft files and player worlds were untouched. The preparer's lightweight `--check` checks completeness and versions, rather than hashing all prepared contents; the full preparation path performs repair.

## Automated baseline gameplay results

All runs used fresh isolated QA homes and saves under `.local/ugn-qa/`, explicit prepared-resource paths, and the existing authenticated localhost control transport. Audio was disabled. Rendering ran offscreen on the actual NVIDIA/Vulkan device at **960 × 540**, with an explicit **60 FPS cap**. Singleplayer used render distance **6**; LAN clients used **2**. Screenshots came from the real renderer and were visually inspected.

| Scenario | Result | Observed behavior |
| --- | --- | --- |
| Creative | PASS, 37.71 s | Generated a fresh world; sprinted 3.03 blocks; jumped; placed stone; mined it; placed it again; saved and exited; reopened with the stone block, 16-stone inventory, and creative mode intact. |
| Survival | PASS, 28.34 s | Created a world through its menus; mined a birch log; collected it; crafted four planks through the inventory's 2 × 2 grid; placed a plank; dropped one; saved and reopened with the placed plank and two remaining inventory planks intact. |
| Local multiplayer | PASS, 22.48 s | Two native clients shared an intentionally offline local LAN world; both player names appeared; host placement reached the guest; guest mining reached the host; a server-given seven-diamond inventory arrived; chat and pig entity updates arrived; disconnect/reconnect retained the diamonds and removed block. |

The creative and LAN scenarios explicitly prepared small stone-floor and clear-air fixtures using commands in their scratch worlds. Block placement and mining assertions used actual gameplay actions after fixture setup. The successful survival run completed the upstream survival scenario without the optional placement fixture fallback.

An earlier survival attempt failed because none of the upstream scenario's eight nearby placement candidates was free in dense vegetation. Mining, pickup, and crafting had already succeeded. That failure remains recorded separately; it was not relabeled as a pass. The later fresh run passed. The QA tool retains the original error and records every explicit fixture command if that precise placement fallback is used in a future run.

Local evidence, relative to the source checkout:

- `.local/ugn-qa/20261215T015302.701309Z/report.json`: successful creative run, with `creative/creative.png` and `creative/reloaded.png`.
- `.local/ugn-qa/20261215T015349.763889Z/report.json`: initial survival placement-candidate failure.
- `.local/ugn-qa/20261215T015530.652373Z/report.json`: successful survival and LAN runs, with `survival/survival.png`, `survival/reloaded.png`, `lan/host.png`, `lan/guest.png`, and `lan/guest-reconnected.png`.

Each run retains command transcripts, private scratch saves, logs, and smoke reports. These evidence directories can contain machine-specific paths and private prepared data; they are not public package inputs.

## Short performance samples

| Baseline scene | Sample | Average FPS | Frame p95 / p99 | CPU average | GPU average |
| --- | --- | --- | --- | --- | --- |
| Creative after reload | 301 frames / 5.016 s | 60.006 | 17.030 / 17.117 ms | 1.682 ms | 0.675 ms |
| Survival after reload | 301 frames / 5.016 s | 60.004 | 17.045 / 17.218 ms | 1.672 ms | 0.628 ms |

These are short, stationary, capped smoke samples while development builds were running. They do not measure maximum FPS, long-distance travel, representative server load, or sustained frametime stability. They establish that these tested scenes rendered and advanced consistently during the sample.

## Public network status and protocol limits

The read-only Java status request to `play.universalgaming.us:25565` succeeded. It advertised **protocol 777**, version name **`Velocity 1.7.2-26.3`**, and **0 / 420** players. Connection plus status response took **297.39 ms**. No login, chat, join, account authentication, or gameplay packet was sent. Local evidence is `.local/ugn-qa/20261215T015306.299062Z/report.json`.

The advertised protocol matches the native client's pinned protocol. A status response does not identify every Paper backend, establish backend configuration, or verify login, secure chat, plugin behavior, resource packs, movement checks, or server switching. Compatibility with this live network remains **unverified**. The live network was not modified.

The actual source contains these recognized adapters:

| Protocol | Release family |
| --- | --- |
| 777 | Native 26.3 |
| 776 | 26.2 |
| 775 | 26.1, 26.1.1, 26.1.2 |
| 774 | 1.21.11 |
| 773 | 1.21.9, 1.21.10 |
| 772 | 1.21.7, 1.21.8 |
| 771 | 1.21.6 |
| 770 | 1.21.5 |
| 769 | 1.21.4 |
| 768 | 1.21.2, 1.21.3 |
| 767 | 1.21, 1.21.1 |
| 766 | 1.20.5, 1.20.6 |
| 765 | 1.20.3, 1.20.4 |
| 764 | 1.20.2 |

The client selects older adapters from the status response by default and still needs its prepared 26.3 resources. Adapter presence does not establish complete compatibility. The upstream [older-server documentation](native-client.md#older-servers) records remaining item-component, movement/combat, and older online-login/chat limitations. This work did not run complete online playthroughs for those adapters. Fabric or Forge Java mods are not native Rust mods.

## Outstanding verification

The fork's own Minecraft-approved Microsoft application client ID is **not configured**, as confirmed by the user. The launcher requires `HORIZON_MSA_CLIENT_ID` at build time or in its environment before Microsoft sign-in can be available. Microsoft authentication, legitimate ownership verification, session renewal, and online-mode joining remain blocked and unverified. No password or account token was requested or captured in these test reports.

The following also remain pending at this recording:

- Dedicated-server process lifecycle and native client connection; LAN results do not cover the supervisor.
- Fullscreen and widescreen menu review, graphics preset changes, sound, extended gameplay, hardcore, weather, swimming, dimensions, and long-session stability.
- Human physical-input gameplay verification on the computer.
- GitHub workflow execution and published artifacts; no workflow-run pass is asserted here.

Preview 1 is not fully verified until the remaining required gates pass. No production-readiness or complete gameplay-parity claim is made.

## Final branded rerun

The following command was run against the final rebuilt native executable:

```powershell
python tools/ugn_preview_smoke.py --game target/fast/horizon-client.exe --scenario survival --scenario creative --scenario lan --scenario settings
```

The tool creates a unique retained evidence directory. Its current version records executable SHA-256, source HEAD, launch timing, control API identity, per-scenario outcomes, fixture commands when used, screenshots, transcripts, and shutdown failures. A report generated by the baseline executable cannot substitute for this final branded run.

The additional `settings` scenario opens About & Credits through the real title widget, navigates to Settings, changes the FOV through its slider, applies render-distance and cloud settings, opens the graphics page, and verifies persisted values after restarting without a render-distance command-line override. Its observed results follow.

The initial branded executable, SHA-256 `83ded73d90b72dd8295ec14c2490f709152a7efaddd8ad4504e5e1cc4fdc6737`, passed survival (62.31 seconds), creative (24.75 seconds), and two-client local LAN (19.36 seconds). Evidence: `.local/ugn-qa/20261215T021622.279708Z/report.json`. The title screenshot was visually inspected and shows the UGN name, studio, preview version and About & Credits link.

Its first settings check falsely required an `options` screen label: startup options deliberately remain in the `title` container. The corrected check verifies the actual registered widgets and rendered frames. It passed in 10.79 seconds, including FOV 90, render distance 4 and fast clouds after restarting without an overriding distance argument. Evidence: `.local/ugn-qa/20261215T021951.186804Z/report.json`. Visual review then found two inherited graphics labels, corrected in source before the final incremental rebuild. Original failed reports remain retained.

The initial branded survival sample measured 59.998 FPS with a 60 FPS cap, p95 17.100 ms, p99 17.164 ms, CPU average 1.414 ms and GPU average 0.524 ms. This was a 5-second, 960 x 540, render-distance-6 smoke sample during background builds. It is not a general benchmark or an improvement claim.

Technical diagnostic markers such as `Horizon: first frame` and `Horizon renderer:` remain because the launcher parses them for launch progress and recovery. UGN startup, window, UI, executable and crash-header branding do not change those compatibility contracts.

### Final native client results

The final executable is **176,749,568 bytes**, SHA-256 **`494b124f7dc7a4200616d878b69296c7b93536428885361b3c776f5a013b86ac`**. Its QA provenance records source HEAD `9e7b833b9303ab89ffc7b340f41d4c988ccd32f3`. The retained report is `.local/ugn-qa/20261215T023159.937900Z/report.json`.

| Scenario | Final result | Scope |
| --- | --- | --- |
| Survival | PASS, 73.33 s | Menu world creation, birch-log mining and pickup, inventory UI crafting, actual survival plank placement, save/reopen with the placed plank and three remaining planks intact. |
| Creative | PASS, 23.46 s | Generated world, sprint movement and jump, placement, mining, save/reopen with block, inventory, and creative mode preserved. |
| Local multiplayer | PASS, 15.49 s | Two intentionally offline native LAN clients; player list, block updates both directions, inventory, chat, pig entity synchronization, disconnect/reconnect with inventory and block state preserved. |
| Settings | PASS, 7.96 s | Real About & Credits and Settings widgets, FOV slider, graphics screen, and FOV 90/render distance 4/fast-cloud persistence after a restart without a distance override. |

The final survival run encountered the previously documented dense-vegetation placement-candidate limitation. Its report retains the original `no free spot` error and the two explicit commands used to prepare a 15-block stone floor and clear its surrounding placement space. Mining, pickup, and inventory crafting had already passed without those commands; the subsequent actual survival placement consumed one crafted plank. The fixture is an isolated QA setup, not a claim that the eight-candidate pathfinding/placement heuristic succeeded in that terrain. The final fallback path did not run the upstream item-drop step; that step passed in the earlier baseline survival run.

Actual final screenshots were visually inspected. `settings/graphics-settings.png` now shows **UGN Worlds** and **UGN Preset** where the earlier screenshot showed the inherited Horizon labels. `survival/survival.png` shows the placed birch plank and live health, hunger, and inventory HUD. Other captures, command transcripts, initial/reload logs, saved worlds, and smoke reports remain in the same private evidence directory.

| Final scene | Sample | Average FPS | Frame p95 / p99 | CPU average | GPU average |
| --- | --- | --- | --- | --- | --- |
| Survival after reload | 300 frames / 5.000 s | 59.996 | 17.063 / 17.218 ms | 1.222 ms | 0.463 ms |
| Creative after reload | 301 frames / 5.016 s | 60.002 | 17.112 / 17.170 ms | 1.159 ms | 0.435 ms |

Both samples retained the 60 FPS cap, 960 x 540 resolution, render distance 6, and disabled audio. Background development builds were running. The first control endpoint became ready in 39.78 seconds; subsequent launches in this run took 3.16 to 4.39 seconds to answer control requests. These are observed launch-to-control timings, not world-ready measurements or stable startup benchmarks. No performance improvement is inferred from comparing the short samples.

All four automated scenarios passed on this final hash. Microsoft sign-in/ownership verification, live Velocity/Paper play, manual physical-input gameplay, audio, and extended feature coverage remain outstanding as listed above.

## Focused unit results

The focused library run compiled the test executables, then reported **58 preparer tests passed, 0 failed, 15 ignored**. The server library initially reported **201 passed, 5 failed, 47 ignored**. One failure was the generated server reference becoming stale after the intentional help and default-MOTD changes. The existing reference test regenerated `docs/api/server-reference.md` with `HORIZON_WRITE_DOCS=1`, then passed again with writing disabled.

The server-launch library initially reported 38 passed and one failed because the hosting guide still showed the previous default MOTD. Updating that documented native default to `UGN Worlds - Preview 1` resolved the mismatch; a complete serial rerun reported **39 passed, 0 failed, 0 ignored**. Vanilla server-properties import semantics remain unchanged.

The four other server-library failures reproduced when run individually with one test thread:

| Test | Serial observation |
| --- | --- |
| `api::tests::a_backup_rejects_control_errors_while_startup_is_finishing` | Expected save-off/save-on control commands; recorded an empty command list. |
| `events::tests::reconnect_after_control_timeout_resumes_the_event_cursor` | Accepted-socket `read_line` failed with Windows error 10035, `WouldBlock`. |
| `proxy::session::tests::a_send_the_client_does_not_take_is_cut_at_the_deadline` | Cut took 1.818 seconds against the existing 1.5-second bound. |
| `proxy::session::tests::a_stalled_disconnect_is_cut_though_the_session_is_already_marked_ended` | Cut took 1.786 seconds against the existing 1.5-second bound. |

The control-test fixtures use nonblocking listeners without restoring the accepted streams to blocking mode. Windows socket inheritance is a plausible explanation for the first two failures. The proxy results are consistent with stalled sends waiting near their two-second socket timeout despite shutdown. These are limited diagnoses from serial execution and inspection of unchanged networking paths; a clean upstream comparison was not compiled or measured. No networking implementation or test assertion was changed to obtain a pass. No complete server-library pass is claimed.

Retained logs and the serial classification are in `.local/ugn-server-qa/serial-units-20261214-182948/verification.json`, including the reference regeneration/check, each failing networking test, the initial server-launch failure and its complete passing rerun. These server evidence-directory names use the host's local date/time, unlike the UTC gameplay evidence names above.

## Dedicated supervisor CLI checks

The refreshed `target/fast/horizon-server.exe`, built from source commit `9e7b833b9303ab89ffc7b340f41d4c988ccd32f3`, has SHA-256:

```text
0a42e3e8925bae98d07450d74acab70e5e89d7d44bfd1ae2e71645751eb05465
```

Five CLI checks passed in a new isolated home, with audio, telemetry and self-update disabled and `HORIZON_EULA=false`:

| Check | Actual result |
| --- | --- |
| `--version` and `--help` | Exit 0; display UGN Worlds, Preview 1 and the unavailable-remote-update guidance. |
| Empty native `server.toml`, then `config --json` | Exit 0; compiled defaults report `UGN Worlds - Preview 1`, online account checks enabled and whitelist enabled. This does not import vanilla properties. |
| `init --yes` without EULA consent | Exit 1 with the agreement refusal; writes `eula=false`, creates no world and does not complete server configuration. |
| `update --check` from the portable layout | Exit 1 with the UGN remote-update refusal and trusted-local-archive instructions, before installation discovery or distribution fetching. No distribution state was created. |

Evidence, stdout/stderr, exit codes, timings, source revision and executable hash are in `.local/ugn-server-qa/final-cli-20261214-183229/report.json`. The earlier legacy update error and the correct vanilla-import behavior remain separately recorded under `.local/ugn-server-qa/20261214-181416-760/`; they are not presented as final-binary failures. No EULA was accepted, no server was started and no public-network request was made in these CLI checks. Dedicated gameplay and supervisor lifecycle verification remain outstanding.

## Repository review gate

`tools/pr_ready.py --base 43df41fcc4f2041720bd842bb0e2a62b50089b5c --quick` was attempted. Public tree, repository hygiene, layers, health, test-stand-in and scoped-review checks passed. The broad gate reported 14 existing formatting failures and an existing 16-name export list against a 15-name policy in untouched `horizon-mod-vocab` files. A newly introduced launcher URL-placement violation was corrected by moving UGN addresses into `horizon-addresses`; the address check then passed. The broad run was stopped after those known gate failures while focused build/gameplay/unit verification continued. No full repository lint/test pass is claimed.

## Final launcher verification

The final release launcher is 84,342,784 bytes, SHA-256 `f1ce92b278ec53c162d79d6b7c1ee9558869c986aa71c222104ce957acc95b4c`. Windows metadata names UGN Worlds Launcher, UGN Studios and Preview 1, file version 0.1.0.0. Its final release build completed without warnings or errors.

All six preview regressions and seven existing theme tests passed on the implementation before the last wording-only review. These cover local binary selection, required installation metadata, relative path handling, refusal of upstream game downloads, Windows runtime payload staging, refusal of the incomplete inherited installer, palette contrast, and saved appearance behavior. Address placement and whitespace checks passed. Actual window capture then found two old product-name sentences in both sign-in renderers. Those and adjacent product descriptions were corrected, with no behavioral changes; the final normal release was rebuilt and its window was visually checked again. No full unit recompilation was claimed for that final text-only correction.

Actual CLI checks recognized and selected local `v0.1.0-preview.1`, printed version 0.1.0, found Java 25.0.4.1 while PATH selected Java 21, and refused Play with exit code 1 because no legitimate Microsoft owner was signed in. No browser or game was launched by that refusal. This verifies the ownership gate, not Microsoft authentication or authenticated end-to-end Play. Evidence: `.local/ugn-launcher-qa/final-binary.json`, `preview-tests.log`, `theme-tests.log` and `cli/`.

The Windows workflow retains diagnostic development packages even when a test fails, then explicitly fails its review gate. Uploading a development artifact does not represent a passing test suite or release approval.

## Portable package and actual local launch

The public portable ZIP is `UGN-Worlds-0.1.0-Preview-1-Windows-x64.zip`, with a companion SHA-256 file and per-file inventory. A clean extraction verified all 460 packaged file checksums, Windows x64 binaries, required license texts (including font licenses), matching tested game/launcher hashes, local version selection, and ownership refusal. The public preparer correctly reports no prepared resources: Minecraft assets, JARs, accounts, credentials and worlds are excluded. After the final wording-only launcher rebuild, the public archive is refreshed and its final inventory is recorded in `.local/ugn-package-qa/verification.json`.

A separate private local installation was created under `%LOCALAPPDATA%/Programs/UGN Worlds Preview 1`. Its privately prepared Minecraft cache passed the installed preparer's completeness check. Desktop and Start-menu shortcuts point to the Rust launcher. Worlds and settings use `%APPDATA%/ugn-worlds`; launcher information uses `%APPDATA%/ugn-worlds-launcher`. The public ZIP contains none of those private installed resources or profiles. No UGN installer executable is produced.

The installed native client was visibly launched into a fresh **UGN Preview World** in survival, at 1280 x 720 and render distance 8. The game reported `playing`, a real player at `[4.5, 65, 5.5]`, and a responding UGN Worlds window. Its own rendered screenshot shows generated terrain, the player hand, health, hunger and hotbar. Logs identify NVIDIA RTX 4060 Laptop/Vulkan, hardware autotuning, and Realtek stereo audio initialization at 48 kHz. This establishes audio-device initialization, not a human audible-sound check. The game is left open for the user.

The corrected installed launcher also opened and was captured independently through its own window, without desktop capture. Its UGN title and sign-in product text were visually inspected; its missing application-registration error remains explicit. Evidence: `.local/ugn-live-session/launcher-final.png`, `first-world.png`, `installation.json`, `game-launch.json` and `world-ready.json`. Human physical-control feedback was requested; it is not inferred from automated input or from an unanswered question.

## Dedicated initialization and EULA refusal check

This is a configuration/refusal check, not a running dedicated-server gameplay check. Use a new isolated directory and the rebuilt native game executable. Pass explicit `--game-dir` and `--home` paths; set `HORIZON_HOME`, `HORIZON_LAUNCHER_HOME`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, launcher trash/clipboard/desktop paths to that scratch directory, and `HORIZON_LAUNCHER_NO_SELF_UPDATE=1` and `HORIZON_NO_AUDIO=1` in the child process environment.

First invoke the game with:

```text
--resources <prepared-resource-directory> --game-dir <fresh-scratch-directory> --home <scratch-home> --dedicated --nogui --initSettings
```

Capture stdout/stderr and the exit code. Verify that `server.properties` and `eula.txt` were created, that the EULA value is `false`, that no world was generated, and that the process exited. Then rerun the same command without `--initSettings`, retaining a second log. Verify the explicit EULA-agreement refusal message and that it exits without opening a world or a listening game server. A refusal may exit successfully because it is a handled startup condition; the refusal text and unchanged files are the assertions. Do not change the EULA to `true` as part of this check.

The native dedicated initialization and refusal checks passed on the initial branded hash above. `--initSettings` exited 0 in 0.128 seconds with `server.properties` and `eula=false`; a second invocation exited 0 in 0.129 seconds with an explicit EULA-agreement refusal. No world files were generated and the EULA bytes remained unchanged. The scratch configuration used loopback and port 0. Evidence: `.local/ugn-dedicated-qa/20261215T022127.822006Z/report.json`. No terms were accepted and no public server was started. A dedicated server that accepts connections and the supervisor lifecycle still require separate verification.

The same two checks were repeated on final native SHA-256 `494b124f7dc7a4200616d878b69296c7b93536428885361b3c776f5a013b86ac`. Initialization passed in 0.082 seconds and EULA refusal passed in 0.095 seconds, both with exit code 0. `eula=false` remained byte-identical and no `level.dat` or region files were generated. Loopback and port 0 constrained the scratch setup. Evidence: `.local/ugn-dedicated-qa/20261215T023233.952400Z/report.json`, with separate initialization/refusal logs. This remains a configuration/refusal check; it does not establish running dedicated-server gameplay or supervisor lifecycle correctness.
