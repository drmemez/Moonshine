//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

pub mod mip_limits;

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);
/// Final spin-wait margin before a frame-wait deadline (`1.5 ms`), absorbing
/// Windows `sleep()` timer overshoot (~0.5–1.5 ms) for smooth 30/40/60 FPS cap
/// frame pacing.
const SPIN_MARGIN: Duration = Duration::from_micros(1500);

/// The least spin tail when it is sized from how late sleeps wake.
const SPIN_LEAST: Duration = Duration::from_micros(300);
/// Added to the worst recent lateness.
const SPIN_SLACK_US: u32 = 200;
/// Worst recent wake-up lateness of the limiter's sleeps, in microseconds.
/// Each sleep takes 1/64 off it before comparing, so a spike fades in about
/// a second at 60 FPS.
static LATE_US: AtomicU32 = AtomicU32::new(SPIN_MARGIN.as_micros() as u32);

/// `LARP_LIMITER_SPIN=adaptive`: size the spin tail from the lateness of
/// recent sleeps (plus 0.2 ms, at least 0.3 ms, never above `SPIN_MARGIN`)
/// instead of always spinning `SPIN_MARGIN`. Spin only covers lateness a
/// sleep has shown, so far less CPU is burnt where the timer is accurate.
fn adaptive_spin() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_LIMITER_SPIN").is_ok_and(|v| v.trim().eq_ignore_ascii_case("adaptive"));
        if on {
            tracing::info!("frame limiter: spin tail sized from measured sleep lateness (LARP_LIMITER_SPIN=adaptive)");
        }
        on
    })
}

fn spin_margin() -> Duration {
    if !adaptive_spin() {
        return SPIN_MARGIN;
    }
    margin_for_lateness(LATE_US.load(Ordering::Relaxed))
}

fn margin_for_lateness(late_us: u32) -> Duration {
    Duration::from_micros(u64::from(late_us.saturating_add(SPIN_SLACK_US))).clamp(SPIN_LEAST, SPIN_MARGIN)
}

fn note_lateness(late: Duration) {
    let late = u32::try_from(late.as_micros()).unwrap_or(u32::MAX);
    let _ = LATE_US.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |worst| Some(decayed_worst(worst, late)));
}

fn decayed_worst(worst: u32, late: u32) -> u32 {
    late.max(worst - worst / 64)
}

/// Splits a wait duration into `(coarse_sleep, spin_tail)`: sleeps up to
/// `margin` before the deadline and spins the remaining tail.
fn sleep_spin_split(wait: Duration, margin: Duration) -> (Duration, Duration) {
    if wait.is_zero() {
        return (Duration::ZERO, Duration::ZERO);
    }
    if wait > margin {
        (wait - margin, margin)
    } else {
        (Duration::ZERO, wait)
    }
}

/// Hybrid sleep + spin tail up to `deadline`; returns how long it blocked and
/// how late it ended, coarse overshoot included.
fn wait_until(deadline: Instant, mut now: impl FnMut() -> Instant, sleep: impl FnOnce(Duration)) -> (Duration, Duration) {
    let began = now();
    let (coarse, _) = sleep_spin_split(deadline.saturating_duration_since(began), spin_margin());
    if !coarse.is_zero() {
        sleep(coarse);
        if adaptive_spin() {
            note_lateness(now().saturating_duration_since(began + coarse));
        }
    }
    let mut end = began;
    if end < deadline {
        end = now();
        while end < deadline {
            std::hint::spin_loop();
            end = now();
        }
    }
    (end.saturating_duration_since(began), end.saturating_duration_since(deadline))
}

/// The title's own lowest rate (its default cap is 30): every wait it times
/// is sized for at least this long a frame.
const QUIET_LEAST_FPS: u32 = 30;
const QUIET_MOST_FPS: u32 = 240;

/// Caps for while frames matter less. Each only ever lowers the rate.
struct QuietCaps {
    /// Pause menus and the front end (the title's pause flags, as
    /// [`in_play`] reads them): `LARP_MENU_FPS`, default 60.
    menu: Option<Duration>,
    /// Another window has the focus, or the game is minimized:
    /// `LARP_BACKGROUND_FPS`, default 30.
    background: Option<Duration>,
}

/// A quiet cap's rate from its variable: 0 turns it off; others are held to
/// 30..=240.
fn quiet_fps(value: Option<&str>, default: u32) -> Option<u32> {
    let fps = value.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(default);
    (fps != 0).then(|| fps.clamp(QUIET_LEAST_FPS, QUIET_MOST_FPS))
}

