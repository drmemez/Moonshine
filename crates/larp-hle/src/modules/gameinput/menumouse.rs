//! The mouse on the title's menus and map, ported from Darner's
//! `gameinput.rs` (v2026.12.04.01): the system cursor shows and points.
//!
//! On a menu the item under the cursor is selected (`mouselook`'s screen
//! hook), left click is A, right click B, the wheel the d-pad's up and
//! down, the side buttons the shoulders. Dragging across a row with the left
//! button held, Shift with the wheel, or tilting the wheel, steps the row
//! left or right: sliders and option lists. On the map the cursor is the map's
//! own: dragging with the left (or middle) button pans it 1:1, the wheel
//! zooms about the cursor, a left click (no drag) is A (a waypoint), right
//! click B, a middle click X. A click on a menu's tab headers steps LB or RB
//! to that tab (`crate::menutabs`), and presses no A.
//!
//! The window's thread feeds it (`window_message`), the poll takes the pad
//! it makes (`pad`), the title's map and menu threads take the cursor, drag
//! and zoom (`mouselook`).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use super::{A, B, DOWN, LEFT, LEFT_SHOULDER, PadState, RIGHT, RIGHT_SHOULDER, UP, X};

/// What the mouse is for now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiMode {
    /// The world (or F10, or no hooks): not the menus'.
    #[default]
    None,
    Menu,
    Map,
}

/// Drag past this (squared pixels) before the map pans.
const DRAG_THRESHOLD_SQ: i32 = 16;
// WM_MOUSEMOVE carries the button state at the time of the move.
const MK_LBUTTON: usize = 0x0001;
const MK_SHIFT: usize = 0x0004;
const MK_MBUTTON: usize = 0x0010;
/// Client-pixel motion squared required on the open map before mouse takes over the map cursor
/// (ignores stationary/synthetic `WM_MOUSEMOVE` messages when a gamepad user opens the map).
const MAP_CURSOR_ACTIVATE_SQ: i32 = 4;
/// How long a click's button is pressed, at most.
const PULSE: Duration = Duration::from_millis(80);
/// A wheel notch on a menu: pressed this long, then let go this long, at most.
const WHEEL_PULSE: Duration = Duration::from_millis(70);
const WHEEL_GAP: Duration = Duration::from_millis(40);
/// A press or a gap ends sooner once the title has presented this many
/// frames since it began (so one whole frame of the title saw it), and no
/// sooner than [`LEAST`]: at 120 FPS a wheel step takes about a third of
/// the time the fixed lengths above give it.
const WHOLE_FRAMES: u64 = 2;
const LEAST: Duration = Duration::from_millis(16);
/// Steps waiting, at most: enough for a quick spin down a list, few
/// enough that the selection stops soon after the wheel does.
const MENU_WHEEL_MOST: i32 = 8;
/// Dragging across a row steps it once per this share of the window's
/// width (24 pixels at 1080p), counted from where the button went down.
const MENU_DRAG_STEP: f32 = 1.0 / 80.0;
/// Steps a drag can have waiting: a slider dragged end to end.
const MENU_DRAG_MOST: i32 = 64;
/// A tab step: LB or RB held at most this long, then let go at most this
/// long, ending sooner once the title has shown [`TAB_GAP_FRAMES`] frames
/// (and [`TAB_GAP_LEAST`]) without it, so a tab's change has been drawn
/// before the next press.
const TAB_PULSE: Duration = Duration::from_millis(80);
const TAB_GAP: Duration = Duration::from_millis(160);
const TAB_GAP_FRAMES: u64 = 6;
const TAB_GAP_LEAST: Duration = Duration::from_millis(40);
/// Frames the menus look at the tabs again after the last step, for the next click.
const TAB_SETTLE_FRAMES: u64 = 12;

/// The title's own frames so far.
fn title_frames() -> u64 {
    larp_gpu::overlay::perf::title_presents()
}

/// Whether a press or a gap that began at `since`, `frame` the title's
/// frame count then, has lasted long enough at `now`.
fn lasted(now: Instant, since: Instant, frame: u64, most: Duration) -> bool {
    lasted_frames(now, since, frame, most, WHOLE_FRAMES, LEAST)
}

fn lasted_frames(now: Instant, since: Instant, frame: u64, most: Duration, frames: u64, least: Duration) -> bool {
    let held = now.duration_since(since);
    held >= most || (held >= least && title_frames().wrapping_sub(frame) >= frames)
}

