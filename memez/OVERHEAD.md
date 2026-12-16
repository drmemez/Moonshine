# OVERHEAD

The brief's proof requirement: CPU time per frame spent in our code against the game's own code and the GPU driver, under 2% of frame time in our layer, and any subsystem above that rewritten. At 120 FPS a frame has 8.33 ms, so 2% is 0.17 ms.

Last updated 2026-12-16.

## Where we stand

One measured figure so far, from John's session at the game's default 30 FPS cap (BASELINE.md): translation prep took 3.4 to 5.6 ms a frame in the world. That is wall time of the layer preparing what the game submits (copying the game's memory, detiling textures, building desktop command lists), so some of it may be waiting rather than CPU work. Even read generously it is 40 to 67% of a 120 FPS frame, far over the target. That work is the per-frame translation decision D4 says cannot go away without changing the game's renderer; it can be made much cheaper (milestone P3: profile, then fix).

The split below measures the whole picture from the next test build on. No numbers yet: TESTPLAN runs 2 and 3 fill the results table.

## How it is measured

The runtime puts the process's CPU totals on one row of the frame log (`LARP_FRAME_LOG`, which the session report and `bench.ps1` both set) once a second (`crates/larp-gpu/src/cpu.rs`):

| Column | What it is | From |
|---|---|---|
| `cpu_ms` | The process's CPU time so far, all threads, user and kernel | `GetProcessTimes` |
| `cycles` | The process's CPU cycles so far | `QueryProcessCycleTime` |
| `title_cycles` | Cycles of the game's threads | `QueryThreadCycleTime` on each |
| `layer_cycles` | Cycles of the layer's frame threads | `QueryThreadCycleTime` on each |
| `submit_on_title_ms` | Time the layer spent preparing submissions on the game's threads | timed around the preparation |

Which thread belongs where is known when it starts, not guessed from names:

- **Game threads**: the game's main thread, every thread the game creates (its `CreateThread` is the layer's, which notes the thread), and the layer's threads that run game code (task queue workers, delayed deliveries, input callbacks, suspend routines).
- **Layer frame threads**: the threads that do a frame's work for the layer: the relay, its helper and the lander, the memory value watcher, the shadow refresh workers, the texture thread, the frame pacer, and the submit-ahead thread when `LARP_SUBMIT_AHEAD` is on.
- **Everything else**: the layer's other threads (pipeline builds, audio decoding, storage, log writers, watchers), the GPU driver's threads and Windows' own.

`bench.ps1` sums the spans between those rows in which every frame was in play, and reports per frame:

- whole process: CPU time divided by frames;
- game: the game threads' share of the cycles times the CPU time, less the layer's preparation on game threads;
- layer: the frame threads' share, plus the layer's preparation on game threads; also as a percentage of frame time (the brief's measure) and of the process's CPU;
- everything else: what is left.

## What the split cannot see

1. **Driver work called from the layer's threads counts as the layer's.** The layer's frame threads and its submission code call D3D12 to record and send work, and the driver's CPU time inside those calls lands in the layer's figure. A native PC build would make comparable calls itself, so the layer's figure is an upper bound on what translation adds.
2. **The layer's replacements for console libraries run on game threads** (files, waits, memory, audio queues), and that time counts as the game's.
3. **Preparation is wall time.** Waits inside it are counted as work, which overstates the layer.
4. **The layer's background threads sit in "everything else"** with the driver's. Most of a pipeline build is the driver's shader compiler.
5. **Short spans are noisy.** Windows updates a process's CPU time at clock ticks; over a whole run that averages out, and `bench.ps1` only reports whole runs.

## The CPU profile

The sampler closes gaps 1, 2 and 3. With `LARP_PROFILE=<file>` (`bench.ps1 -CpuProfile`) the runtime visits the same game and layer threads about every 2 ms and records the code address each one is at (`crates/larp-gpu/src/profiler.rs`). `scripts/profile-report.py` then sorts the samples by the module the address is in:

- **Game code**: the title's images, which Windows loads from the cache's `images` folder as `larp-image-*.dll`;
- **Our layer**: `vodka.exe`, which includes the layer's replacements for console libraries when game threads call them (gap 2), and only the layer's own code, not the driver's (gap 1);
- **D3D12 and DXGI**, the **graphics driver**, **upscalers** and **Windows**.

A sample is a thread caught at work, so waits count only where a thread is caught as it starts to wait, under Windows (gap 3). The report names the layer's hottest functions and source lines from `vodka.pdb`, which the package now carries, and the game's by function start from the image's unwind table.

Each visit stops a thread for a few microseconds, so a profiling run is kept apart from the benchmark runs that fill the table below; its shares, not its frame times, are what count. Sampling ends after 15 minutes: the counts only grow, and a profile needs minutes. Tracy (PROGRESS.md open question 4) would still add exact timings per marked stretch of the layer's code, but the profile no longer waits on it.

## Results

| Run | Settings and cap | Frame time | Process CPU | Game | Layer (upper bound) | Layer, % of frame time | Everything else |
|---|---|---|---|---|---|---|---|

No runs yet.