fn quiet_caps() -> &'static QuietCaps {
    static CAPS: OnceLock<QuietCaps> = OnceLock::new();
    CAPS.get_or_init(|| {
        let read = |name: &str, default| quiet_fps(std::env::var(name).ok().as_deref(), default);
        let (menu, background) = (read("LARP_MENU_FPS", 60), read("LARP_BACKGROUND_FPS", 30));
        tracing::info!(?menu, ?background, "frame rate: caps in menus and pause, and while in the background");
        QuietCaps { menu: menu.map(interval_for), background: background.map(interval_for) }
    })
}

/// Whether a window of this process has the focus.
pub(crate) fn foreground() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: plain queries; the id is written to a local.
    unsafe {
        let window = GetForegroundWindow();
        if window.0.is_null() {
            return false;
        }
        GetWindowThreadProcessId(window, Some(&mut process));
    }
    process == std::process::id()
}

/// The window the game presents to, once its swap chain is made.
static GAME_WINDOW: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn note_game_window(window: windows::Win32::Foundation::HWND) {
    GAME_WINDOW.store(window.0 as isize, Ordering::Relaxed);
}

/// Whether the game is out of sight: minimized, or another program has the
/// focus on the display the game is on. A game left in view on another
/// display, while its player types or watches something there, is not.
pub(crate) fn out_of_sight() -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic};
    if foreground() {
        return false;
    }
    let game = GAME_WINDOW.load(Ordering::Relaxed);
    if game == 0 {
        return true;
    }
    let game = HWND(game as *mut std::ffi::c_void);
    // SAFETY: plain queries; a window that is gone reads as no display.
    unsafe {
        if IsIconic(game).as_bool() {
            return true;
        }
        let other = GetForegroundWindow();
        let shown_on = MonitorFromWindow(game, MONITOR_DEFAULTTONULL);
        other.0.is_null() || shown_on.is_invalid() || MonitorFromWindow(other, MONITOR_DEFAULTTONULL) == shown_on
    }
}

/// F10's quiet caps over the launcher's: [`FOLLOW`] until F10 sets one,
/// 0 for off.
static MENU_ASKED: AtomicU32 = AtomicU32::new(FOLLOW);
static BACKGROUND_ASKED: AtomicU32 = AtomicU32::new(FOLLOW);
const FOLLOW: u32 = u32::MAX;

/// F10's cap in menus and pause: `None` follows `LARP_MENU_FPS`, 0 is off.
pub fn ask_menu_fps(fps: Option<u32>) {
    MENU_ASKED.store(fps.unwrap_or(FOLLOW), Ordering::Relaxed);
}

/// F10's cap in the background: `None` follows `LARP_BACKGROUND_FPS`, 0 is off.
pub fn ask_background_fps(fps: Option<u32>) {
    BACKGROUND_ASKED.store(fps.unwrap_or(FOLLOW), Ordering::Relaxed);
}

fn asked(cap: &AtomicU32, launcher: Option<Duration>) -> Option<Duration> {
    match cap.load(Ordering::Relaxed) {
        FOLLOW => launcher,
        0 => None,
        fps => Some(interval_for(fps.clamp(QUIET_LEAST_FPS, QUIET_MOST_FPS))),
    }
}

fn cap_text(interval: Option<Duration>) -> String {
    match interval {
        Some(d) => format!("{:.0} FPS", 1.0 / d.as_secs_f64()),
        None => "off".into(),
    }
}

/// F10's line for the menu cap: what Default means in this run.
pub fn menu_fps_status() -> String {
    format!("Default is Moonshine's: {}.", cap_text(quiet_caps().menu))
}

/// F10's line for the background cap.
pub fn background_fps_status() -> String {
    format!("Default is Moonshine's: {}.", cap_text(quiet_caps().background))
}

/// The longest frame the quiet caps ask for now, if any applies.
fn quiet_floor() -> Option<Duration> {
    let caps = quiet_caps();
    let menu = asked(&MENU_ASKED, caps.menu).filter(|_| in_play() == Some(false));
    let background = asked(&BACKGROUND_ASKED, caps.background).filter(|_| out_of_sight());
    menu.max(background)
}

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

// Change the cap and restart the clock under the same lock. A concurrent
// SetFrameIntervalX must not restore an interval chosen before an F10 edit.
#[derive(Default)]
struct FrameClock {
    timer: Option<Clock>,
    configured_fps: Option<u32>,
    live: Option<(Duration, u64)>,
    mip_sample: Option<mip_limits::Sample>,
    high: HighRate,
    /// The interval asked for last, before a quiet cap lengthens it.
    wanted: Option<Duration>,
    /// The quiet cap's interval while one applies.
    floor: Option<Duration>,
}

