# Research log

Each entry: what was asked, what was found (source link or measurement), and what we take from it. Newest decisions refer back to these by number.

## R1. Is "static recompilation" (brief stage 4) useful for this game?

Static recompilers translate a console's machine code ahead of time into C or C++ that is then compiled for the PC:

- N64Recomp: MIPS to C. https://github.com/N64Recomp/N64Recomp
- XenonRecomp: Xbox 360 PowerPC to C++, with XenosRecomp converting Xenos shaders to HLSL. https://github.com/bitedits/XenonRecomp, coverage at https://hackaday.com/2025/03/07/run-xbox-360-games-on-your-pc-with-xenondecomp

Both exist because those consoles use a different CPU instruction set from a PC.

The Xbox Series X|S uses x86-64 (AMD Zen 2). VODKA already runs the title's own machine code directly on the PC's CPU (see ARCHITECTURE.md, loading). No CPU instruction is emulated or interpreted. Recompiling the executable would produce the same x86-64 code we already run, so it buys nothing on the CPU side.

What actually sits between the game and the PC is:
1. the GPU command stream and shader translation, covered in GRAPHICS.md;
2. the Xbox OS libraries, implemented in `larp-hle`.

Taken: stage 4, as written in the brief, is dropped as a goal. Its intent (no layer beside the game) maps onto stages 1 to 3, especially moving GPU translation work from per-frame to load time. NATIVE-STATUS.md tracks it. Decision D3 in PROGRESS.md.

## R2. Frame limiter wait precision on John's PC (measured 2026-12-16)

The brief asks for a high-resolution waitable timer plus a short spin. The current limiter (`crates/larp-gpu/src/frame.rs`, `sleep_then_spin`) calls `std::thread::sleep`, then spins the last 1.5 ms (`SPIN_MARGIN`).

Measurement: a scratch program, 400 waits per row, on the idle desktop, on the Ryzen 9 9950X3D under Windows 11 26200. It compared `std::thread::sleep` with an explicit `CreateWaitableTimerExW(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)` timer, with and without `timeBeginPeriod(1)` (the runtime sets period 1 in `larp-hle/src/runtime.rs`). Lateness past the requested time, in ms:

| Wait | Method | p50 | p90 | p99 | max |
|---|---|---|---|---|---|
| 1.0 ms | std sleep | 0.512 | 0.518 | 0.530 | 0.552 |
| 1.0 ms | high-res timer | 0.509 | 0.515 | 0.525 | 0.534 |
| 3.0 ms | std sleep + period 1 | 0.031 | 0.508 | 0.518 | 0.549 |
| 3.0 ms | high-res timer + period 1 | 0.030 | 0.503 | 0.514 | 0.523 |
| 6.0 ms | std sleep + period 1 | 0.058 | 0.333 | 0.515 | 0.524 |
| 6.0 ms | high-res timer + period 1 | 0.072 | 0.284 | 0.481 | 0.510 |

Findings:
- `std::thread::sleep` behaves the same as an explicit high-resolution waitable timer on this toolchain (Rust 1.98.1). The limiter therefore already sleeps on a high-resolution timer.
- Idle wake-up lateness is bounded near 0.55 ms. The 1.5 ms spin tail covers about three times the measured worst case. At a 120 FPS cap that tail is up to 18% of one core spinning each frame; at 60 FPS, 9%.

Not known: lateness under game load, when many threads compete for cores. An idle measurement cannot show it.

Taken: no default change yet. Shrinking the tail is the right direction for the quiet goal, but needs an in-game A/B on "times between presents" variance and CPU use (TESTPLAN item). Planned as milestone P2 with a toggle.

## R3. Waitable swap chain and frame latency 1 (brief section 8)

Microsoft, "Reduce latency with DXGI 1.3 swap chains":
https://learn.microsoft.com/en-us/previous-versions/windows/apps/dn448914(v=win.10)

- Create the swap chain with `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`. The flag cannot be added later with `ResizeBuffers`.
- Wait on `GetFrameLatencyWaitableObject` before starting each frame.
- `IDXGISwapChain2::SetMaximumFrameLatency` (default 1 for waitable swap chains) controls queue depth. https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgiswapchain2-setmaximumframelatency

Without the flag, DXGI lets up to 3 frames queue before `Present` blocks:
- NVIDIA, "Advanced API Performance: Swap Chains": https://developer.nvidia.com/blog/advanced-api-performance-swap-chains
- Intel's D3D12 flip-model sample: https://intel.com/content/www/us/en/developer/articles/code-sample/sample-application-for-direct3d-12-flip-model-swap-chains.html

