# Backlog

Everything asked for so far, in one list. `[x]` done (commit), `[~]` in the build but waiting on a test run, `[ ]` open. New asks go to the bottom of their section.

## Frame rate and smoothness

- [x] 60, 90 and 120 caps, with the engine-clock guard that drops to 60 if the game's clock runs fast (earlier commits, see CHANGELOG)
- [x] 144, 165 and 240 caps under the same guard (f97a8dd); tests prove each reaches the frame clock at its own interval (41474f8)
- [~] Stable 120 in the city. Translation measured at 3.4-5.6 ms of an 8.3 ms frame; runs 2 and 3 decide it
- [ ] Uncapped. The game builds its timer step from the cap, so "off" needs its own guard. After runs 2-3
- [x] Menus as smooth as the game: they follow the game cap; Quiet and Battery keep 60 (927d12a)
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
- [x] The GPU's power draw and temperature in the session report, read-only, NVIDIA through NVML (ad18aa2). AMD and Intel still open
- [x] In-game statistics overlay: F9 already had FPS, frame time, 1% and 0.1% lows, GPU and CPU load and memory; it now adds the card's temperature and power (NVIDIA), and Graphics > Overlay detail starts it Compact or Full (5e5461b, b4a0356)
- [ ] CPU temperature: Windows gives none without a kernel driver, which this build will not install; the closest is the CPU load F9 already shows
- [ ] AMD and Intel temperature and power (no NVML there)

## Change it in game (F10)

- [x] F10 already had about 40 settings live, the frame-rate cap among them
- [x] Menu cap, background cap and frame queue limit in F10, live; the launcher row shows F10's choice and replaces it when changed (7560998, 3e052f4)
- [ ] Texture filtering in F10: needs the game's samplers made again at a change, so it is start-only for now
- [ ] F9 overlay detail and performance overlay on/off in F10 (F9 itself already cycles them)
- [ ] Every F10 row reachable and readable with mouse and controller (audit)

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
- [ ] Carry the Doomsday look further: page headers, the Play page hero, the first-run screens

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
- [x] Export and import launcher and game settings (2ff201d). Keybinds are not in the file yet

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
- [ ] Logs
- [ ] F9 and F10 in-game overlays
- [x] Bugs fixed so far: REGRESSIONS.md

## Stability

- [x] The System page's pagefile fix keeps the previous setting in pagefile-before.txt before replacing it (2445a50)
- [x] Reviewed Mods, System and Logs pages: no confirmed bugs. The NVIDIA profile check can write vodka.exe's driver profile where the user runs without UAC; it is per-program and undone by deleting the profile, so it stays as upstream has it

- [ ] Start with safe defaults after a crash, once, and say so. Mods are part of the pipeline store's identity on purpose (a mod can replace shaders), so a start without them builds pipelines anew and hitches; the safe start should change only settings that leave the store alone, or say that it will hitch
- [ ] Every risky option behind a toggle with a safe default (mission rule, keep auditing)
- [x] The crash card gives no upstream update or issue advice in this build (22bcee2)
- [x] Save backups taken before an import, a restore or an update are never aged out (29d3c64). Reviewed save import, restore, backups, bindings.ini and settings.ini writes for data loss: nothing else found

## Release (after testing is signed off)

- [ ] Only once everything else is done: rename the project folder to Doomsday Launcher, delete the GTA VI caches and prepared shaders, and delete the other VODKA build. Each is confirmed first, by name and size, because it cannot be undone. The packaging script takes VODKA's shader package and runtimes from that build, so they move into this project before it goes
- [x] Dropped: a second copy of this build in VODKA's own look as a contribution. This is our own port

- [ ] Private GitHub repo with every version as a tag. Nothing is pushed before you say so
- [ ] Setup file (installer)
- [ ] Source package. VODKA is GPL-3.0: anyone you give the build to must be able to get the source
