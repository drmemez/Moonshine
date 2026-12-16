//! The engine's millisecond clock, for frame-rate caps above 60
//! (`larp_gpu::frame`). The title makes its timer's least step from the
//! cap; whether it does so past the console's 60 is not known for every
//! scene, so the pacing compares this clock with the wall clock and drops
//! back to 60 when game time runs ahead.

use std::sync::atomic::{AtomicUsize, Ordering};

use larp_gpu::frame::EngineTime;

use crate::mouselook::{
    BUILD, ENGINE_TIME_MS, MENU_PAUSE, SYS_PAUSE, UI_FRONTEND_ACTIVE, USER_PAUSE,
};

static BASE: AtomicUsize = AtomicUsize::new(0);
/// `g_frame_step_ms_q` (u32) in the image, from the build's hook table; 0
/// for none. Reported beside the engine time, not acted on alone.
static STEP: AtomicUsize = AtomicUsize::new(0);

/// Hands the clock to the frame pacing if the image (`blake3_hex`) is
/// [`BUILD`], the one whose addresses are known. Other builds keep caps
/// above 60 at 60. Call before the title runs.
pub fn install_for(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("frame rate: no engine clock for this build, caps above 60 are held at 60");
        return;
    }
    let step = larp_game::hooks::hooks(blake3_hex)
        .and_then(|h| h.mip_counts)
        .map_or(0, |m| m.step);
    STEP.store(step, Ordering::Relaxed);
    BASE.store(base, Ordering::Release);
    larp_gpu::frame::set_engine_clock(now);
}

/// The engine time and the timer's last step, or `None` while a pause or
/// the front end holds the clock (those stretches say nothing about the
/// rate).
fn now() -> Option<EngineTime> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: `BASE` is set only for the mapped image of [`BUILD`], where
    // these are the title's globals (`mouselook` reads the same ones).
    unsafe {
        let byte = |rva: usize| ((base + rva) as *const u8).read_volatile();
        if byte(UI_FRONTEND_ACTIVE) != 0
            || byte(USER_PAUSE) != 0
            || byte(MENU_PAUSE) != 0
            || byte(SYS_PAUSE) != 0
        {
            return None;
        }
        let step = STEP.load(Ordering::Relaxed);
        Some(EngineTime {
            ms: ((base + ENGINE_TIME_MS) as *const u32).read_unaligned(),
            step_ms: if step == 0 {
                0
            } else {
                ((base + step) as *const u32).read_unaligned()
            },
        })
    }
}