static CLOCK: Mutex<FrameClock> = Mutex::new(FrameClock {
    timer: None,
    configured_fps: None,
    live: None,
    mip_sample: None,
    high: HighRate::NEW,
    wanted: None,
    floor: None,
});
static FRAME: AtomicU64 = AtomicU64::new(0);

/// The most the console offers. Above it the layer paces the cap itself
/// when the title asks the device for the console's 60 Hz.
const CONSOLE_MOST_FPS: u32 = 60;
/// Game time over wall time above which a second counts as running ahead.
/// Slow motion and hitches only ever lower it.
const AHEAD_RATIO: f64 = 1.1;
/// Seconds in a row running ahead before a cap above 60 is held at 60.
const AHEAD_SECONDS: u8 = 3;
const HIGH_RATE_WINDOW: Duration = Duration::from_secs(1);

/// The title's clock now, in milliseconds: its engine time, and the step
/// its timer last took (0 where the build's address is not known).
#[derive(Debug, Clone, Copy)]
pub struct EngineTime {
    pub ms: u32,
    pub step_ms: u32,
}

/// `None` while paused or in the front end. Set by `larp_hle::gameclock`
/// for the builds it knows.
static ENGINE_CLOCK: std::sync::OnceLock<fn() -> Option<EngineTime>> = std::sync::OnceLock::new();

/// Lets caps above 60 run: without an engine clock to check them against
/// they are held at 60.
pub fn set_engine_clock(read: fn() -> Option<EngineTime>) {
    let _ = ENGINE_CLOCK.set(read);
}

/// Whether the title's game clock runs (not paused, not in the front
/// end); `None` without an engine clock for this build.
pub fn in_play() -> Option<bool> {
    ENGINE_CLOCK.get().map(|read| read().is_some())
}

/// `LARP_HIGH_RATE_GUARD=0`: never hold a cap above 60 back, only report
/// what the check sees (for telling a wrong hold from a real one).
fn guard_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(std::env::var("LARP_HIGH_RATE_GUARD").as_deref(), Ok("0" | "off"));
        if !on {
            tracing::warn!("frame rate: LARP_HIGH_RATE_GUARD=0, caps above 60 run even if the game clock runs ahead");
        }
        on
    })
}

/// The check of a cap above 60 against the title's clock: if the title
/// kept a 60 Hz least step, each faster frame would move the game a whole
/// sixtieth and it would run fast.
#[derive(Default)]
struct HighRate {
    /// When the current window began, the engine time then, and the
    /// frames begun in it and the timer steps they took.
    window: Option<(Instant, u32)>,
    frames: u32,
    steps_ms: u64,
    ahead: u8,
    kept_time: u8,
    held: bool,
}

impl HighRate {
    const NEW: Self = Self { window: None, frames: 0, steps_ms: 0, ahead: 0, kept_time: 0, held: false };
}

fn interval_for(fps: u32) -> Duration {
    Duration::from_micros((1_000_000u64 + u64::from(fps) / 2) / u64::from(fps))
}

/// The cap the frame clock paces for a configured `fps`: above 60 only
/// with an engine clock to check it against and while it is not held.
pub fn effective_cap(fps: u32) -> u32 {
    if fps <= CONSOLE_MOST_FPS {
        return fps;
    }
    let clock = clock();
    if ENGINE_CLOCK.get().is_none() || (clock.configured_fps == Some(fps) && clock.high.held) {
        CONSOLE_MOST_FPS
    } else {
        fps
    }
}

/// Remember the effective setting at boot without starting the title's clock.
pub fn configure_fps(fps: Option<u32>) {
    let mut clock = clock();
    clock.configured_fps = fps;
    clock.high = HighRate::NEW;
}

/// Apply a live F10 cap immediately, including the title's commit window.
pub fn apply_live_fps(fps: Option<u32>) {
    clock().apply(fps, None, current());
}

/// Returning to the title's own value still needs the brief commit
/// protection, but must not leave a configured cap behind.
pub fn restore_title_fps(fps: Option<u32>) {
    clock().apply(None, fps, current());
}

impl FrameClock {
    fn apply(&mut self, configured: Option<u32>, title: Option<u32>, frame: u64) {
        if configured != self.configured_fps {
            self.high = HighRate::NEW;
        }
        self.configured_fps = configured;
        let Some(fps) = configured.or(title).filter(|&f| f > 0) else {
            self.live = None;
            return;
        };
        let fps = if fps > CONSOLE_MOST_FPS && self.high_rate().is_none() { CONSOLE_MOST_FPS } else { fps };
        let interval = interval_for(fps);
        // The title reads the previous value just before committing the
        // changed settings block. Absorb stale requests for four frames (#219).
        self.live = Some((interval, frame.saturating_add(4)));
        self.restart(interval);
        tracing::info!(fps, ?interval, "frame interval: applied live frame_rate setting");
    }

