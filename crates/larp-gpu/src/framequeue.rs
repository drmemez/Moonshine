//! `LARP_FRAME_QUEUE=1` or `2`: how many presented frames the card may still
//! be working on when the title starts its next game tick, where Reflex is
//! not running (AMD and Intel cards, or Reflex off). Without it the title's
//! update thread runs ahead of a card that cannot keep up until DXGI's own
//! queue of three frames fills, and every one of those frames is input lag.
//!
//! It waits where Reflex's sleep does (the update thread, before the tick),
//! on the presents' own flights: a present sent ahead is a submission whose
//! landing ([`crate::host::finished`]) means the card has the frame. Only
//! presents counted, so ticks without presents (loading) and presents
//! without ticks (menus) never wait. Off while frame generation runs, whose
//! own pacers count frames differently.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// The longest a tick is held back. A card that has not finished a frame
/// this long after the tick wanted to start is not caught up by waiting.
const MOST_WAIT: Duration = Duration::from_millis(50);
/// Waits wake at least this often, so a landing whose notice raced the
/// wait costs no more than this.
const SLICE: Duration = Duration::from_millis(2);
/// Present flights remembered; more than any limit offered.
const KEPT: usize = 8;

/// F10's limit over the launcher's: [`FOLLOW`] until F10 sets one, 0 off.
static ASKED: AtomicU8 = AtomicU8::new(FOLLOW);
const FOLLOW: u8 = u8::MAX;

/// F10's frame queue limit: `None` follows `LARP_FRAME_QUEUE`, 0 is off,
/// 1 or 2 frames.
pub fn ask(frames: Option<u8>) {
    ASKED.store(frames.map_or(FOLLOW, |n| n.min(2)), Relaxed);
}

/// F10's line: what Default means in this run, and whether it can act.
pub fn status() -> String {
    let launcher = match launcher_limit() {
        Some(n) => format!("{n} frame{}", if n == 1 { "" } else { "s" }),
        None => "off".into(),
    };
    let antilag = crate::antilag::status();
    let sep = if antilag.is_empty() { "" } else { " " };
    format!("Default is the launcher's: {launcher}. Only acts while Reflex and Anti-Lag 2 are off.{sep}{antilag}")
}

/// The limit in force: F10's, else the launcher's.
fn limit() -> Option<usize> {
    match ASKED.load(Relaxed) {
        FOLLOW => launcher_limit(),
        0 => None,
        n => Some(usize::from(n)),
    }
}

/// The limit from `LARP_FRAME_QUEUE` (1 or 2), `None` for off.
fn launcher_limit() -> Option<usize> {
    static LIMIT: OnceLock<Option<usize>> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        let limit = parse(std::env::var("LARP_FRAME_QUEUE").ok().as_deref());
        if let Some(n) = limit {
            tracing::info!(frames = n, "frame queue: the game tick waits while more presented frames than this are unfinished, where Reflex is off");
        }
        limit
    })
}

fn parse(value: Option<&str>) -> Option<usize> {
    match value.map(str::trim) {
        Some("1") => Some(1),
        Some("2") => Some(2),
        _ => None,
    }
}

/// Flights of the latest presents sent ahead, oldest first.
static PRESENTS: Mutex<VecDeque<u64>> = Mutex::new(VecDeque::new());
static LANDING: Mutex<()> = Mutex::new(());
static LANDED: Condvar = Condvar::new();
static WAITING: AtomicBool = AtomicBool::new(false);
/// Since the last line: ticks held back, microseconds held, timed out.
static HELD: AtomicU64 = AtomicU64::new(0);
static HELD_US: AtomicU64 = AtomicU64::new(0);
static TIMED_OUT: AtomicU64 = AtomicU64::new(0);

/// A present was sent ahead as submission `flight`.
pub(crate) fn presented(flight: u64) {
    if limit().is_none() || flight == 0 {
        return;
    }
    let mut presents = PRESENTS.lock().unwrap_or_else(PoisonError::into_inner);
    if presents.len() == KEPT {
        presents.pop_front();
    }
    presents.push_back(flight);
}

/// Submissions have landed ([`crate::host::finished`] moved).
pub(crate) fn landed() {
    if WAITING.load(Relaxed) {
        let _landing = LANDING.lock().unwrap_or_else(PoisonError::into_inner);
        LANDED.notify_all();
    }
}

fn unfinished(presents: &VecDeque<u64>, finished: u64) -> usize {
    presents.iter().filter(|&&flight| flight > finished).count()
}

/// Before the title's game tick, where Reflex is not running: wait while
/// more presents than the limit are unfinished.
pub(crate) fn before_tick() {
    let Some(limit) = limit() else { return };
    if crate::dlssfg::generated_each() > 0 || crate::xefg::on() {
        return;
    }
    let over = || unfinished(&PRESENTS.lock().unwrap_or_else(PoisonError::into_inner), crate::host::finished()) > limit;
    if !over() {
        return;
    }
    let _zone = larp_tracy::zone!("frame queue: the tick waits for the card");
    let start = Instant::now();
    let mut landing = LANDING.lock().unwrap_or_else(PoisonError::into_inner);
    WAITING.store(true, Relaxed);
    let timed_out = loop {
        if !over() {
            break false;
        }
        let left = MOST_WAIT.saturating_sub(start.elapsed());
        if left.is_zero() {
            break true;
        }
        landing = LANDED.wait_timeout(landing, left.min(SLICE)).unwrap_or_else(PoisonError::into_inner).0;
    };
    WAITING.store(false, Relaxed);
    drop(landing);
    let us = start.elapsed().as_micros() as u64;
    crate::host::note_hitch_us(crate::host::HITCH_REFLEX, us);
    HELD.fetch_add(1, Relaxed);
    HELD_US.fetch_add(us, Relaxed);
    if timed_out {
        TIMED_OUT.fetch_add(1, Relaxed);
    }
}

/// For the frame-rate line: what the limit did since the last one.
pub(crate) fn line() {
    if limit().is_none() {
        return;
    }
    let held = HELD.swap(0, Relaxed);
    let us = HELD_US.swap(0, Relaxed);
    let timed_out = TIMED_OUT.swap(0, Relaxed);
    if held > 0 {
        tracing::debug!(
            "frame queue: {held} ticks waited for the card, {:.1} ms in all, {timed_out} gave up after {} ms",
            us as f64 / 1000.0,
            MOST_WAIT.as_millis()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_or_two_turn_it_on() {
        assert_eq!(parse(Some("1")), Some(1));
        assert_eq!(parse(Some(" 2 ")), Some(2));
        for off in [None, Some(""), Some("0"), Some("3"), Some("on"), Some("-1")] {
            assert_eq!(parse(off), None, "{off:?}");
        }
    }

    #[test]
    fn only_presents_past_the_finished_submission_count() {
        let presents: VecDeque<u64> = [10, 14, 19, 23].into();
        assert_eq!(unfinished(&presents, 0), 4);
        assert_eq!(unfinished(&presents, 14), 2);
        assert_eq!(unfinished(&presents, 22), 1);
        assert_eq!(unfinished(&presents, 23), 0);
        assert_eq!(unfinished(&VecDeque::new(), 5), 0);
    }
}
