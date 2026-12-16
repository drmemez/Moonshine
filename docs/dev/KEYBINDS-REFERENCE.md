# KEYBINDS-REFERENCE

GTA V's PC key layout, this build's current keys, and the proposed mapping between them. Nothing in the "Proposed" column ships until John approves it (brief section 9, step 4). The vehicle, aircraft, phone and radar changes were approved on 2026-12-16 and ship from 1.0.0-beta.3 (`LayoutVersion = 2`).

## Sources for GTA V's PC defaults

| Source | What it gives | Link |
|---|---|---|
| Rockstar Newswire, "Tailoring your settings and controls" | Rockstar's own statements for menus, phone, flying, weapon slots, character switch, special ability | https://www.rockstargames.com/newswire/article/51974aa3a724o2/rockstar-game-tips-tailoring-your-settings-and-controls-in |
| Cfx.re "Controls" table | All 361 GTA V control actions with the PC default and the Xbox default, read from the game's control data | https://docs.fivem.net/docs/game-references/controls/ |
| GTA Wiki "Controls for GTA V" | Community list; used only as a cross-check | https://gta.fandom.com/wiki/Controls_for_GTA_V |

The full Cfx table is saved as `reference/gtav-controls.tsv` (read 2026-12-16): index, action name, PC default, Xbox default. Rockstar does not publish a complete list, so the Cfx table is the reference and Rockstar's article confirms the rows marked "R" below.

Where sources disagree: the GTA Wiki lists the horn as G; the Cfx table (`INPUT_VEH_HORN`) and John's brief both say E. E is used.

## How keys reach the game in this build

1. **Virtual controller.** Most keys press a button on a virtual Xbox controller (`bindings.ini`: A, B, X, Y, LB, RB, LS, RS, Menu, View, D-pad). The game sees a controller, so these keys follow whatever that button does in the current mode.
2. **Native PC actions.** Some keys are bound directly to the game's own action through its built-in keyboard and mouse device (`native_actions.rs`): next and previous weapon on the mouse wheel, quick-select on the wheel, headlights, quick throw and detonate, switch shoulder, dive, vehicle aim. These work like a PC game's binds: one key, one action, in every mode that has the action.
3. **Mouse look and aim** go straight to the camera (native aim), not through a stick.
4. **Menus** take the mouse through the menu-mouse layer.

Moving more actions from (1) to (2) is milestone I2. It needs the list of every action the game exposes per mode, which milestone I1 extracts from the game's control table at startup.

## Mapping table

GTA V column: the Cfx table's PC default; "R" means Rockstar's article states it too. Today: `bindings.ini` defaults in this build (`launcher/src-tauri/src/bindings.rs`). Status:

- **same**: already matches GTA V.
- **proposed**: a change for John to approve.
- **done**: approved and shipped.
- **I1**: whether this game has the action is unknown until the control dump (milestone I1).
- **check**: matches on paper, needs an in-game check.

### On foot

| Action | GTA V action | GTA V key | Today | Proposed | Status |
|---|---|---|---|---|---|
| Move | INPUT_MOVE_* | W A S D | W A S D | | same |
| Sprint | INPUT_SPRINT | Left Shift | Shift (A) | | same |
| Jump, climb | INPUT_JUMP | Space | Space (X) | | same |
| Stealth, crouch | INPUT_DUCK | Left Ctrl | Ctrl (LS) | | same |
| Take cover | INPUT_COVER | Q | Q (RB) | | same |
| Enter vehicle | INPUT_ENTER | F | F (Y) | | same |
| Context, talk | INPUT_CONTEXT, INPUT_TALK | E | E (D-pad right) | | same |
| Fire | INPUT_ATTACK | Left mouse | Mouse1 (RT) | | same |
| Aim | INPUT_AIM | Right mouse | Mouse2 (LT) | | same |
| Reload | INPUT_RELOAD | R | R (B) | | same |
| Weapon wheel | INPUT_SELECT_WEAPON | Tab (hold) | Tab (LB) | | same |
| Next, previous weapon | INPUT_NEXT_WEAPON, INPUT_PREV_WEAPON | Mouse wheel | Mouse wheel (native) | | same |
| Weapon slots | INPUT_SELECT_WEAPON_* | 1 to 9 (R) | none | 1 to 9 by category, if the game has the actions | I1 |
| Throw grenade | INPUT_THROW_GRENADE | G | G (native quick throw) | | same |
| Detonate | INPUT_DETONATE | G | G (native) | | same |
| Look behind | INPUT_LOOK_BEHIND | C | C (RS) | | same |
| Change camera | INPUT_NEXT_CAMERA | V | V opens the map (View) | V to camera, if the game has a camera action apart from View | I1 |
| Special ability | INPUT_SPECIAL_ABILITY_PC | Caps Lock (R) | Caps Lock, Mouse4 (Focus) | | same role |
| Character switch | INPUT_CHARACTER_WHEEL | Left Alt (hold) (R: F5 to F8 pick directly) | Alt is "mouse as right stick" for minigames | Alt to character switch if the game has it; move "mouse as right stick" to another key | I1 |
| Phone | INPUT_PHONE | Up arrow, middle mouse (R) | Up, middle mouse (D-pad up) | | done |
| Phone navigate, select, back | INPUT_CELLPHONE_* | Arrows, Enter or left mouse, Backspace or right mouse (R) | Arrows, Enter (A), Backspace (B) | | check |
| Interaction menu | INPUT_INTERACTION_MENU | M | none | M, if the game has the action | I1 |
| Pause, map | INPUT_FRONTEND_PAUSE, _ALTERNATE | P, Esc | Esc (Menu), P (View, map) | | same effect |
| Expand radar | INPUT_HUD_SPECIAL | Z | Down, Z (D-pad down: Quick Navigation in this game) | | done |
| Melee light, heavy, block | INPUT_MELEE_ATTACK_LIGHT, _HEAVY, INPUT_MELEE_BLOCK | R, Q, Space | R (B), Shift (A), Space (X) | Q for heavy only in melee, if the game has a separate melee mode | I1 |
| Skip cutscene | INPUT_SKIP_CUTSCENE | Enter, left mouse, Space | Enter (A) | | check |
| Switch shoulder | none in GTA V | | X (native) | | this game only |
| Dive | INPUT_DIVE | Space | Ctrl (native) | | this game's default kept: Space is jump |

