# Mission (John's brief, 2026-12-16)

Standing instructions given with the brief:

- Use git and keep version history so any change can be reverted.
- No crashes; careful, correct work.
- Follow this brief loosely, whatever it takes. Keep working while John is away; continue after usage limits.

---

## 1. Mission

You are the lead engineer on our build. VODKA is our baseline: we start from its code, keep everything it already does, and build our own complete product on top of it. Nothing VODKA does today is lost; everything is kept, improved or rebuilt better, and the result is ours in architecture, features, look and name. Your job is to turn the game, the Xbox Series title you already have the context for, into a PC release that is indistinguishable from a game built for PC from day one.

We are not building an emulator, a wrapper, or a translation layer. The finished product is a native Windows game. Its code runs directly on the CPU, calls Windows and Direct3D 12 directly, and uses the PC's CPU, GPU, memory and storage the way a game written for PC does. Every milestone must leave the build more native than the one before it. Performance is limited only by the user's hardware.

The outcomes that define success:

- Frame rate: 120 fps is the floor on capable hardware, not the cap. High-end PCs run 165, 240 or more. My rig runs 4K at high settings above 90 fps as a minimum, and well past 120 with upscaling off or at quality mode.
- Smoothness: flat frame times, no shader stutter, no streaming hitches, no traversal stutter.
- Latency: the lowest achievable input-to-photon delay on mouse, keyboard and controller, measured and reported in milliseconds.
- Efficiency: the game uses the hardware fully and intelligently, the way a well-made PC game does. It never wastes power, never spins cores for nothing, never pushes components past safe limits, and has a quiet mode.
- Input: complete mouse and keyboard support in gameplay and in every menu, with GTA V's PC key layout mapped onto this game.
- Scalability: every PC above the true minimum spec gets a preset that works. A hardware scan picks sensible settings and the user can choose Max Performance, Balanced, Quality, Quiet or Custom.
- Launcher: rebuilt as our own product. Fast, good-looking, obvious to use, with every feature VODKA has today plus more.
- Completeness: the whole game is playable start to finish, with no blocker bugs, on either input method.

We are taking the hard route on purpose. You may modify the launcher, the runtime, the shaders and the game files. Choose the correct solution over the quick one every time.

## 2. Ground rules

1. Research before you build. Read the entire VODKA codebase and its docs first. Write ARCHITECTURE.md covering how it loads the game, handles graphics, input, audio, storage, threading and memory.
2. Measure before you optimize. No performance change lands without a before and after capture. Never state a number you did not measure or that I did not report.
3. Cite or measure every major decision. Each one gets an entry in RESEARCH.md with a source link or a measurement.
4. Native first, always. When two solutions work, choose the one with less code between the game and Windows. Track the remaining non-native pieces in NATIVE-STATUS.md and shrink that list every milestone.
5. Protect the original dump. Keep a verified backup. Build our modified game files as a separate output so the original is always recoverable.
6. Small reversible commits. Each has a clear message. Every risky feature ships behind a toggle with a safe default.
7. Private build. No telemetry. No network calls except an update check I can turn off. Never bundle or redistribute game files. Leave online services, DRM and anti-cheat alone.
8. Say when something is impossible or a bad idea. Then propose the closest thing that works.
9. No placeholders. No stubbed features, no TODO comments left in shipped paths, no fake numbers in the UI.

## 3. Native-first architecture

VODKA is the baseline, not the final design. Keep its working behavior and features as the starting point, then replace its internals piece by piece with our own until the product is entirely ours. The end state is a standalone native Windows executable of the game with our runtime compiled into it, and no separate layer running beside it. Wherever VODKA's layer sits between the game and the PC today, replace it with the most native option that works, in this order of preference:

1. Patch the game binary to call the PC API directly, by static patching or load-time rewriting of call sites and import tables.
2. Replace the Xbox system library with our own implementation that is a thin, inlined, zero-copy pass-through to the Windows equivalent.
3. Keep a shim only where the two platforms truly differ. Make it branch-free and allocation-free on hot paths.

Apply that rule to each subsystem:

- Graphics. Xbox Series D3D12 is close to desktop D3D12. Map calls one to one. Convert console-only features once at load time, never per frame. Precompile every shader and pipeline state for desktop so nothing is converted during play.
- Console assumptions. Find and remove them at the source: fixed resolution targets, frame caps, fixed memory pools, fixed core counts, console texture and streaming budgets, console LOD and draw-distance limits. Replace each with a value driven by detected hardware and user settings.
- Memory. Replace the console's unified-memory model with separate system RAM and VRAM management sized to the machine.
- Threads. Replace the console's fixed core layout with a scheduler that uses however many cores the PC has.
- Storage, audio, input, saves. Native Windows implementations with no intermediate abstraction.
- Above-console quality. Expose settings beyond the Xbox presets: larger texture pools, higher shadow resolution, longer draw distance, higher ray tracing quality, higher density.

