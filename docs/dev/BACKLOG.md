# Backlog

Everything asked for so far, in one list. `[x]` done (commit), `[~]` in the build but waiting on a test run, `[ ]` open. New asks go to the bottom of their section.

## From the 12:00 test (2026-12-16), in order

Measured in session 2 (`..\recordings\2026-12-16_1136`): 65-77 FPS in busy streets (3,000-6,700 draws a frame), 90-99 in lighter ones; the card 94-97% busy at only ~175 W of 360 W, 52 C, fans 30%; Reflex sleeping 5-8 ms a frame; translation 3.5 ms prep plus 2-4 ms waiting on list translation.

- [ ] Card time by kind of work and the idle between lists: `gpu-timing.cmd` (LARP_CARD_TIMES), a busy street, 2-3 minutes. Decides what the translation fix is.
- [ ] Cut the biggest card cost it shows (barriers, serial lists, idle between submissions).
- [ ] Cut the stutters: list-translation waits of 74-429 ms and a 125 ms pipeline wait at world load (11:54:37, 11:57:17).
- [x] Keep the game on the X3D cache die (`LARP_ONE_DIE`, launcher switch on by default; 4367c7b, 44bfef7). Pinned by hand: 0.78 ms of translation per thousand draws, from 1.04.
- [ ] Test Upscaler mode Performance against Quality in the same street: shows whether resolution or translation holds the card.
- [ ] Log: host view heap past slot 606,782 reads null on NVIDIA (title heap 1,245,184, host 1,000,000 less 393,216 list slots). Measure the highest slot the title writes in busy scenes (diagnostics build) before changing the split.
- [ ] Log: indirect draws dropped once per signature while their pipeline is made (world load): confirm they draw once it is ready.
- [ ] Log: root signature over 64 DWORDs (one pipeline made without promoted bindings), unordered and plain buffer views left null, rpcrt4.dll refused by the host policy: find what each costs the picture.
- [ ] Menus: the pause and settings menus run at 30 (the title waits ~28 ms a frame for its own pacing); lift them to the in-world cap. Not the frame interval: the session log shows the title asking for 60 Hz and getting the 120 cap, with no menu cap, so the wait is inside the title. Next: a CPU profile with 30 s in the pause menu (TESTPLAN, CPU profile run).
- [~] Menus: dragging across a row with the left button held steps it left or right, once per 1/80 of the window's width (sliders, option lists); Shift + wheel and a tilting wheel do the same. Presses and wheel steps now last two of the game's frames (16 ms at least, the old lengths at most), so the wheel steps about three times faster at 120 FPS. Still open: a click on a tab switching to it (needs the tab widgets found in the menus' code).
- [~] Menus: Q and E switch tabs and the prompts say so, as in GTA V on PC. The LB and RB prompts show Q and E while those keys switch tabs (a menu look of their key caps), and Tab and Q again in the world.
- [x] Rename: Moonshine everywhere a player sees it: `Moonshine.exe`, `moonshine-runtime.exe`, the folders and the package. Settings pointing at `vodka.exe` move over on their own.
- [x] Our own version numbers: 1.0.0-beta.1, in the app and on `moonshine-runtime.exe`.
- [~] Setup file for new players: `scripts/moonshine-setup.nsi`, built by `build-release.ps1` where NSIS is installed.
- [x] The game's own key art from the player's game folder on Play, read at run time, never bundled.
- [x] Moonlight look with four layouts, switched in Settings › Appearance (Top bar is the default). Not yet seen in the installed app
- [x] The Play page holds the last session (time, FPS, 1% low, stability), the active profile and whether pipelines are ready.
- [x] Optimizer under Tuned for this PC: aims for 60, 90, 120 or 144 FPS from this PC's hardware, then tunes from each session of three minutes or more.
- [ ] Profiles and per-hardware tuning checked against real sessions on each card class.

## Frame rate and smoothness

- [x] 60, 90 and 120 caps, with the engine-clock guard that drops to 60 if the game's clock runs fast (earlier commits, see CHANGELOG)
- [x] 144, 165 and 240 caps under the same guard (f97a8dd); tests prove each reaches the frame clock at its own interval (41474f8)
- [~] Stable 120 in the city. Translation measured at 3.4-5.6 ms of an 8.3 ms frame; runs 2 and 3 decide it
- [ ] Uncapped. The game builds its timer step from the cap, so "off" needs its own guard. After runs 2-3
- [x] Menus as smooth as the game: they follow the game cap; Quiet and Battery keep 60 (927d12a)
- [x] At least 60 on every capable PC: every goal but Quiet, Cinematic and Battery picks 60 or more on every card; Cinematic 30 only on an entry card, Battery anywhere (658cda8)
- [x] A PC left on the game's own 30 FPS cap is told what it can hold, with one click to set it (System, 0bc0d8f); the cap's choice reads Game instead of Auto
- [x] After a session, offer a cap the PC holds when the set one was out of reach (ac1d337): a steady 60 beats a missed 120 for pacing, heat and noise
- [ ] 60 FPS measured on an entry or console-class card (needs someone with one; COMPAT.md has the classes)
- [ ] 1% lows: pipeline hitches (keep pipelines), frame clock catch-up, CPU-side spikes. Run 2 numbers first
- [ ] Cut the per-frame translation cost: needs the optional CPU profile run
- [ ] Never generated frames: no preset, advisor or default turns on frame generation or DLSS 5 (D1, D17, D18 hold this)

## Graphics

- [x] Every upstream graphics setting kept (FEATURE-PARITY.md)
- [~] Texture filtering 4×/8×/16×, which drivers cannot force in Direct3D 12 (7d1c783, a38776e). Off until it has been looked at in game (TESTPLAN optional run)
- [ ] Put 16× filtering in the Quality and Cinematic profiles once it is seen to look right and cost little

## Quiet hardware

- [x] Quiet caps for menus (60) and the game in the background (30)
- [x] Tuned presets use Reflex On, not Boost (Boost holds full clocks)
- [x] Nothing touches clocks, voltages, power limits or fans (mission rule)
- [x] The GPU's power draw and temperature in the session report, read-only, NVIDIA through NVML (ad18aa2); temperature on any card since 945b930
- [x] In-game statistics overlay: F9 already had FPS, frame time, 1% and 0.1% lows, GPU and CPU load and memory; it now adds the card's temperature and power (NVIDIA), and Graphics > Overlay detail starts it Compact or Full (5e5461b, b4a0356)
- [ ] CPU temperature: Windows gives none without a kernel driver, which this build will not install; the closest is the CPU load F9 already shows
- [~] AMD and Intel temperature on F9, through what the driver reports to Windows (4fa8aa9). Read right on this PC's NVIDIA card; not yet seen on an AMD or Intel one. Power in watts has no source there (the driver gives a share of the limit)
- [x] The session report's temperature on AMD and Intel, from the card the game uses (945b930). Power stays NVIDIA-only: Windows gives other cards' power only as a share of their limit, not in watts

## AMD, NVIDIA and Intel cards

- [x] Card classes for the hardware scan cover RTX 20 to 50, RX 6000 to 9000 and Arc A and B, with video memory as the fallback (pc-tier.ts)
- [x] Upscaler per vendor in every preset: DLSS on NVIDIA, FSR on AMD, XeSS on Intel Arc; native frames everywhere
- [~] Input lag on AMD and Intel: presets set Frame queue limit 2 (1 on Competitive) where NVIDIA gets Reflex (6de2768). Ships only once TESTPLAN's optional frame queue run is clean (it runs the same code on John's card with Reflex off)
- [~] AMD Anti-Lag 2 through the Radeon driver (62094e4, f374486), off by default. Needs someone with an RX 5000 or newer: turn it on, check the driver's latency monitor (Alt+Shift+L) shows it active, and that the log says "Anti-Lag 2: on". Then the presets can turn it on for Radeon cards
- [x] AMD driver row on System, with version and date, warning before Adrenalin 24.7.1 (f13ff85)
- [x] AMD car glass shader choice in Advanced (Auto, On, Off) instead of an environment variable (e9cd0d1)
- [x] The enhanced barriers error says to update the driver (b864186)
- [ ] Intel XeLL (Intel's low-latency mode, already loaded for XeSS frame generation) as the Intel counterpart of Reflex, once someone with an Arc card can test it
- [ ] Power in watts on AMD and Intel: Windows gives only a share of the limit; AMD's own sensor library would need a download, which needs John's OK
- [ ] This PC's built-in Radeon reports Error in Device Manager, so AMD paths can't be run here. Turning it on is a firmware or driver change on John's PC and his call

## Change it in game (F10)

- [x] F10 already had about 40 settings live, the frame-rate cap among them
- [x] Menu cap, background cap and frame queue limit in F10, live; the launcher row shows F10's choice and replaces it when changed (7560998, 3e052f4)
- [ ] Texture filtering in F10: needs the game's samplers made again at a change, so it is start-only for now
- [x] Dropped: F9 overlay on/off and detail in F10. F9 switches it live and the app sets how it starts; a third saved copy in F10 would disagree with both
- [x] Mouse in F10: hover selects, left and right click step the choice, the wheel scrolls, page names open their page (e2872bb). Waits on run 1 to be seen in game
- [~] Every F10 row reachable and readable with mouse and controller. Read through: every row is reached by d-pad or stick with wrap-around, pages by the shoulders or left and right, A edits, B backs out; the mouse reaches the same (e2872bb). The four rows the launcher sets at launch (resolution, upscaler scale, frame rate on Linux pins, frame generation) now say to change them in the launcher. Waits on run 1 step 4 with a pad in hand

## Input

- [x] Raw mouse look on its own thread
- [x] Keys and mouse buttons start an input poll as they change (d798f53, 11741ce)
- [x] Controller buttons and triggers do the same, XInput and SDL pads (67f6f89)
- [~] GTA V style keyboard and mouse layout: run 4 reports which actions feel wrong
- [~] Mouse cursor driving the game's own menus: run 4
- [~] Rebind every keyboard and mouse action from the launcher (Keybinds page: keys, mouse buttons, wheel, conflicts shown; upstream). Open: GTA V defaults one click away once run 4 settles the table, and pad rebinding
- [ ] Mouse sensitivity and acceleration curves matched to GTA V's PC options

## Launcher look

- [x] Rename to **Doomsday Launcher by MemeZ** (replaces MemeZ Loader): name, wordmark, window title, shortcut, settings-file names, overlays (09bc47a)
- [x] A new look with aura: Doomsday theme (night blue, corona gold), eclipse wordmark, Bahnschrift display type, a corona around Play. The other themes stay (a4c1a16, 09bc47a)
- [x] DD monogram (one D in the text colour, one in gold, cut where they touch) in the rail and as the window and taskbar icon (193c617)
- [x] DD logo on the game's own window: taskbar button, title bar, Alt+Tab (e7bfc94)
- [x] vodka.exe's own icon and version text: the logo in Explorer and on a pinned taskbar button, Doomsday in Task Manager
- [x] Messages that named VODKA name Doomsday, 13 languages (7d8f8ef)
- [x] Superseded: the Moonshine look (beta.1) covers page headers, the Play page and the first-run screens

- [x] Rename to MemeZ Loader (short: MemeZ) (5df1e19). Superseded: the name is now Doomsday Launcher by MemeZ
- [x] Remove the Ko-fi and Fluxer links and anything else asking for money (5df1e19)
- [x] New default colours, kept alongside the old themes, in the launcher and the overlays (5df1e19, 1d564f0)
- [~] New type and Play button glow (5df1e19, 8cebce7). Spacing scale and a full layout pass still open
- [~] Play page names the profile in force (4f6e083); shader readiness was already in the facts bar. The settings a profile sets are still only in its tooltip
- [ ] Launcher opens faster: measure cold start first, then cut what is slow

## Setup and profiles

- [x] Hardware tier presets: Performance, Balanced, Quality, Quiet, Competitive, Cinematic
- [x] Graphics card check asks the card itself (143c73d)
- [x] Setup ends on a profile: the one picked, Custom (keep the settings as they are), or the recommended one, which is marked (889091a, 618e47c)
- [x] Automatic resolution from the display at setup, and the Resolution menu marks the display size (889091a)
- [x] Save and load named custom profiles (8033c63)
- [x] Export and import launcher and game settings (2ff201d), key binds included; named profiles leave keys alone

## Mods

- [x] VODKA's own mods folder and ViceHook plugins and scripts (upstream)
- [x] Add a mod from a .zip, .dll or .asi from the Mods page (f2c5b71)

## Every VODKA feature, reviewed

- [ ] Play
- [ ] Settings: every tab, every upstream setting still there (FEATURE-PARITY.md)
- [ ] Keybinds
- [ ] Mods
- [ ] Saves
- [ ] System
- [~] Logs: rows read as module, message and values; shader progress steps left out (4ae9fdf). Waits on run 1 step 7
- [ ] F9 and F10 in-game overlays
- [x] Bugs fixed so far: REGRESSIONS.md

## Stability

- [x] The System page's pagefile fix keeps the previous setting in pagefile-before.txt before replacing it (2445a50)
- [x] Reviewed Mods, System and Logs pages: no confirmed bugs. The NVIDIA profile check can write vodka.exe's driver profile where the user runs without UAC; it is per-program and undone by deleting the profile, so it stays as upstream has it

- [x] Start with safe settings after a crash, once, and say so: a button on the crash card. Native mods go off only when some load (they are part of the pipeline store's identity, so the start hitches then, and the notice says so)
- [ ] Every risky option behind a toggle with a safe default (mission rule, keep auditing)
- [x] The crash card gives no upstream update or issue advice in this build (22bcee2)
- [x] Save backups taken before an import, a restore or an update are never aged out (29d3c64). Reviewed save import, restore, backups, bindings.ini and settings.ini writes for data loss: nothing else found

## Release (after testing is signed off)

- [~] Rename the project folder (done: `Downloads\Moonshine`) and remove the other VODKA build (done, Recycle Bin, PROGRESS 51). Still open, only once everything else is done: delete the GTA VI caches and prepared shaders before the fresh first-start test. Confirmed first, by name and size, because it cannot be undone
- [x] Dropped: a second copy of this build in VODKA's own look as a contribution. This is our own port

- [x] GitHub repo `drmemez/Moonshine` with every version as a tag (v1.0.0-beta.1, beta.2)
- [x] Setup file (installer), published from beta.2
- [x] Source with every release (GitHub's source archives of the tag). VODKA is GPL-3.0: anyone given the build must be able to get the source