In VODKA, NVIDIA cards run Reflex (On by default), which limits the queue itself. AMD and Intel cards get no Reflex, so the DXGI default of 3 applies to them.

Taken: a vendor-neutral queue limit for non-NVIDIA GPUs is a real latency gain for AMD and Intel users. It has to be wired where the title's frame starts (the frame-origin wait in `frame.rs`), not just set on the swap chain. Planned as milestone L2, behind a toggle, defaulting on only after an AMD or Intel test.

## R4. Frame limiter design in Special K (prior art)

Sources are forum discussion plus Microsoft's DXGI article (R3):
- Special K on Blur Busters: https://forums.blurbusters.com/viewtopic.php?p=58168
- Special K's Steam group: https://steamcommunity.com/groups/SpecialK_Mods/discussions/0/2254560552295659435

The design described there sleeps for most of the wait, spins briefly for precision, and can place the limit before `Present` rather than after. Several claims come from the developer rather than independent measurement.

Taken: VODKA's limiter already waits where the title starts its frame (the frame-origin event), which is the latency-friendly side. That matches Special K's preferred placement, so the limiter needs no change on that point. The spin length is R2.

## R5. Pipeline caching to remove shader stutter (prior art)

vkd3d-proton keeps its own cache of translated shaders, aimed at reducing late pipeline-creation stutter (https://github.com/HansKristian-Work/vkd3d-proton). Version 2.9 used graphics pipeline libraries to avoid compile stutter (https://www.phoronix.com/news/VKD3D-Proton-2.9). DXVK's state cache replays known pipeline states at load (https://github.com/doitsujin/dxvk/issues/764 and the 0.80 release notes: https://www.gamingonlinux.com/2018/09/dxvk-080-is-out-with-a-new-cache-to-reduce-stutter-and-further-cpu-overhead-improvements).

VODKA already has both halves:
- a disk cache of translated shaders;
- a pipeline manifest replayed at startup (`vodka prepare-shaders --prepare-mode full`, README "Offline shader prewarming").

Taken: the remaining work is coverage (pipelines first seen in play) and reporting, not a new design. See GRAPHICS.md.

## R6. GTA V for PC default controls (brief section 9)

Official: Rockstar Newswire, "Rockstar Game Tips: Tailoring Your Settings and Controls in GTAV PC", 1 May 2015.
https://www.rockstargames.com/newswire/article/51974aa3a724o2/rockstar-game-tips-tailoring-your-settings-and-controls-in

Community: GTA Wiki, "Controls for GTA V and GTA Online". It is marked under construction, and many key glyphs are images, so it is used only to confirm rows.
https://gta.fandom.com/wiki/Controls_for_GTA_V

The full reference with per-row sources is in KEYBINDS-REFERENCE.md.

## R7. Native keyboard path inside the game's own control system

`crates/larp-hle/src/native_actions.rs` shows the title, an Xbox build of a RAGE engine game, still carries the engine's keyboard and mouse device (global at RVA `0x9ab1bc0`). Its control system can be subscribed to that device (`0x41c9310`). VODKA already uses this to bind a few `INPUT_*` actions straight to keyboard and mouse sources, for example mouse wheel to `INPUT_NEXT_WEAPON` and `H` to `INPUT_VEH_HEADLIGHT_NEXT`. Everything else goes through a virtual controller (`gameinput/mnk.rs`).

The executable keeps only two `INPUT_*` names as strings (`INPUT_FEED_INTERACT_HOLD`, `INPUT_LANGUAGE`; read-only scan of `game_scarlett_master.exe`). Controls are identified by `joaat` hashes of their names (`native_actions::joaat`).

Taken: the GTA V layout can be made native per action, as real keyboard sources in the engine's mapper, not as fake pad buttons, which is the brief's "do not emulate a d-pad". The first step is an inventory: a read-only startup dump of the game's control table with names resolved against the GTA V action list. Milestone I1.

## R8. Upstream's own published performance figures

From `source/README.md`, VODKA v0.3.0 measurements. The hardware is not named in the README.
- Prologue cutscene: median 49.7 FPS; the 3000-4500 draw band 38.6 FPS.
- Open-world city stress test, 120 s: median 33.0 FPS, 7000+ draws 32.0 FPS, peak VRAM 5867 MB.

These are upstream's numbers, kept for context. They are not measurements on John's PC. John's own session is in BASELINE.md.
