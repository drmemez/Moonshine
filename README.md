# Moonshine

[![Latest release](https://img.shields.io/github/v/release/drmemez/Moonshine?sort=semver&label=latest%20release)](https://github.com/drmemez/Moonshine/releases/latest)
[![Latest beta](https://img.shields.io/github/v/release/drmemez/Moonshine?include_prereleases&sort=semver&label=latest%20beta)](https://github.com/drmemez/Moonshine/releases)
[![License](https://img.shields.io/github/license/drmemez/Moonshine)](LICENSE)

**Grand Theft Auto VI on PC, from the Xbox Series copy you own: real frames at high frame rates, low
input lag, mouse and keyboard that feel native, and a PC that stays quiet while you play.**

Moonshine is a standalone Windows x64 compatibility runtime and desktop app for the Xbox Series
release of Grand Theft Auto VI. The game's code already runs directly on your processor, since the
Xbox Series uses the same x86-64 architecture as a PC. Moonshine's engine stands in for the console's
system services and turns the console's graphics work into Direct3D 12 for your graphics card. The
desktop app scans your hardware, picks settings that fit it, prepares the shaders and starts the
game.

> **Status:** the game is playable from the prologue into the open world on the tested PC. The
> badges above always show the newest release, and Moonshine updates itself to it from the app.
> Read [Benchmarks](#benchmarks) for what has been measured and what is still an estimate.

This repository and its releases contain no game files, game code, game assets, saves, caches or
proprietary SDK binaries. You supply your own copy of the game. Moonshine is an independent project
with no connection to the game's developer or publisher.

## Where Moonshine comes from

Moonshine was built from a fork of [VODKA](https://github.com/skuza-oss/vodka) 0.7.6, itself a fork of
the larp compatibility layer, and has been heavily changed since. The engine underneath carries the
work of every project listed in [CREDITS.md](CREDITS.md); the goals are Moonshine's own:

- **Speed first, your choice on top.** The work goes into rendering real frames faster, and that is the
  default. DLSS, FSR and XeSS upscaling and frame generation are all there for you to combine as you
  like.
- **PC input.** Mouse and keyboard behave the way GTA V's PC version does, in the world and in every
  menu, and controllers are read directly with no extra software.
- **Quiet hardware.** A high frame rate should not need a card at full power and fans at full speed.
- **A good start on any PC.** The app reads the hardware and sets the game up for it, then adjusts
  from what each session measured.

What changed since the fork:

| Area | VODKA 0.7.6 | Moonshine |
|---|---|---|
| Setup | Graphics presets | **Tuned for this PC**: seven goals (Performance, Balanced, Quality, Quiet, Competitive, Cinematic, Battery) sized from a scan of the card, its video memory and the processor, plus the display's own resolution |
| Tuning | Manual | **Optimizer**: pick 60, 90, 120 or 144 FPS and it sets the look, then corrects the look or the cap after every session of three minutes or more |
| Frame caps | Title-paced | 30 to 240 FPS paced by the runtime, a guard that holds the cap at 60 if the game's clock would run fast, and separate caps for menus and for a game in the background, all changeable live in F10 |
| Input lag | Inputs read every 8 ms | Read every 4 ms at above-normal priority, and at once when a key, button or trigger changes; Reflex On (not Boost) on GeForce, AMD Anti-Lag 2 on Radeon, a frame queue limit elsewhere |
| Processor | Windows' scheduling | On two-die Ryzen X3D processors the game stays on the die with the extra cache: 0.78 ms of translation per thousand draws instead of 1.04 in the measured run |
| Controllers | Xbox; PlayStation through SDL or native reading | DualSense, DualSense Edge and DualShock 4 read directly over USB and Bluetooth, listed in the app as connected, with PlayStation prompts in game while you use one |
| Mouse and keyboard | Upstream bindings | GTA V's PC layout on foot, in vehicles and in aircraft; Q and E switch menu tabs and clicking a tab works; drag or tilt the wheel to change sliders; mouse in the F10 menu; optional mouse steering and flying |
| Session feedback | Logs | A report after every session: time, average FPS, 1% low, late frames and their causes, card power and temperature, and a one-click steadier cap |
| Desktop app | VODKA's design | A new app with four layouts (Top bar, Sidebar, Focus, Side panel), eight colour themes and your own colours, a plain description on every setting, controller navigation, saved profiles, a settings file that carries your key binds |
| Network | Update checks, mirror, donation and chat links | An update check you can turn off, and the runtimes you ask for. Nothing else |
| Saves | Import from VODKA and LarpCity | Import from 20 ports' save folders, portable copies included |
| Mods | `.dll` and `.asi` files | A mod's `.zip` keeps its own folders; an install guide on the Mods page |
| Releases | ZIP | Setup file, portable ZIP, SHA-256 checksums and the matching source for every version |

## Contents

- [Features](#features)
- [Benchmarks](#benchmarks)
- [Requirements](#requirements)
- [Install](#install)
- [First start](#first-start)
- [Profiles and the Optimizer](#profiles-and-the-optimizer)
- [Playing](#playing)
- [Controls](#controls)
- [Graphics and picture](#graphics-and-picture)
- [Performance and quiet running](#performance-and-quiet-running)
- [Saves](#saves)
- [Mods](#mods)
- [Settings file](#settings-file)
- [Troubleshooting](#troubleshooting)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [Build from source](#build-from-source)
- [Versions and releases](#versions-and-releases)
- [Reporting a problem](#reporting-a-problem)
- [Privacy](#privacy)
- [License and credits](#license-and-credits)

## Features

- **Real frames by default, frame generation when you want it.** Profiles render every frame. Frame
  generation sits beside them on the Play page: DLSS at 2×, 3× or 4× on GeForce RTX, FSR at 2× on most
  cards, XeSS on Intel Arc and at 2× elsewhere. Caps run from 30 to 240 FPS.
- **Set up for your PC.** Moonshine reads your graphics card, video memory, processor, display and
  battery, then recommends a profile. Resolution follows your display, and the resolution menu
  names the sizes (4K, 1440p, 1080p) and marks the one that matches your screen.
- **Optimizer.** Choose the frame rate you want. Moonshine picks the best look it expects your PC to
  hold there and adjusts after each session from what it measured. When the processor sets the pace
  it keeps your picture and moves the cap instead, since a lighter picture would not help.
- **Low input lag by default.** NVIDIA Reflex on GeForce cards, AMD Anti-Lag 2 on Radeon cards
  (experimental), a frame queue limit elsewhere, and key, button and trigger reads the moment they
  change.
- **Quiet hardware.** Reflex On instead of Boost, so the card is not held at full clocks under a
  cap; lower caps while the game is minimized or covered; a Quiet goal that caps menus too. Moonshine
  never changes clocks, voltages, power limits or fan curves.
- **Mouse and keyboard like a PC game.** 1:1 raw mouse aim on its own thread, GTA V's key layout, a
  cursor that drives the game's own menus and map, PC key prompts, a key editor in the app and a live
  one in game.
- **Controllers.** Xbox, DualSense, DualSense Edge and DualShock 4 (both versions), the PlayStation
  pads read directly over USB or Bluetooth with no Steam Input or DS4Windows. Settings › Controller
  lists what is connected. DualSense adaptive triggers, haptics and light bar.
- **Change settings while you play.** F9 shows frame rate, 1% low, frame time, how busy the card and
  processor are, memory, card temperature and power. F10 changes caps, graphics, HDR and controls
  live.
- **A report after every session**, with the stretches that held the frame rate back and what to do
  about them.
- **PC checks.** Pagefile, driver, graphics card features, the right card on PCs with two, hardware
  scheduling, power plan, display refresh rate, overlays and remappers known to cause trouble, memory
  and disk.
- **Upscaling and picture.** DLSS, FSR and XeSS, HDR10, ultrawide and any resolution with a scaled
  HUD, first-person field of view, anisotropic filtering, and switches for motion blur, depth of field,
  vignette and other screen effects.
- **Saves from other ports.** The Saves page finds saves from VODKA, LarpCity, Victory, ReVive,
  Darner and fifteen other ports, and backs up your own before it imports.
- **Mods.** Add a mod's `.zip`, `.dll` or `.asi` from the Mods page. Archives keep their folders,
  installers are left out, and ViceHook and VISE mods load as they do on VODKA.
- **Your layout.** Settings › Appearance arranges the app as a top bar, a sidebar, full-window art or a
  side panel, with comfortable or compact rows, the game's key art on or off, and the page to open on.
- **Thirteen languages** in the app.

## Benchmarks

All figures are native frames: no frame generation in any run.

### Measured

Test PC: **GeForce RTX 5080 16 GB, Ryzen 9 9950X3D, Windows 11**. Settings: 2560x1440, DLSS Quality,
High profile (Series X preset), FPS cap 120, Reflex On. A development build from just before
1.0.0-beta.1, seven minutes of free play on foot and driving in the open world, measured from the
per-frame log (`bench.ps1`).

| Scene | Time | Median FPS | Average FPS |
|---|---|---|---|
| Lighter scenes: interiors, side streets, the coast (under 2,000 draws a frame) | 203 s | **119.9** (holding the 120 cap) | 97.2 |
| Busy city (3,000 to 6,700 draws a frame) | 205 s | **70.1** | 62.0 |
| Whole session, menus and loading left out | 436 s | **106.0** | 79.4 |

The card while it ran: **106 W median and 186 W at most** of its 360 W limit, **54 °C at most**, fans
at about 30%.

Notes on this run:

- In the busy city the graphics card sets the pace. It reads about 93% busy, yet draws under half its
  power at full clocks: it spends its time waiting on its own work more than computing. Making the
  translated work easier for the card is the main open task (see [Roadmap](#roadmap)), and the
  `bench.ps1 -CardTimes` run measures where that time goes.
- 1% lows are not listed. This build dropped to 30 FPS whenever another window had the focus, even
  with the game in full view on a second display, which happened often in this run and makes its
  lows meaningless. That is fixed; the next measured run will list them.

For comparison, VODKA's own README reports an RTX 3070 with a Ryzen 5 7600 at 30.4 FPS median in the
city (1920x1080, Series S preset, DLSS Quality), measured on VODKA 0.4.0.

### Estimates for other cards (not measured)

Nobody has measured Moonshine on these cards yet. The figures below are estimates: the measured busy
city figure scaled by how fast each card class usually is against an RTX 5080 in public reviews, at
the profile and resolution Moonshine recommends for it, then rounded down into a range. Treat them as
a guide, not a promise. The processor matters too: with fewer than 16 threads the city can be held
lower, and the app offers lower caps there.

| Class | Example cards | Recommended setup | Busy city | Lighter scenes |
|---|---|---|---|---|
| Enthusiast, top | RTX 5090, RTX 4090 | High, 1440p or 4K with upscaling | 85 to 110 FPS | 120 (cap) |
| Enthusiast | **RTX 5080 (measured: 70)**, RTX 4080, RTX 5070 Ti, RX 9070 XT\*, RX 7900 XTX\* | High, 1440p, upscaling Quality | 55 to 75 FPS | 110 to 120 |
| High end | RTX 5070, RTX 4070, RTX 3080, RTX 3090, RX 9070\*, RX 7800 XT\* | Medium (Series S preset), 1440p, upscaling Quality | 45 to 60 FPS | 75 to 100 |
| Mainstream | RTX 5060, RTX 4060 Ti, RTX 4060, RTX 3070, RTX 3060, RX 7600\*, RX 6700 XT\*, Arc B580\* | Low (Series S preset), 1080p, upscaling Performance, 60 cap | 30 to 45 FPS | 50 to 60 |
| Entry | Cards with 8 GB of video memory or less, older cards | Low, 1080p, upscaling Performance | 25 to 35 FPS | 30 to 45 |

\* Radeon and Intel Arc run an experimental path that is still being tuned; expect the lower half of
the range.

### Measure your own

`scripts\bench.ps1` (included with every release) records every frame's time and the system once a
second while you play, then writes `summary.md` with average and median FPS, 1% and 0.1% lows,
processor and card load, card power and temperature:

```powershell
.\scripts\bench.ps1 -Label city-1440p-120
```

Press Play in the app, play your route, then close the game normally. Only frames while the game
clock runs count, so menus and loading screens do not skew the result. Open an issue with your
`summary.md`, your card and processor, and a measurement replaces an estimate above.

### Testing for PortWatch Lab

[PortWatch](https://portwatch-vi.xyz/) ranks ports from players' own test reports, all at one setup:
1440p upscaled to a 4K output with DLSS or FSR on Quality, ray tracing on and no frame generation.
To report a Moonshine run there:

1. In Moonshine, open **Settings › Upscaling** and click **Apply Lab settings**. It sets that setup
   with High's Series X picture and a 120 FPS cap. Ray tracing is always on in Moonshine.
2. Start the run with `.\scripts\bench.ps1 -Label portwatch`, play a few minutes in the open world,
   then close the game normally.
3. The end of `summary.md` lists the three figures the Lab asks for: average FPS, the game's video
   memory and its RAM. Video memory is recorded on any card, NVIDIA, AMD or Intel.
4. Add a screenshot and the run's `frames.csv` as the frame-time log: the Lab counts reports with
   them for more.

The Lab weights recent reports most and needs 25 testers for a mode to count, so a build's place
there comes from people testing it, not from anything this project can claim.

## Requirements

| | Minimum | Recommended |
|---|---|---|
| System | Windows 10 or 11, 64-bit | Windows 11, current updates |
| Processor | x86-64 with AVX2 (Intel Core since 2013, any AMD Ryzen) | 8 cores, 16 threads; a Ryzen X3D is ideal |
| Graphics | Direct3D 12 with hardware ray tracing, Shader Model 6.6, Resource Binding Tier 3 and enhanced barriers: GeForce RTX 20, Radeon RX 6000, Intel Arc or newer | GeForce RTX 4070 or Radeon RX 7800 XT class, 12 GB or more |
| Video memory | 8 GB | 12 GB or more for the Series X preset |
| Memory | 16 GB | 32 GB |
| Storage | An SSD with room for the game, about 5 GB of prepared shaders, and a cache of decoded game data you can cap in Settings | An NVMe SSD |
| Game | Your own copy of the Xbox Series release | |

GeForce RTX cards are the tested configuration. Radeon RX 6000 and newer run and are still being
tuned; on some Radeon drivers the car glass shader is skipped and windows can look dark. Intel Arc is
unverified. The app's **System** page tells you if your card is missing anything the game needs,
before you press Play.

Linux is experimental and not part of the releases yet; see [linux/README.md](linux/README.md) to
run a build from source under Wine or Proton.

## Install

1. Open the [Releases](../../releases) page and download `Moonshine-Setup.exe` and `SHA256SUMS.txt`
   from the same release.
2. Check the download in PowerShell and compare the result with its line in `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash -Algorithm SHA256 .\Moonshine-Setup.exe
   ```
3. Run the setup. It installs for your user only, in a folder of its own outside the game's folder,
   and adds Moonshine to the Start menu and Installed apps.

**Portable copy.** Download `moonshine-win64.zip` instead, check it the same way, and extract it to a
writable folder outside the game's folder. An empty file named `moonshine-portable.txt` beside
`Moonshine.exe` keeps Moonshine's settings in that folder.

**Updating.** Moonshine updates itself: when it opens, it looks for a newer release on GitHub, checks
the download against its SHA-256 checksum, backs up your saves, installs it and restarts. Settings ›
App turns that off, and has Check for updates and Other versions to do it by hand. A beta moves to the
next beta or to the full release, whichever the project has reached; a full release is never moved to
a beta. Running a newer setup file or extracting a newer ZIP over the old folder works too. Settings,
saves, prepared shaders and key binds stay, and shader preparation only redoes what changed.

**Uninstalling.** Use Installed apps, or run the setup file again: it finds the copy you have, updates
it in place instead of adding a second one, and offers Uninstall. You then choose between keeping your
saves and settings for the next install and removing everything: saves and their backups, settings,
prepared shaders, logs, runtimes and mods. The game's files are never touched.

**Coming from another port?** The first start offers to import your saves from it; see
[Saves](#saves) for the ports it finds. The other install is left as it is.

## First start

1. **Game folder.** Point Moonshine at the folder that holds `game_scarlett_master.exe`.
2. **Runtimes.** Press **Install recommended**. It downloads Microsoft's Direct3D 12 Agility SDK, which
   the game cannot start without, SDL3, and the upscaler for your card (DLSS, FSR or XeSS). Each
   download is checked against a fixed SHA-256 hash, and its license is saved beside it.
3. **Hardware scan and profile.** Moonshine reads your card, processor and display, sets the display's
   resolution, and recommends a profile. Keep it, pick another, or choose Custom to keep your own
   settings.
4. **Shaders.** Prepare shaders once. This translates the game's shaders for your card and takes a
   while the first time. Let it finish: pipelines that are ready before you play are what keeps the
   first minutes free of stutter.
5. **Play.**

## Profiles and the Optimizer

**Tuned for this PC** sorts your card into one of four classes by name and video memory, and your
processor by thread count, then gives each goal a graphics preset and an FPS cap:

| Goal | What it is for | Cap on a strong PC |
|---|---|---|
| Performance | The highest steady frame rate with a good picture | 120 |
| Balanced | Picture and frame rate in equal measure | 90 |
| Quality | The best picture at a steady 60 | 60 |
| Quiet | Lower power and fan noise: the card idles part of every frame | 60 |
| Competitive | The lowest input lag: light picture, high cap, Reflex Boost | 120 |
| Cinematic | The richest picture, motion blur and depth of field on | 60 |
| Battery | Laptops on battery (only offered where a battery is found) | 40 |

The graphics presets behind them:

| Preset | Console data | Upscaling | Textures | Draw distance | Crowds and traffic | Motion blur, depth of field |
|---|---|---|---|---|---|---|
| Low | Series S | Performance | One level down | 80% | 65% | Off |
| Medium | Series S | Quality | Full | 100% | 75% | Off |
| High | Series X | Quality | Full | 100% | 100% | Game default |
| Ultra | Series X | Native (DLAA on GeForce) | Full | 125% | 100% | Game default |

Upscaling uses DLSS on GeForce, XeSS on Intel Arc and FSR elsewhere. Every preset renders native
frames.

**The Optimizer** sits on the Play page. Pick 60, 90, 120 or 144 FPS. Moonshine starts from the look
it expects your PC to hold at that rate. After each session of three minutes or more it reads what
the session measured: if the cap was missed it lightens the picture, if there was room to spare it
raises it, and if the processor or pipeline building set the pace it keeps the picture and offers a
cap the PC can hold. Your own changes always win; the Optimizer only moves what it set.

**Saved profiles** keep the app's and the game's settings under a name, to switch between a quiet
evening setup and a competitive one in one click.

## Playing

| Key | Action |
|---|---|
| F9 | Performance overlay: off, compact, full |
| F10 | Live settings and controls |
| F11 | Hide or show the performance alert bar |
| F7 | First-person camera, on supported game builds |
| F6 | Free the mouse (click the game, or press F6 again, to look around again) |
| F12 | Keyboard driving on or off (off gives vehicles the on-foot keys) |
| F8 | Vehicle camera auto-center: cycle its modes |
| `[` and `]` | Aim sensitivity down and up |
| Alt+Enter | Borderless fullscreen |

**F9** shows the title's frame rate and frame time over the last second with a graph, the 1% and 0.1%
lows of the last minute, how busy the card and the processor are, memory and video memory, the card's
temperature and power, and what currently limits the frame rate.

**F10** changes settings while you play: the FPS cap, the menu and background caps, graphics options,
screen effects, HDR, field of view, crowds and traffic, and every key. Hover selects a row, clicks and
the wheel change it, and controllers work too. Settings that need a restart say so.

Close the game normally to get the session report on the Play page.

## Controls

The default mouse and keyboard layout follows GTA V on PC. Rebind any action in **Settings › Mouse &
Keyboard** or in game under **F10 › Controls**; changes apply at once and clashes are shown before
you save. Button prompts (PC keys, Xbox or PlayStation) follow what you play with, or can be set by
hand.

On foot:

| Action | Keys |
|---|---|
| Move | W, A, S, D |
| Sprint | Shift (tap) |
| Jump, climb | Space |
| Crouch | Ctrl |
| Aim, fire | Right mouse, left mouse |
| Reload | R |
| Take cover | Q |
| Weapon wheel | Hold Tab |
| Next or previous weapon | Mouse wheel |
| Interact, talk | E |
| Enter a vehicle | F |
| Throw | G |
| Switch shoulder | X |
| Focus | Caps Lock or mouse button 4 |
| Look behind | C |
| Phone | Up arrow or middle mouse |
| Quick Navigation | Hold Z or the down arrow |
| Map | P or V |
| Pause | Esc |
| Dive while swimming | Ctrl |

Driving and flying:

| Action | Keys |
|---|---|
| Accelerate, brake, steer | W, S, A and D |
| Handbrake | Space |
| Horn | E (on foot E stays Interact; while driving, partner prompts use the right arrow) |
| Headlights | H |
| Exit | F |
| Aim and fire from a vehicle | Right mouse, left mouse |
| Look behind | C |
| Aircraft throttle | W and S |
| Aircraft yaw | A and D |
| Aircraft pitch | Numpad 8 (nose down) and Numpad 5 (nose up) |
| Aircraft roll | Numpad 4 and Numpad 6 |
| Landing gear | G |

The numpad keys need Num Lock on. **Mouse Steering & Flying** (off by default) lets you hold the left
mouse button in a car, boat or aircraft to steer or fly with the mouse; aim with the right button
first to shoot instead. Key files saved by earlier versions move to these keys once, and any key you
changed yourself stays.

In the game's menus:

| Action | Mouse and keyboard |
|---|---|
| Previous or next tab | Q or E, or click the tab |
| Select a row | Move the mouse over it |
| Change a slider or a list of choices | Drag sideways with the left button, Shift + wheel, or tilt the wheel |
| Scroll a list | Wheel |
| Accept | Left click or Enter |
| Back | Esc, Delete or right click |
| Map | P; drag to pan, wheel to zoom |

**Controllers.** Xbox controllers work as they are. The DualSense, DualSense Edge and both DualShock 4
models, and Sony's DualShock 4 wireless adapter, are read directly from the pad over USB or
Bluetooth: no Steam Input or DS4Windows. **Settings › Controller** lists the controllers Windows sees
and how each is connected.

| | DualSense, DualSense Edge | DualShock 4 | Xbox |
|---|---|---|---|
| Buttons, sticks, triggers | Yes | Yes | Yes |
| Rumble | Yes | Yes | Yes |
| Adaptive triggers, light bar | Yes | Light bar | |
| Haptics | USB only | | |
| Prompts in game | PlayStation symbols | PlayStation symbols | Xbox buttons |

Prompts follow whatever you touched last, so picking up the pad switches the hints to its buttons and
touching the keyboard switches them back to keys. Fix them to one style under **Settings › Mouse &
Keyboard › On-Screen Button Prompts**. If a PlayStation pad is not seen, install SDL3 under Runtimes and
choose SDL as PlayStation input. With more than one controller connected, Moonshine checks for
doubled input from remapping software.

Advanced: the keys live in `bindings.ini` beside the game (or in Moonshine's data folder when the
game folder is read-only). The game reloads it when it changes, so you can edit it while you play.

## Graphics and picture

- **Upscaling.** DLSS on GeForce (including DLAA at Native), FSR on any card, XeSS on Intel Arc and
  others. Quality, Balanced, Performance and Ultra Performance modes.
- **Console data.** The Series X preset streams the larger data set and needs more video memory; the
  Series S preset is lighter on the card and on memory.
- **HDR10.** Turn on HDR in Windows, enable HDR10 in Settings › Graphics and restart the game. Peak
  brightness (match your display, 400 to 4000 nits), black level, brightness and HUD brightness are
  in the app and live in F10 › HDR & FX.
- **First-person field of view.** 70° to 120° (horizontal at 16:9) in Settings › Graphics or F10, on
  supported game builds. F7 switches to first person.
- **Ultrawide and any resolution**, with the HUD scaled to fit.
- **Screen effects.** Motion blur, depth of field, vignette, aim vignette, dark edges and heat haze
  each have a switch.
- **Texture filtering.** Anisotropic 4×, 8× or 16× in Settings › Quality & World.
- **Crowds, traffic and draw distance** from 0% to 125%.
- **Experimental engine settings.** 81 more of the game's own settings, each with a plain description
  of what it is believed to do, under Settings › Experimental.

## Performance and quiet running

- Start from the profile Moonshine recommends, or let the Optimizer aim for a frame rate.
- **A steady cap feels better than a higher rate the PC cannot hold.** When a session shows your PC
  missing its cap, the report offers one it can hold, in one click.
- **Menus and the background.** The menu cap (off by default; the Quiet goal sets 60) and the
  background cap (30, while the game is minimized or covered on its own display) only ever lower the
  rate. Both change live in F10.
- **Reflex On, not Boost.** Boost keeps the card at full clocks under any cap; On gives nearly all of
  the latency gain without the noise. The Competitive goal uses Boost on purpose.
- **Ryzen X3D.** On two-die X3D processors Moonshine keeps the game on the cache die, as Windows does
  for games it recognizes. Keep Windows on the Balanced power plan; the PC checks warn otherwise.
- **The first session after shader preparation or an update** can hitch while the last pipelines
  build. Later sessions start from the stored pipelines.
- **What Moonshine never does:** change clocks, voltages, power limits or fan curves, or turn off
  thermal protection.

## Saves

Moonshine keeps saves in `%APPDATA%\com.memez.moonshine\data\7952987A\saves`, in the same layout
as larp and the ports built on it. The **Saves** page backs up your progress, restores a backup, and
imports saves from another install. A backup is taken before every import, restore and update, and
those are never aged out.

Other ports write the same save format, so an import is a copy. The Saves page looks in:

| Port | Where it looks |
|---|---|
| VODKA, vodka-rdna | `%APPDATA%\app.skuza.vodka`, `%APPDATA%\app.vglalala.vodka-rdna`, and the data folder set in their own settings |
| LarpCity, larp CNF, MiniXS, larp-amd, GIMZZY, bandaid | `%LOCALAPPDATA%\larp\data` |
| Victory, victory-bogdy, ReVIctory | `%LOCALAPPDATA%\victory`, `VIctoryBogdy` and `revictory`, `VICTORY_DATA_DIR`, `VICTORY_HOME` |
| ReVive | `%LOCALAPPDATA%\VictoryX` and the folder set in its `launcher.toml` |
| Darner, JustCity | `%LOCALAPPDATA%\darner` and `JustCity`, `DARNER_DATA_DIR`, `DARNER_HOME` |
| Mandy (Leonida), kestrel-next, Leila, DarlingLucia, Whiskey | Their `%LOCALAPPDATA%` folders and the folders set in their own settings |
| Portable copies (Tequila and others) | Folders named after a port in Desktop, Downloads, Documents, Games and `C:\Games` |

Anything else: click **Choose folder** and pick the other install's `data` folder, its `7952987A`
folder or its `saves` folder.

Not imported: XCL keeps saves in its own container format, and saves from a PS5 or an Xbox console
need converting before any PC port can read them.

### Editing saves

**Story saves** on the Saves page opens a save in the editor: money, stats and skills, the
relationship meter (with a lock), weapons and ammo, outfits for Lucia and Jason, cars and
properties, the map, collectibles and 100% completion, trophies and cheats. **Unlock everything**
queues all of it at once. Nothing is written until you review the list of changes, a backup is
taken first, and the new version is read back before it counts. Close the game before saving.

Story progress itself (which missions are done) cannot be written by hand: it is the game's own
record of hundreds of script steps, and changing only the % or chapter leaves the save disagreeing
with itself. Instead **Start from any mission** keeps a copy of every story save Moonshine sees and
reads each one's chapter, next mission and %. Pick a chapter, then **Start here** on a mission to
begin a new profile just before it, or **Skip to** to move past the mission you are on. **Skip the
prologue** and **New game** start fresh playthroughs. Missions without a save yet fill in as you
play, or with **Add saves…** / **Add a save pack (.zip)…** from another install or a save pack.

Saves are encrypted. The editor needs the save key once: **Download the save key** fetches it from
its published source, or **Load key file…** reads a copy you already have. Editing is based on
[Save Garage](https://github.com/NotHGM/save-garage) by NotHGM. Moonshine ships a modified version
of it; it is not made or supported by NotHGM.

## Mods

1. Download the mod. [PortWatch's mod list](https://portwatch-vi.xyz/mods/) shows which ports each
   one is tested on. Moonshine loads mods from the same `mods` folder as VODKA.
2. In Moonshine, open **Mods**, click **Add mod** and pick the mod's `.zip`, `.dll` or `.asi`. An
   archive keeps its own folders (a mod's data folder, a plugin host's `plugins` folder), and its
   installers and readme files are left out. Nothing already in the folder is replaced.
3. Start the game. **Logs** lists each mod that loaded and why one did not.

A switch beside each mod turns it off without deleting it. Mods with their own installer, such as
VISE and the multiplayer clients, install beside `moonshine-runtime.exe`: point the installer at
Moonshine's folder, the one that holds `mods`. Only add mods you trust: a mod runs with the game's
rights.

How popular mods fit, from their source and install steps (not yet tried in game on Moonshine; open
an issue with what you find):

| Mod | Install | Notes |
|---|---|---|
| Kerosene | Add mod (its `.zip`) | Loads through ViceHook. It does not know Moonshine by name and takes VIctory's hotkeys (F7, F8, F9), which Moonshine also uses for the camera, auto-center and overlay. |
| Menyoo DX12 | Add mod | Finds the game by its code; no host checks. |
| VISE | Its installer: `Install-VISE.cmd /install "<Moonshine folder>"` | The Mods page then lists VISE, its plugins and scripts, with a switch for each. |
| Modmee character editor | VISE plugin | Installs into VISE's `plugins` folder. |
| Custom Radio Station | VISE plugin | Turn off VISE's `vise-mnk.asi`: Moonshine already handles mouse and keyboard. |
| Grand Theft Menu | Add mod | Its installer wants one program in the folder: point it at `moonshine-runtime.exe`. |
| GTA VI Achievements | Add mod | Uses Moonshine's data folder; no host checks. |
| Meritline | Add mod | Uses the same file name as GTA VI Achievements, so keep one of the two. Its trophy art turns on only under VODKA's program name. |
| GTA VI Spotify Radio, Mandy-love, protagonist swap | Add mod | Their own installers look for VODKA; Add mod does the same copy. |
| AmericasM | Add mod | Recognises Moonshine as a larp-based runtime. |
| ReVIvedMP | Add mod (the client DLL) | Its launcher expects `larp.exe`; the client DLL alone loads. |
| VI:MP | Add mod | Looks for VODKA's settings folder for its data and cache, so it falls back to larp's default folders here. |

## Settings file

**Settings › App** exports the app's and the game's settings, with your key binds, to one file you can
import on another PC. Folders stay as they are on each PC.

## Troubleshooting

| Problem | What to do |
|---|---|
| The game will not start | Open **System** and apply the fixes it lists, then **Logs** for the exact error. |
| "Enhanced barriers" or "Shader Model 6.6" error | Update your graphics driver. |
| "No hardware ray tracing" | The card is older than GeForce RTX 20 or Radeon RX 6000; the game needs ray tracing hardware. |
| Stutter in the first minutes | Pipelines are finishing. Let shader preparation complete before playing; it settles after the first session. |
| The frame rate drops to 30 when I look at another screen | Update: since 1.0.0-beta.1 the background cap applies only when the game is minimized or covered on its own display. Or set the background cap to Off in F10. |
| The pointer shows and the mouse will not look around | F6 freed the mouse. Click in the game or press F6 again. |
| A PlayStation controller does nothing | Check **Settings › Controller**: it lists the controllers Windows sees. If yours is listed and still does nothing, close Steam Input and DS4Windows, or install SDL3 under Runtimes and choose SDL as PlayStation input. |
| Numpad flight keys open the phone | Turn Num Lock on. |
| Clicking a menu tab does nothing | Use Q and E. To help fix it, start the game with `LARP_MENU_DUMP` set to a folder: each click on a menu writes its layout there. `LARP_MENU_TAB_CLICK=0` turns tab clicks off. |
| The picture starts dim in HDR | Change an HDR value in F10 and change it back. |
| The app reports WebView2 missing | Install Microsoft's Evergreen WebView2 Runtime. The runtime itself runs without it. |
| The app says the game exited with a crash | Use **Start once with safe settings** on the crash card, then open an issue with the log. |

## FAQ

**Are these frame rates from frame generation?** Not unless you turn it on. Profiles and the benchmarks
here use rendered frames. Frame generation is one click on the Play page if you want it.

**Does Moonshine need the internet?** Only to download the runtimes once. After that it looks for a
new version on GitHub when it opens, which Settings › App turns off. There is no account and no
telemetry.

**Will it push my hardware?** It runs the card like any PC game would, and its defaults lean quiet:
Reflex On instead of Boost, lower caps in the background, and a Quiet goal for evening play. It never
touches clocks, voltages, power limits or fans.

**Does it work on AMD?** Yes, on Radeon RX 6000 and newer, through a path that is still being tuned:
FSR, Anti-Lag 2 and an AMD driver check are built in. GeForce RTX is the tested configuration.

**Can I play online?** No. Moonshine runs the single-player game and leaves online services alone.

**Can I use the files from my console?** You need your own copy of the Xbox Series release of the
game, as files on your PC. Moonshine does not provide or download game files.

**Where are the logs?** In the app under **Logs**, with Copy and Open Logs Folder. Check them for
personal paths before you share them.

**Is it related to VODKA?** It began as a fork of VODKA 0.7.6 and has been heavily changed since; see
[Where Moonshine comes from](#where-moonshine-comes-from). Report Moonshine's problems here, not to
VODKA.

## Roadmap

In order of priority:

1. **The busy city at 90 and then 120 FPS** on enthusiast cards: measure where the card's time goes
   (`bench.ps1 -CardTimes`) and cut the largest share of the translated work.
2. **Smoother 1% lows:** remove the waits on graphics-work translation (74 to 429 ms in the measured
   run) and the last pipeline builds at world load.
3. **Menus at the full rate:** the game's pause and settings menus still pace themselves near 30 FPS
   on their own; the next step is a processor profile taken in the pause menu.
4. **Measured numbers for every card class**, replacing the estimates above.
5. **Radeon and Intel Arc tuning** on real hardware.
6. **More native PC actions** (weapon slots on 1 to 9, character switch) once the game's own action
   list confirms them.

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

The checks need no game files. `build-release.ps1` builds `moonshine-runtime.exe` for x86-64-v3 and
packages it with `Moonshine.exe` and the replacement shaders; `-AllowDirty` builds from uncommitted
changes for local testing, `-SkipInstaller` leaves out the setup file.

How the source is laid out:

| Folder | What it holds |
|---|---|
| `apps/larp` | `moonshine-runtime.exe`, the command-line runtime |
| `crates/larp-hle` | The console's system services: memory, threads, files, input, audio, settings and the F10 menu |
| `crates/larp-gpu` | Graphics: command translation to Direct3D 12, pipelines, frame pacing, upscalers, the F9 and F10 overlays |
| `crates/larp-shader` | The console shader translator |
| `crates/larp-game` | What is specific to this game: settings, prompts, hooks |
| `crates/larp-ultrawide` | Ultrawide and any-resolution support |
| `launcher` | `Moonshine.exe`, the desktop app (Tauri, TypeScript) |
| `shaders/replace` | Hand-written replacement shaders |
| `scripts` | Checks, release packaging, runtime downloads, `bench.ps1` |

## Versions and releases

Moonshine follows [Semantic Versioning](https://semver.org/). Every release is tagged `vX.Y.Z` and
published on the [Releases](../../releases) page with the setup file, the portable ZIP,
`SHA256SUMS.txt` and the source for that exact build. Changes are listed in
[CHANGELOG.md](CHANGELOG.md).

## Reporting a problem

Open an issue with the **Bug report** form. Include your card, processor, Windows version, the
Moonshine version, what you did, and the log from **Logs** (check it for
personal paths first). For performance, a `bench.ps1` summary says more than a screenshot.

## Privacy

Moonshine sends nothing about you or your PC anywhere. It connects to the internet only to download a
runtime you choose to install. New versions are announced on the Releases page.

## License and credits

Moonshine is licensed under GPL-3.0-or-later; see [LICENSE](LICENSE). It builds on VODKA and on the
projects and people listed in [CREDITS.md](CREDITS.md). Third-party source keeps its upstream
notices.

Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage). The save editor bundles a
modified version of it under GPL-3.0 with its NOTICE in `third_party/save-garage`; the save
container format was first documented by gta6-ps5-to-victory (MIT).

Moonshine is an independent project and is not affiliated with, endorsed by or connected to the
game's developer or publisher. All trademarks belong to their owners.
