//! `LARP_FRAME_LOG=<file>`: one CSV row per presented frame, for benchmark
//! runs (`scripts/bench.ps1`). Percentile lows need every frame; the log's
//! five-second summaries cannot give them.
//!
//! The present thread only hands a row to a bounded queue; a writer thread
//! formats and writes it. A full queue drops the row and counts it, so a
//! slow disk never stalls a frame. The file is flushed at least every half
//! second, so a crash loses little.

use std::io::Write;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::time::{Duration, Instant};

pub(crate) const HEADER: &str = "t_ms,frame_ms,prep_ms,pre_prep_ms,present_ms,gpu_wait_ms,thin_wait_ms,\
reflex_ms,frame_wait_ms,pso_wait_ms,heapfeed_ms,draws,pipelines_making,in_play";

/// Waits in microseconds, in `host::HITCH_*` order.
pub(crate) struct Row {
    pub at: Instant,
    pub frame_us: u32,
    pub waits_us: [u64; 10],
    pub draws: u64,
    pub making: u64,
    pub in_play: Option<bool>,
}

struct Log {
    tx: SyncSender<Row>,
}

static LOG: OnceLock<Option<Log>> = OnceLock::new();
static DROPPED: AtomicU64 = AtomicU64::new(0);
/// Rows a burst of slow writes can absorb: a few seconds at 240 FPS.
const QUEUE: usize = 1024;

fn log() -> Option<&'static Log> {
    LOG.get_or_init(|| {
        let path = std::env::var_os("LARP_FRAME_LOG").filter(|p| !p.is_empty())?;
        let file = match std::fs::File::create(&path) {
            Ok(file) => file,
            Err(e) => {
                tracing::warn!(path = %std::path::Path::new(&path).display(), "frame log: cannot create the file: {e}");
                return None;
            }
        };
        let (tx, rx) = std::sync::mpsc::sync_channel(QUEUE);
        let start = Instant::now();
        let spawned = std::thread::Builder::new()
            .name("larp-frame-log".into())
            .spawn(move || write_rows(file, rx, start));
        if let Err(e) = spawned {
            tracing::warn!("frame log: no writer thread: {e}");
            return None;
        }
        tracing::info!(path = %std::path::Path::new(&path).display(), "frame log: writing one row per presented frame");
        Some(Log { tx })
    })
    .as_ref()
}

/// Whether frames are being logged; the caller skips building rows if not.
pub(crate) fn on() -> bool {
    log().is_some()
}

pub(crate) fn push(row: Row) {
    let Some(log) = log() else { return };
    if let Err(TrySendError::Full(_)) = log.tx.try_send(row) {
        DROPPED.fetch_add(1, Ordering::Relaxed);
    }
}

fn write_rows(file: std::fs::File, rx: Receiver<Row>, start: Instant) {
    let mut out = std::io::BufWriter::with_capacity(1 << 16, file);
    let mut ok = writeln!(out, "{HEADER}").is_ok();
    let mut reported = 0;
    while ok {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(row) => ok = out.write_all(format_row(&row, start).as_bytes()).is_ok(),
            Err(RecvTimeoutError::Timeout) => ok = out.flush().is_ok(),
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let dropped = DROPPED.load(Ordering::Relaxed);
        if dropped != reported {
            tracing::warn!(dropped, "frame log: the writer fell behind; rows were dropped");
            reported = dropped;
        }
    }
    if !ok {
        tracing::warn!("frame log: writing failed; logging stopped");
    }
    let _ = out.flush();
}

fn ms(us: u64) -> f64 {
    us as f64 / 1e3
}

pub(crate) fn format_row(row: &Row, start: Instant) -> String {
    use std::fmt::Write as _;
    let w = &row.waits_us;
    let mut line = String::with_capacity(128);
    let t = row.at.saturating_duration_since(start).as_secs_f64() * 1e3;
    let _ = write!(line, "{t:.3},{:.3}", ms(u64::from(row.frame_us)));
    for at in [
        crate::host::HITCH_PREP,
        crate::host::HITCH_PRE_PREP,
        crate::host::HITCH_PRESENT,
        crate::host::HITCH_GPU_WAIT,
        crate::host::HITCH_THIN_WAIT,
        crate::host::HITCH_REFLEX,
        crate::host::HITCH_FRAME_WAIT,
        crate::host::HITCH_PSO_WAIT,
        crate::host::HITCH_HEAPFEED,
    ] {
        let _ = write!(line, ",{:.3}", ms(w[at]));
    }
    let play = match row.in_play {
        Some(true) => "1",
        Some(false) => "0",
        None => "",
    };
    let _ = writeln!(line, ",{},{},{play}", row.draws, row.making);
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_has_one_value_per_header_column_in_milliseconds() {
        let start = Instant::now();
        let mut waits_us = [0u64; 10];
        waits_us[crate::host::HITCH_PREP] = 4_250;
        waits_us[crate::host::HITCH_PSO_WAIT] = 1;
        let row = Row {
            at: start + Duration::from_micros(16_667),
            frame_us: 8_333,
            waits_us,
            draws: 2613,
            making: 3,
            in_play: Some(true),
        };
        let line = format_row(&row, start);
        assert_eq!(line, "16.667,8.333,4.250,0.000,0.000,0.000,0.000,0.000,0.000,0.001,0.000,2613,3,1\n");
        assert_eq!(line.trim_end().split(',').count(), HEADER.split(',').count());
        let paused = Row { in_play: Some(false), ..row };
        assert!(format_row(&paused, start).ends_with(",2613,3,0\n"));
        let unknown = Row { in_play: None, ..paused };
        assert!(format_row(&unknown, start).ends_with(",2613,3,\n"));
    }
}
