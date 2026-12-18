# Changelog

All notable changes to Moonshine are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/). Changes made before Moonshine,
in the VODKA builds it is forked from, are kept in
[docs/vodka-changelog.md](docs/vodka-changelog.md).

## [2.1.0-beta.13] - 2026-12-18

### Fixed

- Go here in game stopped at step 3 of 12 on the way to Breakfast Run. That step is a join: it comes on only once all 9 of its branches have finished, and the move followed just one of them. A move now takes in every step that leads into the mission after the jump (69 for Breakfast Run). The game runs the ones it can by itself; each one still waiting after 4 seconds is moved on through its exits into the mission. The move stops only when nothing has changed for 40 seconds, and names the steps it waits on.
- Missions on the way that start by themselves no longer pause the story mid-move: they are armed before it starts, so each is passed the moment it comes on. A step the game refuses for a moment is tried again instead of being counted as done.
- The panel at the top of the game now starts with the game's first frame. Before, it could start late or not at all.

### Experimental

- Story moves in game (Go here, Pass, Skip prologue, Save now, Switch character, Go to start) are experimental. They run the game's own story code through ViceHook, on game build 1.0.2.1 only. Your saves are backed up before every move, as "Before a story move".
- A step that is moved on for you doesn't play out: a text, a call or a side mission on the way is skipped, as a jump skips it.

## [2.1.0-beta.12] - 2026-12-18

### Added

- Moonshine's own panel at the top of the game shows what a story move is doing while it runs, from the backup and the jump to each step, the switch, the move to the start and the save. It's yellow while it works, green when it's done and red if it stopped, and stays up 12 seconds after. A backup being put back shows there too. It comes from Moonshine's runtime, so no other mod is needed.
- The Story and missions page shows the same log under the timer while a move runs, then a green "Done" box (or a red one saying where it stopped) until the next move.

### Fixed

- Go here in game stopped after the jump, at about 7 seconds. The step-by-step move was never given the game folder, so it was refused before the first step.
- Switching to the mission's character waits until the game says the other lead is ready, for up to 10 seconds, and switches the way the game's own switch does.

### Experimental

- Story moves in game (Go here, Pass, Skip prologue, Save now, Switch character, Go to start) are experimental. They run the game's own story code through ViceHook, on game build 1.0.2.1 only. Your saves are backed up before every move, as "Before a story move".
- A step that is moved on for you doesn't play out: a text or call on the way is skipped, as a jump skips it.
- The switch needs the other lead in the world. Right after a move the story usually brings them in. If not, the page says so.

## [2.1.0-beta.11] - 2026-12-18

### Fixed

- Go here in game left you as the wrong character in the wrong place. A jump moves the story straight onto a mission and skips the steps that lead into it, and those steps are the ones that switch the character, set where each lead is and move you. Moonshine now jumps to the main mission before yours, then takes the game through every step from there to your mission, from the game's own story map. Steps the game finishes by itself (a switch, a schedule, a join) run as they would in play. A step still waiting after 4 seconds, such as a drive to a marker, a text or the time of day, is moved on through the same exit it takes when it completes.
- Moving the story no longer stalls with a jump that never finishes: the second jump that beta 10 could send on top of the first is gone.
- Less stutter during a story move: Moonshine checks on the game every 3 seconds instead of every 2.
- With more than 400 story steps active after a jump, Moonshine could miss that you had arrived. It now reads up to 3,000.

### Experimental

- Story moves in game (Go here, Pass, Skip prologue, Save now, Switch character, Go to start) are experimental. They run the game's own story code through ViceHook, on game build 1.0.2.1 only. Your saves are backed up before every move, as "Before a story move".
- A step that is moved on for you doesn't play out: a text or call on the way is skipped, as a jump skips it.
- If the story stops on the way, Moonshine says at which step. Your backup from before the move is under Backups.

## [2.1.0-beta.10] - 2026-12-18

### Fixed

- Switching character, moving to a mission's start, saving the game and the map entries after a move did nothing. ViceHook refuses game functions that come in through its pipe, because the pipe runs outside the game's scripts. Moonshine now hands those calls to ViceHook's console script, which runs inside the game, and reads the answers back from its log. Only ViceHook's own story commands still go over the pipe.

### Changed

- Go here in game now works the way ViceMenu's story page does. The game jumps to the main mission just before the one you picked, and then that mission is passed, as "Missions on offer: pass one" does. The game plays its own hand-off into your mission: its cutscene, the character and the place. If the mission before can't be passed because it starts by itself, the game jumps straight to your mission instead.

### Experimental

- Story moves in game (Go here, Pass, Skip prologue, Save now, Switch character, Go to start) are experimental. They run the game's own story code through ViceHook, on game build 1.0.2.1 only. Your saves are backed up before every move, as "Before a story move".
- Which lead plays each mission comes from GTABase's mission pages, not from the game files.
- Each game call now goes through a file that ViceHook checks twice a second, so a move takes a few seconds longer than the jump alone.