/// Presses of one of two opposite buttons, one per step, each held and then
/// let go for long enough that the menus count every one.
#[derive(Debug, Default)]
struct Steps {
    waiting: i32,
    /// The press now: the positive button or not, since when, at which frame.
    now: Option<(bool, Instant, u64)>,
    /// The gap after the last press: since when, at which frame.
    gap: Option<(Instant, u64)>,
}

impl Steps {
    /// A turn of the wheel: one the other way starts over instead of first
    /// working off the steps still queued.
    fn turn(&mut self, steps: i32) {
        let kept = if steps != 0 && (steps < 0) != (self.waiting < 0) { 0 } else { self.waiting };
        self.waiting = (kept + steps).clamp(-MENU_WHEEL_MOST, MENU_WHEEL_MOST);
    }

    /// Steps of a drag, which follows the cursor both ways.
    fn add(&mut self, steps: i32) {
        self.waiting = (self.waiting + steps).clamp(-MENU_DRAG_MOST, MENU_DRAG_MOST);
    }

    /// The button pressed now, `Some(true)` for the positive one.
    fn poll(&mut self, now: Instant) -> Option<bool> {
        self.poll_with(now, |since, frame| lasted(now, since, frame, WHEEL_PULSE), |since, frame| {
            lasted(now, since, frame, WHEEL_GAP)
        })
    }

    /// As [`Steps::poll`], for tabs: a longer gap, so each change is drawn.
    fn poll_tab(&mut self, now: Instant) -> Option<bool> {
        self.poll_with(now, |since, frame| lasted(now, since, frame, TAB_PULSE), |since, frame| {
            lasted_frames(now, since, frame, TAB_GAP, TAB_GAP_FRAMES, TAB_GAP_LEAST)
        })
    }

    fn poll_with(
        &mut self,
        now: Instant,
        pressed_enough: impl Fn(Instant, u64) -> bool,
        gap_enough: impl Fn(Instant, u64) -> bool,
    ) -> Option<bool> {
        if let Some((_, since, frame)) = self.now
            && pressed_enough(since, frame)
        {
            self.now = None;
            self.gap = Some((now, title_frames()));
        }
        if self.now.is_none()
            && self.waiting != 0
            && self.gap.is_none_or(|(since, frame)| gap_enough(since, frame))
        {
            let positive = self.waiting > 0;
            self.waiting -= if positive { 1 } else { -1 };
            self.now = Some((positive, now, title_frames()));
            self.gap = None;
        }
        self.now.map(|(positive, ..)| positive)
    }

    /// No step waiting and none pressed.
    fn idle(&self) -> bool {
        self.waiting == 0 && self.now.is_none()
    }
}

/// One drag step since the map last took one: where the cursor was and is
/// (normalized to the client area), and by how many pixels it moved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DragStep {
    pub prev_norm: [f32; 2],
    pub cur_norm: [f32; 2],
    pub dx_px: i32,
    pub dy_px: i32,
}

static CURSOR_X: AtomicU32 = AtomicU32::new(0x3f00_0000);
static CURSOR_Y: AtomicU32 = AtomicU32::new(0x3f00_0000);
static HOVER_SEQ: AtomicU64 = AtomicU64::new(0);
static HOVER_TAKEN: AtomicU64 = AtomicU64::new(0);
static MAP_CURSOR_ACTIVE: AtomicBool = AtomicBool::new(false);
static ZOOM_WHEEL: AtomicI32 = AtomicI32::new(0);
static DRAG: Mutex<Option<DragStep>> = Mutex::new(None);
/// The row of tabs under the cursor as the menus last saw it: the low half
/// the steps from the selected tab to the one under the cursor (or
/// [`NO_TABS`], or [`TABS_UNKNOWN`] when no tab is known to be selected), the
/// high half the cursor's move it was seen at.
static TAB_UNDER: AtomicU64 = AtomicU64::new(NO_TABS as u32 as u64);
const NO_TABS: i32 = i32::MIN;
const TABS_UNKNOWN: i32 = i32::MIN + 1;
/// The menus look at the tabs every frame up to this frame of the title,
/// cursor moved or not: while tab steps are pressed, and a moment after.
static TAB_RECHECK_UNTIL: AtomicU64 = AtomicU64::new(0);
static DUMP_WANTED: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The cursor, normalized to the client area (0..1 each way).
pub fn cursor_norm() -> [f32; 2] {
    [f32::from_bits(CURSOR_X.load(Ordering::Relaxed)), f32::from_bits(CURSOR_Y.load(Ordering::Relaxed))]
}