### Vehicle

| Action | GTA V action | GTA V key | Today | Proposed | Status |
|---|---|---|---|---|---|
| Accelerate, brake | INPUT_VEH_ACCELERATE, _BRAKE | W, S | W, S (keyboard driving) | | same |
| Steer | INPUT_VEH_MOVE_LR | A D | A D | | same |
| Handbrake | INPUT_VEH_HANDBRAKE | Space | Space | | same |
| Horn | INPUT_VEH_HORN | E | E while driving; E stays Interact on foot, and a driver's D-pad right prompts show the right arrow | | done |
| Headlights | INPUT_VEH_HEADLIGHT | H | H (native) | | same |
| Exit | INPUT_VEH_EXIT | F | F (Y) | | same |
| Duck | INPUT_VEH_DUCK | X | X (pad X in vehicles) | | check |
| Radio wheel, next station | INPUT_VEH_RADIO_WHEEL, _NEXT_RADIO | Q (hold), . and , | Q (RB in vehicles) | Q wheel; period and comma next and previous, if the game has them | I1 |
| Cinematic camera | INPUT_VEH_CIN_CAM | R | R (B) | | check |
| Look behind | INPUT_VEH_LOOK_BEHIND | C | C (RS) | | same |
| Aim, fire | INPUT_VEH_AIM, _ATTACK | Right mouse, left mouse | Mouse2 (native vehicle aim), Mouse1 | | same |
| Mouse steering | INPUT_VEH_MOUSE_CONTROL_OVERRIDE | Hold left mouse (R) | Hold left mouse, with Mouse Steering & Flying on (off by default); aiming first keeps the left button for fire | | done |

### Aircraft

| Action | GTA V action | GTA V key | Today | Proposed | Status |
|---|---|---|---|---|---|
| Throttle | INPUT_VEH_FLY_THROTTLE_UP, _DOWN | W, S | W, S | | same |
| Yaw | INPUT_VEH_FLY_YAW_LEFT, _RIGHT | A, D | A, D | | done |
| Pitch | INPUT_VEH_FLY_PITCH_UP_ONLY, _DOWN_ONLY | Numpad 8, Numpad 5 (R) | Numpad 8, Numpad 5 | | done |
| Roll | INPUT_VEH_FLY_ROLL_LEFT_ONLY, _RIGHT_ONLY | Numpad 4, Numpad 6 (R) | Numpad 4, Numpad 6 | | done |
| Landing gear | INPUT_VEH_FLY_UNDERCARRIAGE | G | G | | same |
| Mouse flying | INPUT_VEH_FLY_MOUSE_CONTROL_OVERRIDE | Hold left mouse (R) | Hold left mouse, with the same switch: mouse sideways rolls, forward and back pitch | | done |

The numpad keys need Num Lock on: with it off, Windows reports Numpad 8 as the up arrow, which opens the phone. The first layout's flight keys (Q E yaw, A D roll, Shift Ctrl pitch) suit a keyboard without a numpad; set them under Vehicles & Aircraft. A `bindings.ini` without a `LayoutVersion` line moves to these keys once, the next time the app reads it or starts the game; a key the player changed stays, and so does a new key that is already in use.

### Menus

| Action | GTA V key | Today | Status |
|---|---|---|---|
| Navigate | Arrows, W A S D (R) | Arrows (D-pad), W A S D (left stick) | same |
| Accept | Enter, left mouse (R) | Enter (A), left mouse (menu mouse) | same |
| Back | Esc, Backspace, right mouse (R) | Backspace (B), right mouse (menu mouse), Esc | check |
| Previous, next tab | Q, E (Cfx: INPUT_FRONTEND_LB, _RB); mouse side buttons | Tab and Mouse4 (LB), Q and Mouse5 (RB), E is D-pad right | done: in menus Q gives LB and E gives RB, as in GTA V (Keybinds > GTA V Menu Tabs, `MenuTabKeys`, on by default). Upstream's Q moved to the next tab. Needs menu mouse on (the default). |

## Actions with no GTA V equivalent

To fill in from the I1 control dump: every action this game exposes that the table above does not cover, with the nearest free left-hand key in its mode, for John's approval (brief section 9, step 4).

## Standard PC Shooter preset (draft for approval)

| Action | Key |
|---|---|
| Move, sprint, jump, crouch | W A S D, Shift, Space, Ctrl |
| Interact, enter vehicle | E, F |
| Fire, aim | Left mouse, right mouse |
| Reload, melee | R, V |
| Grenade, cover | G, Q |
| Weapons | 1 to 9, mouse wheel, Tab wheel |
| Map, pause | M, Esc |
| Camera | C toggles first and third person, if the game has both |
| Vehicle | W S, A D, Space handbrake, E horn, H lights |
| Aircraft | W S throttle, A D roll, Shift Ctrl pitch, Q E yaw |

Rows that depend on the I1 dump (weapon slots, camera, melee as its own action) stay on the virtual controller until the dump shows the game's action exists.
