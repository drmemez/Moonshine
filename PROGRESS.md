# PROGRESS

Private build of VODKA for John. Read this first at the start of every session, then `memez/MISSION.md` (the brief).

- Branch: `memez/native-120`. `git log vodka-v0.7.6-baseline..` lists everything we changed. The tag `vodka-v0.7.6-baseline` is untouched upstream (0f331e0).
- Push to `upstream` is disabled on purpose.
- Docs: `memez/`. Test build: `..\MemeZ-native120\vodka-launcher.exe` (rebuild with `scripts\package-memez.ps1`).
- Checks before every commit: `scripts\check.ps1` with `VODKA_SHADER_REPLACE_DIR=%LOCALAPPDATA%\VODKA\shader-replace`; see decision D6.

## Current phase

Phase 0, recon and baseline. In progress.

| Item | State |
|---|---|
| Upstream checks pass on our branch (`check.ps1`, full) | done 2026-12-16 |
| ARCHITECTURE.md | being written |
| GRAPHICS.md (renderer map, per-frame translation inventory) | done |
| FEATURE-PARITY.md | being written |
| RESEARCH.md | started (R1-R8) |
| BASELINE.md | first version from John's own session log; needs a benchmark run |
| Benchmark harness | next (milestone P0) |
| Console assumptions list, frame-time-dependent systems list | next |
| KEYBINDS-REFERENCE.md | next |

## Done

Each item is one commit on the branch.

1. 90 and 120 FPS caps. The runtime paces the cap itself above 60, and once a second it checks the engine clock against the wall clock. If the game runs fast for 3 s it holds the cap at 60. `LARP_HIGH_RATE_GUARD=0` turns the guard off.
2. Input latency: keys, buttons and pads are polled every 4 ms on fixed deadlines at above-normal priority (was 8 ms after each poll). The mouse wheel no longer runs on after a flick. P opens the map, as in GTA V.
3. The launcher no longer checks for or installs upstream updates, which would overwrite this build.
4. Launcher "Tuned for this PC": Performance / Balanced / Quality from a GPU and CPU scan, each with a preset and an FPS cap. Presets use native frames only, and Reflex On instead of Boost.
5. `scripts/package-memez.ps1` assembles the portable test build.
6. Three upstream tests that failed in debug builds on this PC now pass (top-down test buffers).

## In progress

- Phase 0 documents (above).
- Benchmark harness, milestone P0 below.

## Next five tasks

1. P0: per-frame frame log (`LARP_FRAME_LOG`) plus `scripts/bench.ps1`. One results file with average, 1% and 0.1% lows, frame-time variance, CPU, GPU, VRAM, RAM, watts and temperatures.
2. I1: read-only dump of the game's control table with names resolved by hash, so the full action list per mode is known (needed for the GTA V mapping table).
3. Rebuild and repackage, then write TESTPLAN.md for John's first measured run.
4. KEYBINDS-REFERENCE.md and the first mapping table: this game's actions against GTA V's defaults.
5. CONSOLE-ASSUMPTIONS.md and the frame-time-dependent systems list.

## Ranked plan: first performance and input milestones

Ranked by expected effect on John's goals per unit of risk. Every performance item is measured before and after with P0.

| Rank | Milestone | Why it ranks here | Risk |
|---|---|---|---|
| 1 | P0 benchmark harness | Every later change needs before/after numbers (ground rule 2). | None to gameplay; logging only, off by default. |
| 2 | P1 pipeline stutter: build the title's recorded pipeline descriptions into driver blobs before play; keep graphics pipelines instead of releasing and rebuilding them | GRAPHICS.md: draws wait up to 500 ms a frame for pipelines, then are dropped. `prepare-shaders` never builds the real pipelines. Directly affects "no shader stutter". | Medium. VRAM and RAM for kept pipelines; needs a toggle. |
| 3 | I1 + I2 native GTA V keyboard layout | R7: the engine's own keyboard device can bind actions natively. Brief section 9. | Medium. Per-action in-game checks by John. |
| 4 | P2 limiter spin tail 1.5 ms to about 0.75 ms (toggle, then default) | R2: about 1 ms of spinning per frame saved; quieter at 120. | Low, needs an A/B on pacing variance. |
| 5 | L2 frame-queue limit for AMD/Intel (waitable swap chain) | R3: up to 3 queued frames today on non-NVIDIA. | Medium; John has no AMD/Intel card to test. |
| 6 | P3 CPU profile of the translation layer in the city (Tracy build) | The city is CPU-bound in translation (GRAPHICS.md section 6). The fix list needs a profile, not guesses. | None; a profiling build for John to run once. |
| 7 | P4 smart caps: lower cap in menus, pause, loading and when unfocused | Brief section 7; saves power where frames don't matter. | Low. |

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
