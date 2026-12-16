# Moonshine

Moonshine runs the Xbox Series release of Grand Theft Auto VI on a Windows PC from a copy you own,
and makes it play like a PC game: real frames at high frame rates, low input lag, mouse and keyboard
that feel native, and a quiet machine while you play.

The game's code already runs directly on your processor; the Xbox Series uses the same x86-64
architecture as a PC. Moonshine's engine stands in for the console's system services and turns the
console's graphics work into Direct3D 12 for your graphics card. The desktop app sets all of it up
for your hardware, prepares the shaders, and starts the game.

> **Status:** beta. The first release, 1.0.0, is being tested. Expect changes between betas.

This repository contains no game files, game code, game assets, saves or proprietary SDK binaries.
You supply your own copy of the game. Moonshine is an independent project with no connection to the
game's developer or publisher. It began as a fork of [VODKA](https://github.com/skuza-oss/vodka) and
is developed separately; see [Credits](CREDITS.md).

## Contents

- [Features](#features)
- [Requirements](#requirements)
- [Install](#install)
- [First start](#first-start)
- [Playing](#playing)
- [Performance and quiet running](#performance-and-quiet-running)
- [Controls](#controls)
- [Troubleshooting](#troubleshooting)
- [Build from source](#build-from-source)
- [Versions and releases](#versions-and-releases)
- [Privacy](#privacy)
- [License](#license)

## Features

- **Real frames.** Every frame on screen is rendered. Frame generation is never turned on for you;
  frame caps run from 30 to 240 FPS, or off.
- **Set up for your PC.** Moonshine reads your graphics card, video memory, processor and display,
  then offers profiles sized to them: Performance, Balanced, Quality, Quiet, Competitive, Cinematic,
  Battery on laptops, or your own. Resolution follows your display automatically.
- **Optimizer.** Pick the frame rate you want (60, 90, 120 or 144). Moonshine sets the best look it
  expects your PC to hold there, then corrects itself after each session from what it measured.
- **Low input lag by default.** NVIDIA Reflex on GeForce cards, AMD Anti-Lag 2 on Radeon cards
  (experimental), a frame queue limit elsewhere, and key and button reads that happen the moment you
  press.
- **Quiet hardware.** A minimized or covered game runs at a lower cap, and the Quiet profile caps
  menus and pauses too. On two-die
  Ryzen X3D processors the whole game stays on the die with the extra cache, as Windows does for
  games it recognizes. Moonshine never changes clocks, voltages, power limits or fan curves.
- **Mouse and keyboard like a PC game.** 1:1 raw mouse aim, a GTA V-style key layout, a mouse that
  works in the game's menus and map, PC key prompts, and a live key editor in game.
- **Controllers.** Xbox and PlayStation controllers, including DualSense triggers, haptics and light
  bar.
- **Change settings while you play.** F9 shows frame rate, 1% lows, frame time, card temperature and
  power. F10 changes caps, graphics and controls live.
- **A report after every session.** Play time, frame rate, lows, the stretches that held it back and
  how hot the card ran, with one-click suggestions.
- **PC Setup checks.** Pagefile, drivers, GPU selection on PCs with two graphics adapters, hardware
  scheduling, overlays and remappers that cause trouble, memory and disk space.
- **Upscaling and picture.** DLSS, FSR and XeSS, HDR10, ultrawide and any-resolution support,
  first-person field of view, and switches for motion blur, depth of field, vignette and other screen
  effects.
- **Mods.** Load trusted `.asi` and `.dll` mods from the mods folder.

## Requirements

| | Minimum |
|---|---|
| System | Windows 10 or 11, 64-bit |
| Processor | x86-64 with AVX2 (Intel since 2013, any AMD Ryzen) |
| Graphics | Direct3D 12 with hardware ray tracing, Shader Model 6.6, Resource Binding Tier 3 and enhanced barriers: GeForce RTX 20, Radeon RX 6000, Intel Arc or newer, with a current driver |
| Memory | 16 GB; 32 GB recommended |
| Storage | An SSD with room for the game, about 5 GB of prepared shaders, and a cache of decoded game data you can cap in Settings |
| Game | Your own copy of the Xbox Series release |

GeForce RTX cards are the tested configuration. Radeon RX 6000 and newer work and are still being
tuned. Intel Arc is unverified. The System page in the app tells you if your card is missing anything
the game needs.

## Install

1. Open the [Releases](../../releases) page and download `Moonshine-Setup.exe` and `SHA256SUMS.txt`
   from the same release.
2. Check the download in PowerShell and compare the result with its line in `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash -Algorithm SHA256 .\Moonshine-Setup.exe
   ```
3. Run the setup and choose a folder outside the game's folder.

For a portable copy, download `moonshine-win64.zip` instead, check it the same way, and extract it
to a writable folder. An empty file named `moonshine-portable.txt` beside `Moonshine.exe` keeps
Moonshine's settings in that folder.

## First start

1. **Game folder.** Point Moonshine at the folder that holds `game_scarlett_master.exe`.
2. **Runtimes.** Install the recommended files: Microsoft's Direct3D 12 runtime and the upscaler for
   your card. Each download is checked against a fixed SHA-256 hash.
3. **Profile.** Keep the one Moonshine recommends for your hardware, pick another, or choose Custom
   to keep your own settings.
4. **Shaders.** Prepare shaders once. This translates the game's shaders for your card and takes a
   while the first time; later updates only prepare what changed.
5. **Play.**

## Playing

| Key | Action |
|---|---|
| F9 | Performance overlay: off, compact, full |
| F10 | Live settings and controls |
| F7 | First-person camera |
| F6 | Release or capture the mouse |
| Alt+Enter | Borderless fullscreen |

Close the game normally to get the session report on the Play page.

## Performance and quiet running

- Start from the profile Moonshine recommends, then use **Tuned for this PC** to aim for frame rate,
  quiet running or picture quality.
- Or let the **Optimizer** do it: pick a frame rate on the Play page and play for a few minutes. After
  each session it moves the look up or down, or lowers the cap when the processor is what holds the
  frame rate back, since a lighter picture would not help there.
- A steady cap feels smoother than a higher rate the PC cannot hold. When a session shows your PC
  missing its cap, the session report offers a cap it can hold.
- The first session after shader preparation or an update may hitch while pipelines finish; it
  settles after that.
- Keep Windows on the Balanced power plan, especially on Ryzen X3D processors.

## Controls

The default mouse and keyboard layout follows GTA V on PC. Rebind any action in **Settings › Mouse &
Keyboard** or in game under **F10 › Controls**; changes apply at once. Controller options are under
**Settings › Controller**, and button prompts (PC keys, Xbox or PlayStation) follow what you play
with or can be set by hand.

In the game's menus:

| Action | Mouse and keyboard |
|---|---|
| Previous or next tab | Q or E, or click the tab |
| Select a row | Move the mouse over it |
| Change a slider or a list of choices | Drag sideways with the left button, Shift + wheel, or tilt the wheel |
| Scroll a list | Wheel |
| Back | Esc or right click |
| Map | P; drag to pan, wheel to zoom |

## Troubleshooting

| Problem | What to do |
|---|---|
| The game will not start | Open **System** and apply the fixes it lists, then **Logs** for the exact error. |
| Stutter in the first minutes | Pipelines are finishing. Let shader preparation complete before playing. |
| "Enhanced barriers" error | Update your graphics driver. |
| A PlayStation controller does nothing | Install SDL3 under Runtimes and choose SDL as PlayStation input. |
| The app reports WebView2 missing | Install Microsoft's Evergreen WebView2 Runtime. |
| Clicking a menu tab does nothing | Use Q and E. To help fix it, start the game with `LARP_MENU_DUMP` set to a folder: each click on a menu writes the menu's layout there. `LARP_MENU_TAB_CLICK=0` turns tab clicks off. |

## Build from source

You need Rust (via rustup; the toolchain is pinned in `rust-toolchain.toml`), Visual Studio Build
Tools with the C++ x64 workload and the Windows SDK, the DirectX Shader Compiler, Node.js 24 and
pnpm 11. NSIS builds the setup file.

```powershell
.\scripts\check.ps1                  # every test: engine and app
.\scripts\check.ps1 -Scope Runtime   # the engine only
.\scripts\check.ps1 -Scope Launcher  # the desktop app only
.\scripts\build-release.ps1          # portable folder, ZIP, setup and checksums under dist\
```

The checks need no game files.

## Versions and releases

Moonshine follows [Semantic Versioning](https://semver.org/). Every release is tagged `vX.Y.Z` and
published on the Releases page with the setup file, the portable ZIP, `SHA256SUMS.txt` and the
source for that exact build. Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## Privacy

Moonshine sends nothing about you or your PC anywhere. It connects to the internet only to download
a runtime you choose to install. New versions are announced on the Releases page.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE) and [CREDITS.md](CREDITS.md) for the projects and people
Moonshine builds on.
