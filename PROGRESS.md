# PROGRESS

Private build of VODKA for John. Read this first at the start of every session, then `memez/MISSION.md` (the brief).

- Branch: `memez/native-120`. `git log vodka-v0.7.6-baseline..` lists everything we changed. The tag `vodka-v0.7.6-baseline` is untouched upstream (0f331e0).
- Push to `upstream` is disabled on purpose.
- Docs: `memez/`. Test build: `..\MemeZ-native120\vodka-launcher.exe` (rebuild with `scripts\package-memez.ps1`). Current package: build `0f331e0875b1-memez-native120-20261216060212`, runtime from f4f460e (with its `vodka.pdb`), launcher from 914d2dc. The store of built pipelines is tied to the runtime's file, so the first start on a new runtime builds them again once.
- Checks before every commit: `scripts\check.ps1` with `VODKA_SHADER_REPLACE_DIR=%LOCALAPPDATA%\VODKA\shader-replace`; see decision D6.

## Current phase

Phase 0, recon and baseline. Everything that can be done without John at the PC is done; the measured baseline waits on his first benchmark runs (`memez/TESTPLAN.md`).

| Item | State |
|---|---|
| Upstream checks pass on our branch (`check.ps1`, full) | done 2026-12-16 |
| ARCHITECTURE.md | done |
| GRAPHICS.md (renderer map, per-frame translation inventory) | done |
| FEATURE-PARITY.md | done (1,778 items) |
| RESEARCH.md | R1-R8 |
| BASELINE.md | first version from John's own session log; the measured one needs TESTPLAN runs 1-3 |
| Benchmark harness (`bench.ps1`, `LARP_FRAME_LOG`) | done, tested on a synthetic run; not yet run in game |
| KEYBINDS-REFERENCE.md | first table done; waits on John's approval |
| Input action dump (`LARP_CONTROL_DUMP`) | done; fills in during TESTPLAN run 4 |
| TESTPLAN.md | done |
| Backups | saves and settings: `..\backups\game-data-20261216-024256`, verified. Game dump: `C:\Games\GTA VI original backup\game`, all 111 files identical to the original by SHA-256 (`MANIFEST.sha256` beside it). Its `bindings.ini` is written by the launcher, so that one hash will change |
| Console assumptions list, frame-time-dependent systems list | first version: `memez/CONSOLE-ASSUMPTIONS.md`; the unknowns wait on run 2 |
| COMPAT.md | requirements, existing measurements and the tiering; expected FPS per GPU class waits on measured runs |
| DESIGN.md | launcher budget measured (start, idle CPU, GPU and memory met); today's design and contrast recorded; the design system itself comes with the rebrand |
| POLISH.md | thirteen entries cleared; two open, both kept for the rebrand (a rail edge case at 130% in the smallest window; a spacing scale) |
| REGRESSIONS.md | no reports from John yet; two bugs found and fixed here |
| OVERHEAD.md | method done, CPU split by thread owner in the frame log and `bench.ps1`; results wait on runs 2-3 |

## Done

Each item is one commit on the branch.

