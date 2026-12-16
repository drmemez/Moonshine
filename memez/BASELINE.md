# BASELINE

What the game does today, before our changes are measured in game. Every number here comes from a log or a measurement named next to it. Nothing is estimated unless the line says "arithmetic" and shows the inputs.

## Sources

| Source | What it is |
|---|---|
| `baseline/2026-12-16-upstream-0.7.6-session.txt` | The runtime's own 5-second stats lines from John's session on 2026-12-16, 07:24 to 07:33 UTC, upstream VODKA 0.7.6 (the release install, not our build). 100 windows. |
| John's launcher.log, same session | Config lines: Series X profile, 3840x2160 output, DLSS preset K, estimated 6.80 GB of a 14.85 GB VRAM budget, frame generation off (`dlssfg_ms=0.0` on every hitch line). |
| RESEARCH.md R2 | Timer wake-up lateness on this PC, measured with a scratch program. |
| RESEARCH.md R8 | Upstream README figures (v0.3.0, hardware not stated). Context only; not comparable with John's PC. |

PC: RTX 5080 16 GB, Ryzen 9 9950X3D (16 cores, 32 threads), 64 GB RAM, 2560x1440 239 Hz G-Sync display, hardware GPU scheduling on, Windows Balanced power plan.

## The session in numbers

The game's frame-rate setting was at its default, which caps at 30 FPS. Every window below was capped, so these numbers say nothing about how fast the game can run. They do show how much CPU work each frame costs and how even the pacing is.

### Front end and menus (84 windows, 5 to 97 draws a frame)

| Measure | Min | Median | Max |
|---|---|---|---|
| FPS | 23.0 | 30.0 | 30.0 |
| Translation prep per frame | 0.1 ms | 0.2 ms | 12.4 ms |
| 99th-percentile frame time | 33.4 ms | 33.6 ms | 465.0 ms |
| Longest frame in the window | 33.4 ms | 33.7 ms | 1146.0 ms |

Pipelines being built in the background: 82,219 at the peak (07:25:36), falling to 0 just before the world loaded (07:31:43).

### In the world (16 windows, 558 to 3,821 draws a frame)

| Measure | Min | Median | Max |
|---|---|---|---|
| FPS | 0.8 (the load window) | 30.0 | 30.0 |
| Median frame time | 33.2 ms | 33.3 ms | 33.3 ms |
| 99th-percentile frame time | 33.5 ms | 33.8 ms | 64.7 ms |
| Translation prep per frame | 3.4 ms | 4.3 ms | 5.6 ms |
| Draws per frame | 558 | 2,612 | 3,821 |

Prep only loosely follows the draw count. A straight-line fit over the 15 in-world windows outside the load gives about 3.1 ms fixed plus 0.4 µs a draw, but explains only a quarter of the variation (r² 0.25). The 558-draw window still took 3.8 ms.

### Hitches (the runtime's own hitch lines)

| Time | Frame | Prep | Pipeline wait | Thin wait | Draws | Note |
|---|---|---|---|---|---|---|
| 07:31:43 | 279.7 ms | 252.7 ms | 0 | 0 | 10 | Front end, last pipelines finishing |
| 07:31:53 | 8,428.8 ms | 29.0 ms | 127.3 ms | 460.1 ms | 6,617 | Entering the world. 90 draws a frame dropped for lack of a pipeline and 213 indirect executions dropped in that window. The other ~7.8 s are outside every measured wait: the title was loading and not presenting. |
| 07:31:54 | 179.4 ms | 110.1 ms | 2.2 ms | 0.1 ms | 4,881 | First frames in the world; 105 pipelines still being made |

After the load, in-world pacing at the cap was tight: frame-to-frame change had a median of 0.1 to 0.2 ms, and a 95th percentile of 0.2 to 2.5 ms (7.9 ms in the first window after loading).

### Timer (RESEARCH R2)

`std::thread::sleep` on this PC already uses a high-resolution waitable timer. Wake-up lateness about 0.5 ms, worst 0.56 ms idle. The limiter spins for the last 1.5 ms of each frame.

## What this tells us, ranked

Each line says whether it is measured or still open.

1. **How fast the game runs uncapped is not known.** Every in-world frame was capped at 30. The first job of the test build is a run at the 120 cap with the frame log on (TESTPLAN.md). Open.
2. **CPU translation on the present thread costs 3.4 to 5.6 ms a frame at 558 to 3,821 draws.** Measured. At 120 FPS a frame has 8.33 ms, so every measured window fits with 2.7 ms or more to spare. Upstream's README reports city scenes with over 7,000 draws, and how prep behaves there is not known: it tracks draws only loosely (above), so neither a proportional nor a flat projection can be trusted. This thread runs beside the title's own CPU work, which the stats line does not time. The dense city is the main CPU question (P3 profile, then fixes). CPU-bound.
3. **Pipeline creation adds to the load hitch and drops draws.** Measured: 82,219 pipelines queued during the front end; on entering the world a 127 ms pipeline wait and an average of 90 draws a frame dropped over that window; 105 still building on the first in-world frames. Most of the 8.4 s load frame was the title loading, not pipelines. Milestone P1. CPU-bound (driver compile).
4. **GPU load is not known.** The stats line's "ms on the GPU" is the time the title waited for the GPU, and at a 30 FPS cap it never waited. A run at 120 with nvidia-smi sampling (bench.ps1) answers this. Open.
5. **Frame pacing at a cap is already good.** Measured: in the 15 in-world windows outside the load, the 99th-percentile frame is within 0.5 ms of the median in 9 and within 1.5 ms in 14; the 15th is the window right after loading (64.7 ms). The limiter design is sound; only the spin tail (P2) and the queue depth on non-NVIDIA cards (L2) remain.

## Not yet measured

- Any frame rate above 30 in the world.
- GPU utilisation, power, temperature, clocks and fan speed under load.
- CPU load per core, RAM and VRAM use over a long session.
- Input latency (needs NVIDIA FrameView or Reflex's latency analyser, or a high-speed camera; see LATENCY.md once written).
- CPU temperature and package power (Windows exposes neither without a sensor tool).

`scripts/bench.ps1` records everything on this list except input latency and CPU temperature and power. TESTPLAN.md asks John for the runs.
