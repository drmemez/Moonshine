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

- Advanced > "Keep built pipelines in memory" (Off, Base pipelines, All with variants): keeps the graphics pipelines built at startup in RAM instead of rebuilding them from disk the first time a scene draws with them. It sets upstream's `LARP_KEEP_GRAPHICS_PIPELINES`, which stops keeping more once free memory is under 4 GB. Off until tested. (1a255b5)
- Four more goals in "Tuned for this PC": Quiet (60, a step lighter than Balanced; 40 on entry-level cards), Competitive (light settings at the highest cap the PC can feed, Reflex Boost on NVIDIA), Cinematic (Quality's settings with motion blur and depth of field on, at 60, or 30 where the card can't hold Ultra at 60) and Battery (Low at 40 or 30, shown only on laptops and handhelds). The scan now looks for a system battery, and diagnostics list it. (6520549)
- "Tuned for this PC" on Play and in first-run setup: Performance, Balanced and Quality, picked from a scan of the GPU (class and video memory) and CPU threads. Every preset renders native frames only (no frame generation) and uses Reflex On, not Boost. (66189e6)
- No update checks against upstream: an upstream release would replace this build's runtime. (c3b201b)

### Fixes

- Changing the menu or background cap, the frame queue limit or the limiter spin, or running `bench.ps1` (a new log path each run), no longer throws away the store of built pipelines. Those switches had counted toward its identity, so every such change rebuilt every pipeline, with the stutter that brings. (508fdc7)

### Tools

- `bench.ps1`: starts the launcher, records a run (frame times, GPU and CPU samples, the game log, the game's input actions) and writes a summary with average FPS, 1% and 0.1% lows, p99, frame-time spread, power, temperature, VRAM and RAM. (4b3488d, fa9d940, dccb9b3)
- `LARP_FRAME_LOG=<file>`: one CSV row per presented frame: frame time, where the frame's time went (translation, present, GPU, pipeline and frame waits), draws, pipelines being built and whether the game was in play. A slow disk drops rows rather than stalling a frame. (4b3488d)
- `LARP_CONTROL_DUMP=<folder>`: writes the game's input actions with their names, and which key or button drives each, per mode. (dccb9b3)
- `scripts/package-memez.ps1` assembles the portable test build. (068b07f)
- Three upstream tests that failed in debug builds on this PC now pass. (83c9fce)

### Notes

- `memez/`: the brief, progress, architecture, graphics, research, baseline, keybinds, feature parity and test plan. (92544a2, 4449134, fa9d940)
