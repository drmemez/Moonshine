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
| A crash lost up to the last five seconds of the frame log at 120 FPS. | The log reached the disk only when 64 KiB had built up. | It is flushed every half second while frames keep coming. (764df49) |
