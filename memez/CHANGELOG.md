# CHANGELOG

Changes in this build against upstream VODKA 0.7.6 (tag `vodka-v0.7.6-baseline`), newest first. Each line names its commit; `git show <commit>` has the detail. Nothing here has been measured in game yet: see `memez/TESTPLAN.md`.

## 2026-12-16

### Controls

- In menus Q goes to the previous tab and E to the next, as in GTA V. Keybinds > GTA V Menu Tabs turns it off. (0e17ef6)
- Keys, mouse buttons and pads are read every 4 ms on fixed deadlines, at above-normal thread priority. Upstream slept 8 ms after each read, at normal priority. Beside a raw PlayStation pad the period stays 8 ms, which its duplicate filter needs. (0e7b7c1)
- The mouse wheel no longer keeps scrolling after a quick flick. (0e7b7c1)
- P opens the map, as in GTA V. V still does too. (0e7b7c1)

### Frame rate and noise

- Frame queue limit for cards without Reflex (AMD, Intel, or Reflex off): Advanced > Frame queue limit (Off, 1 frame, 2 frames). The game tick waits while the card is more than that many frames behind, as Reflex does on NVIDIA. Off until tested. (ee01bf8)
- Pause menus and the title screen run at most 60 FPS. While another window has the focus, or the game is minimized, it runs at most 30. Each cap is in Graphics (Off, 30, 45, 60) and only ever lowers the rate. (76f5ec3)
- 90 and 120 FPS caps. Above 60 the runtime paces the cap itself and checks the game clock against the wall clock once a second; if the game runs fast for 3 seconds in a row, the cap is held at 60 for the session and the launcher says so. (332304b)
- Optional `LARP_LIMITER_SPIN=adaptive`: the frame limiter spins only as long as recent sleeps have actually overshot, instead of always 1.5 ms. Off until measured. (76f5ec3)

### Launcher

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

- Launcher: the update menu no longer points at upstream's releases, which would replace this build; it says this is a private build. The session report survives a damaged log, and the game drive check names a drive mounted in a folder correctly. Hovering the selected view in the rail no longer fades it. (9ab5aa2, c76317c, eecf2a2, 8f9ea58)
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
