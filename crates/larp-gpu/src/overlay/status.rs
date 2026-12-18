//! What the launcher is doing to the game's story (a move to a mission, a backup put back), shown at the top while
//! it runs: the launcher writes `story-status.txt` next to the runtime, this reads it a few times a second. Its
//! lines: the state (`working`, `done` or `failed`), the Unix time it was written, a heading, then the log.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{Band, Panel, Row, Span, Tone};

const FILE: &str = "story-status.txt";
const COLUMNS: u16 = 52;
const LINES: usize = 6;
/// A finished move stays up this long, so its result can be read.
const KEEP: u64 = 12;

static STARTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn start() {
    // Called on every present: one relaxed load once it runs.
    if STARTED.load(Ordering::Relaxed) || STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(path) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(FILE))) else {
        return;
    };
    let _ = std::thread::Builder::new().name("story-status".into()).spawn(move || watch(path));
}

fn watch(path: PathBuf) {
    let mut seen: Option<SystemTime> = None;
    let mut status: Option<Status> = None;
    let mut showing = false;
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if modified != seen {
            seen = modified;
            status = std::fs::read_to_string(&path).ok().and_then(|t| parse(&t));
            if let Some(s) = &status {
                if s.live(now()) {
                    super::show_at_top(panel(s));
                    showing = true;
                }
            }
        }
        if showing && !status.as_ref().is_some_and(|s| s.live(now())) {
            super::hide_top();
            showing = false;
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[derive(Debug, PartialEq)]
struct Status {
    state: String,
    at: u64,
    title: String,
    lines: Vec<String>,
}

impl Status {
    fn live(&self, now: u64) -> bool {
        self.state == "working" || now.saturating_sub(self.at) <= KEEP
    }
}

fn parse(text: &str) -> Option<Status> {
    let mut lines = text.lines();
    let state = lines.next()?.trim().to_owned();
    let at = lines.next()?.trim().parse().ok()?;
    let title = lines.next()?.trim().to_owned();
    Some(Status { state, at, title, lines: lines.map(|l| l.trim_end().to_owned()).filter(|l| !l.is_empty()).collect() })
}

fn panel(s: &Status) -> Panel {
    let colour = match s.state.as_str() {
        "done" => super::ok_rgb(),
        "failed" => super::danger_rgb(),
        _ => super::warn_rgb(),
    };
    let fit = |t: &str| t.chars().take(COLUMNS as usize).collect::<String>();
    let mut rows = vec![Row { band: Band::Title, spans: vec![Span { column: 0, text: fit(&s.title), tone: Tone::Rgb(colour) }] }];
    let from = s.lines.len().saturating_sub(LINES);
    rows.extend(s.lines[from..].iter().map(|l| Row { band: Band::Plain, spans: vec![Span { column: 0, text: fit(l), tone: Tone::Text }] }));
    Panel { columns: COLUMNS, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_file_is_read_and_a_finished_one_goes_away() {
        let s = parse("done\n100\nDone: Breakfast Run\nStep 1 of 11\n\nSaved.\n").unwrap();
        assert_eq!(s.title, "Done: Breakfast Run");
        assert_eq!(s.lines, ["Step 1 of 11", "Saved."]);
        assert!(s.live(100 + KEEP));
        assert!(!s.live(101 + KEEP));
        assert!(parse("working\nsoon\nx\n").is_none());
        assert_eq!(panel(&s).rows.len(), 3);
    }
}