Proof requirement. Write OVERHEAD.md measuring CPU time per frame spent in our code versus the game's own code and the GPU driver. The target is under 2% of frame time in our layer. Any subsystem above that is rewritten using option 1 or 2.

Path to fully native. Work toward the end state in stages, and report progress on each in NATIVE-STATUS.md:

1. Stage 1: every hot-path call patched to hit Windows and D3D12 directly. No per-frame conversion of anything.
2. Stage 2: all shaders, pipeline states and assets converted once, ahead of time, into PC-native formats stored on disk. The game loads them as a PC game would.
3. Stage 3: every Xbox system library replaced by our own native Windows implementation, linked in rather than intercepted.
4. Stage 4: static recompilation of the executable into a standalone Windows binary. Research this from day one, write up feasibility, effort and risk in PROGRESS.md, and begin as soon as stages 1 to 3 are stable.

At every stage the game must behave like a native title to Windows itself: correct DPI awareness, proper window and focus handling, standard audio and input device handling, Game Mode and overlay compatibility, and normal behavior with capture and monitoring tools.

## 4. Research method

Do this in writing before building. RESEARCH.md holds the findings.

Reverse engineering

- Use Ghidra or IDA for static analysis and x64dbg for live debugging. Identify the engine, leftover symbols, RTTI and string references.
- Locate the functions for: frame limiter, time step, camera update, input polling, UI focus and navigation, resolution selection, streaming budgets, LOD selection, memory pool setup and thread creation.
- Record each with its address, a byte signature that survives game updates, its purpose, and exactly what we patch.

Profiling tools

| Area | Tools | What to capture |
|---|---|---|
| CPU hot paths | Tracy or Superluminal, Intel VTune, AMD uProf | Per-function time, cache misses, lock contention |
| Scheduling | Windows Performance Analyzer (ETW) | Context switches, core migration, thread waits |
| GPU | PIX on Windows, RenderDoc | Per-pass GPU time, overdraw, barriers, descriptor use |
| Frame pacing | PresentMon | Average, 1% low, 0.1% low, frame-time variance |
| Latency | PresentMon latency metrics, Reflex and Anti-Lag markers | Click-to-photon and PC latency in ms |
| Power and heat | HWiNFO-style sensor logging | Watts, temperatures, fan speed, clock speeds |

Prior art to study and cite

- Static recompilation ports of console games: how they unlock frame rate, add ultrawide and rework input.
- Other bring-your-own-dump Xbox Series layers: their approach to shaders, upscalers, and mouse and keyboard.
- DXVK and vkd3d-proton: pipeline caching and stutter elimination.
- Special K: frame limiter design and latency reduction.
- Vendor SDK documentation: DLSS and Streamline, FSR, XeSS, Reflex, Anti-Lag 2, XeLL, DirectStorage, the D3D12 Agility SDK.
- PC ports of other games on the same engine: which settings they expose and how they scale.

For each source, record what it does and what we borrow.

## 5. Phase 0: recon and baseline

Nothing gets optimized until this phase is written up.

1. Build VODKA unmodified and confirm it matches upstream behavior.
2. Write FEATURE-PARITY.md: every screen, dialog, setting, tooltip, hotkey, command-line flag and config option in VODKA's launcher and overlay. This is the checklist that guarantees we keep everything.
3. Map the game's renderer: frame graph, render passes, internal resolution logic, any dynamic resolution system, and the frame limiter.
4. List every console assumption found in the binary, with the address and the proposed fix.
5. List every system tied to frame time: physics, vehicle handling, animation, camera, cutscenes, scripts, AI, audio sync and UI timers.
6. Build the benchmark harness: a repeatable route or scene, automatic capture of frame times, CPU and GPU load, VRAM, RAM, temperatures and power, and export to a single results file.
7. Write BASELINE.md with the unmodified numbers and a ranked list of bottlenecks, each labeled CPU-bound or GPU-bound.
8. Write the first PROGRESS.md and a ranked plan for the first performance and input milestones.

## 6. Performance

Work in order of measured impact from BASELINE.md.

CPU

