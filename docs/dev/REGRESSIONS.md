# REGRESSIONS

Every bug: what was seen, the root cause, the fix and its commit. Bugs John reports come first; bugs found here before a report are listed apart.

Last updated 2026-12-16.

## Reported by John

None yet.

## Found here

| Seen | Root cause | Fix |
|---|---|---|
| Every `bench.ps1` run, and every change of the menu or background cap, the frame queue limit or the limiter spin, would have rebuilt every pipeline on the next start, with the stutter that brings. | The pipeline store's identity hashes every `LARP_*` variable; these switches, and the per-run log path, counted toward it. | Runtime-only switches are listed apart and left out of the identity. (508fdc7) |
| A session log with a damaged time (`1e15` in the last row, say) would have made the launcher ask for about 67 GB and abort, on every start until the file was deleted. | The late-frame strip was sized from the last row's time with no limit, and the float-to-integer cast saturates. | The strip spans at most a day; a time past that is left out of it. (c76317c) |
| One damaged byte in the session log cut the report short at that row, without saying so. | Lines were read as text, and reading stopped at the first line that was not UTF-8. | Lines are read as bytes; a damaged one fails to parse and is skipped alone. (c76317c) |
| A game folder on a drive mounted in a folder (an HDD at `C:\Games`, say) would have been reported as the drive the folder is on, and the hard-drive warning would not show. | The drive check took the drive letter of the folder's path. | It asks Windows for the volume that holds the folder and queries that volume. (eecf2a2) |
| The update menu and Settings > Game & Launcher told the user to download upstream's `vodka-win64.zip` and linked upstream's releases. Following that would have replaced this build. | Turning updates off (c3b201b) reused upstream's manual mode, which exists for its Linux archive. | A private mode says so and offers nothing; the three updater commands refuse whatever asks. (9ab5aa2) |
| With `LARP_PROFILE` set and the frame log off, every ended game thread kept an open handle that the profiler queried every 2 ms, so the cost grew all session. The same happened after a failed frame-log write. | Only the frame log's writer closed ended threads' handles, and neither switch turned off when its thread stopped. | The profiler retires ended threads itself; both switches turn off when their thread stops; profiling ends after 15 minutes, since its counts only grow. (f4f460e) |
| After turning the session report off, Settings > Reset section turned it back on but the Last session card stayed hidden until the next game or a restart. | Turning it off drops the loaded report; the per-row revert reloaded it, the section reset did not. | The section reset reloads it too, with a test that fails without the fix. (6e33acf) |
| Turning Advanced > Instant key reads off (TESTPLAN run 4 asks for it if a key misbehaves) would have rebuilt every pipeline on the next start, with the stutter that brings, and muddied that run. | The switch is `LARP_INPUT_WAKE=0`, and the store's identity hashes every `LARP_*` variable that is not on its runtime-only list; the switch was added after that list was last checked (d798f53, 11741ce). | It is on the list, beside the other input switches, and the identity test covers it. (ad41ed4) |
| A crash lost up to the last five seconds of the frame log at 120 FPS. | The log reached the disk only when 64 KiB had built up. | It is flushed every half second while frames keep coming. (764df49) |
| After ten newer backups, a day-old backup taken before an import, a restore or an update was removed, even though it could be the only copy of the saves it replaced; enough clicks on Saves > Back up now would do it. Found in review, not reported. | Retention counted every backup alike and kept only the ten newest past a day (upstream). | Only manual backups age out; the others stay until removed by hand, with a test. (29d3c64) |
| The System page's pagefile fix replaced the pagefile setting with no way back to the old one. Found in review, not reported. | The fix script set the managed pagefile directly and kept nothing. | It first writes the old setting to `pagefile-before.txt` beside the launcher (only if that file is not there yet), then changes it; the result message says where. (2445a50) |
| A graphics card check that got no answer (a driver slow to start, say) stayed unanswered for the rest of the launcher's run; Recheck all could not fix it. Found in review. | The answer, none included, was kept once per run. | Only an answer is kept; no answer is asked again after a minute. (7194524) |
| System > Apply all could report "Recommended settings applied." while the hardware scan was still running, with nothing applied. Found in review. | The fix ran with no video-memory figure and took that as nothing to do. | It says to wait for the scan and counts as not applied. (7194524) |
