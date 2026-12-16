# TESTPLAN

What John runs, in order, and what to send back. The test uses 1.0.0-beta.5 installed with the setup file from GitHub. `record-session.ps1` runs beside it the whole time; `bench.ps1` records the labelled runs.

## Before the first run

- Close Moonshine and the game.
- Saves and game settings were backed up on 2026-12-16 to `Moonshine\backups\game-data-20261216-024256` (12 files, each checked against its source by SHA-256). This is the way back if anything goes wrong.
- The game dump is copied to `C:\Games\GTA VI original backup\game`: all 111 files match the original by SHA-256 (`MANIFEST.sha256` beside it). Moonshine never writes to the game's files: every change is made in memory while it runs.
- Each new `moonshine-runtime.exe` builds the game's graphics pipelines again the first time it runs, because the store of built pipelines is tied to the exact executable. Expect hitches in run 1 while that happens. Frame-rate and stutter numbers count from run 2 on.

## Run 0: fresh install (20 minutes, most of it shader preparation)

The recorder is already running before this starts, so the setup, shader preparation and every session are kept in `Moonshine\recordings\<time>\`. To start it by hand:

```powershell
powershell -ExecutionPolicy Bypass -File C:\Users\jglot\Downloads\Moonshine\source\scripts\record-session.ps1
```

1. Download `Moonshine-Setup.exe` from the beta.5 release on GitHub and run it. It finds beta.4: choose Uninstall, then Remove everything, for a start like a new PC, and run it again. It installs to `%LOCALAPPDATA%\Moonshine` with new settings in `%APPDATA%\com.memez.moonshine`; the portable copy and its settings stay as they are. Windows may warn that the publisher is unknown, because the file is not signed.
2. Follow the setup steps on Play: game folder, runtimes (one click), saves (your progress is in the VODKA entry, `app.skuza.vodka`), the recommended profile, then Prepare shaders. Note any step that is unclear, and how long the shaders took.
3. The look: the Top bar layout opens first. Settings › Appearance › Layout: try Sidebar, Focus and Side panel on Play and on Settings, then keep the one you like. Try Density and Banner art too. "by MemeZ" should be under the name in all of them.
4. Turn frame generation on from Play once (2×) and off again, to see that the runtime it needs is offered and installs.

## How to start a recorded run

Open PowerShell and run:

```powershell
cd $env:LOCALAPPDATA\Moonshine\scripts
powershell -ExecutionPolicy Bypass -File .\bench.ps1 -Label smoke
```

The script opens Moonshine. Press Play, do the run, then quit the game from its own menu. The results land in `%LOCALAPPDATA%\Moonshine\benchmarks\<time>-<label>\`:

- `summary.md`: frame rate, 1% and 0.1% lows, frame-time spread, GPU load, power, temperature, VRAM, CPU and memory.
- `frames.csv`: one row per frame.
- `controls\`: the game's input actions per mode.

## Run 1: smoke test (10 minutes)

Label: `smoke`.

1. Moonshine opens in midnight blue with the block M and a pale Play button. The taskbar shows the same M.
2. Open Settings. Every setting has a line under it saying what it does. Display > Resolution names the sizes (4K, 1440p, 1080p) and marks your display's own size. Tell me any setting whose line is unclear or wrong.
3. On Play, try the Optimizer row: pick a frame rate and check that the settings it changes make sense for it. Then pick Performance under Tuning.
4. Play, load your save, walk around for a minute. Press F9 for the performance overlay.
5. Press Esc for the pause menu.
   - The prompts for switching tabs now read Q and E (they read Tab and Q before). Q goes back a tab, E forward.
   - Click a tab header two or three tabs away: the menu should step to it (it presses RB or LB for you, one step at a time) and nothing else on the page should be chosen. Click the tab already open: nothing should happen. If a click does nothing, or lands on the wrong tab, note which menu and tab. Then, for one run, set `LARP_MENU_DUMP` to a folder (for example `C:\Users\jglot\Downloads\Moonshine\recordings\menus`) before starting Moonshine, click that tab once, and send the newest `menu-*.txt` from the folder.
   - On a row with a slider or a list of choices (brightness, a volume, subtitles), hold the left button and drag sideways: it should step with the mouse. Shift with the wheel, or tilting the wheel, steps it too.
   - Scroll a long list with the wheel. It should feel about three times quicker than in the last test.
6. Press P for the map. Drag it, scroll to zoom.
7. Put a browser on your second display and click into it while the game stays in view: the frame rate should stay at your cap (it dropped to 30 in the last test). Then minimize the game for ten seconds: it drops to the background cap while hidden, and comes straight back.
8. Quit from the game's menu. On Play, the Last session card should show average FPS, 1% low and time played, and Session details further down the late frames. Send me a screenshot of it.

## Run 2: 120 FPS in the city (5 minutes)

Label: `city-120`.

1. FPS cap 120.
2. Drive through the densest part of the city for 3 to 4 minutes. Stop once to stand in a busy street for 30 seconds.
3. Watch whether the game's speed looks right at 120: cars, people walking, the clock.
4. Quit normally.

## Run 3: same route at 60 (5 minutes)

Label: `city-60`. Run 2 with the cap at 60. Shows the headroom, and how much quieter the PC is at 60.

## Run 4: where the card's time goes (5 minutes)

Label: `city-card`. Start it with the card timer on:

```powershell
powershell -ExecutionPolicy Bypass -File .\bench.ps1 -Label city-card -CardTimes
```

Same route and settings as run 2. In the last test the card set the pace in the open world (about 70 FPS while Reflex waited on it). This run shows which kinds of work take its time, so the next optimizations go where they matter. The timer costs a little speed, so this run's frame rate doesn't count.

## Run 5: input sweep (10 minutes)

Label: `input`. Spend about 30 seconds in each:

- on foot: walk, sprint, jump, crouch, cover, aim, shoot, reload
- weapon wheel (hold Tab)
- phone (Up arrow)
- a car: drive, handbrake, horn (E), headlights, radio; any partner prompt while driving should show the right arrow
- the phone with the middle mouse button, and Quick Navigation by holding Z
- a boat, a motorbike or a plane if one is handy; in a plane, A and D yaw, Numpad 8 and 5 pitch, Numpad 4 and 6 roll (Num Lock on)
- Settings › Keybinds › Mouse Steering & Flying on, then in a car and a plane: hold the left button and move the mouse; aim with the right button and fire with the left
- the map (P) and the pause menu (Esc)
- any lockpick or minigame you meet

Note any prompt that names the wrong key, and any key that sticks, repeats or is missed.

## Run 6: controller, saves and mods (10 minutes)

Label: `pad`.

1. Settings › Controller: the panel at the top lists your DualSense with USB beside it. Unplug it, click Refresh: it disappears. Plug it back in (or pair it by Bluetooth) and it comes back. If you have a DualShock 4, try it too.
2. Play, load your save. Touch the DualSense: the hints change to PlayStation symbols (cross, circle, square, triangle). Touch the keyboard: they go back to keys. Note any hint that stays wrong.
3. Drive and shoot a little with the pad: triggers, rumble and light bar should all work.
4. Quit. On the Saves page, check the list of other installs it offers to import from: it should list the old VODKA folder if it is still there. Don't import anything; just tell me what it lists.
5. Mods page: open "How to install a mod" and read it. If you want, add a small mod's `.zip` (GTA VI Achievements, for example) and check it shows in the list and in the mods folder with its own folders. Switch it off afterwards if you don't want it loading.

## Run 7: PortWatch Lab settings (5 minutes)

Label: `portwatch`.

1. Settings › Upscaling › Apply Lab settings. Output goes to 4K and DLSS to Quality, so the picture renders at 1440p.
2. Run 2's route for 3 minutes, then quit normally.
3. The end of `summary.md` has the three figures the Lab asks for (average FPS, video memory, RAM). Send it; if you want to post it to PortWatch, attach a screenshot and the run's `frames.csv`.
4. Put your own settings back afterwards: pick your profile on Play.

## Optional: above 120 (5 minutes)

Only once run 2 held 120. Your display is 239 Hz: try 144 (`city-144`), then 240 (`city-240`) if 144 holds. Expect more fan noise at 240.

## Optional: Quiet and Competitive (10 minutes)

Run 2's route twice more, with the Optimizer set to Quiet (`city-quiet`), then Competitive (`city-competitive`). The summaries' power and temperature show what Quiet really saves. Tell me how loud the fans were each time.

## Optional: CPU profile (5 minutes)

`.\bench.ps1 -Label city-profile -CpuProfile`, run 2's settings and route for 3 minutes, then 30 seconds in the pause menu (Esc) before you close the game: the menus still run near 30 and this shows what the game waits on there. Send the folder: `profile.csv` is read here with this build's `moonshine-runtime.pdb`. The sampling slows the game a little, so its frame rate doesn't count.

## What to send back

- Each run's `summary.md` (or zip the whole `benchmarks` folder).
- `controls\active.tsv` and `controls\controls.tsv` from run 5.
- From run 6: what the Controller panel and the Saves page listed.
- Your notes from runs 1 and 5, and the Last session screenshot.