- Remove per-draw overhead in our runtime: redundant state changes, locks, heap allocations and copies on hot paths.
- Schedule threads for PC CPUs. Handle Intel P-cores and E-cores, AMD dual-CCD and X3D chips, and SMT. Keep the main, render and input threads on the fastest cores. Avoid oversubscription.
- Scale the game's job system to the real core count instead of the console's fixed eight.
- Use AVX2 as the fast path, since VODKA assumes x86-64-v3. Evaluate a fallback for older CPUs and report whether it is worth building.
- Use a high-resolution waitable timer with a short spin at the end for the frame limiter. No coarse sleeps.

GPU

- Precompile all shaders and pipeline states on first launch with a progress screen. Store them in a disk cache keyed by GPU and driver version. Compile any stragglers on background threads. The result is zero shader stutter during play.
- Fix or replace problem shaders per vendor. Do not disable effects to hide bugs.
- Tune descriptor heaps, resource barriers and upload paths for desktop GPUs with dedicated VRAM.
- Size the texture streaming pool from detected VRAM. Cards with 6 GB and 8 GB must not stutter or crash. Drop mip levels gracefully under pressure.
- Stream assets asynchronously. Evaluate DirectStorage with GPU decompression for load times and traversal.
- Remove traversal stutter: profile world streaming while driving or flying at top speed and fix every spike above 2 ms.

Uncapped frame rate

- Remove the internal cap entirely. Offer Unlimited plus caps at 30, 60, 90, 120, 144, 165, 240, 360, custom, and match-display-refresh.
- Verify correct behavior at 30 fps and at 240 fps and above. Fix every frame-rate-dependent system with proper delta time, or a fixed simulation step with render interpolation.
- Give cutscenes their own optional cap only if they cannot be fixed.
- At very high fps the CPU is the limit. Report the CPU-bound ceiling per scene and keep raising it.

Upscaling and frame generation

- Integrate DLSS, FSR and XeSS with correct motion vectors, depth, jitter and exposure. Include native-resolution anti-aliasing modes.
- Offer frame generation from each vendor as an option, always paired with that vendor's latency reducer and clearly labeled.
- Add dynamic resolution scaling that holds a chosen frame-rate target.
- Report real rendered fps separately from generated fps. Targets in this document are judged on real frames.

Reporting

Every benchmark run records average fps, 1% low, 0.1% low, frame-time variance, CPU-bound versus GPU-bound time, VRAM, RAM, watts and temperatures.

## 7. Hardware respect: efficient, cool, quiet

The game should use the hardware the way a well-optimized PC title does: fully when asked, never wastefully, never beyond safe limits.

- Never touch hardware limits. No overclocking, no voltage or power-limit changes, no fan-curve overrides, no disabling of thermal protections. We only control our own workload.
- No wasted work. Idle threads sleep. No busy-wait loops outside the final sub-millisecond of the frame limiter. No rendering of hidden UI. No duplicate passes.
- Smart caps. Cap fps in menus, pause screens, loading screens and when the window is unfocused or minimized. Make each cap adjustable.
- Quiet preset. Frame cap plus dynamic resolution tuned so GPU load sits near 70 to 85% and CPU threads are not pinned. Show the user the estimated watts saved.
- Efficiency metric. Track frames per watt in the benchmark. A change that raises fps but lowers frames per watt sharply needs a justification.
- Thermal awareness. Read temperatures where the OS exposes them. Warn the user if the CPU or GPU is thermal throttling, and suggest the Quiet preset. Never hide throttling.
- VRAM and RAM headroom. Stay under the detected budget with a safety margin so the system never pages or evicts mid-game.
- Laptop and handheld handling. Detect battery power and offer a battery preset. Respect the selected Windows power mode.

## 8. Input latency

The target is latency at or below a native D3D12 PC game at the same frame rate, proven with numbers in LATENCY.md.

- Measure the whole chain first: input sampling point, simulation, render queue depth, present mode and display.
- Use a flip-model swapchain with tearing support, a waitable swapchain object and a maximum frame latency of 1.
- Support VRR properly: G-Sync, FreeSync and a VRR-aware frame cap just under the refresh rate.
- Integrate NVIDIA Reflex, AMD Anti-Lag 2 and Intel XeLL. Provide a vendor-neutral fallback using late input sampling and a render-queue limit.
- Sample input as late as possible in the frame, on a dedicated high-priority thread. Gameplay input never passes through the Windows message queue.
- Remove hidden input buffering in the game's own code: queued frames of input, smoothing filters and fixed-rate polling tied to the old 30 or 60 Hz tick.
- Controller: use the lowest-latency API available, poll at the device's full rate, and add no dead zone or smoothing on top of the game's own.
- Give me a click-to-photon test I can run with a phone's slow-motion camera, with clear steps and a results template.

