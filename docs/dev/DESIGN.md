# DESIGN

The brief asks for a design system written before the UI overhaul and a launcher that meets a performance budget. This page starts with the budget, measured, then records what the launcher's design is today, which is the base the rebrand builds on, and what the brief still wants from it.

Last updated 2026-12-16.

## UI performance budget

Measured on John's PC (Ryzen 9 9950X3D, RTX 5080, Windows 11 build 26200, WebView2 159.0.4402.55) with the launcher from 9d691ad and `scripts/launcher-budget.ps1`, which starts the launcher, waits until its start-up work is done, then measures it and its WebView2 processes for 10 seconds shown and 10 seconds minimized. Minimized is how the launcher sits while the game runs.

| Measure | Budget | Measured | Result |
|---|---|---|---|
| Cold start to interactive on an SSD | Under 1 second | Window after 41 to 62 ms; start-up work done after 0.74 s. Warm starts only: the files were in Windows' cache. A first start after a reboot is not measured yet. | Met on a warm start |
| Idle CPU | Near 0% | Shown: 0 to 2.5% of one thread across six runs, at most 0.08% of the whole CPU. Minimized: 0 to 0.16% of one thread, down from 0.94% before 9d691ad. | Met |
| Idle GPU | Near 0% | 0.00% on every engine, shown and minimized (the counters list 16 engine instances for the launcher's processes, all idle). 52 MB of video memory. | Met |
| Idle memory | Under 150 MB | 83 MB shown, 66 MB minimized, as private working set, the figure Task Manager's Memory column shows: about 5 MB for the launcher, the rest for WebView2's six processes. | Met |
| Animation and scrolling | 60 fps, no dropped frames | Not measured yet | |
| In-game overlay, visible | Under 0.3 ms per frame | Not measured yet: needs two frame logs, overlay on and off | |
| In-game overlay, hidden | Zero | Not measured yet | |

Two larger memory figures exist and are easy to mistake for the real one. Commit is 196 MB, most of it reserved and never touched. The full working set is 351 MB shown and 293 MB minimized, because it counts the DLL pages WebView2's processes share once per process.

The brief says the launcher releases its heavy processes when the game starts. Today it minimizes (upstream) and, since 9d691ad, tells WebView2 to give memory back while minimized. That takes private memory from 83 to 66 MB and CPU to about zero. It keeps its seven processes and 52 MB of video memory. Closing WebView2 for the whole session would free roughly another 60 MB of memory and the 52 MB of video memory, but the launcher would have to rebuild its UI when the game exits, and the Logs page could no longer follow the game's output live. Not done: 52 MB is 0.3% of a 16 GB card and 0.6% of an 8 GB one. Worth revisiting if a report from a low-memory PC shows the game short of video memory.

Tauri with WebView2 meets the measured part of the budget, so the brief's condition for evaluating another UI framework is not met.

## The design today

Moonshine's own since 1.0.0-beta.4.

**Layouts.** One set of markup in four arrangements: Top bar (default), Sidebar, Focus and Side panel. `launcher/src/layouts.css` places the parts from `data-layout` on the root element, `appearance.ts` holds the choice, and `actionbar.ts` moves the one Play group between the title and the bottom bar so its menu, focus and ids survive. "by MemeZ" sits under the name in all of them.

**Colour.** 14 tokens per theme in `launcher/src/theme.css`: bg, bg-elevated, surface, surface-hover, border, border-strong, fg, fg-muted, fg-subtle, accent, accent-fg, ok, warn and danger. Eight themes: Moonlight (the default), Moonshine, Ember, Obsidian, Paper, Zinc, Chalk and Ink. Palette Studio edits them in the app. `launcher/src/palette.ts` holds the same presets, and a test fails if the two files differ. `shell.css` derives eight more from them: frame, page, raise, raise-hi, well, line, accent-hi and accent-soft.

**Type.** Segoe UI Variable, the family Windows 11 ships (Segoe UI on Windows 10), Text for the UI and Display for titles, 600 at most. Other scripts use their Windows UI font: Microsoft YaHei UI and JhengHei UI, Yu Gothic UI, Malgun Gothic, and Segoe UI with Noto Sans Arabic. Numbers are tabular; logs use Cascadia Mono, then Consolas.

**Shape, elevation and motion.** Pills for anything pressed, 8 and 10 px for fields, 14 px for cards. One raised level, `--shadow-pop` for pop-overs; everything else is flat, separated by borders and fills. A pressed fill (`--press`). Three duration tokens and one easing curve. Windows' "Animation effects" setting, or the launcher's own Animations setting, turns transitions and animations off.

**Contrast.** Checked for all six themes on 2026-12-16 against bg, panel (bg-elevated), page, surface and surface-hover:

- Text tokens (fg, fg-muted, ok, warn, danger) reach WCAG AA's 4.5:1 on bg, panel, page and surface in every theme. The one pair under 4.5:1 anywhere is Zinc's danger on surface-hover, at 4.09:1, and no danger text is drawn there: hovered log rows sit on surface, and the one red glyph on a hovered control is an icon, which needs 3:1 and gets 3.27:1. A test (`tests/theme-contrast.test.mjs`) checks secondary text, warnings and errors on the surfaces they sit on.
- fg-subtle colours only icons and the disabled Play button. Icons need 3:1 and get at least 3.08:1 (Zinc, on surface). On surface-hover Ember and Zinc fall to 2.98 and 2.67, but hovered icons switch to fg. Disabled controls are exempt.
- Input placeholders use fg-muted.

## What the brief still wants

1. A spacing scale. Spacing is written inline in 26 sizes; putting it on a scale moves the layout, so it comes with the rebrand (POLISH.md, open item 2).
2. One file for all branding: name, logo, app icon, window title, config folder and update channel. "VODKA" is spread across `tauri.conf.json`, the UI strings and the runtime.
3. A display face apart from the UI face. Segoe UI Variable has an optical size for each, so one family serves as both.
4. Measure animation and scrolling smoothness, and the in-game overlay's cost.

Done since the first version of this file: pressed states on every control and a check of loading states, controller navigation, the launcher's own Animations switch, tokens for the colours that were written outside `theme.css` (the two support links keep their brand colours until the rebrand), the duration and elevation tokens, and the removal of 345 `style.css` declarations that `shell.css` always overrode. POLISH.md has the details.
