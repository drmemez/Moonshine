# TESTPLAN

What John runs, in order, and what to send back. Every run uses the portable build in `C:\Users\jglot\Downloads\MemeZLoader\MemeZ-native120` and records itself with `bench.ps1`.

## Before the first run

- Close every launcher and the game.
- Saves and game settings were backed up on 2026-12-16 to `MemeZLoader\backups\game-data-20261216-024256` (12 files, each checked against its source by SHA-256). This build and the upstream VODKA install share the same saves, so this copy is the way back if anything goes wrong.
- The game dump is copied to `C:\Games\GTA VI original backup\game`: all 111 files match the original by SHA-256 (`MANIFEST.sha256` beside it). Nothing in this build writes to the game's files: every change is made in memory while it runs.
- Every new `vodka.exe` builds the game's graphics pipelines from scratch the first time it runs, because the store of built pipelines is tied to the exact executable. Expect hitches in run 1 while that happens. Later runs with the same build reuse them, so frame-rate and stutter numbers only count from run 2 on.

## How to start a recorded run

Open PowerShell and run:

```powershell
cd C:\Users\jglot\Downloads\MemeZLoader\MemeZ-native120
powershell -ExecutionPolicy Bypass -File .\bench.ps1 -Label smoke
```

The script opens the launcher. Press Play, do the run, then quit the game normally from its own menu. The script then writes the results to `MemeZ-native120\benchmarks\<time>-<label>\`:

- `summary.md`: frame rate, 1% and 0.1% lows, frame-time spread, GPU load, power, temperature, VRAM, CPU and memory.
- `frames.csv`: one row per frame.
- `controls\`: the game's input actions, recorded per mode (for the GTA V key layout).

## Run 1: smoke test (5 minutes)

Label: `smoke`.

1. In the launcher, check the Play page loads and your settings are still there. Then open System: the PC recommendations should now include Display refresh rate (240 Hz), Power plan (Balanced) and Game drive (NVMe SSD). Tell me if any of them reads wrong. If the launcher prepares shaders before the game starts, glance at its taskbar button: it now fills with the preparation's progress, and clears when it ends.
2. Play, load your save, walk around for a minute.
3. Press P: the map should open. Move the mouse over the map and drag it; scroll to zoom.
4. Press Esc: the pause menu. Click through two or three tabs with the mouse, then try Q and E: Q should go back a tab and E forward, as in GTA V. With F9 on, the frame rate here should sit at 60 or below (the new pause-menu cap; Graphics > "Frame-rate cap in menus").
5. Back in the game, Alt-Tab to the desktop for ten seconds, then come back. While away the game runs at 30 at most (Graphics > "Frame-rate cap in the background"); it should go straight back to your cap when you return.
6. Quit the game from its menu.
7. Back in the launcher, the Play page now has a Last session card under Graphics: time played, average FPS, 1% low, late frames, and what held the late frames up. Check that the time played is about how long you were in the world (time in the pause menu and on the title screen doesn't count), and send me a screenshot of the card.

Tell me: did anything look or feel different from upstream VODKA, good or bad?

## Run 2: 120 FPS in the city (5 minutes)

Label: `city-120`.

1. In the launcher's Play page, use "Tuned for this PC" and pick the row it recommends, or set the FPS cap to 120 by hand.
2. Load your save and drive through the densest part of the city you can reach for 3 to 4 minutes. Stop once to stand still in a busy street for 30 seconds.
3. Press F9 during the drive to see the overlay. It shows the cap actually being paced: if it drops from 120 to 60, the guard held it (the run's `summary.md` also says so on the "Guard for caps above 60" line). Note when.
4. Watch whether the game's speed looks right at 120: cars, people walking, the clock. Note anything that looks too fast or too slow.
5. Quit normally.

## Run 3: same route at 60 (5 minutes)

Label: `city-60`. Same as run 2 with the cap at 60. This shows how much headroom there is and how much quieter the PC runs at 60.

## Run 4: input sweep (10 minutes)

Label: `input`. Not about frame rate: it records which actions the game uses in each mode. Spend about 30 seconds in each of the following:

- on foot: walk, sprint, jump, crouch, take cover, aim, shoot, reload
- weapon wheel (hold Tab)
- phone (Up arrow)
- a car: drive, handbrake, horn, headlights, radio
- a boat, a motorbike or a plane if one is handy
- the map (P) and the pause menu (Esc)
- any lockpick or minigame you meet

## Only if the guard held run 2 at 60

The guard holds 120 back to 60 if the game's clock runs fast. To see what happens without it, start the run from PowerShell like this, and watch the game speed closely:

```powershell
$env:LARP_HIGH_RATE_GUARD = '0'
powershell -ExecutionPolicy Bypass -File .\bench.ps1 -Label city-120-noguard
```

Close the game at once if things move visibly too fast. Close that PowerShell window afterwards: the setting stays on for every run started from it.

## Optional: limiter A/B (5 minutes)

Only once run 2 is done. The frame limiter normally burns the last 1.5 ms before each frame in a busy loop so frames start on time. This build can size that from how late the PC's sleeps really wake, which wastes less CPU. Run 2's route again with it on:

```powershell
$env:LARP_LIMITER_SPIN = 'adaptive'
powershell -ExecutionPolicy Bypass -File .\bench.ps1 -Label city-120-adaptive
```

The two summaries side by side show whether CPU load drops without the frame-time spread getting worse. If it does, it becomes the default.
Close that PowerShell window afterwards, as above.

## Optional: frame queue limit (10 minutes)

For AMD and Intel cards, which have no Reflex. On your card it can only be tried with Reflex off. Two runs on run 2's route at 120:

1. Graphics: Reflex Off. Advanced: Frame queue limit Off. Label `city-120-noreflex`.
2. Same, with Frame queue limit at 1 frame. Label `city-120-queue1`.

Afterwards set Reflex back to On and the limit back to Off. Tell me whether aiming felt different between the two, and whether anything hitched. The summaries show the frame rate and the time the game waited for the card (the frame log's `reflex_ms`).

## Optional: Quiet against 120 (10 minutes)

Run 2's route twice more, picking the goal in "Tuned for this PC" before each:

1. Quiet. Label `city-quiet`.
2. Competitive. Label `city-competitive`.

The summaries' power and temperature columns against run 2 give the watts Quiet really saves on your PC, which the launcher can then show. Tell me how loud the fans were in each, and whether aiming felt sharper in Competitive. Pick Performance again afterwards.

## Optional: the launcher with a controller (3 minutes)

1. With the launcher open and in front, press any button on your pad. Then use only the pad: the d-pad moves (a ring shows where), A selects, B goes back, LB and RB switch between Play, Settings, Saves and the other views, LT and RT switch Settings sections.
2. In Settings, change a setting or two with left and right, open Palette Studio with A and close it with B.
3. Start the game with A on Play. In the game, the launcher must not react to the pad at all.
4. Tell me anything that was hard to reach or went somewhere you didn't expect. Settings > Game & Launcher > Controller navigation turns it off.

## Optional: CPU profile (5 minutes)

Shows where the CPU time goes inside each frame: the game's own code, our layer, D3D12, the graphics driver or Windows, down to the layer's busiest functions. Most useful straight after run 2.

1. Start the run with `.\bench.ps1 -Label city-profile -CpuProfile`, with the cap and settings of run 2.
2. Drive run 2's route for 3 minutes, then quit normally.
3. Send the run folder. It holds `profile.csv`; the report is made from it here, with this build's `vodka.pdb`.

The sampling slows the game's threads a little, so this run's frame rate is not comparable with runs 2 and 3.

## Optional: keep built pipelines (10 minutes)

Tests whether keeping the game's graphics pipelines in memory removes hitches the first time a place is seen. Each run needs a part of the map you have not visited since starting the game, so do each right after starting the game:

1. Advanced: "Keep built pipelines in memory" Off. Drive somewhere new for 3 minutes. Label `fresh-keep-off`.
2. Restart the game, set it to "Base pipelines", and drive a different new route for 3 minutes. Label `fresh-keep-base`.

Compare the summaries' 1% and 0.1% lows, "Frames over twice the median" and "Frames waiting on pipelines", and the memory line: Base should use several GB more. Set it back to Off afterwards unless Base was clearly smoother.

## What to send back

- Each run's `summary.md` (or zip the whole `benchmarks` folder).
- `controls\active.tsv` and `controls\controls.tsv` from run 4.
- Your notes from runs 1, 2 and 4.
- Answers to the open questions in PROGRESS.md, if you have them.