/// The cursor's move now, and the cursor if it moved since a menu last took it.
pub fn take_hover() -> (u64, Option<[f32; 2]>) {
    let seq = HOVER_SEQ.load(Ordering::Acquire);
    (seq, (HOVER_TAKEN.swap(seq, Ordering::AcqRel) != seq).then(cursor_norm))
}

/// Whether the menus should look at the tabs again this frame.
pub fn tab_recheck_due() -> bool {
    title_frames() <= TAB_RECHECK_UNTIL.load(Ordering::Acquire)
}

/// Whether a click asked for the menu's widgets to be written.
pub fn take_dump_request() -> bool {
    DUMP_WANTED.swap(false, Ordering::AcqRel)
}

/// What the menus found under the cursor at its move `seq`: a row of tabs or not.
pub(crate) fn set_tab_row(row: Option<crate::menutabs::TabRow>, seq: u64) {
    let steps = row.map_or(NO_TABS, |row| row.steps().unwrap_or(TABS_UNKNOWN));
    TAB_UNDER.store(((seq as u32 as u64) << 32) | u64::from(steps as u32), Ordering::Release);
}

/// A click now: `None` off the tabs, `Some(None)` on tabs with none known
/// to be selected, else the steps to the tab under the cursor. Only what was
/// seen at the cursor's present place counts.
fn tab_under_cursor() -> Option<Option<i32>> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var("LARP_MENU_TAB_CLICK").map_or(true, |v| v.trim() != "0")) {
        return None;
    }
    let packed = TAB_UNDER.load(Ordering::Acquire);
    if (packed >> 32) as u32 != HOVER_SEQ.load(Ordering::Acquire) as u32 {
        return None;
    }
    match packed as u32 as i32 {
        NO_TABS => None,
        TABS_UNKNOWN => Some(None),
        steps => Some(Some(steps)),
    }
}

fn forget_tabs() {
    TAB_UNDER.store(NO_TABS as u32 as u64, Ordering::Release);
    TAB_RECHECK_UNTIL.store(0, Ordering::Release);
}

