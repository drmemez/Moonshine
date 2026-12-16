# CHANGELOG

Changes in this build against upstream VODKA 0.7.6 (tag `vodka-v0.7.6-baseline`), newest first. Each line names its commit; `git show <commit>` has the detail. Nothing here has been measured in game yet: see `memez/TESTPLAN.md`.

## 2026-12-16

### Controls

- Controller buttons and triggers start an input read the moment they change too: XInput pads through a watcher that reads them every millisecond while a pad is there and the game is in front (it sleeps otherwise), SDL pads from SDL's own thread. Sticks keep the 4 ms schedule. Off with Instant key reads. A failed wait now sleeps instead of spinning. (67f6f89)
- A key or mouse button now starts an input read the moment it changes, through the raw-input thread, instead of waiting up to 4 ms for the next scheduled read; the schedule itself is unchanged. The wait uses a high-resolution timer: measured on this PC over 300 waits of 4 ms, 31 µs late at the median and 0.45 ms at worst, the same as the plain sleep it replaces. Not beside a raw PlayStation pad, whose duplicate check counts reads as time. Settings > Advanced > Instant key reads (on) or `LARP_INPUT_WAKE=0` turns it off. (d798f53, 11741ce)
- In menus Q goes to the previous tab and E to the next, as in GTA V. Keybinds > GTA V Menu Tabs turns it off. (0e17ef6)
- Keys, mouse buttons and pads are read every 4 ms on fixed deadlines, at above-normal thread priority. Upstream slept 8 ms after each read, at normal priority. Beside a raw PlayStation pad the period stays 8 ms, which its duplicate filter needs. (0e7b7c1)
- The mouse wheel no longer keeps scrolling after a quick flick. (0e7b7c1)
- P opens the map, as in GTA V. V still does too. (0e7b7c1)

### Frame rate and noise