1. 90 and 120 FPS caps. The runtime paces the cap itself above 60, and once a second it checks the engine clock against the wall clock. If the game runs fast for 3 s it holds the cap at 60. `LARP_HIGH_RATE_GUARD=0` turns the guard off.
2. Input latency: keys, buttons and pads are polled every 4 ms on fixed deadlines at above-normal priority (was 8 ms after each poll). The mouse wheel no longer runs on after a flick. P opens the map, as in GTA V.
3. The launcher no longer checks for or installs upstream updates, which would overwrite this build.
4. Launcher "Tuned for this PC": Performance / Balanced / Quality from a GPU and CPU scan, each with a preset and an FPS cap. Presets use native frames only, and Reflex On instead of Boost.
5. `scripts/package-memez.ps1` assembles the portable test build.
6. Three upstream tests that failed in debug builds on this PC now pass (top-down test buffers).
7. Per-frame log (`LARP_FRAME_LOG`) and `scripts/bench.ps1`: one folder per run with frame times, GPU and CPU samples, the game log, a summary (average, 1% and 0.1% lows, p99, variance, watts, temperatures, VRAM, RAM) and what the guard for caps above 60 did.
8. Phase 0 documents: MISSION (brief, verbatim), ARCHITECTURE, GRAPHICS, RESEARCH, BASELINE, KEYBINDS-REFERENCE, FEATURE-PARITY, TESTPLAN.
9. `LARP_CONTROL_DUMP=<folder>`: records the game's input actions and which source drives each, per mode (on foot, driver, aircraft, menus...), with names resolved by hash (963 known names).
10. Quiet caps: pause menus and the title screen run at most 60 FPS, and the game at most 30 FPS while another window has the focus or it is minimized. Set in Graphics (Off, 30, 45, 60). Only ever lower the rate.
11. `LARP_LIMITER_SPIN=adaptive` (off by default): the limiter's spin tail follows the measured lateness of recent sleeps instead of always 1.5 ms. Needs TESTPLAN's optional A/B before it can be the default.
12. GTA V menu tabs: in menus Q goes to the previous tab and E to the next (Keybinds > GTA V Menu Tabs, on by default).
13. Frame queue limit for cards without Reflex (milestone L2): Advanced > Frame queue limit, `LARP_FRAME_QUEUE=1|2`, off by default. Waits at the game tick on the presents' own flights instead of a DXGI waitable object (no swap chain change, no count to drift).
14. "Tuned for this PC" gained the brief's Quiet, Competitive, Cinematic and Battery goals. Battery only appears when the scan finds a system battery (Windows power status; on Linux a power supply of type Battery that isn't a peripheral's).
15. Fix: this build's runtime switches (menu and background caps, frame queue, limiter spin, high-rate guard, frame log, control dump) no longer count toward the pipeline blob identity. Before, each `bench.ps1` run started from an empty pipeline store, which would have made every benchmark's stutter numbers meaningless.
16. Advanced > "Keep built pipelines in memory" (Off / Base / All), first step of P1: exposes upstream's `LARP_KEEP_GRAPHICS_PIPELINES`. Off until TESTPLAN's A/B.
17. Presets pick XeSS instead of FSR on Intel cards, and the Preset row matches on picture settings only (Competitive's Reflex Boost keeps it showing). The launcher's UI was checked in a browser preview against this PC's real config and hardware scan.
18. `bench.ps1` records the GPU's thermal slowdown each second and warns in the summary when the card throttled.
19. PC checks from the brief's scan list: display refresh rate against the highest the main display offers, power plan (warns on Power saver, and on High or Ultimate performance for two-die X3D CPUs), mains or battery on laptops, and the game drive's type (hard drive, SATA or NVMe SSD). Each was read on this PC before commit: 240 Hz, Balanced, NVMe; the probe caught two wrong plan GUIDs before they shipped.
20. Session report, the brief's frame-time analyzer (section 12B): the launcher has the runtime log every Play session's frames to the cache folder (`session-frames.csv`, replaced each session), and once the game closes the Play page shows time played, average FPS, 1% low, late frames per minute and the measured wait each late frame spent its extra time in (pipeline builds, the graphics card, graphics translation, or none of them: the game's own work), with what to try for the commonest. The figures follow `bench.ps1`. The log has no streaming column, so a streaming hitch counts under whichever wait covered it, or the game's own work. A log that `bench.ps1` names is read back instead of replaced.
21. CPU per frame by thread owner, for OVERHEAD.md: once a second the frame log carries the process's CPU totals and the cycles of the game's threads and of the layer's frame threads, each thread noted as it starts, plus the layer's submission work on game threads. `bench.ps1` turns them into CPU per frame for the game, the layer (with its share of frame time) and the rest. Checked against a synthetic log with known totals, which caught PowerShell rounding `[Math]::Max(0, x)` to a whole number.
22. COMPAT.md, first version: what the runtime needs, the only uncapped measurements that exist (upstream's RTX 3070 figures), and how "Tuned for this PC" sorts hardware. Class 1 cards (RTX 3070 class) are no longer offered a cap above 60.
23. The brief's launcher budget, measured with the new `scripts/launcher-budget.ps1` (DESIGN.md): window in about 60 ms and start-up done in 0.74 s on a warm start, idle CPU and GPU about zero, 83 MB of memory shown. The launcher now has WebView2 give memory back while it is minimized, as it is during play: 66 MB, CPU from 0.94% of one thread to about zero.
24. Taskbar progress during shader preparation (brief 12B, "Taskbar progress during setup"), through Tauri's own call: no new dependency. The button is only touched when what it shows changes, so nothing reaches the window during play.
25. CPU profile without a profiler download (milestone P3's first half): `LARP_PROFILE` samples the game's threads and the layer's frame threads about every 2 ms, and `scripts/profile-report.py` splits their time by part and names the layer's hottest functions and lines from `vodka.pdb` (now in the package). Checked end to end on a busy test thread (caught in its own function 100% of the time, named down to the loop's two lines) and on a synthetic profile over the real title image (299,257 function ranges read from its unwind table). TESTPLAN has an optional profiling run.
26. POLISH.md and REGRESSIONS.md started. Launcher polish cleared from them: durations and the fixed colours on tokens, `style.css`'s overridden root tokens gone (8e16eea); an Animations setting, System or Off (ea4e4ca); an audit of focus, disabled states, keyboard use and window sizes from 820 x 560 to 3840 x 2160 on all 15 screens, with nothing found but an upstream trade-off at 130% in the smallest window.
27. Controller navigation in the launcher (4c0455e): d-pad or stick, A, B, bumpers for views, triggers for Settings sections, right stick to scroll; read only while the launcher is in front. Checked in the preview with a simulated pad; TESTPLAN has an optional run with a real one.
28. Launcher CSS: the 345 `style.css` declarations that `shell.css` always overrides are gone, with no visual change (every element's computed style compared old against new on every screen, at two window sizes), and elevation is two tokens (39a1ffe). The spacing scale waits for the rebrand (POLISH.md).
29. Pressed states on every launcher control, Windows style: the label dims and the fill sinks below rest (d83d504). Loading states were checked one by one; every slow action already shows one.
30. A fresh review of every change since the baseline, runtime and launcher backend, by reviewers given the code and not my conclusions. Runtime: nothing that can crash, hang or deadlock on a default path. Five bugs found and fixed (REGRESSIONS.md): the session report could abort the launcher on a damaged log (c76317c), the drive check misnamed a drive mounted in a folder (eecf2a2), the update menu pointed at upstream's releases (9ab5aa2), and the profiler and a failed frame log kept handles of ended threads (f4f460e).

## In progress

- Waiting on John: TESTPLAN runs 1-4 (smoke, city at 120, city at 60, input sweep).

## Next five tasks

1. Read John's TESTPLAN results: fill BASELINE.md with measured numbers, and decide from the guard line whether 120 holds in the city.
2. From `controls\active.tsv` (run 4): complete the per-mode action list and finish the GTA V mapping table.
3. P1 pipeline stutter: read the fresh-area A/B (`fresh-keep-off` / `fresh-keep-base`) and decide the default for kept pipelines; see D14 for building blobs ahead of play.
4. Fill CONSOLE-ASSUMPTIONS.md's frame-time unknowns from run 2's notes, and REGRESSIONS.md from anything found.
5. Fill OVERHEAD.md's results from runs 2 and 3, and read the optional profiling run with `scripts/profile-report.py`: the layer's hottest functions are where P3's fixes start.

## Ranked plan: first performance and input milestones

Ranked by expected effect on John's goals per unit of risk. Every performance item is measured before and after with P0.

| Rank | Milestone | Why it ranks here | Risk |
|---|---|---|---|
| 1 | P0 benchmark harness | Every later change needs before/after numbers (ground rule 2). | None to gameplay; logging only, off by default. |
| 2 | P1 pipeline stutter: build the title's recorded pipeline descriptions into driver blobs before play; keep graphics pipelines instead of releasing and rebuilding them | GRAPHICS.md: draws wait up to 500 ms a frame for pipelines, then are dropped. `prepare-shaders` never builds the real pipelines. Directly affects "no shader stutter". | Medium. VRAM and RAM for kept pipelines; needs a toggle. |
| 3 | I1 + I2 native GTA V keyboard layout | R7: the engine's own keyboard device can bind actions natively. Brief section 9. | Medium. Per-action in-game checks by John. |
| 4 | P2 limiter spin tail 1.5 ms to about 0.75 ms (toggle, then default) | R2: about 1 ms of spinning per frame saved; quieter at 120. | Low, needs an A/B on pacing variance. Toggle done (item 11). |
| 5 | L2 frame-queue limit for AMD/Intel | R3: up to 3 queued frames today on non-NVIDIA. | Medium; John has no AMD/Intel card to test. Done behind a switch (item 13); TESTPLAN has a Reflex-off check. |
| 6 | P3 CPU profile of the translation layer in the city (Tracy build) | The city is CPU-bound in translation (GRAPHICS.md section 6). The fix list needs a profile, not guesses. | None; a profiling build for John to run once. |
| 7 | P4 smart caps: lower cap in menus, pause and when unfocused | Brief section 7; saves power where frames don't matter. | Low. Done (item 10); loading screens are not covered, the game has no pause flag for them that we know of. |

## Open questions for John

1. Is PresentMon (Intel, free, MIT licence) OK to use for benchmark captures? Assumption until answered: the harness works without it, from the game's own per-frame log and Windows counters, and uses PresentMon only if it is already installed.
2. Do you own GTA V on PC? If so, a screenshot of its Settings > Key Bindings page would let me confirm every default key in KEYBINDS-REFERENCE.md. Assumption until answered: rows that only the community wiki or your brief give are marked "to verify".
3. Your log shows the only in-world play so far was at the game's default 30 FPS cap. Assumption: first test runs use the "Tuned for this PC" row (High at 120 on your PC).
4. May I download Tracy for profiling? That means the `tracy-client` crates from crates.io for a profiling build of the runtime, and the Tracy profiler (BSD licence) from its GitHub releases to read the captures. Upstream already marks its hot paths for it. Assumption until answered: the built-in CPU profile (item 25) names the slow functions; Tracy would add exact timings per marked stretch of code.
5. The runtime installs (System > Install recommended, or one row's Install) still download when clicked, as upstream does: Microsoft's Direct3D 12 runtime from NuGet, then SDL and your card's upscaler (NVIDIA DLSS, AMD FSR or Intel XeSS) from their makers' GitHub releases, each checked against a pinned hash. The brief allows no network calls but an update check. Assumption until answered: a download you start with a click is yours, not the launcher's, so it stays; nothing is fetched on its own.

## Decisions

- D1 (2026-12-16) Native frames only: no frame generation and no DLSS 5 in any preset. John asked for real frames, and the brief judges targets on real frames.
- D2 (2026-12-16) Caps above 60 ship with the engine-clock guard on. The game's timer step comes from its own frame-rate setting, which the console stops at 60. Whether every system keeps time above 60 is unknown until John tests, so the safe default holds 60 if the clock runs fast.
- D3 (2026-12-16) Brief stage 4 (static recompilation) is dropped as a goal. The game's CPU code already runs natively on the PC, so recompiling it changes nothing (RESEARCH R1). The intent (no layer beside the game) is pursued through stages 1 to 3, mainly by moving GPU translation work from per-frame to load time.
- D4 (2026-12-16) "No translation layer" is not reachable without changing the game's renderer. The title emits console-format GPU work every frame, and re-expressing it on the CPU is inherent (GRAPHICS.md sections 6 and 7). We shrink and cache that work; NATIVE-STATUS.md tracks what is left. This is ground rule 8.
- D5 (2026-12-16) Upstream update checks are off in this build, because an upstream release would replace our runtime.
- D6 (2026-12-16) The `shipped_replacements` check runs against the release shader package (`%LOCALAPPDATA%\VODKA\shader-replace`, identical to what we package), not against shaders this checkout compiles. Its DXC differs from upstream's release DXC, so its bytes differ, but it is never shipped.
- D7 (2026-12-16) The limiter's spin tail stays 1.5 ms until an in-game A/B. The idle measurement (R2) shows 0.55 ms worst-case wake-up lateness, but nothing yet shows the lateness under game load.
- D8 (2026-12-16) Quiet caps are on by default (60 in pause menus and the title screen, 30 in the background). They only lower the rate where frames are not being played, and each can be turned off in Graphics. Loading screens are not capped: the pause flags the runtime reads do not cover them.
- D10 (2026-12-16) GTA V menu tabs ship on by default, ahead of John's approval of the full mapping table. The brief's rule is that an action with a GTA V equivalent gets that exact key, and Q/E are GTA V's menu tab keys; one switch turns it off. The rest of the table (new keys, moved keys) still waits for approval.
- D11 (2026-12-16) The frame queue limit counts presents sent to the card and waits on their completion, rather than using DXGI's frame-latency waitable object. The waitable object is a counter: if the game ticks without presenting (loading) or presents without ticking (menus), waits and signals drift apart, and the limit either stalls every tick or stops limiting. Counting unfinished presents has no state to drift.
- D12 (2026-12-16) The Quiet goal is a 60 cap with settings a step under Balanced, not the brief's "dynamic resolution holding GPU load near 70 to 85%". The runtime has no resolution control of its own that could follow GPU load, and the title's own scaling is not mapped. The brief's "estimated watts saved" is not shown either: there is no measured number yet. TESTPLAN's optional Quiet run measures it with bench.ps1's power column, and the launcher can show it once there is data per GPU class.
- D13 (2026-12-16) P1 starts from upstream's own retention (`LARP_KEEP_GRAPHICS_PIPELINES`, Tequila's work) rather than new pipeline code. It already keeps what startup builds, with free-memory floors and recovery bands, and is tested upstream; what was missing was a way to turn it on and a measurement. New code goes where upstream has nothing: building pipelines before the first run.
- D14 (2026-12-16) Building the recorded pipelines into blobs during shader preparation is deferred. The blob store is named from the whole play session's identity (the executable, translation settings, post-processing settings read from the game's settings file, shader replacements, sampler set, D3D12 modules and every `LARP_*` variable that is not runtime-only), so a preparation process would have to reproduce the launcher's play environment exactly or its work is thrown away. The startup replay already builds the whole list while the menu shows (about 3.5 minutes for the second batch on 32 threads, per `pipeline/created.rs`), and TESTPLAN now treats a new build's first run as the warm-up. Revisit if John's runs, or a PC with few threads, show stutter in the first minutes of a new build.
- D15 (2026-12-16) The session report is on by default. It reuses the per-frame log `bench.ps1` already relies on: the present thread only queues a row, a writer thread formats and writes it, and a full queue drops rows rather than wait, so the game never waits on the disk. A row is about 80 bytes, so at 120 FPS the log grows by roughly 35 MB an hour, and each session replaces the last. Settings > Display > Session report turns it off.
- D16 (2026-12-16) "Tuned for this PC" offers class 1 cards (RTX 3070, 4060, RX 7600 class) at most a 60 cap. Upstream's README measured an RTX 3070 with a Ryzen 5 7600 at 30.4 FPS median in the city and 47 in the prologue at 1080p on the Series S preset, so 90 was never reachable there and only let the card run flat out. Class 2 and up keep their caps until runs on those cards say otherwise.
- D9 (2026-12-16) The game dump backup is a plain copy outside the game's install folder (its uninstaller would remove a backup inside it), checked file by file against SHA-256 hashes of the original.
