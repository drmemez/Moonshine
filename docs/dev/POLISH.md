# POLISH

Rough edges noticed while working, in the launcher, the runtime or the tools. The brief: clear them before starting new features. An entry says where the edge is and what clears it; cleared entries move down with their commit.

Last updated 2026-12-16.

## Open

1. **Spacing scale** (DESIGN.md item 1): 401 padding, margin and gap declarations use 26 sizes, and 67 of them are odd (1 to 13 px). Tokens on a scale mean moving those by a pixel, which shifts the layout on every screen. That goes with the rebrand, which redraws the layout anyway; doing it now would mean doing it twice. Elevation is done (below).

## Cleared

- The FPS cap's ten choices wrapped as six over four, the last row stretched across the width and "Game" broken over two lines in narrow columns. A choice list of nine or more now sits in five even columns with each label on one line; the cap is the only such list today (checked across every Settings tab). (e1d73c5)

- At 130% interface size in the smallest window (820 x 560), Logs used to scroll out of the rail: the support cards took the room. With them gone the rail shows all six views at that size with nothing to scroll (checked in the preview). (5df1e19)

- Zinc's danger on a hovered surface (4.09:1): no danger text is drawn on that surface. Hovered log rows sit on `surface` (4.71:1, and `tests/theme-contrast.test.mjs` checks it), and the one red glyph on a hovered control is an icon, which needs 3:1 and gets 3.27:1. Nothing to change. (DESIGN.md corrected.)
- Durations: three tokens, `--dur-fast` 120 ms, `--dur` 150 ms and `--dur-slow` 180 ms, now carry every transition; the palette drawer's hide delay uses the same token as its slide, so they cannot drift apart. The three looping animations keep their own periods. Three timings moved slightly: the rail's update button from 140 to 150 ms, the video memory badge from 160 to 150 ms, and the update bar's fill from 160 to 180 ms, to match the other progress fill. (8e16eea)
- `style.css` declared 345 values that `shell.css` always overrides: same selector, later in the cascade, same or no media condition. They were upstream's first look, left under its redesign, and editing them did nothing. They are gone, 28 rules whole, and the stylesheet is 80.3 kB instead of 88.8. Every element's computed style, with its `::before` and `::after`, all 526 properties, was compared old against new on all 15 screens, the palette drawer, a dialog and both menus, at the default size and at 820 x 560: no difference. A planted 1 px change was caught, so the check works. Two real hovers matched too. (39a1ffe)
- Pressed states: only the primary button answered a press (it moves down 1 px). Now every control does, as Windows' own controls do: the label dims and the fill sinks below rest (`--press`, between the page and a raised control), so in light themes, where hover darkens, a press goes a step lighter. Selected and checked controls and the red close button keep their look. Checked in the preview for each family in Ember, Paper, Chalk and Zinc, with hover and press applied through a rewritten copy of the live stylesheet. (d83d504)
- Loading states: every action that takes time already says so. Saves show "Backing up saves…", "Restoring saves…" and "Importing saves…" and lock the page; runtime installs, setup steps, PC checks and the driver read show "Checking…" or their own progress; Play shows starting and stopping; shader preparation has its progress bar and the taskbar button. The session card stays hidden until its report has loaded. Nothing to add.
- Hovering the view you are on faded it: the rail's hover tint (4% of the text colour) replaced the selected fill, which in the dark themes is lighter. It now rises to `--raise-hi`, as other raised controls do. (8f9ea58)
- The version button in the rail still read "Updates" once updates were gone, and opened a menu that offers none. It reads "Private build" now; the two languages where that ran past the button (Polish, Spanish) use a shorter word. (914d2dc)
- Elevation: two raised levels, both tokens: pop-overs (`--shadow-pop`) and the primary button's hover glow (`--shadow-glow`, which follows the theme's accent). The other shadows are inset rings and edge bars, which draw borders, not height. (39a1ffe)
- Colours outside `theme.css`: the close button, the white highlights, the backdrops and the pop-over shadow are tokens now (`--close-bg`, `--close-fg`, `--shine`, `--scrim`, `--scrim-soft`, `--shadow-pop`). The two support links keep their own brand colours, already custom properties that a test checks; they go with the rebrand. (8e16eea)
- `style.css` no longer declares the faces, easing and radii that `shell.css` overrides. Computed values are unchanged: `main.ts` imports `style.css` before `shell.css`, and nothing else loads either. (8e16eea)
- Animations switch: Settings, Game & Launcher, Animations: System (Windows' Animation effects decides) or Off. Off applies the same rules as the Windows setting, which a test keeps in step; the choice is kept like Interface size and is reset with its section. All 13 languages. (ea4e4ca)
- Audit, 2026-12-16, in the browser preview with the real UI:
  - Focus: every focusable element on all 15 screens (Play, Saves, Mods, System, Logs and the ten Settings sections) has a visible focus style; Tab skips hidden reset buttons; arrow keys move and select within choice groups.
  - Disabled: buttons, inputs and selects share one disabled style, and every hover style is guarded with `:not(:disabled)`.
  - Sizes: no sideways scrolling, nothing off-screen and no cut text on any screen at 820 x 560 (the minimum), 1024 x 768, 1920 x 1080, 2560 x 1440 and 3840 x 2160, nor at 130% in the minimum window. Windows' own scaling does not change the layout: the window's minimum and the interface size are in logical pixels.
  - Wide windows keep content in a 980 px column beside the navigation, as Windows 11 Settings does; upstream set this on purpose.
  - Pressed and loading states: see below.
- Controller navigation, from the audit: every screen, dialog, menu and the palette drawer now works with a pad only (the d-pad or left stick, A, B, the bumpers and triggers). Checked in the preview with a simulated pad: views, sections, choice groups, switches, lists, a confirmation dialog and the drawer; nothing reacts while the window is not in front. Chromium never shows the keyboard focus ring for focus a script moves, so pad mode repeats every focus ring, and a test keeps the two in step. (4c0455e)