- F10 (Picture) now changes the menu cap, the background cap and the frame queue limit while you play: Frame-rate cap in menus and in the background (Off, 30, 45, 60, 90, 120) and Frame queue limit (Off, 1, 2). Each applies at once and is kept in `settings.ini`; Default follows the launcher, and F10's status line says what that is. A cap or queue chosen in F10 shows on its launcher row, and changing that row (or picking a goal that sets the menu cap) replaces it. (7560998, 3e052f4)
- Menus run at the game's own cap by default; the Quiet and Battery goals keep the 60 FPS menu cap, and Graphics > Frame-rate cap in menus still sets it by hand. (927d12a, D20)
- Tests show each cap above 60 (90, 120, 144, 165, 240) reaching the frame clock at its own interval over the console's 60 Hz request, and 144, 165 and 240 read from `settings.ini`. (41474f8)
- Frame-rate caps of 144, 165 and 240, on the Play page, in Settings and in F10, beside 90 and 120. They work as 90 and 120 do: the runtime paces them and drops back to 60 if the game's clock runs ahead. The game has not been played above 120 yet. (f97a8dd)
- The in-game performance advisor (F9 and F10's Limiter row) no longer tells you to turn on frame generation. GPU-bound it suggests a lower DLSS mode or resolution; CPU-bound, a lower cap (steadier frames, since graphics settings will not help). (f97a8dd, D18)
- Frame queue limit for cards without Reflex (AMD, Intel, or Reflex off): Advanced > Frame queue limit (Off, 1 frame, 2 frames). The game tick waits while the card is more than that many frames behind, as Reflex does on NVIDIA. Off until tested. (ee01bf8)
- Pause menus and the title screen run at most 60 FPS. While another window has the focus, or the game is minimized, it runs at most 30. Each cap is in Graphics (Off, 30, 45, 60) and only ever lowers the rate. (76f5ec3)
- 90 and 120 FPS caps. Above 60 the runtime paces the cap itself and checks the game clock against the wall clock once a second; if the game runs fast for 3 seconds in a row, the cap is held at 60 for the session and the launcher says so. (332304b)
- Optional `LARP_LIMITER_SPIN=adaptive`: the frame limiter spins only as long as recent sleeps have actually overshot, instead of always 1.5 ms. Off until measured. (76f5ec3)

### Graphics

- F9 panel: the graphics card's temperature and power draw (for example "62 C  215 W"), in the warning colour from 85 °C. Read through NVML on a thread of its own once a second while the panel shows, nothing while it is hidden, and only on an NVIDIA card that NVML sees alone, so a figure is never another card's. Graphics > Overlay detail picks what the overlay starts as: Compact (frame rate, 1% low, temperature and power) or Full; F9 still cycles compact, full and off. (5e5461b, b4a0356)
- Texture filtering (Settings > Quality & World): Default, 4×, 8× or 16× anisotropic filtering on the game's samplers, so roads and floors seen at an angle stay sharp. Graphics drivers cannot force it in Direct3D 12 games, so before this nothing could. Linear samplers become anisotropic at that count and anisotropic ones below it are raised; shadow-comparison, min/max, point and flat samplers stay as the game made them. It changes no pipeline, so switching it rebuilds nothing. Default until it has been looked at in game; no profile turns it on. (7d1c783, a38776e)

### Launcher

- Logo: a DD monogram, one D in the text colour and one in gold, cut where they touch. It replaces the eclipse in the rail and is the window and taskbar icon. Each page has a faint gold rim of light at its top; nothing in it moves. (193c617, af61ce8)
- Mods: Add mod takes a `.dll`, `.asi` or `.zip`. From an archive it copies the plugins, wherever they sit in it, and the `.ini` files named like them. A name already in the mods folder, on or off, stops the add before any file is written, and archives that unpack past 256 MB are refused. (f2c5b71)
- The graphics card check asks the card again a minute after a read that gave no answer, instead of never for the rest of the run. A mods list read while its folders changed is read again. The recommended-settings fix says to wait for the hardware scan instead of reporting success with nothing applied. (7194524)
- Doomsday Launcher by MemeZ replaces the MemeZ Loader name: window title, wordmark (an eclipse beside DOOMSDAY), desktop shortcut ("Doomsday Launcher"), settings files. New default theme Doomsday, night blue with corona gold, also in the in-game overlays; display type is Bahnschrift, which ships with Windows, so nothing is downloaded. Play wears a gold corona that breathes while the game is ready (opacity only; it stops during play and with Animations off). A launcher still on the MemeZ or Ember default moves to Doomsday once; a theme picked by hand stays, and MemeZ stays a choice. (a4c1a16, 09bc47a)
- The session report adds the graphics card's average and highest power draw and temperature, on NVIDIA cards (read through the driver's NVML every two seconds while the game runs; read-only). (ad18aa2)
- The System page's pagefile fix first saves the previous pagefile setting to `pagefile-before.txt` beside the launcher, so it can be put back. (2445a50)
- MemeZ Loader: new name, wordmark and default theme (night indigo and neon pink), also in the in-game overlays. The other themes stay, Ember included. A launcher still on upstream's default Ember moves to the new theme once; one set by hand stays. Section titles and session figures in sentence case, and the Play button glows while the game is ready to start (only its opacity moves; it stops during play and with Animations off). (5df1e19, 1d564f0, 8cebce7, D21)
- The Ko-fi and Fluxer links are gone from the rail, and the launcher can no longer open them. (5df1e19)
- The desktop shortcut is named "MemeZ Loader", so making one no longer replaces VODKA's own. (5df1e19)
- Finishing first-run setup sets the output resolution to the largest listed size that fits the main display (its own shape first) while it is still the console default, and applies the recommended goal if none was picked and the picture was not already set: Performance where the card holds 90 or more with it, Balanced below. The Resolution menu marks the size that fits the display. Before, a 1440p display on the Series X profile got a 4K output scaled down. (889091a, D22)
- The line under the Play title names the profile in force, or Custom. (4f6e083)
- "Tuned for this PC" marks the goal the hardware scan recommends with a dot, and first-run setup names it in its hint while nothing is picked. Setup also offers Custom, which keeps the settings as they are when setup finishes. (618e47c)
- Settings > Game & Launcher > Settings file: Export writes the launcher's options, theme and language and the game's settings to a file; Import reads one back on a new install or another PC. The file holds no folders or file paths, and an import keeps this PC's, takes only values this build accepts, and is checked before anything is saved. (2ff201d)
- Settings > Game & Launcher > Saved profiles: type a name and Save profile (or press Enter) to keep the launcher's and the game's settings as they are now; pick one and Load to switch back in one go. Replacing or deleting one asks first. Profiles are files in `profiles\` beside the launcher's config, in the settings-file format, so one can also be imported elsewhere. (8033c63)
- The crash card no longer tells you to check for a VODKA update, which this build never takes, and no longer offers upstream's issue form for this build's crashes. (22bcee2)
- Controller navigation: with a pad, the d-pad or left stick moves through the launcher, A selects, B goes back (closing a dialog, a menu or the palette), LB and RB switch views, LT and RT switch Settings sections, and the right stick scrolls. Choice groups and lists change with left and right, as with the arrow keys. The pad is read only while the launcher window has focus, so the game in front never makes it react, and not at all without a pad. Settings > Game & Launcher > Controller navigation turns it off. (4c0455e)
- Settings > Game & Launcher > Animations: System follows Windows' Animation effects switch, as before; Off turns the launcher's animations off whatever Windows says. (ea4e4ca)
- Shader preparation shows its progress on the launcher's taskbar button, so it can be followed with the window minimized or behind another; the button clears when preparation ends. (e2e2ac7)
- While minimized, as it is during play, the launcher has WebView2 give memory back: 66 MB instead of 83, and CPU from about 1% of one thread to about zero. (9d691ad)
- "Tuned for this PC" no longer offers class 1 cards (RTX 3070, 4060, RX 7600 class) a cap above 60: upstream measured an RTX 3070 at about 30 FPS in the city. (bb9a968)
- Session report: once the game closes, the Play page shows how the session ran: time played, average FPS, 1% low, late frames (over twice the median frame time) per minute, and which measured wait each late frame spent its extra time in (pipeline builds, the graphics card, graphics translation, or none of them: the game's own work), with what to try for the commonest. The figures follow `bench.ps1`. Settings > Display > Session report turns it off; its log is replaced each session. (f56d5dc)
- Four more PC checks under System: the main display's refresh rate against the highest it offers at its resolution, the power plan, mains or battery on laptops, and whether the game sits on a hard drive or an SSD (NVMe or SATA). Each says what to change in Windows; none changes anything itself. (7a173b0, c8d8446)
- Presets use XeSS instead of FSR on Intel cards, which run it on their own matrix units. The Preset row now matches on picture settings only, and its descriptions no longer name Reflex. (60dc010, 90bb35b)
- Advanced > "Keep built pipelines in memory" (Off, Base pipelines, All with variants): keeps the graphics pipelines built at startup in RAM instead of rebuilding them from disk the first time a scene draws with them. It sets upstream's `LARP_KEEP_GRAPHICS_PIPELINES`, which stops keeping more once free memory is under 4 GB. Off until tested. (1a255b5)
- Four more goals in "Tuned for this PC": Quiet (60, a step lighter than Balanced; 40 on entry-level cards), Competitive (light settings at the highest cap the PC can feed, Reflex Boost on NVIDIA), Cinematic (Quality's settings with motion blur and depth of field on, at 60, or 30 where the card can't hold Ultra at 60) and Battery (Low at 40 or 30, shown only on laptops and handhelds). The scan now looks for a system battery, and diagnostics list it. (6520549)
- "Tuned for this PC" on Play and in first-run setup: Performance, Balanced and Quality, picked from a scan of the GPU (class and video memory) and CPU threads. Every preset renders native frames only (no frame generation) and uses Reflex On, not Boost. (66189e6)
- No update checks against upstream: an upstream release would replace this build's runtime. (c3b201b)

### Fixes

- Turning Advanced > Instant key reads off no longer rebuilds every pipeline on the next start. (ad41ed4)
- Save backups taken before an import, a restore or an update are no longer removed after ten newer ones; only manual backups age out. Enough clicks on Back up now could have deleted the only copy of saves an import replaced. (29d3c64)

- Launcher: System's Graphics card row now asks the card itself, in a copy of the launcher that exits at once, and says before Play when the game cannot run on it: no hardware ray tracing (GTX 10 and 16, Radeon RX 5000 and older, Intel integrated graphics before Arc), no Direct3D 12, or a driver without Shader Model 6.6. Before, such a card only failed after shader preparation. (143c73d)
- Launcher: Settings > Upscaling & Frame Gen's one-click preset no longer turns on frame generation and MFG-Unlocker. It sets DLSS (NVIDIA), XeSS (Intel Arc) or FSR at Quality with native frames, plus Reflex on NVIDIA. Frame generation is still a manual setting. (4ee3761, D17)
- Launcher: the update menu no longer points at upstream's releases, which would replace this build; it says this is a private build. The session report survives a damaged log, and the game drive check names a drive mounted in a folder correctly. Hovering the selected view in the rail no longer fades it. Resetting a Settings section that turns the session report back on shows the last session again. (9ab5aa2, c76317c, eecf2a2, 8f9ea58, 6e33acf)
- Runtime, diagnostics only: profiling without the frame log no longer piles up handles of ended threads, and the frame log and the profiler switch themselves off when their thread stops. Profiling ends after 15 minutes. (f4f460e)
- The frame log reaches the disk every half second while frames keep coming. Before, it was written only when 64 KiB had built up, about every five seconds at 120 FPS, so a crash lost those seconds. (764df49)
- Changing the menu or background cap, the frame queue limit or the limiter spin, or running `bench.ps1` (a new log path each run), no longer throws away the store of built pipelines. Those switches had counted toward its identity, so every such change rebuilt every pipeline, with the stutter that brings. (508fdc7)

### Tools

- `LARP_PROFILE=<file>` (`bench.ps1 -CpuProfile`): the runtime samples where the game's threads and the layer's frame threads are about every 2 ms, and `scripts/profile-report.py` turns that into each group's time by part (game code, our layer, D3D12, driver, Windows), the busiest threads, and the layer's hottest functions and lines. The package now carries `vodka.pdb` so the report can name them. See OVERHEAD.md. (b666456)
- `scripts/launcher-budget.ps1` measures the launcher against the brief's UI budget: time to window and to the end of start-up work, then CPU, GPU, memory and video memory while shown and while minimized. Results in DESIGN.md. (f793fd5)
- Once a second the frame log carries the process's CPU totals by who owns the thread (the game's threads, the layer's frame threads, the rest), and `bench.ps1` reports CPU per frame for each, with the layer's share of frame time: the brief's OVERHEAD measure. Method and limits in OVERHEAD.md. (ca6355b)
- `bench.ps1` records each second whether the GPU cut its clocks for heat, counts those seconds in the summary and warns when there were any. (7a11d18)
- `bench.ps1`: starts the launcher, records a run (frame times, GPU and CPU samples, the game log, the game's input actions) and writes a summary with average FPS, 1% and 0.1% lows, p99, frame-time spread, power, temperature, VRAM and RAM. (4b3488d, fa9d940, dccb9b3)
- `LARP_FRAME_LOG=<file>`: one CSV row per presented frame: frame time, where the frame's time went (translation, present, GPU, pipeline and frame waits), draws, pipelines being built and whether the game was in play. A slow disk drops rows rather than stalling a frame. (4b3488d)
- `LARP_CONTROL_DUMP=<folder>`: writes the game's input actions with their names, and which key or button drives each, per mode. (dccb9b3)
- `scripts/package-memez.ps1` assembles the portable test build. (068b07f)
- Three upstream tests that failed in debug builds on this PC now pass. (83c9fce)

### Notes

- `memez/`: the brief, progress, architecture, graphics, research, baseline, keybinds, feature parity and test plan. (92544a2, 4449134, fa9d940)
