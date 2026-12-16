# PROGRESS

Private build of VODKA for John. Read this first at the start of every session, then `memez/MISSION.md` (the brief).

- Branch: `memez/native-120`. `git log vodka-v0.7.6-baseline..` lists everything we changed. The tag `vodka-v0.7.6-baseline` is untouched upstream (0f331e0).
- Push to `upstream` is disabled on purpose.
- Docs: `memez/`. Test build: `..\MemeZ-native120\vodka-launcher.exe` (rebuild with `scripts\package-memez.ps1`). Current package: build `0f331e0875b1-memez-native120-20261216090721`, commit 6520549 (runtime and launcher).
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
| Console assumptions list, frame-time-dependent systems list | next |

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

## In progress

- Waiting on John: TESTPLAN runs 1-4 (smoke, city at 120, city at 60, input sweep).

## Next five tasks

1. Read John's TESTPLAN results: fill BASELINE.md with measured numbers, and decide from the guard line whether 120 holds in the city.
2. From `controls\active.tsv` (run 4): complete the per-mode action list and finish the GTA V mapping table.
3. P1 pipeline stutter, second step: build the game's recorded pipeline descriptions into blobs during shader preparation, so a new build's first run doesn't compile them in play (today every new `vodka.exe` starts with an empty blob store). Toggle, default off until measured.
4. CONSOLE-ASSUMPTIONS.md and the frame-time-dependent systems list (what may run fast or slow above 60).
5. NATIVE-STATUS.md, LATENCY.md, OVERHEAD.md, CHANGELOG.md.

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
- D9 (2026-12-16) The game dump backup is a plain copy outside the game's install folder (its uninstaller would remove a backup inside it), checked file by file against SHA-256 hashes of the original.
