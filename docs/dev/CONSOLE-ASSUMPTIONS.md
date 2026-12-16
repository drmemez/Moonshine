# CONSOLE-ASSUMPTIONS

What the game takes for granted because it was built for an Xbox Series console, what that means on a PC, and what this build does about it. The second half lists the systems whose behaviour may depend on frame time, which decides whether caps above 60 are safe.

"Known" means the code or a log shows it. "Unknown" means nobody has checked yet; each unknown names the TESTPLAN run that answers it.

## 1. What the game assumes

| Assumption | On the console | On a PC | What this build does |
|---|---|---|---|
| Frame rate | 30 or 60 FPS. The game's timer takes its smallest step from the frame-rate setting (`video.frameRateLimit`, applied by `frame_settings_apply_display_q`; `crates/larp-game/src/settings.rs`). | Players want 90, 120 or more. | 90, 120, 144, 165 and 240 caps. The runtime paces them itself, because the game still asks the device for 60 Hz, and compares the engine clock with the wall clock; if game time runs fast for 3 s, the cap is held at 60 (`crates/larp-gpu/src/frame.rs`, `crates/larp-hle/src/gameclock.rs`). |
| One fixed machine | Series X or Series S, chosen at build time. The game reads which one from the system (`crates/larp-hle/src/modules/xsystem.rs`). | Any CPU, any GPU, any amount of memory. | The launcher picks Series S or Series X data per preset; the hardware scan picks a preset and a cap per PC (`launcher/src/pc-tier.ts`). |
| Unified memory | 16 GB shared by CPU and GPU (10 GB fast, on Series X). | Separate system RAM and video memory, each of any size. | The runtime splits the console's memory into host memory and card memory and streams textures within a card budget; the launcher estimates the fit per setting and warns before play (`launcher/src-tauri/src/budget.rs`). |
| Console GPU commands | The game records GPU work in the console's own format, and its shaders are compiled for the console GPU. | Desktop D3D12 and DXIL only. | Every frame's commands are translated, and shaders are translated once into a cache (`docs/dev/GRAPHICS.md`, sections 1 and 2). This is the main cost of running the game on a PC; see NATIVE-STATUS.md. |
| Pipelines ready at load | The console ships its shaders compiled; building a pipeline costs almost nothing. | Each of the game's ~85,000 pipelines has to be built by the PC's driver. | Built in the background at startup and stored on disk per driver and per build. Options: keep them in memory (Advanced, off by default), Shader preparation mode (`docs/dev/GRAPHICS.md` 2.5 to 2.7). |
| Fast, fixed storage | The console's SSD and its hardware decompression. | Any drive; decompression on the CPU or through DirectStorage. | Upstream's DirectStorage path and cache size (Advanced). Not changed here. |
| Controller first | Menus are moved through with a pad; prompts show pad buttons. | Keyboard and mouse, or any pad. | Upstream hooks the game's UI so the mouse cursor gives real focus in menus and on the map. This build adds GTA V's Q/E menu tabs and P for the map (`docs/dev/KEYBINDS-REFERENCE.md`). |
| One display | 16:9 output at the console's resolution, HDR handled by the console. | Any size and aspect, windowed or not, any refresh rate, VRR. | Upstream's ultrawide option, output resolution, HDR settings and tearing/VSync choices. Not changed here. |
| The game always has the focus | The console suspends the game when it is not in front. | The window can lose the focus or be minimized while the game runs. | Background cap: 30 FPS at most while another window has the focus (Graphics, on by default). |
| Platform services | Xbox Live, achievements, the store. | None of them. | Left alone, as the brief requires: no online services, DRM or anti-cheat are touched. |

## 2. Frame-time-dependent systems

The question for caps above 60: does every system scale with the game's frame time, or do some count frames and so run faster at 120? The engine-clock guard catches the case where the game's own clock runs fast. It does not catch a system that counts frames while the clock is correct.

| System | What is known | State |
|---|---|---|
| Game clock | Its smallest step comes from the frame-rate setting. If it kept a 60 Hz step at 120, each frame would move time by a whole step and the game would run fast. The guard measures this. | Known risk, guarded. TESTPLAN run 2 shows whether the guard trips. |
| Input updates | The native action layer runs on input-update frames of about 60 Hz (`crates/larp-hle/src/native_actions.rs`). The runtime's own input poll runs every 4 ms whatever the frame rate. | Input sampling does not depend on the cap. Whether the game's own input frame follows the frame rate is unknown; run 4 and John's notes on aiming at 120 answer it. |
| Camera and mouse look | The mouse turns the camera through `look_pull` with a sensitivity in radians per count, independent of frame time (`crates/larp-hle/src/mouselook.rs`). | Known: frame-rate independent. |
| Vehicle physics, character movement, animation | Not inspected. | Unknown. Run 2: John watches cars, people walking and the clock at 120. |
| Scripts and missions with timers | Not inspected. | Unknown. Shows up only in play; anything that seems too fast or too slow at 120 goes into REGRESSIONS.md. |
| UI animation, menus | Not inspected. Menus are capped at 60 by default anyway (quiet caps). | Unknown above 60; does not matter while the menu cap is on. |
| Audio | Not inspected. | Unknown. Run 2: sound out of step with the picture at 120 would show it. |
| Particles, cloth, water | Not inspected. | Unknown. Run 2. |

If run 2 shows a system running fast at 120 while the guard does not trip, that system goes here with what was seen. The fix is either a hook that gives it the right time step, or holding the cap at 60 while it is active.