    fn restart(&mut self, interval: Duration) {
        self.wanted = Some(interval);
        let interval = self.floor.map_or(interval, |floor| interval.max(floor));
        // A new interval starts from now, after the last tick handed out.
        let first = LAST.iter().map(|t| t.load(Ordering::Relaxed)).max().unwrap_or(0);
        self.timer = Some(Clock { start: Instant::now(), interval, first });
    }

    /// Once a frame: start or end a quiet cap. Returns whether it changed.
    fn set_floor(&mut self, floor: Option<Duration>) -> bool {
        if floor == self.floor {
            return false;
        }
        self.floor = floor;
        let wanted = self.wanted.or_else(|| self.timer.as_ref().map(|c| c.interval)).unwrap_or(SIXTIETH);
        self.restart(wanted);
        true
    }

    fn effective_interval_us(&self, asked_us: u32, frame: u64) -> Duration {
        if let Some((interval, until)) = self.live && frame <= until {
            return interval;
        }
        // Under a cap above 60 the title can still ask for the console's 60 Hz.
        if matches!(asked_us, 16_666..=16_667)
            && let Some(fps) = self.high_rate()
        {
            return interval_for(fps);
        }
        // Adapted from @Anon0ne's #1073. Series S can request 60 Hz for a
        // configured 40 FPS at boot and on later display commits (#1023).
        match asked_us {
            16_667 if self.configured_fps == Some(40) => Duration::from_micros(25_000),
            0 => SIXTIETH,
            // Never faster than the console once a high cap is held back.
            us if self.high.held && us < 16_666 => SIXTIETH,
            us => Duration::from_micros(u64::from(us)),
        }
    }

    /// The configured cap when it is above 60 and may run there: there is
    /// an engine clock to check it with and the check has not held it.
    fn high_rate(&self) -> Option<u32> {
        self.configured_fps
            .filter(|&fps| fps > CONSOLE_MOST_FPS && !self.high.held && ENGINE_CLOCK.get().is_some())
    }

    /// Once a frame while a cap above 60 runs: a second at a time, how far
    /// the engine clock moved against the wall clock. Seconds the clock
    /// stood (loading) or jumped (a skip in time) are left out.
    fn check_high_rate(&mut self, now: Instant) {
        let Some(fps) = self.high_rate() else {
            self.high.window = None;
            self.high.ahead = 0;
            return;
        };
        let Some(time) = ENGINE_CLOCK.get().and_then(|read| read()) else {
            self.high.window = None;
            self.high.ahead = 0;
            return;
        };
        let Some((since, since_ms)) = self.high.window else {
            self.high.window = Some((now, time.ms));
            self.high.frames = 0;
            self.high.steps_ms = 0;
            return;
        };
        self.high.frames += 1;
        self.high.steps_ms += u64::from(time.step_ms);
        let wall = now.saturating_duration_since(since);
        if wall < HIGH_RATE_WINDOW {
            return;
        }
        let (frames, steps_ms) = (self.high.frames.max(1), self.high.steps_ms);
        self.high.window = Some((now, time.ms));
        self.high.frames = 0;
        self.high.steps_ms = 0;
        let wall_ms = wall.as_secs_f64() * 1000.0;
        let game_ms = time.ms.wrapping_sub(since_ms);
        let ratio = f64::from(game_ms) / wall_ms;
        if game_ms == 0 || ratio > 4.0 {
            self.high.ahead = 0;
            return;
        }
        let frame_ms = wall_ms / f64::from(frames);
        let step_ms = steps_ms as f64 / f64::from(frames);
        if ratio <= AHEAD_RATIO {
            self.high.ahead = 0;
            if self.high.kept_time < 5 {
                self.high.kept_time += 1;
                if self.high.kept_time == 5 {
                    tracing::info!(
                        fps,
                        ratio = format_args!("{ratio:.3}"),
                        frame_ms = format_args!("{frame_ms:.2}"),
                        title_step_ms = format_args!("{step_ms:.2}"),
                        "frame rate: the engine clock keeps time above 60"
                    );
                }
            }
            return;
        }
        self.high.ahead = self.high.ahead.saturating_add(1);
        tracing::info!(
            fps,
            ratio = format_args!("{ratio:.3}"),
            frame_ms = format_args!("{frame_ms:.2}"),
            title_step_ms = format_args!("{step_ms:.2}"),
            seconds = self.high.ahead,
            "frame rate: the engine clock ran ahead of the wall clock"
        );
        if self.high.ahead >= AHEAD_SECONDS && guard_on() {
            self.high.held = true;
            self.high.window = None;
            self.live = None;
            self.restart(SIXTIETH);
            crate::overlay::advisor::note_frame_cap(Some(CONSOLE_MOST_FPS));
            tracing::warn!(
                fps,
                ratio = format_args!("{ratio:.3}"),
                "frame rate: the game ran fast at this cap (its clock keeps a 60 Hz step here), held at 60 until the cap changes"
            );
        }
    }
}