## 9. Mouse, keyboard and controllers

The game must never treat the mouse as a fake analog stick.

Mouse

- Use Raw Input: no OS acceleration, no smoothing, one-to-one response, correct at 1,000 to 8,000 Hz polling, independent of frame rate.
- Feed mouse deltas straight into the camera and aim code. Find and bypass the stick dead zone, response curve, aim acceleration and turn-speed cap.
- Separate sensitivity for look, aim, scoped weapons, vehicles and aircraft. Invert options per mode. Optional FOV-scaled sensitivity.
- Optional mouse steering and mouse flying toggles, as GTA V offers.

Keybinds: GTA V's PC layout, mapped by action

1. Pull Rockstar's official GTA V PC default controls. Save the full list with its source link in KEYBINDS-REFERENCE.md.
2. Extract every action this game exposes, per mode: on foot, combat, cover, vehicle, bike, aircraft, boat, menus, phone.
3. Build a mapping table: this game's action, the equivalent GTA V action, GTA V's default key. An action with an equivalent gets that exact key.
4. An action with no equivalent gets the nearest free key by the same logic: left-hand reach and no conflicts within a mode. List these separately for my approval.
5. Ship a second preset called Standard PC Shooter, plus full rebinding.

Core GTA V defaults to start from. Verify each against the reference before use.

| Mode | Action | Key |
|---|---|---|
| On foot | Move | W A S D |
| On foot | Sprint | Left Shift |
| On foot | Jump or climb | Space |
| On foot | Stealth | Left Ctrl |
| On foot | Take cover | Q |
| On foot | Enter or exit vehicle | F |
| On foot | Context action | E |
| On foot | Fire or attack | Left Mouse |
| On foot | Aim or lock on | Right Mouse |
| On foot | Reload | R |
| On foot | Weapon wheel | Hold Tab |
| On foot | Next or previous weapon | Mouse Wheel |
| On foot | Weapon slots | Number keys |
| On foot | Throw grenade while aiming | G |
| On foot | Look behind | C |
| On foot | Change camera view | V |
| On foot | Special ability | Caps Lock |
| On foot | Character or quick switch | Hold Left Alt |
| On foot | Phone | Up Arrow, arrows to navigate, Enter select, Backspace back |
| On foot | Interaction menu | M |
| On foot | Pause and map | P or Esc |
| On foot | Expand radar | Z |
| Vehicle | Accelerate, brake or reverse | W, S |
| Vehicle | Steer | A D |
| Vehicle | Handbrake | Space |
| Vehicle | Horn | E |
| Vehicle | Headlights | H |
| Vehicle | Duck | X |
| Vehicle | Radio | Hold Q for wheel, tap for next |
| Vehicle | Cinematic camera | R |
| Vehicle | Aim and fire | Right Mouse, Left Mouse |
| Aircraft | Throttle | W S |
| Aircraft | Yaw | A D |
| Aircraft | Pitch and roll | Numpad 8 and 5, 4 and 6 |
| Aircraft | Landing gear | G |
| Menus | Accept, back | Enter or left click, Esc or Backspace or right click |

Rebinding

- Conflict detection, two binds per action, mouse side buttons, hold or toggle per action, per-mode sets, reset to default, import and export.
- Sensible keyboard handling for analog actions such as walk versus run and partial throttle.

Menus and prompts

- True mouse support in every menu: visible cursor, hover states, click, scroll wheel, drag on sliders and the map, right click or Esc to go back.
- Hook the game's UI system so the cursor drives real focus. Do not emulate a d-pad.
- Keyboard and mouse glyphs replace controller glyphs in prompts, tutorials and menus. Glyphs switch automatically to the last-used device.
- Hot-swap between controller and mouse and keyboard at any moment with no pause or prompt.
- Real keyboard text entry wherever the game opens a console virtual keyboard.

Controllers

- Xbox, DualSense, DualShock 4, Switch Pro and generic XInput and DirectInput pads.
- Rumble, adaptive triggers and haptics where the device supports them. Gyro aim as an option.
- Correct glyphs per controller brand. Adjustable dead zones and response curves. Steam Input friendly.

## 10. Native PC feature set

Display

- Any resolution and aspect ratio: 16:9, 16:10, 21:9, 32:9, and handheld 16:10 at 800p and 1200p.
- Correct FOV scaling and HUD anchoring on ultrawide. Option to keep the HUD in the centre 16:9 area.
- Borderless, windowed and fullscreen modes. Monitor selection. Clean alt-tab. No crash on display or device change.
- HDR with calibration for peak brightness and paper white. Correct SDR gamma.
- FOV sliders for on foot, vehicles and first person where the game has it.