/// The map's cursor follows the mouse (it moved, clicked or scrolled on the map).
pub fn map_cursor_active() -> bool {
    MAP_CURSOR_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_map_cursor_active(on: bool) {
    MAP_CURSOR_ACTIVE.store(on, Ordering::Relaxed);
}

/// The wheel's delta on the map since it was last taken (positive: in).
pub fn take_zoom_wheel() -> i32 {
    ZOOM_WHEEL.swap(0, Ordering::AcqRel)
}

/// The drag since it was last taken.
pub fn take_drag() -> Option<DragStep> {
    lock(&DRAG).take()
}

fn clear_map_inputs() {
    ZOOM_WHEEL.store(0, Ordering::Relaxed);
    *lock(&DRAG) = None;
}

/// Discard any gesture interrupted by focus loss or the F10 overlay.
pub(super) fn cancel() {
    lock(&UI).sync(UiMode::None);
}

/// Real host gamepad input arrived: yield the map cursor back to the controller
/// immediately so a resting Windows cursor never blocks gamepad map navigation.
pub(crate) fn on_pad_activity() {
    let was_cursor = MAP_CURSOR_ACTIVE.swap(false, Ordering::Relaxed);
    let had_wheel = ZOOM_WHEEL.swap(0, Ordering::Relaxed) != 0;
    if !was_cursor && !had_wheel {
        return;
    }
    let mut ui = lock(&UI);
    let mode = ui.mode;
    *ui = Ui { mode, ..Default::default() };
    *lock(&DRAG) = None;
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    down: bool,
    origin: (i32, i32),
    last: (i32, i32),
    origin_norm: [f32; 2],
    last_norm: [f32; 2],
    dragged: bool,
}

impl Held {
    fn release(&mut self) -> bool {
        let was = std::mem::take(self);
        was.down && !was.dragged
    }

    fn press(&mut self, at: (i32, i32), norm: [f32; 2]) {
        *self = Held { down: true, origin: at, last: at, origin_norm: norm, last_norm: norm, dragged: false };
    }

    /// The pixels moved and the step's start, `None` short of a drag.
    fn moved(&mut self, at: (i32, i32), norm: [f32; 2]) -> Option<((i32, i32), [f32; 2])> {
        if !self.down {
            return None;
        }
        let from = if self.dragged {
            (self.last, self.last_norm)
        } else {
            let (dx, dy) = (at.0 - self.origin.0, at.1 - self.origin.1);
            if dx * dx + dy * dy < DRAG_THRESHOLD_SQ {
                return None;
            }
            self.dragged = true;
            (self.origin, self.origin_norm)
        };
        self.last = at;
        self.last_norm = norm;
        Some(((at.0 - from.0.0, at.1 - from.0.1), from.1))
    }
}

#[derive(Debug, Default)]
struct Ui {
    mode: UiMode,
    last_xy: Option<(i32, i32)>,
    lmb: Held,
    mmb: Held,
    rmb: bool,
    xb1: bool,
    xb2: bool,
    /// Clicks: the button, since when, at which frame of the title.
    pulses: Vec<(u32, Instant, u64)>,
    /// The wheel: up is positive.
    wheel: Steps,
    wheel_rest: i32,
    /// Left and right: right is positive.
    side: Steps,
    side_wheel_rest: i32,
    /// A drag across the row the left button went down on: the steps it
    /// has asked for so far. The selection stays on that row while it lasts.
    adjusting: Option<i32>,
    /// The left button went down on a row of tabs: no A while it is held.
    on_tabs: bool,
    /// LB and RB presses to a clicked tab: right (RB) is positive.
    tabs: Steps,
    tabs_busy: bool,
}

static UI: Mutex<Ui> = Mutex::new(Ui {
    mode: UiMode::None,
    last_xy: None,
    lmb: Held { down: false, origin: (0, 0), last: (0, 0), origin_norm: [0.5; 2], last_norm: [0.5; 2], dragged: false },
    mmb: Held { down: false, origin: (0, 0), last: (0, 0), origin_norm: [0.5; 2], last_norm: [0.5; 2], dragged: false },
    rmb: false,
    xb1: false,
    xb2: false,
    pulses: Vec::new(),
    wheel: Steps { waiting: 0, now: None, gap: None },
    wheel_rest: 0,
    side: Steps { waiting: 0, now: None, gap: None },
    side_wheel_rest: 0,
    adjusting: None,
    on_tabs: false,
    tabs: Steps { waiting: 0, now: None, gap: None },
    tabs_busy: false,
});

impl Ui {
    fn poll_buttons(&mut self, buttons_held: u32) {
        let held = |vk: u32| buttons_held & (1 << vk) != 0;
        // A map click is emitted on button-up. The physical poll can see
        // a release before the window receives that message (#218,
        // @hodenbaer in #1201). Use the message order for map gestures.
        if self.mode != UiMode::Map && !held(1) {
            self.lmb = Held::default();
            self.adjusting = None;
            self.on_tabs = false;
        }
        if !held(2) {
            self.rmb = false;
        }
        if !held(5) {
            self.xb1 = false;
        }
        if !held(6) {
            self.xb2 = false;
        }
    }

    fn map_move_buttons(&mut self, wparam: usize) {
        // If a release was lost outside the client area, the next move
        // must not drag the map or finish the old click.
        if wparam & MK_LBUTTON == 0 {
            self.lmb = Held::default();
        }
        if wparam & MK_MBUTTON == 0 {
            self.mmb = Held::default();
        }
    }

    fn note_move_xy(&mut self, x: i32, y: i32) -> bool {
        match self.last_xy {
            None => {
                self.last_xy = Some((x, y));
                false
            }
            Some((lx, ly)) => {
                let (dx, dy) = (x - lx, y - ly);
                if dx * dx + dy * dy >= MAP_CURSOR_ACTIVATE_SQ {
                    self.last_xy = Some((x, y));
                    true
                } else {
                    false
                }
            }
        }
    }

    fn pulse(&mut self, button: u32) {
        self.pulses.retain(|(b, ..)| *b != button);
        self.pulses.push((button, Instant::now(), title_frames()));
    }

    /// The cursor at `at` (`norm` in the window) with the left button held
    /// on a menu: once it has gone a step across more than it has gone up
    /// or down, the row it went down on steps left or right with it.
    /// Returns whether the drag is adjusting that row.
    fn drag_across(&mut self, at: (i32, i32), norm: [f32; 2]) -> bool {
        if !self.lmb.down || self.on_tabs {
            return false;
        }
        let wanted = ((norm[0] - self.lmb.origin_norm[0]) / MENU_DRAG_STEP) as i32;
        let sent = match self.adjusting {
            Some(sent) => sent,
            None => {
                let (dx, dy) = (at.0 - self.lmb.origin.0, at.1 - self.lmb.origin.1);
                if wanted == 0 || dx.abs() <= 2 * dy.abs() {
                    return false;
                }
                0
            }
        };
        self.side.add(wanted - sent);
        self.adjusting = Some(wanted);
        true
    }

    /// A left click on a menu: on a row of tabs, the steps to the tab under
    /// the cursor (while none are still being pressed); elsewhere A.
    fn menu_click(&mut self, tabs: Option<Option<i32>>) {
        let Some(steps) = tabs else {
            self.pulse(A);
            return;
        };
        self.on_tabs = true;
        match steps {
            Some(steps) if steps != 0 && self.tabs.idle() => {
                tracing::info!(steps, "menu mouse: a click on a tab; the shoulder buttons step to it");
                self.tabs.add(steps);
                self.tabs_busy = true;
                TAB_UNDER.store(NO_TABS as u32 as u64, Ordering::Release);
                TAB_RECHECK_UNTIL.store(u64::MAX, Ordering::Release);
            }
            Some(_) => {}
            None => tracing::debug!("menu mouse: a click on a row of tabs with none known to be selected"),
        }
    }

    /// Wheel notches from `delta`, with what is left of a notch kept in `rest`.
    fn notches(rest: &mut i32, delta: i32) -> i32 {
        *rest += delta;
        let notches = *rest / 120;
        *rest %= 120;
        notches
    }

    /// Follows the mode: a new mode starts clean (a button held across
    /// the change is never a click in it).
    fn sync(&mut self, mode: UiMode) {
        if self.mode != mode {
            *self = Ui { mode, ..Default::default() };
            clear_map_inputs();
            forget_tabs();
            if mode != UiMode::Map {
                set_map_cursor_active(false);
            }
        }
    }
}

fn client(hwnd: *mut std::ffi::c_void) -> Option<(i32, i32)> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a plain query on a window of this process.
    (unsafe { wm::GetClientRect(hwnd, &mut rect) } != 0 && rect.right > 0 && rect.bottom > 0)
        .then_some((rect.right, rect.bottom))
}