fn clock() -> std::sync::MutexGuard<'static, FrameClock> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = {
        let mut clock = clock();
        let interval = clock.effective_interval_us(length, current());
        clock.restart(interval);
        interval
    };
    tracing::info!(?interval, asked_us = length, "frame interval: asked by the title");
    S_OK
}

#[cfg(feature = "replay")]
fn unpaced() -> bool {
    static ACTIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ACTIVE.get_or_init(|| {
        let active = std::env::var("LARP_REPLAY_UNPACED").as_deref() == Ok("1");
        if active {
            tracing::warn!("CPU diagnostic: bypassing blocking frame-event waits, title simulation unchanged");
        }
        active
    })
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

#[derive(Debug)]
struct Plan {
    tick: u64,
    poll: bool,
    hr: HRESULT,
    target: Duration,
    planned: Duration,
}

fn plan(elapsed: Duration, interval: Duration, first: u64, last: u64, limit: Duration, replay: bool) -> Option<Plan> {
    let period = interval.as_nanos().max(1);
    let poll = limit < interval;
    let after = last.checked_add(1)?;
    let next = first.checked_add(u64::try_from(elapsed.as_nanos() / period).ok()?)?.checked_add(1)?.max(after);
    let at = u128::from(next - first).checked_mul(period)?;
    let remaining = at.saturating_sub(elapsed.as_nanos());
    let (tick, hr, planned) = if limit.as_nanos() >= remaining && next > after {
        (next - 1, S_OK, Duration::ZERO)
    } else if replay && !poll {
        (next, S_OK, Duration::ZERO)
    } else if remaining > limit.as_nanos() {
        (next, TIMEOUT, limit)
    } else {
        (next, S_OK, Duration::from_nanos(u64::try_from(remaining).ok()?))
    };
    Some(Plan { tick, poll, hr, target: elapsed.checked_add(planned)?, planned })
}

fn issues_token(kind: u32, hr: HRESULT, flags: u32) -> bool {
    kind == ORIGIN && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0)
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let (start, elapsed, interval, first, previous) = {
        let mut clock = clock();
        let now = Instant::now();
        let c = clock.timer.get_or_insert(Clock { start: now, interval: SIXTIETH, first: 0 });
        (c.start, now.saturating_duration_since(c.start), c.interval, c.first, last(kind).load(Ordering::Relaxed))
    };
    let limit = Duration::from_millis(u64::from(timeout_ms));
    #[cfg(feature = "replay")]
    let replay = unpaced();
    #[cfg(not(feature = "replay"))]
    let replay = false;
    let Plan { tick, poll, mut hr, target, planned } = plan(elapsed, interval, first, previous, limit, replay)
        .unwrap_or(Plan { tick: previous, poll: limit < interval, hr: TIMEOUT, target: elapsed, planned: Duration::ZERO });
    let _timed = crate::framewaits::call(if poll {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    let (blocked, _late) = if planned.is_zero() {
        (Duration::ZERO, Duration::ZERO)
    } else if let Some(deadline) = start.checked_add(target) {
        wait_until(deadline, Instant::now, std::thread::sleep)
    } else {
        hr = TIMEOUT;
        (Duration::ZERO, Duration::ZERO)
    };
    if hr == S_OK {
        last(kind).fetch_max(tick, Ordering::Relaxed);
    }
    let wait_us = blocked.as_micros() as u64;
    crate::framewaits::slept(wait_us);
    crate::host::note_hitch_us(crate::host::HITCH_FRAME_WAIT, wait_us);
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait_us);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if issues_token(kind, hr, flags) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        let floor = quiet_floor();
        let quieter = {
            let mut clock = clock();
            clock.check_high_rate(Instant::now());
            clock.set_floor(floor).then_some(clock.timer.as_ref().map(|c| c.interval))
        };
        if let Some(interval) = quieter {
            tracing::info!(?floor, ?interval, "frame rate: quiet cap changed");
        }
        crate::host::tick();
        crate::cardmem::pressure_tick(frame);
        mip_limits::frame();
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        planned_us = planned.as_micros() as u64,
        blocked_us = wait_us,
        late_us = _late.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_survive_preemption_and_coarse_overshoot() {
        let epoch = Instant::now();
        let us = Duration::from_micros;
        for (limit, delay, blocked, hr) in [
            (16000, 0, 8000, S_OK), (16000, 2000, 6000, S_OK), (16000, 6900, 1100, S_OK),
            (16000, 10000, 0, S_OK), (3000, 1000, 2000, TIMEOUT), (3000, 9000, 0, TIMEOUT),
            (8000, 0, 8000, S_OK),
        ] {
            let p = plan(us(8000), us(16000), 0, 0, us(limit), false).unwrap();
            assert_eq!(p.hr, hr);
            let now = std::cell::Cell::new(epoch + us(8000 + delay));
            let (actual, late) = wait_until(epoch + p.target, || {
                let t = now.get();
                now.set(t + us(1));
                t
            }, |d| now.set(now.get() + d));
            assert_eq!(actual, us(blocked));
            assert_eq!(late, us(delay).saturating_sub(p.planned));
        }
        let time = std::cell::Cell::new(epoch);
        assert_eq!(wait_until(epoch + us(8000), || time.get(), |d| time.set(epoch + d + us(2000))),
            (us(8500), us(500)));
    }

    #[test]
    fn polls_catch_up_replay_and_tokens() {
        let ms = Duration::from_millis;
        let check = |t, last, limit, replay| {
            let p = plan(ms(t), ms(10), 0, last, ms(limit), replay).unwrap();
            (p.tick, p.hr, p.poll, p.planned)
        };
        assert_eq!(check(19, 0, 0, true), (2, TIMEOUT, true, ms(0)));
        assert_eq!(check(19, 0, 1, false), (1, S_OK, true, ms(0)));
        assert_eq!(check(97, 0, 10, true), (9, S_OK, false, ms(0)));
        assert_eq!(check(1, 2, 10, false), (3, TIMEOUT, false, ms(10)));
        assert_eq!(check(1, 2, 10, true), (3, S_OK, false, ms(0)));
        assert_eq!(check(1, 2, 29, false), (3, S_OK, false, ms(29)));
        assert!(issues_token(ORIGIN, S_OK, 0));
        assert!(!issues_token(ORIGIN, TIMEOUT, 0));
        assert!(issues_token(ORIGIN, TIMEOUT, TOKEN_ON_TIMEOUT));
        assert!(!issues_token(1, S_OK, TOKEN_ON_TIMEOUT));
        assert!(plan(ms(1), ms(1), u64::MAX, 0, ms(1), false).is_none());
        assert!(plan(ms(1), ms(1), 0, u64::MAX, ms(1), false).is_none());
    }

    #[test]
    fn caps_stay_on_the_original_phase() {
        for hz in [30, 40, 60, 120, 240] {
            let interval = Duration::from_micros((1_000_000 + hz / 2) / hz);
            for i in 0..500 {
                let p = plan(interval * i + Duration::from_micros(300), interval, 12, 12 + u64::from(i), interval, false).unwrap();
                assert_eq!((p.hr, p.target, p.tick), (S_OK, interval * (i + 1), 13 + u64::from(i)));
            }
        }
    }

    #[test]
    fn sleep_spin_split_keeps_zero_overhead_and_caps_spin_tail_at_1500us() {
        let split = |wait| sleep_spin_split(wait, SPIN_MARGIN);
        assert_eq!(split(Duration::ZERO), (Duration::ZERO, Duration::ZERO));
        assert_eq!(split(Duration::from_micros(500)), (Duration::ZERO, Duration::from_micros(500)));
        assert_eq!(split(Duration::from_micros(1500)), (Duration::ZERO, Duration::from_micros(1500)));
        assert_eq!(split(Duration::from_micros(1501)), (Duration::from_micros(1), Duration::from_micros(1500)));
        assert_eq!(split(SIXTIETH), (Duration::from_micros(16_667 - 1500), Duration::from_micros(1500)));
        assert_eq!(
            sleep_spin_split(SIXTIETH, Duration::from_micros(700)),
            (Duration::from_micros(16_667 - 700), Duration::from_micros(700))
        );

    }

    #[test]
    fn the_adaptive_spin_covers_recent_lateness_within_bounds() {
        assert_eq!(margin_for_lateness(0), SPIN_LEAST);
        assert_eq!(margin_for_lateness(500), Duration::from_micros(700));
        assert_eq!(margin_for_lateness(5_000), SPIN_MARGIN);
        assert_eq!(margin_for_lateness(u32::MAX), SPIN_MARGIN);
        // A late wake-up counts at once; it fades by 1/64 a sleep.
        assert_eq!(decayed_worst(500, 900), 900);
        assert_eq!(decayed_worst(1_280, 0), 1_260);
        let mut worst = 1_500;
        for _ in 0..200 {
            worst = decayed_worst(worst, 450);
        }
        assert_eq!(worst, 450);
    }

    #[test]
    fn quiet_caps_read_their_variable_and_stay_in_range() {
        assert_eq!(quiet_fps(None, 60), Some(60));
        assert_eq!(quiet_fps(Some(" 45 "), 60), Some(45));
        assert_eq!(quiet_fps(Some("0"), 60), None);
        assert_eq!(quiet_fps(Some("10"), 60), Some(QUIET_LEAST_FPS));
        assert_eq!(quiet_fps(Some("1000"), 60), Some(QUIET_MOST_FPS));
        assert_eq!(quiet_fps(Some("fast"), 30), Some(30));
    }

    #[test]
    fn a_quiet_cap_only_lengthens_frames_and_lifts_back_to_the_cap_asked_for() {
        set_engine_clock(test_engine_clock);
        let interval = |clock: &FrameClock| clock.timer.as_ref().unwrap().interval;
        let mut clock = FrameClock::default();
        clock.apply(Some(120), None, 10);
        assert_eq!(interval(&clock), Duration::from_micros(8_333));
        assert!(clock.set_floor(Some(SIXTIETH)));
        assert_eq!(interval(&clock), SIXTIETH);
        assert!(!clock.set_floor(Some(SIXTIETH)));
        // A cap changed in the pause menu applies once the menu closes.
        clock.apply(Some(90), None, 20);
        assert_eq!(interval(&clock), SIXTIETH);
        assert!(clock.set_floor(None));
        assert_eq!(interval(&clock), Duration::from_micros(11_111));
        // Slower than the quiet cap already: left alone.
        clock.apply(Some(30), None, 30);
        clock.set_floor(Some(SIXTIETH));
        assert_eq!(interval(&clock), Duration::from_micros(33_333));
        clock.set_floor(None);
        assert_eq!(interval(&clock), Duration::from_micros(33_333));
        // Before the title set any interval: the console's sixtieth.
        let mut fresh = FrameClock::default();
        fresh.set_floor(Some(interval_for(30)));
        assert_eq!(interval(&fresh), Duration::from_micros(33_333));
        fresh.set_floor(None);
        assert_eq!(interval(&fresh), SIXTIETH);
    }

    #[test]
    fn live_fps_override_absorbs_stale_title_set_interval_during_commit() {
        let mut clock = FrameClock::default();
        clock.apply(Some(60), None, 100);
        assert_eq!(clock.effective_interval_us(33_333, 100), SIXTIETH);
        clock.apply(Some(30), None, 100);
        assert_eq!(clock.effective_interval_us(16_667, 104), Duration::from_micros(33_333));
        assert_eq!(clock.effective_interval_us(25_000, 105), Duration::from_millis(25));
    }

    #[test]
    fn configured_40_corrects_only_the_reported_interval_at_boot_and_later() {
        let clock = FrameClock { configured_fps: Some(40), ..Default::default() };
        assert!(clock.timer.is_none());
        assert_eq!(clock.effective_interval_us(16_667, 0), Duration::from_millis(25));
        assert_eq!(clock.effective_interval_us(0, 1), SIXTIETH);
        for us in [8_333, 16_666, 20_000, 25_000, 33_333, 50_000] {
            assert_eq!(clock.effective_interval_us(us, 100), Duration::from_micros(u64::from(us)));
        }
        assert_eq!(clock.effective_interval_us(16_667, 200), Duration::from_millis(25));
        for configured_fps in [None, Some(0), Some(20), Some(30), Some(45), Some(60)] {
            let clock = FrameClock { configured_fps, ..Default::default() };
            assert_eq!(clock.effective_interval_us(16_667, 0), SIXTIETH);
        }
    }

    #[test]
    fn live_40_survives_display_commits_until_changed_or_cleared() {
        let mut clock = FrameClock::default();
        clock.apply(Some(40), None, 100);
        assert_eq!(clock.timer.as_ref().unwrap().interval, Duration::from_millis(25));
        assert_eq!(clock.effective_interval_us(33_333, 104), Duration::from_millis(25));
        assert_eq!(clock.effective_interval_us(33_333, 105), Duration::from_micros(33_333));
        assert_eq!(clock.effective_interval_us(16_667, 200), Duration::from_millis(25));
        clock.apply(Some(60), None, 201);
        assert_eq!(clock.effective_interval_us(25_000, 201), SIXTIETH);
        assert_eq!(clock.effective_interval_us(16_667, 300), SIXTIETH);
        clock.apply(Some(40), None, 301);
        clock.apply(None, None, 302);
        assert_eq!(clock.effective_interval_us(16_667, 302), SIXTIETH);
        clock.apply(Some(40), None, 303);
        clock.apply(None, Some(40), 304);
        assert_eq!(clock.effective_interval_us(16_667, 304), Duration::from_millis(25));
        assert_eq!(clock.effective_interval_us(16_667, 309), SIXTIETH);
    }

    // One engine clock for the whole test binary (it is set once); only the
    // guard test moves it.
    static ENGINE_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    fn test_engine_clock() -> Option<EngineTime> {
        (!PAUSED.load(Ordering::Relaxed)).then(|| EngineTime { ms: ENGINE_MS.load(Ordering::Relaxed), step_ms: 8 })
    }

    #[test]
    fn caps_above_60_replace_the_console_interval_until_held() {
        set_engine_clock(test_engine_clock);
        let mut clock = FrameClock { configured_fps: Some(120), ..Default::default() };
        assert_eq!(clock.effective_interval_us(16_667, 100), Duration::from_micros(8_333));
        assert_eq!(clock.effective_interval_us(16_666, 100), Duration::from_micros(8_333));
        assert_eq!(clock.effective_interval_us(33_333, 100), Duration::from_micros(33_333));
        clock.configured_fps = Some(90);
        assert_eq!(clock.effective_interval_us(16_667, 100), Duration::from_micros(11_111));
        clock.high.held = true;
        assert_eq!(clock.effective_interval_us(16_667, 100), SIXTIETH);
        assert_eq!(clock.effective_interval_us(8_333, 100), SIXTIETH);
        assert_eq!(clock.effective_interval_us(33_333, 100), Duration::from_micros(33_333));
    }

    #[test]
    fn every_cap_above_60_paces_its_own_interval_over_the_consoles_request() {
        set_engine_clock(test_engine_clock);
        for (fps, us) in [(90, 11_111), (120, 8_333), (144, 6_944), (165, 6_061), (240, 4_167)] {
            let mut clock = FrameClock::default();
            clock.apply(Some(fps), None, 10);
            assert_eq!(clock.timer.as_ref().unwrap().interval, Duration::from_micros(us), "{fps}");
            // After the commit window the title still asks the device for 60 Hz.
            assert_eq!(clock.effective_interval_us(16_667, 100), Duration::from_micros(us), "{fps}");
            assert_eq!(clock.high_rate(), Some(fps));
        }
    }

    #[test]
    fn a_live_cap_above_60_paces_it_and_a_new_cap_clears_a_hold() {
        set_engine_clock(test_engine_clock);
        let mut clock = FrameClock::default();
        clock.apply(Some(120), None, 10);
        assert_eq!(clock.timer.as_ref().unwrap().interval, Duration::from_micros(8_333));
        clock.high.held = true;
        clock.apply(Some(120), None, 20);
        assert_eq!(clock.timer.as_ref().unwrap().interval, SIXTIETH);
        clock.apply(Some(90), None, 30);
        assert!(!clock.high.held);
        assert_eq!(clock.timer.as_ref().unwrap().interval, Duration::from_micros(11_111));
    }

    #[test]
    fn the_cap_is_held_at_60_after_three_seconds_of_game_time_running_ahead() {
        set_engine_clock(test_engine_clock);
        let mut clock = FrameClock { configured_fps: Some(120), ..Default::default() };
        let start = Instant::now();
        let mut ms = 10_000;
        let mut second = |clock: &mut FrameClock, n: u64, game_ms: u32| {
            ms += game_ms;
            ENGINE_MS.store(ms, Ordering::Relaxed);
            clock.check_high_rate(start + Duration::from_secs(n));
        };
        second(&mut clock, 0, 0);
        // In step, then in slow motion: never held.
        for n in 1..=6 {
            second(&mut clock, n, if n < 4 { 1_000 } else { 400 });
        }
        assert!(!clock.high.held);
        // Twice as fast for two seconds, then a second in step: the run restarts.
        second(&mut clock, 7, 2_000);
        second(&mut clock, 8, 2_000);
        second(&mut clock, 9, 1_000);
        assert!(!clock.high.held);
        // Two fast seconds, a pause, then one more: not three in a row.
        second(&mut clock, 10, 2_000);
        second(&mut clock, 11, 2_000);
        PAUSED.store(true, Ordering::Relaxed);
        second(&mut clock, 12, 0);
        PAUSED.store(false, Ordering::Relaxed);
        second(&mut clock, 13, 0);
        second(&mut clock, 14, 2_000);
        assert!(!clock.high.held);
        for n in 15..=16 {
            second(&mut clock, n, 2_000);
            assert_eq!(clock.high.held, n == 16, "second {n}");
        }
        assert_eq!(clock.timer.as_ref().unwrap().interval, SIXTIETH);
        assert_eq!(clock.effective_interval_us(16_667, 1_000), SIXTIETH);
    }
}