Graphics menu

- Individual controls for texture quality, shadows, reflections, ray tracing, global illumination, LOD and draw distance, population and traffic density, volumetrics, water, particles, ambient occlusion and anisotropic filtering.
- Separate toggles for motion blur, film grain, chromatic aberration, depth of field, lens flare, vignette and camera shake.
- Anti-aliasing and upscaler selection with a sharpness slider and render-scale slider from 50 to 200%.
- Every option shows its fps cost and VRAM cost. A live VRAM meter shows usage against the card's budget.
- A preview image or short description for each option so the user knows what changes.
- Settings apply without a restart wherever the engine allows. The rest are clearly marked.

Audio

- Output device selection, stereo, surround and spatial audio, separate volume sliders, dynamic range option, no crackle at high fps.

Saves and files

- Saves in a standard Windows user folder with automatic rotating backups and optional import of a console save.
- All settings in one readable config file, with a per-profile override.

Quality of life

- Skip intro videos. Fast resume. Screenshot key with lossless output. Photo mode hooks if the game has one.
- Accessibility: subtitle size and background, colour-blind filters, hold-to-toggle conversions, reduced camera shake, UI scale.

## 11. Hardware compatibility

Every PC above the true minimum spec gets a working, tuned experience.

- Support NVIDIA, AMD and Intel Arc GPUs, modern integrated graphics, and Windows handhelds.
- Detect the D3D12 feature level and optional features at startup. Choose code paths to match. Missing features degrade gracefully with a clear note in the log.
- Keep per-vendor and per-driver workarounds in one data file, each with the driver range it applies to and the reason.
- Determine the true minimum and recommended specs by measurement. Publish them in COMPAT.md with expected fps per preset for each GPU tier.
- Show a clear, friendly message when hardware is below minimum, stating exactly which requirement failed.
- Build tier presets from real data: entry (4 to 6 GB VRAM), mainstream (8 GB), high (12 to 16 GB), enthusiast (24 GB and up), integrated and handheld.
- Test matrix for me: at least one NVIDIA, one AMD and one Intel GPU, plus a low-VRAM card and a handheld if I can get one. List exactly what to check on each.

## 12. Launcher features

Keep every VODKA feature listed in FEATURE-PARITY.md, including its setup flow, its settings and its launcher toggles. Then add the following. Nothing VODKA does is removed without my sign-off. Where we rebuild a VODKA feature, ours must do everything the original did, and do it better.

First-run setup

- Locate and verify the game dump with a hash check and a missing-file report.
- Hardware scan: CPU model, cores and instruction sets; GPU, VRAM and driver version; RAM; storage type and free space; display resolution, refresh rate, HDR and VRR.
- Optional 60-second benchmark, then a preset choice: Max Performance, Balanced, Quality, Quiet, Battery or Custom. Each shows its expected fps range on this machine.
- Shader precompilation with a progress bar and time estimate.
- Input choice: GTA V layout or Standard PC Shooter, with a one-screen summary of the keys.

Performance overlay and counters

Each item is its own toggle in the launcher and in the in-game overlay, with a global show or hide hotkey.

- FPS counter, with a choice of real fps, generated fps or both.
- Frame time in ms and a live frame-time graph.
- 1% and 0.1% lows over a rolling window.
- CPU load per core and total, CPU temperature and clock speed.
- GPU load, GPU temperature, GPU power draw, fan speed.
- VRAM and RAM used against the budget.
- Input latency and render latency in ms.
- Current render resolution, upscaler mode and dynamic-resolution scale.
- CPU-bound or GPU-bound indicator.
- Clock, session timer, and battery level on laptops and handhelds.
- Overlay customization: corner or free position, size, opacity, colour, font, compact or detailed layout, and saved overlay presets.

Optimization features

- One-click Optimize: re-scan hardware and re-tune settings to a chosen fps target.
- Target-fps mode: the user picks a number and dynamic resolution and upscaling hold it.
- Auto-tune after driver or hardware change, with a prompt before applying.
- Shader cache manager: rebuild, clear, show size, and automatic rebuild when the driver changes.
- Background-app check that warns about known fps-killing software and overlays.
- CPU options: core affinity mode, priority class, and a toggle to keep the game off E-cores.
- Memory options: texture pool size, streaming budget, and a low-VRAM mode.
- Power options: Quiet mode, menu and background fps caps, battery preset.
- Latency options: Reflex, Anti-Lag 2 or XeLL mode, VRR-aware cap, render-queue limit.
- Per-scene dynamic settings, for example lower density only while driving fast, as an advanced option.

Settings and customization