## [2.1.0-beta.9] - 2026-12-18

### Changed

- Go here in game knows who each mission is played as: 72 missions are played by one lead only (Breakfast Run is Lucia, Dealer's Choice is Jason, and so on), and the dialog picks that lead. Missions either lead can play keep whoever you are. You can change the pick, and it is remembered per mission.
- After the jump lands, Moonshine switches to that lead, so the other one goes where the story has them (Jason back in bed before Breakfast Run), puts you at the mission's start point from the game's own mission data, and then the game saves there. The message says where your pre-move backup is.
- Missions that start by themselves are left alone after the jump: no switch, no move, so their opening plays as the game sets it up.

### Notes

- Which lead plays each mission comes from GTABase's mission pages. The start points come from the game's mission start data, which has one for 149 missions; a mission without one is not moved.

## [2.1.0-beta.8] - 2026-12-18

### Changed

- In the game: Go here in game uses the game's own story jump. It lands in a few seconds, with everything before the mission set up and the mission on offer, instead of waiting for the game to offer every mission on the way. Most missions only start when you walk into them, so the old way could wait forever.
- From inside a mission or cutscene, Go here asks once and then jumps anyway. Load the save the jump writes to leave the old mission behind.
- Pass on a mission that is already running jumps to the next main mission instead.
- Skip prologue jumps to chapter 2's first mission when the game is connected.
- The game saves where a move lands, and Save the game now writes the game's autosave whenever you like.

### Fixed

- PC recommendations said shader replacements needed fixing on a correct install. The check compared against a fingerprint from before this build's shader changes. The release build now stops if the fingerprint and the shaders ever disagree.

### Notes

- The game's jump can reset cash and some per-mission stats. Set them again in the save editor afterwards.

## [2.1.0-beta.7] - 2026-12-18

### Fixed

- In the game: Pass and Go here in game did nothing. The backup taken before the move waited for the game to close, so the move stopped before it reached the game. The backup now runs while the game is open.
- New game, no prologue made a save at the start of the prologue: the game's own list counts the prologue as chapter 1. It now starts at chapter 2, from a save the game wrote right after the prologue when one is kept.

### Notes

- A soft, fuzzy picture in the distance comes from Upscaler mode. Unset, it uses the Series X default, Performance, which renders at half resolution (1280x720 for 2560x1440). Quality or Native in Settings > Picture fixes it on cards that can afford it.

## [2.1.0-beta.6] - 2026-12-18

### Added

- In the game: missions passed on the way to a mission now fill in the map and the mission list the way playing them would, for every mission in the story, not only the first two chapters. Pass on a single mission does the same.
- In the game: Switch to the other character puts you in Jason or Lucia the way the game's own switch does, once the story has both.
- In the game: Go to start, on missions on offer, puts you at the mission's start point.

### Fixed

- When the game closes, the save list, the save open in the editor and Story and missions are read again, so nothing on screen is older than the saves the game wrote. Changes not applied yet stay queued.
- A backup is no longer made when the saves are the same as in the newest backup. A Play backup that stands in for a manual or edit backup is kept as long as that kind.

## [2.1.0-beta.5] - 2026-12-18

### Added

- Saves → Story and missions → In the game has the in-game story tools: Missions on offer lists the missions the game offers right now, each with Pass; missions that start by themselves can be armed so the game passes them the frame they start; armed missions can be listed and cleared; Story status shows the game's story runner.

### Changed

- Go here in game passes every story step before the mission you pick, side missions and missions that start by themselves included, in the game's own story order (266 steps).
- While the game is running, This save and A new save are locked, with a note saying why: the game writes its own copy over save files. In the game stays usable while you play.
- The game link installs only ViceHook. Its in-game menu, ViceMenu, is no longer installed: the launcher does what its story page did, and the menu took about 5 ms a frame.

### Notes

- Moving the story through the in-game story steps is checked against the game's own story list; past chapter 2, ViceHook does not send the map-discovery message for a passed mission, so parts of the map may stay unrevealed after a long move.

## [2.1.0-beta.4] - 2026-12-18

### Added

- Ctrl+K opens a quick finder for every page, settings section and common action (play, apply the recommended settings, fix PC setup problems, check for updates, go back to an earlier version), with a search of every setting underneath.
- Logs → Save support file: one zip with the diagnostics report and the ends of the app and crash logs, with your user name and personal paths removed, ready to attach to a bug report.
- The saves of the active profile are backed up before each launch; the newest five of these are kept.
- Saves: each profile shows its 15 save slots, filled or empty, with each save's story progress, and the save editor explains how editing works at the top.
- Stick sensitivity and response curve for each stick on the Controller page.

### Changed

- The game's own loading screen shows by default. The toggle is now Skip Intro and Loading Screen; existing installs switch to the new default once.
- Saves → Story and missions → In the game: Go here in game now passes each main mission on the way, in order, as the game reaches it (missions that start by themselves included), instead of the game's story jump. The jump dropped older finished story steps, reset per-mission stats and could leave the cash at $0; passing mission by mission runs the game's own steps for each one. The page shows which mission the game is at while it moves, and says where it stopped if the story stops moving for five minutes.

### Fixed

- After a graphics driver update, shader preparation counted the old driver's pipelines as ready, and the new driver then refused each one in play, so they compiled during gameplay. Pipelines are now kept per card and driver: an update prepares them again, the cache from before is carried over once, and other drivers' pipelines are removed after 14 days unused (the newest is kept for a driver rollback).

### Notes

- The first launch after this update prepares shaders again, as it does after any VODKA update that changes the translator. Shaders already prepared are moved into the new per-card folder and kept.
- Going here in game only moves forward; earlier missions go through This save or A new save. Whether the game also switches to the chapter's character and reveals that chapter's part of the map on the way has not been seen in game yet.

### From VODKA 0.7.7

- The runtime's speed and memory changes from VODKA 0.7.7 (reused upload slabs, shader preparation that resumes after a crash or close, stick settings), merged with Moonshine's own changes.

## [2.1.0-beta.3] - 2026-12-18

### Added

- Settings profiles on the Play page, under the performance modes. Save every setting as it is now under a name (the game settings plus the console data, resolution, DLSS preset, ray tracing, frame queue, caps and memory budgets), then switch back to it in one click. Profiles can be updated with the current settings, renamed and deleted; up to 50 are kept with the app's settings.

### Changed

- Presets and performance modes fit the card's video memory, not only its speed:
  - 4 GB cards (GTX 1050 Ti, GTX 1650 and similar): the Series S data, streamed textures two levels down, the upscaler on Performance, draw distance 70% and crowds and traffic 50%, in every mode.
  - 6 GB cards: the Series S data, streamed textures one level down, and Balanced in place of Quality or Native upscaling.
  - 8 GB cards: the Series X presets keep their look with streamed textures one level down, and Ultra upscales at Quality in place of native.
  - 10 GB and more: unchanged.

### Fixed

- GTX cards (GTX 10 and GTX 16 series) were treated as RTX cards: presets picked DLSS for them, which needs an RTX card. They now get FSR, the DLSS-only settings are greyed out on them, and Reflex stays available.

### Notes

- The 4, 6 and 8 GB tuning has not been run on real 4, 6 or 8 GB cards. To try a smaller card's limits on a bigger one, set Settings → Advanced → Video memory limit (about 3500 MB for a 4 GB card, 7000 MB for an 8 GB card): the layer then keeps to that budget the way such a card would.
- Whether a 4 GB card holds a steady frame rate depends on its speed too; the modes cap entry cards at 60 FPS or lower.

## [2.1.0-beta.2] - 2026-12-17

### Added

- Story moves in the running game. Saves → Story and missions → In the game connects to the game while you play and moves its story with the game's own story system: Go here in game runs the game's jump to any mission, Pass in game passes the mission you are on. The missions on the way are passed by the game itself, so safehouses, phone apps, contacts and objectives match where you land, and the game writes its own save. Your saves are backed up before every move.
- The game link is installed from the same page in one click: Moonshine downloads ViceHook 0.14.2 (MIT, by 0x000NULL) from its GitHub release, checks its SHA-256, puts it in the mods folder with its licence and turns on its control pipe. A ViceHook you already have is kept as it is.
- Story repairs in the save editor: Raul won't call Lucia, Monty's intel missing, cell towers for Hidden Charges, missions that stall because you already own the clothes or guns they hand out, gang hideout watches, missed time-limited events, street encounters that never come back, and passing open side tasks one by one.
- Save packs import from .rar and .7z archives as well as .zip.

### Fixed

- An archive import stops as soon as what it unpacks passes the size limit, and an archive whose contents can't be listed is refused.

### Notes

- In the game needs the game running with a save loaded, in free roam and unpaused. A jump started during a mission or cutscene does not tear the running mission down cleanly.
- A jump can leave cash and some per-mission stats different from playing the missions (ViceHook's own tests saw cash at $0 after a jump). The save editor can set them afterwards.
- This save and A new save still change save files offline: they move the story position but not what skipped missions set up in the world. Load such a save and use In the game to make the world match.
- Moves in the running game have not been run in game on this build yet.

## [2.0.1] - 2026-12-17

### Changed

- While a save editor change or a story move is waiting, the Apply bar floats over the
  bottom-left of the window, so Apply to save is in reach wherever the page is scrolled.

### Fixed

- A new install now starts with motion blur, depth of field and both vignettes off even when
  Play or a graphics mode writes the game's settings first. Before, only reading them did.

### Notes

- Story moves set the story's own progress, the tasks, who is playable and the load-in spot.
  What the game's mission scripts set as they play (phone apps and contacts, which safehouse
  is yours, some mission set-up) is not rebuilt, so a moved save can differ from a real save at
  that point and a mission can fail to start. Saves the game wrote itself, such as autosaves
  kept in Backups, are the reliable way to start at a mission.

## [2.0.0] - 2026-12-17

### Changed

- Saves page reorganised. Import saves is at the top; with no profile open it brings saves in
  as a new profile. Below it, the profiles: each one is a card with Open, Rename and a red
  Delete profile, plus ways to make a new one (empty, new game, new game without the
  prologue). The open profile then shows its story saves, Story and missions, and Backups,
  each a section that folds away. Saves stay hidden until a profile is opened.
- The save editor and the Story and missions bar say Unsaved changes while anything is picked
  but not applied, and closing the editor with changes asks before dropping them.
- The Play page's profile picker has no box around it; the rounded picker itself is in the
  accent colour, and amber while nothing is picked.
- Bigger, bolder headings with a small accent mark: page titles, setting categories, section
  titles and the Mods page's sections.
- The Play button is bold and has a soft glow in the theme's accent colour. It always follows
  the theme.
- Settings: the category list and the settings each scroll on their own, and the search bar
  stays at the top.
- The Play page shows a Detected hardware panel above the graphics modes: graphics card and
  generation, video memory, CPU threads, display and refresh rate, and the card's class, with
  what that means for the modes. Apply recommended sits right under it.
- Mods page grouped into Installed mods, VISE, Folders and How to install a mod, with Add mod,
  Refresh and Logs at the top.
- The Play page's save profile picker starts on None selected. Play stays locked, and says
  Pick a save profile, until a profile or + New game is picked. The picker stands out in the
  accent colour, and in amber while nothing is picked.
- Every delete or remove button is red, says exactly what it removes, and asks first with a
  red confirm button.
- Fine-tune on the Play page is always shown under the graphics modes instead of folded away.
- Settings are grouped under Game, Controls, Moonshine and Advanced. The change counts beside
  each category are gone.
- Story moves and save editor changes are staged first. Picking a mission, Skip or a chapter
  marks it as Picked, and nothing is written until Apply to save. Unlock everything waits for
  Apply to save too. A green Save updated box says where the save is afterwards.
- No graphics mode caps the frame rate above the display's refresh rate, and the mode cards
  show the refresh rate. GTX 10 and 16 series cards get the entry tier by name.
- Every layout shows the same Last session card and status list. Sidebar shows them beside the
  Play page like Top bar does, so the side rail has no empty gaps.

### Added

- Five colour themes: Vice, Ocean, Crimson, Aurora and Sunset.
- Moving a save's story also sets who is playable at that point: Jason, Lucia or both, the
  way the story hands them over.
- Delete save on every story save card. All saves are backed up first, so a deleted save can
  be restored from Backups.
- Delete backup on every backup, and Delete all backups.
- Moving a save's story loads the player in where that mission starts in the world, read from
  the game's own mission start table. Skip loads in at the next main mission's start; a
  mission with no fixed start uses the nearest one in the same chapter.

### Fixed

- Moving a save forward left earlier chapter tasks open on the objectives list (Pick Up a Gun,
  Go See Cal, Collect Brian's Rent and others). Tasks that no mission at or after the target
  still needs are closed, the way the game closes them.

### Removed

- VODKA as an import source on the Saves page.
- About 230 unused translation entries, unused code in the app and the save editor, and an
  old 13 GB build folder from the source tree.
- The save editor's teleport height map (1.6 MB), unused since Teleport was removed. Updating
  removes it from the install.

### Notes

- A new install starts with motion blur, depth of field and vignettes off. Settings already
  made are kept.
- The translation layer is unchanged in 2.0; making it faster is the next release's work.
- Deleting a backup can't be undone. Deleting a save or a profile can: both are backed up
  first.
- Delete profile isn't offered for the profile the game uses; open another one first.
- Choosing a save profile is asked once per start of Moonshine. A Play started from the
  desktop shortcut uses the profile the game used last.
- The save editor's money, stats, weapons, clothes, cars, completion and trophies run on a
  modified Save Garage (NotHGM, https://github.com/NotHGM/save-garage). Its licence requires
  that credit in the app and the README, so it is on System, About. Story moves, new saves and
  load-in positions are Moonshine's own code.
- The save editor's compiled Python cache moved to %LOCALAPPDATA%\Moonshine\save-editor-pyc;
  the old one in the data folder is removed on first use.
- Load-in positions are mission start points. A few missions begin with a phone call and have
  none; those use the nearest start in the same chapter. Moving back to the prologue leaves
  the position to the game.
- Cars, garages and homes need free spots: the game keeps 40 vehicles at most, and a car that
  doesn't fit says so instead of being added.

## [1.0.7] - 2026-12-17

### Changed

- Opening a save in the editor takes about 1 second instead of 2.5 to 3 on the two saves
  measured. The parts of a save that the summary and the item lists both need are read once
  per open instead of up to five times, and reading a value no longer walks the whole section
  first. What the editor shows is byte for byte the same, and so is every saved file.
- New saves from nothing, Unlock everything and All values finish in about half the time, for
  the same reason.

## [1.0.6] - 2026-12-17

### Added

- Everything tab in the save editor: every item the editor can change, one row each, in about
  90 categories grouped by Quick, Money & inventory, Lucia, Jason, Lucia & Jason, Cars & homes,
  Map & world, 100% & collectibles, Trophies & cheats and Stats. Rows are switches, or a number
  box with presets where there is an amount. Search covers every item; each category has
  Select all, and the review lists every pick before anything is written.
- Per item: money and BuckMe balances; ammo and supplies by type; every weapon, edition,
  finish and standout weapon; skills, levels, bars and armour; every clothing piece, make-up,
  nail, piercing, grillz and tattoo choice and saved outfit for both characters; hairstyle, hair colour, beard, beard colour, brows and lashes, worn at once as
  the barber does it; the criminal profile; every car, bike, standout car, police car, armed vehicle and edition car; every garage and
  home; tracker, bulletproof, upgrades, condition and paint finish for parked cars; time of
  day, relationship and lock, fog, radio, news and phone contacts; map places and regions; each collectible group, stunt group, challenge,
  activity, shooting range, robbery line and location, gym, hoop and compendium entry; cheats,
  trophies and awards; and every labelled stat, by combat, crime, wellbeing, money and progress.
- Items already done in the save show as done. Items the game does not allow yet show why and
  can't be picked.

### Changed

- Changes save in an order the game accepts: money and ammo first, then garages and homes,
  then standout cars, then other vehicles, so new cars have somewhere to park.
- Each trophy, activity, wardrobe tool and vehicle saves as its own change, so one the game
  refuses doesn't hold back the others. Once the garages are full, the remaining vehicles are
  reported as not fitting without another pass over the save.
- Clearing a wardrobe runs before clothes are added in the same review.
- A stat changed by an earlier change in the same review (the both-characters total, lifetime
  earnings) is no longer refused as changed since it was read.
- Stat amounts stop at the most each stat can hold; a per-character stat stops at half, so the
  both-characters total still fits.
- A balance already above the editor's usual cap keeps its own value as the top of its box.
- The save editor's time limit is 10 minutes, for reviews with a thousand or more changes.
- Error messages name the reason for refused changes (full outfit slots, full garage list,
  story not finished, Kenton's missions not played, and so on).

### Removed

- Teleport (where the save loads in) from the save editor's map tab.

### Notes

- Body paint colour can't be set: where the game keeps it in a save is not known. Paint finish
  can.
- New cars need a free garage spot; standout cars need an indoor spot in a garage you already
  own. Buying a garage or home in the same review frees spots.
- WAiNK, underwater finds and playlist posters open once the story is finished; Kenton's
  treasures open after his missions Rivals and Maritime Disputes.
- Each character has 10 outfit slots; two saved outfits that use the same slot can't both be
  kept.
- A gun keeps at most three editions or finishes; past that the rest are left off.
- On a full garage list (the game keeps 40 vehicles) the vehicles that don't fit are listed as
  refused; the ones before them are added.
- Standout weapons need a save with a character in the world; a free-roam save made right after
  a mission may not have one.
- Every category was applied in full to copies of two story saves and read back. None of the
  edited saves have been loaded in the game yet.

## [1.0.5] - 2026-12-17

### Added

- New saves from nothing: A new save on Saves works on a fresh install where the game has never
  saved. Moonshine builds the save from a story save it carries, sets the story to the mission
  or chapter you pick, puts it in its own profile and switches to that profile, so it can be
  edited or loaded right away. It needs the save key.
- All values in the save editor: every value in a story save, by section, with search by name
  or by a number you can see in the game. Change any of them and save; each value keeps its
  kind and the game's number format, the rest of the save is left byte for byte, and the save
  is backed up first.

### Changed

- Options, runtimes and checks no longer carry Experimental or Untested tags, and the save
  editor's stats lose their console test notes.

### Fixed

- Skipping a mission passes every part of it; skipping the prologue left its second part
  running.
- A save at the very start of the story shows 0% instead of -0%.

### Notes

- A new save made from nothing starts with the money, weapons, clothes and spawn point of the
  save Moonshine carries, from early in chapter one. Only the story is set to the mission you
  pick; use the save editor for the rest.
- Moving or skipping the story does not hand out the rewards of the missions it passes.
- All values shows keys as the game stores them, mostly as hashes; only the stats, story flow,
  story tags and completion sections have names. Values the game does not expect can stop a
  save from loading, so restore from Backups if one does.
- Saves made from nothing, moved stories, skips and edits from All values have been checked on
  copies of saves by reading them back; they have not yet been loaded in the game.

## [1.0.4] - 2026-12-17

### Added

- Story and missions on Saves: pick a save, then any mission in any chapter to play from there,
  or skip the mission you are on. The chapter, next mission and % are set the way the game
  would set them, read from your own game files, and the save is backed up first. Going back to
  an earlier mission replays the story from a new game up to it. Money, weapons and other
  mission rewards are not added; the save editor can add those.
- One-click chapter starts, and an option to also pass every side mission before the chosen
  mission. Skip the prologue now moves a save straight to the first chapter.
- New saves at any mission: Moonshine builds one in its own profile from the earliest save it
  has kept, with the story set to the mission you pick, ready to edit like any other save.

### Changed

- Where a kept story save stands (chapter, next mission and %) is now read by Moonshine itself.
- Saves lists profiles first, then the saves in the active profile, then the story. The save
  editor's story tab opens the mission picker on that save.
- Weapons from the save editor go in the weapon locker, ready to equip.

## [1.0.3] - 2026-12-17

### Added

- A save editor on Saves: money, stats and skills, the relationship meter with a lock, weapons
  and ammo, outfits for both characters, cars and properties, the map, collectibles and 100%
  completion, trophies and cheats, and Unlock everything. Changes are listed for review before
  anything is written, a backup is taken first and the save is read back after. Based on Save
  Garage by NotHGM; the save key is downloaded on request or loaded from a file.
- Start from any mission on Saves: every story save Moonshine sees is kept with its chapter,
  next mission and %, listed by chapter and mission. Start here begins a new profile just before
  that mission, Skip to moves past the one you are on, and New game and Skip the prologue start
  a fresh playthrough. Saves from another install or a save pack (folder or .zip) can be added
  to fill in more missions.
- Performance modes on Play: Max FPS, Balanced, Max graphics, Quiet, Low input lag, Cinematic
  and, on laptops, Battery. Each says what it sets on this PC, and Apply recommended picks the
  best fit.
- First start shows the scanned graphics card, video memory, CPU and display, says what they
  suit, and explains each mode before you pick one.
- One-click fixes in System: repair a changed shader pack by reinstalling this version, switch
  to the Balanced power plan, and open Windows display settings for a low refresh rate.
- Controller: left and right change number fields, the triggers switch save editor sections,
  Menu starts the game, and a button legend shows while a pad is in use (Y hides it).
- Keybinds: a full key list that can be copied, and a note on how the game's prompts follow
  the keys you bind.

### Changed

- The Display, Upscaling, World and Effects settings are split into titled groups, with the
  one-click upscaling setups in their own group.
- Quick graphics on Play keeps the preset, resolution, upscaler, frame generation and FPS cap
  under Fine-tune.

### Fixed

- The cursor could stay on screen with mouse look stuck, the keyboard still working, after
  F6 freed the mouse or the game lost focus. Switching back to the game or a left click in it
  now takes the mouse back; that click does not fire.

## [1.0.2] - 2026-12-17

### Added

- Save profiles: separate playthroughs, such as a story run and a free-roam save, each
  with its own saves. Pick one on Play before you start; create, rename, switch and remove
  them on Saves. A removed profile's saves stay as a backup.


## [1.0.1] - 2026-12-17

### Added

- A Linux package, `moonshine-linux-x86_64.tar.gz`, with the app built for Linux. It runs the
  game through Proton or Wine; see `linux/README.md`.

### Changed

- B's second key is Delete instead of Backspace, which mod menus use to go back.
- The on-foot toggle for keyboard driving moved from F5 to F12. F5 is left to mod menus.

### Fixed

- First start on a graphics card that cannot run the game (no Direct3D 12, no hardware
  ray tracing or no Shader Model 6.6) says so at the top and does not install runtimes or
  prepare shaders.


## [1.0.0] - 2026-12-16

The first full release. Betas from here on are published as pre-releases;
full releases always replace them.

### Removed

- Upstream's disabled foliage mesh shaders, which were neither built nor
  shipped.


## [1.0.0-beta.6] - 2026-12-16

### Changed

- The game window is named GTA VI. It carried the console build's project name
  with frame statistics appended; F9 shows those.

## [1.0.0-beta.5] - 2026-12-16

### Added

- Moonshine updates itself. It looks for a newer release on GitHub when it
  opens, verifies the download, backs up saves, installs it and restarts.
  Settings › App has the switch, Check for updates and Other versions. A full
  release always goes before a beta, and only a beta is offered the next beta.
- Running the setup file again finds the installed copy and updates it where it
  is, reinstalls it or uninstalls it. A second copy can no longer be installed.
- Uninstalling asks whether to keep saves and settings or remove everything:
  saves, settings, prepared shaders, logs, runtimes and mods. Linked folders
  are unlinked, never emptied.

### Changed

- Setup and the uninstaller ask to close Moonshine when it is running, and
  Setup only installs into a folder of its own.
- Betas are published as pre-releases on GitHub.

### Fixed

- A fresh install had no step for the runtimes, so preparing shaders ended in
  Direct3D error 0x887E0003. Setup now installs them in one click before the
  shaders, and Play and Prepare offer the install when Direct3D 12 is missing.
- The setup file adds Microsoft's Visual C++ files on a PC that has none;
  without them the game could not start there. With the ZIP, Moonshine now
  says what is missing and where to get it.

## [1.0.0-beta.4] - 2026-12-16

### Added

- Four layouts in Settings › Appearance, switched without a restart: Top bar
  (the default: tabs on top, the last session and status on the right),
  Sidebar, Focus (the game's key art across the window, with the main
  settings as quick chips) and Side panel.
- Settings › Appearance also sets the row density, the key art on or off, and
  whether Moonshine opens on Play or on the last page used. These travel with
  saved profiles and the exported settings file.
- The Play page has one-click resolutions and shows the size the upscaler
  renders at.

### Changed

- New default look, Moonlight: midnight blue with a pale accent, Windows' own
  Segoe UI Variable type and a new block M icon. The green and yellow look
  stays available as the Moonshine theme. Installs on the old default move to
  Moonlight once; a theme or colours you chose stay.
- F9 and F10 in game use the Moonlight colours too.
- Language and controller navigation moved to Settings › App.
- The window opens at 1120 x 720.
- `scripts\record-session.ps1` can start before Moonshine is installed and
  finds the settings and log of an installed or a portable copy.

### Fixed

- In Arabic, the window buttons no longer cover the logo.

### Removed

- The bundled Archivo font.

## [1.0.0-beta.3] - 2026-12-16

### Added

- Mouse Steering & Flying, off by default: hold the left mouse button in a
  car, boat or aircraft to steer or fly with the mouse, as in GTA V. Aiming
  with the right button first keeps the left button for firing.
- Aircraft Roll Left and Roll Right keys, in the app and in F10 › Controls.
- The exported settings file carries your key binds too. Named profiles
  still leave keys alone.
- `scripts\bench.ps1` comes with every release, to measure a run and share
  its summary. It records the game's video memory on any card, not only
  NVIDIA, and ends its summary with the figures a PortWatch Lab report asks
  for.
- Settings › Upscaling › Apply Lab settings sets the setup PortWatch Lab
  scores every build at: 1440p upscaled to a 4K output with DLSS or FSR on
  Quality, the Series X picture with ray tracing, no frame generation and a
  120 FPS cap.
- Settings › Controller lists the connected controllers: DualSense,
  DualSense Edge, both DualShock 4 models and Sony's wireless adapter, Xbox
  controllers and others, with USB or Bluetooth.
- The Saves page finds saves from 20 other ports: VODKA and vodka-rdna,
  LarpCity, Victory, ReVIctory, ReVive, Darner, JustCity, Mandy, kestrel-next,
  Leila, DarlingLucia, Whiskey and portable copies named after a port.
- The Mods page has an install guide and a link to PortWatch's mod list.
- Game starts set `VICEHOOK_GAME_DIR`, so ViceHook mods find the game's
  pictures without VODKA's settings file.

### Changed

- A mod's `.zip` keeps its own folders: its `mods` folder when it has one,
  otherwise the folder of its top plugin. Installers, scripts and loose
  readme files are left out, and VISE archives point to their own
  installer.
- The On-Screen Button Prompts setting explains that Auto follows the
  device you use last, and its Auto choice is no longer labelled PC.

- Vehicles, aircraft and the phone follow GTA V's keys: E sounds the horn
  while driving and stays Interact on foot, the middle mouse button opens
  the phone, Z holds Quick Navigation, and aircraft yaw on A and D, pitch
  on Numpad 8 and 5 and roll on Numpad 4 and 6. Look behind is C alone.
  Key files from earlier versions move to the new keys once; keys you
  changed yourself stay.
- While driving, D-Pad Right prompts show the right arrow, since E is the
  horn there.

## [1.0.0-beta.2] - 2026-12-16

### Added

- Clicking a tab header in the game's menus steps to that tab. The game
  switches tabs only with LB and RB, so Moonshine finds the row of tabs
  under the cursor and presses them for you, and the click no longer
  presses A on the row that was selected. `LARP_MENU_TAB_CLICK=0` turns it
  off, and `LARP_MENU_DUMP=<folder>` writes a menu's layout on each click.

### Changed

- The installer, Installed apps and both programs' file properties name
  MemeZ as the publisher, and the installer's first page no longer speaks
  of a launcher.

## [1.0.0-beta.1] - 2026-12-16

First Moonshine release, forked from VODKA 0.7.6.

### Added

- **Optimizer** on the Play page: pick a target of 60, 90, 120 or 144 FPS.
  Moonshine sets the best look it expects your PC to hold at that rate,
  then corrects the look or the FPS cap after each session of three
  minutes or more, from what that session measured. When the processor or
  pipeline builds set the pace, it keeps the picture and only moves the cap.
- **Tuned for this PC**: Performance, Balanced, Quality, Quiet,
  Competitive, Cinematic and Battery, picked from a scan of the graphics
  card (class and video memory) and the processor. Every one renders native
  frames, with no frame generation.
- First-run setup picks the display's own resolution and the recommended
  profile. The resolution menu names sizes (4K, 1440p, 1080p) and marks the
  one that matches your display.
- FPS caps of 90, 120, 144, 165 and 240, paced by the runtime, plus
  separate caps for menus and for when the game is in the background. All of
  them can be changed in game from F10.
- Last session card: time played, average FPS, 1% low and late frames, what
  caused them, the card's power and temperature, and a one-click steadier cap
  when the set one was out of reach.
- The bottom bar shows the profile and FPS cap in force, when the last
  session ended and how long it ran, its average FPS and 1% low, and how many
  recent sessions ended without a crash.
- Mouse support in the F10 menu, Q and E to switch menu tabs as in GTA V,
  P for the map, and key and button reads that start the moment an input
  changes.
- In the game's menus, the tab prompts name Q and E. Dragging sideways on a
  row with the left button held steps a slider or a list of choices, and so
  do Shift with the wheel and tilting the wheel. Clicks and wheel steps last
  two of the game's frames, so the wheel scrolls about three times faster
  at 120 FPS.
- AMD Anti-Lag 2 for Radeon cards and a frame queue limit for cards without
  Reflex. An AMD driver check under System.
- Anisotropic texture filtering (4×, 8×, 16×) in Settings → Quality & World.
- F9 overlay readings for the graphics card's temperature and power.
- Settings → Game for the game's own options (language, intro movies,
  weather and rain fixes, saves) and Settings → App for Moonshine itself.
- Every setting carries a plain description, including the 81 untested
  engine settings under Experimental.
- Settings files and saved profiles: export, import and switch whole setups.
- Controller navigation in Moonshine itself.
- Save import from VODKA and LarpCity installs.
- `bench.ps1`, a per-frame log (`LARP_FRAME_LOG`) and a CPU profiler
  (`LARP_PROFILE`) for measuring runs. `bench.ps1 -CardTimes` adds the
  graphics card's time by kind of work.

### Changed

- New name, M logo and look: black and bottle green with a yellow Play
  button, set in Archivo. The game's window and taskbar button carry the M.
- The runtime is `moonshine-runtime.exe` and the app is `Moonshine.exe`.
  Existing settings that point at `vodka.exe` or `larp.exe` move over on
  their own.
- Presets and the one-click upscaling preset use DLSS on NVIDIA, XeSS on
  Intel Arc and FSR elsewhere, always with native frames.
- Keys, mouse buttons and pads are read every 4 ms at above-normal priority.
  Upstream read them every 8 ms.
- Updates are published on the Moonshine releases page.

### Fixed

- Changing a menu cap, the frame queue or the limiter no longer throws away
  the pipeline store, so it no longer rebuilds every pipeline on the next
  start.
- Turning off instant key reads no longer rebuilds every pipeline.
- Save backups taken before an import, restore or update are kept; only
  manual backups age out.
- The frame log reaches the disk every half second, so a crash keeps its
  last seconds.
- The background cap no longer drops the game to 30 FPS while it is still
  in view on another display. It applies while the game is minimized, or
  another window has the focus on the game's own display.
- Quieter logs: a Windows DLL the console does not have either is an
  information line, and a statistics line repeated every 5 seconds is gone.

### Removed

- Upstream's donation, chat and mirror links, and its update checks.

[Unreleased]: https://github.com/drmemez/Moonshine/compare/v1.0.5...HEAD
[1.0.5]: https://github.com/drmemez/Moonshine/compare/v1.0.4...v1.0.5
[1.0.4]: https://github.com/drmemez/Moonshine/compare/v1.0.3...v1.0.4
[1.0.3]: https://github.com/drmemez/Moonshine/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/drmemez/Moonshine/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/drmemez/Moonshine/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/drmemez/Moonshine/compare/v1.0.0-beta.6...v1.0.0
[1.0.0-beta.6]: https://github.com/drmemez/Moonshine/compare/v1.0.0-beta.5...v1.0.0-beta.6
[1.0.0-beta.5]: https://github.com/drmemez/Moonshine/compare/v1.0.0-beta.4...v1.0.0-beta.5
[1.0.0-beta.4]: https://github.com/drmemez/Moonshine/compare/v1.0.0-beta.3...v1.0.0-beta.4
[1.0.0-beta.3]: https://github.com/drmemez/Moonshine/compare/v1.0.0-beta.2...v1.0.0-beta.3
[1.0.0-beta.2]: https://github.com/drmemez/Moonshine/compare/v1.0.0-beta.1...v1.0.0-beta.2
[1.0.0-beta.1]: https://github.com/drmemez/Moonshine/releases/tag/v1.0.0-beta.1