/// `LARP_MENU_DUMP` is set: menu clicks write the menu's widgets (`mouselook`).
fn menu_dump_wanted() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MENU_DUMP").is_some_and(|v| !v.is_empty()))
}

fn norm_at(x: i32, y: i32, size: (i32, i32)) -> [f32; 2] {
    [(x as f32 / size.0 as f32).clamp(0.0, 1.0), (y as f32 / size.1 as f32).clamp(0.0, 1.0)]
}

/// The messages the menus do not take while the title is held for its
/// pipelines (`larp_gpu::pipeline::holding_input`): a press or a wheel turn
/// then would queue a pulse, or leave a button held, that presses the title's
/// buttons once the hold ends. A button pressed then is not held after it;
/// its release is still taken.
fn ignored_while_held(message: u32) -> bool {
    matches!(
        message,
        wm::WM_LBUTTONDOWN
            | wm::WM_RBUTTONDOWN
            | wm::WM_MBUTTONDOWN
            | wm::WM_XBUTTONDOWN
            | wm::WM_MOUSEWHEEL
            | wm::WM_MOUSEHWHEEL
    )
}

/// A window message while the mouse is the menus' (`mode` not `None`):
/// the cursor's position, clicks, drags and the wheel. Returns whether it
/// was taken (the bindings do not see it).
pub(super) fn window_message(mode: UiMode, hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> bool {
    let mut ui = lock(&UI);
    ui.sync(mode);
    if mode == UiMode::None {
        return false;
    }
    if larp_gpu::pipeline::holding_input() && ignored_while_held(message) {
        return true;
    }
    let at = ((lparam & 0xffff) as u16 as i16 as i32, ((lparam >> 16) & 0xffff) as u16 as i16 as i32);
    let size = client(hwnd);
    let norm = size.map_or_else(cursor_norm, |s| norm_at(at.0, at.1, s));
    let place = |norm: [f32; 2]| {
        let moved = cursor_norm() != norm;
        CURSOR_X.store(norm[0].to_bits(), Ordering::Relaxed);
        CURSOR_Y.store(norm[1].to_bits(), Ordering::Relaxed);
        if moved {
            HOVER_SEQ.fetch_add(1, Ordering::AcqRel);
        }
    };
    let map = mode == UiMode::Map;
    match message {
        wm::WM_MOUSEMOVE => {
            if map {
                ui.map_move_buttons(wparam);
                let already_active = map_cursor_active();
                let moved_enough = ui.note_move_xy(at.0, at.1);
                if !already_active && !moved_enough && !ui.lmb.down && !ui.mmb.down {
                    return false;
                }
                if size.is_some() {
                    place(norm);
                }
                set_map_cursor_active(true);
                let step = ui.lmb.moved(at, norm).or_else(|| ui.mmb.moved(at, norm));
                if let Some(((dx, dy), prev)) = step {
                    let mut drag = lock(&DRAG);
                    match drag.as_mut() {
                        Some(s) => {
                            s.cur_norm = norm;
                            s.dx_px = s.dx_px.saturating_add(dx);
                            s.dy_px = s.dy_px.saturating_add(dy);
                        }
                        None => *drag = Some(DragStep { prev_norm: prev, cur_norm: norm, dx_px: dx, dy_px: dy }),
                    }
                }
            } else if size.is_some() && !ui.drag_across(at, norm) {
                place(norm);
            }
        }
        wm::WM_LBUTTONDOWN => {
            place(norm);
            ui.lmb.press(at, norm);
            ui.on_tabs = false;
            if map {
                ui.last_xy = Some(at);
                set_map_cursor_active(true);
            } else {
                if menu_dump_wanted() {
                    DUMP_WANTED.store(true, Ordering::Release);
                }
                ui.menu_click(tab_under_cursor());
            }
        }
        wm::WM_LBUTTONUP => {
            if ui.lmb.release() && map {
                ui.pulse(A);
            }
            ui.adjusting = None;
            ui.on_tabs = false;
        }
        wm::WM_MBUTTONDOWN if map => {
            place(norm);
            ui.last_xy = Some(at);
            set_map_cursor_active(true);
            ui.mmb.press(at, norm);
        }
        wm::WM_MBUTTONUP if map => {
            if ui.mmb.release() {
                ui.pulse(X);
            }
        }
        wm::WM_MBUTTONDOWN | wm::WM_MBUTTONUP => {}
        wm::WM_RBUTTONDOWN => {
            if map {
                set_map_cursor_active(true);
            }
            ui.rmb = true;
            ui.pulse(B);
        }
        wm::WM_RBUTTONUP => ui.rmb = false,
        wm::WM_XBUTTONDOWN | wm::WM_XBUTTONUP => {
            let down = message == wm::WM_XBUTTONDOWN;
            let (held, button) =
                if (wparam >> 16) & 0xffff == 2 { (&mut ui.xb2, RIGHT_SHOULDER) } else { (&mut ui.xb1, LEFT_SHOULDER) };
            *held = down;
            if down {
                ui.pulse(button);
            }
        }
        wm::WM_MOUSEWHEEL => {
            let delta = i32::from((wparam >> 16) as u16 as i16);
            if map && crate::mouselook::map_zoom_hooked() {
                set_map_cursor_active(true);
                ZOOM_WHEEL.fetch_add(delta, Ordering::Relaxed);
            } else if !map && wparam & MK_SHIFT != 0 {
                // Up raises a slider, as on volume controls.
                let notches = Ui::notches(&mut ui.side_wheel_rest, delta);
                ui.side.turn(notches);
            } else {
                let notches = Ui::notches(&mut ui.wheel_rest, delta);
                ui.wheel.turn(notches);
            }
        }
        wm::WM_MOUSEHWHEEL if !map => {
            let delta = i32::from((wparam >> 16) as u16 as i16);
            let notches = Ui::notches(&mut ui.side_wheel_rest, delta);
            ui.side.turn(notches);
        }
        _ => return false,
    }
    true
}

/// The pad the mouse makes on the menus now; `buttons` the mouse buttons
/// held now (bits by virtual key, as `GetAsyncKeyState` has them), so a
/// release the window missed lets go.
pub(super) fn pad(mode: UiMode, buttons_held: u32) -> PadState {
    let mut ui = lock(&UI);
    ui.sync(mode);
    if mode == UiMode::None {
        return PadState::default();
    }
    ui.poll_buttons(buttons_held);
    let now = Instant::now();
    ui.pulses.retain(|&(_, since, frame)| !lasted(now, since, frame, PULSE));
    let mut buttons = ui.pulses.iter().fold(0, |v, (b, ..)| v | b);
    if mode == UiMode::Menu && ui.lmb.down && ui.adjusting.is_none() && !ui.on_tabs {
        buttons |= A;
    }
    if ui.rmb {
        buttons |= B;
    }
    if ui.xb1 {
        buttons |= LEFT_SHOULDER;
    }
    if ui.xb2 {
        buttons |= RIGHT_SHOULDER;
    }
    // The wheel and drags across a row: one press per step, a gap between.
    if mode == UiMode::Menu
        && let Some(right) = ui.side.poll(now)
    {
        buttons |= if right { RIGHT } else { LEFT };
    }
    if mode == UiMode::Menu {
        if let Some(right) = ui.tabs.poll_tab(now) {
            buttons |= if right { RIGHT_SHOULDER } else { LEFT_SHOULDER };
        } else if ui.tabs_busy && ui.tabs.idle() {
            ui.tabs_busy = false;
            TAB_RECHECK_UNTIL.store(title_frames() + TAB_SETTLE_FRAMES, Ordering::Release);
        }
    }
    let mut pad = PadState { buttons, ..Default::default() };
    if let Some(up) = ui.wheel.poll(now) {
        match mode {
            UiMode::Menu => pad.buttons |= if up { UP } else { DOWN },
            // The map without the zoom hook: the triggers zoom.
            _ => {
                if up {
                    pad.right_trigger = 1.0;
                } else {
                    pad.left_trigger = 1.0;
                }
            }
        }
    }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poll_before_the_map_receives_button_up_must_not_lose_the_click() {
        let mut ui = Ui { mode: UiMode::Map, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.mmb.press((100, 100), [0.5; 2]);
        // The poll sees the physical release before Windows dispatches either up message.
        ui.poll_buttons(0);
        assert!(ui.lmb.release());
        assert!(ui.mmb.release());
        assert!(!ui.lmb.release());
        assert!(!ui.mmb.release());
    }

    #[test]
    fn queued_drag_and_missed_release_do_not_set_waypoints() {
        let mut ui = Ui { mode: UiMode::Map, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.poll_buttons(0);
        ui.map_move_buttons(MK_LBUTTON);
        assert!(ui.lmb.moved((120, 120), [0.6; 2]).is_some());
        assert!(!ui.lmb.release());

        ui.lmb.press((100, 100), [0.5; 2]);
        ui.mmb.press((100, 100), [0.5; 2]);
        ui.map_move_buttons(0);
        assert!(ui.lmb.moved((120, 120), [0.6; 2]).is_none());
        assert!(ui.mmb.moved((120, 120), [0.6; 2]).is_none());
        assert!(!ui.lmb.release());
        assert!(!ui.mmb.release());
    }

    #[test]
    fn menu_hold_still_ends_even_when_button_up_is_lost() {
        let mut ui = Ui { mode: UiMode::Menu, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.poll_buttons(0);
        assert!(!ui.lmb.down);
    }

    #[test]
    fn presses_and_the_wheel_wait_out_the_pipeline_hold_but_releases_do_not() {
        for down in [
            wm::WM_LBUTTONDOWN,
            wm::WM_RBUTTONDOWN,
            wm::WM_MBUTTONDOWN,
            wm::WM_XBUTTONDOWN,
            wm::WM_MOUSEWHEEL,
            wm::WM_MOUSEHWHEEL,
        ] {
            assert!(ignored_while_held(down));
        }
        for other in [wm::WM_LBUTTONUP, wm::WM_RBUTTONUP, wm::WM_MBUTTONUP, wm::WM_XBUTTONUP, wm::WM_MOUSEMOVE] {
            assert!(!ignored_while_held(other));
        }
    }

    #[test]
    fn dragging_across_a_row_steps_it_and_keeps_the_selection_on_it() {
        let mut ui = Ui { mode: UiMode::Menu, ..Default::default() };
        // Half a step past `steps` steps from where the button went down.
        let x = |steps: f32| 0.5 + (steps + steps.signum() / 2.0) * MENU_DRAG_STEP;
        ui.lmb.press((960, 540), [0.5, 0.5]);
        // Down the list is not across it.
        assert!(!ui.drag_across((970, 600), [x(0.0), 0.55]));
        assert!(!ui.drag_across((990, 600), [x(1.0), 0.55]));
        assert_eq!(ui.side.waiting, 0);
        ui.lmb.press((960, 540), [0.5, 0.5]);
        assert!(ui.drag_across((1060, 545), [x(3.0), 0.5]));
        assert_eq!(ui.side.waiting, 3);
        // Then it follows the cursor both ways, even straying up or down.
        assert!(ui.drag_across((1000, 700), [x(1.0), 0.65]));
        assert_eq!(ui.side.waiting, 1);
        assert!(ui.drag_across((900, 540), [x(-3.0), 0.5]));
        assert_eq!(ui.side.waiting, -3);
        ui.poll_buttons(0);
        assert_eq!(ui.adjusting, None);
        assert!(!ui.drag_across((1060, 545), [x(3.0), 0.5]));
    }

    #[test]
    fn a_step_is_pressed_then_let_go_before_the_next() {
        let start = Instant::now();
        let mut steps = Steps::default();
        steps.turn(2);
        steps.turn(1);
        assert_eq!(steps.waiting, 3);
        steps.turn(-1);
        assert_eq!(steps.waiting, -1);
        steps.turn(2);
        assert_eq!(steps.poll(start), Some(true));
        assert_eq!(steps.poll(start + LEAST / 2), Some(true));
        // With no frames presented, the full lengths.
        assert_eq!(steps.poll(start + WHEEL_PULSE), None);
        assert_eq!(steps.poll(start + WHEEL_PULSE + WHEEL_GAP / 2), None);
        assert_eq!(steps.poll(start + WHEEL_PULSE + WHEEL_GAP), Some(true));
        assert_eq!(steps.poll(start + 2 * WHEEL_PULSE + WHEEL_GAP), None);
        assert_eq!(steps.waiting, 0);
        let mut drag = Steps::default();
        drag.add(40);
        drag.add(40);
        assert_eq!(drag.waiting, MENU_DRAG_MOST);
    }

    #[test]
    fn a_click_on_a_tab_steps_the_shoulders_and_presses_no_a() {
        use crate::menutabs::TabRow;
        // Off the tabs: A, as before.
        let mut ui = Ui { mode: UiMode::Menu, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.menu_click(None);
        assert!(!ui.on_tabs);
        assert_eq!(ui.pulses.len(), 1);
        // Two tabs right of the selected one: RB twice, no A while held, no drag.
        let mut ui = Ui { mode: UiMode::Menu, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.menu_click(Some(Some(2)));
        assert!(ui.on_tabs && ui.tabs_busy);
        assert!(ui.pulses.is_empty());
        assert_eq!(ui.tabs.waiting, 2);
        assert!(!ui.drag_across((300, 102), [0.6, 0.5]));
        // Another click before those are pressed waits its turn: nothing added.
        ui.menu_click(Some(Some(-1)));
        assert_eq!(ui.tabs.waiting, 2);
        let start = Instant::now();
        assert_eq!(ui.tabs.poll_tab(start), Some(true));
        assert_eq!(ui.tabs.poll_tab(start + TAB_PULSE), None);
        assert_eq!(ui.tabs.poll_tab(start + TAB_PULSE + TAB_GAP), Some(true));
        assert_eq!(ui.tabs.poll_tab(start + 2 * TAB_PULSE + TAB_GAP), None);
        assert!(ui.tabs.idle());
        // On the selected tab, or on tabs with none known selected: nothing at all.
        for steps in [Some(0), None] {
            let mut ui = Ui { mode: UiMode::Menu, ..Default::default() };
            ui.menu_click(Some(steps));
            assert!(ui.on_tabs && ui.pulses.is_empty() && ui.tabs.idle());
        }

        // What the menus saw counts only at the cursor's present place.
        let seq = HOVER_SEQ.load(Ordering::Acquire);
        set_tab_row(Some(TabRow { count: 4, clicked: 3, selected: Some(1) }), seq);
        assert_eq!(tab_under_cursor(), Some(Some(2)));
        set_tab_row(Some(TabRow { count: 4, clicked: 3, selected: None }), seq);
        assert_eq!(tab_under_cursor(), Some(None));
        set_tab_row(None, seq);
        assert_eq!(tab_under_cursor(), None);
        set_tab_row(Some(TabRow { count: 4, clicked: 0, selected: Some(1) }), seq.wrapping_sub(1));
        assert_eq!(tab_under_cursor(), None);
        forget_tabs();
    }

    #[test]
    fn stationary_mouse_does_not_steal_map_cursor_and_pad_yields_it_back() {
        let mut ui = Ui::default();
        assert!(!ui.note_move_xy(500, 300));
        assert!(!ui.note_move_xy(500, 300));
        assert!(!ui.note_move_xy(501, 300));
        assert!(ui.note_move_xy(503, 300));

        set_map_cursor_active(true);
        ZOOM_WHEEL.store(120, Ordering::Relaxed);
        on_pad_activity();
        assert!(!map_cursor_active());
        assert_eq!(ZOOM_WHEEL.load(Ordering::Relaxed), 0);
    }
}