- Full graphics, display, audio, input and accessibility settings from the launcher, mirrored in game.
- Settings search box. Every setting has a plain description, its fps and VRAM cost, and a reset control.
- Basic and Advanced views. Advanced reveals every tunable with safe ranges.
- Named profiles, for example "4K quality" and "240 Hz competitive", switchable from the play screen. Import, export and share profiles as a file.
- Compare two profiles side by side with their benchmark results.
- Launcher themes: dark, light, high contrast and accent colour choice. Custom background image. Compact or comfortable density. UI scale.
- Custom hotkeys for overlay, screenshot, benchmark, fps-cap toggle and profile switch.
- Launch options: monitor, window mode, skip intros, offline mode, custom arguments.

Tools

- Built-in benchmark with history, graphs over time and an export file I can send back.
- One-click diagnostics bundle: logs, config, hardware info and crash dump.
- Crash handler with a readable cause and a safe-mode relaunch.
- Driver check with warnings for known-bad versions and a link to the vendor page.
- Mod and patch manager with load order, toggles, conflict warnings and per-profile mod sets.
- Save manager with backups, restore points and console-save import.
- Update channel for our build with release notes and rollback to the previous version.
- Game file verify and repair against the original dump hashes.
- Play-time tracking, optional Discord presence, optional add-to-Steam shortcut. All off by default.
- Screenshot gallery and a capture hotkey.

## 12A. Setup, hardware scan and presets

This is the flow every user goes through after pointing the launcher at their game files, as in VODKA's setup, extended.

Step 1: game files

- Pick the dump folder, or let the launcher find it. Verify every file by hash. Report missing or damaged files by name.
- Build our native-format output in a separate folder: converted shaders, pipeline cache and patched executable. Show progress and remaining time. The original stays untouched.

Step 2: hardware and PC scan

The scan takes a few seconds and reads:

- CPU: model, physical and logical cores, P-core and E-core layout, cache size, instruction sets, current clock behavior.
- GPU: model, VRAM, driver version and date, D3D12 feature level, ray tracing support, which upscalers and frame generation it supports, whether it is integrated or discrete, and which GPU drives the display.
- Memory: amount, speed, and whether it runs in dual channel.
- Storage: SSD or hard drive, NVMe or SATA, free space, measured read speed on the game folder.
- Display: resolution, refresh rate, HDR capability and peak brightness, VRR support, and whether the refresh rate in Windows is set below what the monitor supports.
- System: Windows build, Game Mode, power plan, laptop on battery or mains, background apps known to hurt fps, overlays that conflict.
- Input: connected controllers and their type, mouse polling rate.

The launcher shows the result as a plain summary card with a rating per component and the single biggest limit on this PC, for example "Your GPU is the limit at 4K" or "Your monitor is set to 60 Hz but supports 144 Hz". Each finding has a one-click fix or a short instruction where a fix is possible.

Step 3: optional benchmark

- A 60-second run of real gameplay scenes replaces estimates with measured numbers. Skippable, and re-runnable any time.

Step 4: choose how to play

| Preset | Goal | How it gets there |
|---|---|---|
| Performance | Highest stable fps | Lower-cost settings, upscaling at performance or balanced mode, latency reducer on, uncapped or capped at refresh |
| Balanced | High fps with strong visuals | Settings tuned by cost per visual gain, quality upscaling, cap at refresh rate |
| Quality | Best image this PC can hold at a smooth frame rate | High or maximum settings, native AA or quality upscaling, ray tracing where the GPU can afford it |
| Custom | The user decides everything | Opens the full settings with the scan's recommendation pre-filled as a starting point |
| Quiet | Cool and silent | Frame cap plus dynamic resolution holding GPU load near 70 to 85% |
| Battery | Longest play time on laptops and handhelds | Lower cap, lower resolution scale, reduced background work |
| Competitive | Lowest latency | Uncapped or VRR cap, latency reducer at its strongest mode, post effects off |
| Cinematic | Maximum visuals | Everything maxed, 30 or 60 fps cap by choice, for screenshots and showcase |

Rules for presets:

- Presets are computed per machine from the scan and benchmark, not fixed lists. The same preset name produces different settings on different PCs.
- Each preset card shows its expected average fps, 1% low, resolution, VRAM use and power draw on this PC before the user picks it.
- The launcher marks one preset as Recommended and says why in one sentence.
- A target-fps picker sits beside the presets: choose 60, 90, 120, 144, 165, 240 or a custom number, and the preset adjusts to hold it.
- Changing any setting by hand switches the profile to Custom and keeps the user's changes. A "what changed from the preset" list is always available.
- Re-scan runs automatically when the GPU, driver, monitor or power source changes, and asks before changing anything.
- Advanced users can edit the rules that generate presets in a readable file.

Step 5: controls and finish

- Choose GTA V layout or Standard PC Shooter. Detect the controller and show its glyphs.
- HDR calibration if the display supports it. Brightness and gamma check otherwise.
- A final summary screen, then Play. The whole flow is skippable with safe defaults and can be re-run from settings.

## 12B. More features to build

These go beyond VODKA and beyond what I listed. Build them after the core goals are met, in the order that helps users most. Propose anything larger in PROGRESS.md first.

Behaves like a native Windows game

- Registers as a game with Windows so Game Mode, the Game Bar, per-app GPU preference and per-app HDR and VRR settings apply.
- Windows notifications for finished shader builds and updates. Taskbar progress during setup. Jump-list shortcuts for Play and each profile.
- Works correctly with capture and monitoring tools, vendor overlays, Steam overlay and Steam Input when added as a non-Steam game.
- Correct behavior on sleep, resume, display hot-plug, audio device change, controller disconnect and remote desktop.
- Proper installer and uninstaller, portable mode, and support for several game installs or versions side by side.

Smarter performance

- Automatic profile switching: docked versus handheld, mains versus battery, one monitor versus another.
- Adaptive quality: when fps drops below the target for several seconds, lower the cheapest-to-notice settings first, then restore them when headroom returns. Every step is logged and can be disabled.
- Frame-time analyzer: after a session, show where stutters happened and what caused them, CPU, GPU, streaming or shader, with a suggested fix.
- Stutter-free guarantee mode: finish every shader and asset conversion before allowing play.
- Upscaler library manager: detect installed upscaler versions and let the user select which one to use.
- VRAM guard: predict VRAM use before applying settings and block combinations that would overflow, with an explanation.
- Load-time optimizer: reorder and pack assets for faster streaming on the user's drive.
- Background mode: pause or throttle rendering when minimized, resume instantly.

Settings experience

- Live preview: change a setting and see the effect on a paused frame, with an A and B split view.
- Safe apply: display and resolution changes revert after 15 seconds unless confirmed.
- Undo history for settings and a "what changed since last session" list.
- In-game quick menu on one key for fps cap, upscaler mode, overlay and profile switch without opening full settings.
- Per-display and per-controller profiles remembered automatically.
- Sensitivity converter: enter a GTA V or other game's mouse sensitivity and get the matching value here.
- Input test screen: shows every key, button, stick, trigger and mouse movement live, with polling rate.
- Built-in latency test and built-in monitor refresh and VRR check.

Customization

- HUD options: scale, opacity, safe-zone, per-element show or hide, minimap size and position.
- Crosshair options where the game shows one: style, size, colour.
- Launcher layout options: reorder the sidebar, pin favourite settings to the play screen, choose what the home screen shows.
- Overlay layouts saved per profile, with a streamer mode that hides personal details.
- Sound packs and themes for the launcher, all optional.

For power users

- Command-line and headless mode for benchmarks and automated test runs.
- A developer console and a free camera for testing, off by default.
- A documented mod loader: load order, per-mod settings pages inside the launcher, and a clean API for script and asset mods.
- Exportable performance reports with graphs, for comparing builds and drivers.
- A config file reference documenting every option, its range and its default.

## 13. UI overhaul and design system

Rebuild the launcher and every overlay we own so the product is unmistakably ours. Keep VODKA's overall layout language and feel so it stays familiar. Change the identity: typography, colour, iconography and logo.

Design system (write DESIGN.md first, then build)

- Typography: one display face and one UI face, both licensed for bundling. Define the full type scale, weights and line heights.
- Colour: tokens for background, surface, border, text, accent, success, warning and danger. No hard-coded colours anywhere. All text meets WCAG AA contrast.
- Spacing, corner radius, elevation and motion tokens. Animations are short and purposeful and can be turned off.
- Component library: buttons, toggles, sliders, dropdowns, tabs, cards, lists, tooltips, modals, toasts, progress bars and graphs. Each has hover, focus, pressed, disabled and loading states.
- One theme file controls all branding, so the later rebrand is a file swap.

Surfaces to rebuild

- Launcher: play screen, first-run setup, hardware scan results, preset picker, graphics, display, input and keybinds, controller, audio, overlay, optimization, mods, benchmark, diagnostics, updates, about.
- In game: performance overlay, settings overlay, key prompts and glyphs, notifications, crash and error screens.

Ease of use

- The play button is reachable in one click from launch. First-run setup takes under two minutes excluding shader compilation.
- A new user never needs to open Advanced to get a good experience.
- Every screen works with mouse, keyboard only and controller only, with visible focus and screen-reader labels.
- DPI-aware from 100% to 300% scaling, from 720p handheld screens to 4K and ultrawide. No clipped text.
- All strings live in a localization file from day one.

UI performance budget

| Measure | Budget |
|---|---|
| Launcher cold start to interactive on an SSD | Under 1 second |
| Launcher idle CPU and GPU use | Near 0% |
| Launcher idle memory | Under 150 MB |
| Launcher animation and scrolling | 60 fps minimum, no dropped frames |
| In-game overlay cost when visible | Under 0.3 ms per frame |
| In-game overlay cost when hidden | Zero |

The launcher releases its heavy processes when the game starts. If the current UI framework cannot meet the budget, evaluate alternatives in RESEARCH.md and recommend one before rewriting.

Make it ours

- Replace VODKA naming, logos and strings on all user-facing surfaces with values from the theme file.
- Our own app icon, window title, installer, config folder and update channel.

## 14. Quality, stability and the testing loop

Engineering quality

- Structured logging with levels. Logs rotate and never fill the disk.
- Automated checks on every commit: build, unit tests for input mapping, config parsing and hardware detection, and a smoke test that boots to the menu.
- Soak guidance for long sessions: memory growth, handle leaks and VRAM creep.
- REGRESSIONS.md: every bug I report gets an entry, a root cause and a fix note.
- POLISH.md: every rough edge you notice. Clear it before starting new features.

How we test together

I do all hands-on testing. You cannot see my screen.

- Each build ships with TESTPLAN.md: numbered steps, what to look for, exactly which files to send back, and roughly how long it takes.
- Do not call a build 120-ready until your research and profiling give a written, concrete reason to expect it on my rig.
- When I report results, update BASELINE.md, re-rank the bottlenecks and plan the next iteration.
- Version every build. Keep a CHANGELOG.md in plain language.

## 15. Working autonomously

I am away. Keep going without waiting for me.

- Maintain PROGRESS.md at the repo root: current phase, what is done, what is in progress, the next five tasks, open questions for me, and each decision you made with its reasoning. Update it after every meaningful step.
- At the start of every session, including after a usage limit or restart, read PROGRESS.md and continue from where it stopped.
- When blocked on something only I can answer, write the question into PROGRESS.md, choose the most reasonable assumption, label it as an assumption, and move to the next unblocked task.
- Never do anything irreversible to the original game dump or to my system settings.
- After each milestone, review your earlier work against section 1 and fix what falls short.
- Propose large additions in PROGRESS.md with cost and benefit before building them.
- Do not declare the project finished. When every check in section 16 passes, find the weakest remaining area and improve it.

## 16. Definition of done

The standard is a release people would assume came from a top studio's PC team. A milestone is finished only when its checks pass with measured evidence.

- [ ] 120 fps or more in real frames at the Balanced preset on my rig in the benchmark route, with stable 1% lows.
- [ ] 90 fps or more at 4K high settings on my rig, and uncapped mode running well beyond 120 where the hardware allows.
- [ ] Game logic verified correct at 30 fps and at 240 fps.
- [ ] No shader, streaming or traversal stutter after first-run compilation.
- [ ] The game runs as a native Windows program with no emulation and no per-frame translation, NATIVE-STATUS.md shows stages 1 to 3 complete, and OVERHEAD.md shows our code under 2% of frame time.
- [ ] Measured input latency at or below a native D3D12 PC game at the same fps.
- [ ] Quiet preset holds its fps target with GPU load near 70 to 85% and no thermal throttling.
- [ ] Whole game completable on mouse and keyboard alone and on controller alone, every menu included, with correct glyphs.
- [ ] GTA V keybind mapping table approved by me and shipped as the default.
- [ ] Working presets verified on at least one NVIDIA, one AMD and one Intel GPU, plus a low-VRAM card.
- [ ] FEATURE-PARITY.md fully checked off. No VODKA feature lost.
- [ ] Every overlay counter and launcher toggle in section 12 works and is customizable.
- [ ] DESIGN.md implemented on every surface and the UI performance budget met.
- [ ] No crash in a 4-hour soak session and no memory growth over time.
- [ ] Fresh-machine install completes setup with zero manual file editing.
- [ ] All documents named in this prompt exist and are current.

First action. Start Phase 0 now. Your first output is ARCHITECTURE.md, FEATURE-PARITY.md, BASELINE.md with whatever you can measure without me, PROGRESS.md, and a ranked plan for the first performance and input milestones.
