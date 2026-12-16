use super::*;

pub(super) fn read_lines(stream: impl Read, source: &'static str, output: mpsc::SyncSender<Line>) {
    let mut reader = BufReader::new(stream);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        const LIMIT: u64 = 16 * 1024;
        match (&mut reader).take(LIMIT).read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                if bytes.len() == LIMIT as usize && bytes.last() != Some(&b'\n') {
                    // Drain a single oversized record without parsing its suffix as evidence.
                    if reader.skip_until(b'\n').is_err() {
                        break;
                    }
                    bytes.extend_from_slice(b" [truncated]");
                }
                let text = String::from_utf8_lossy(&bytes)
                    .trim_end_matches(['\n', '\r'])
                    .to_owned();
                if output.send(Line { source, text }).is_err() {
                    break;
                }
            }
            Err(error) => {
                let _ = output.send(Line {
                    source,
                    text: format!("Reading process output: {error}"),
                });
                break;
            }
        }
    }
}

pub(crate) struct Output {
    pub(super) installation: crate::instance::Installation,
    pub(super) app: AppHandle,
    pub(super) log: File,
    pub(super) status: Status,
    pub(super) history: Arc<Mutex<crate::diagnostics::History>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Taskbar {
    Nothing,
    Waiting,
    Percent(u64),
}

impl Taskbar {
    pub(super) fn of(status: &Status) -> Self {
        match (status.kind, status.active, status.done, status.total) {
            (Kind::Shaders, true, Some(done), Some(total)) if total > 0 => {
                Self::Percent(done.min(total) * 100 / total)
            }
            (Kind::Shaders, true, ..) => Self::Waiting,
            _ => Self::Nothing,
        }
    }

    fn code(self) -> u64 {
        match self {
            Self::Nothing => u64::MAX,
            Self::Waiting => 101,
            Self::Percent(percent) => percent,
        }
    }
}

/// Shader preparation's progress on the launcher's taskbar button, where it
/// shows while the window is minimized or behind another. The window is only
/// touched when what the button shows changes.
pub(super) fn taskbar(app: &AppHandle, status: &Status) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use tauri::window::{ProgressBarState, ProgressBarStatus};
    static SHOWN: AtomicU64 = AtomicU64::new(u64::MAX);
    let shown = Taskbar::of(status);
    if SHOWN.swap(shown.code(), Ordering::Relaxed) == shown.code() {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let (status, progress) = match shown {
        Taskbar::Nothing => (ProgressBarStatus::None, None),
        Taskbar::Waiting => (ProgressBarStatus::Indeterminate, None),
        Taskbar::Percent(percent) => (ProgressBarStatus::Normal, Some(percent)),
    };
    let _ = window.set_progress_bar(ProgressBarState {
        status: Some(status),
        progress,
    });
}

impl Output {
    pub(crate) fn message(&mut self, message: impl Into<String>) {
        self.status.message = message.into();
        let _ = self.app.emit("process-status", &self.status);
        taskbar(&self.app, &self.status);
    }

    pub(super) fn lines(&mut self, lines: &[Line]) {
        for line in lines {
            let _ = writeln!(self.log, "[{}] {}", line.source, line.text);
        }
        let events: Vec<_> = lines
            .iter()
            .map(|line| {
                crate::diagnostics::LogEvent::new(line, self.status.kind, self.status.failed)
            })
            .collect();
        self.history
            .lock()
            .unwrap()
            .record(&events, self.status.crash.as_ref());
        let _ = self.app.emit("process-log", &events);
    }

    pub(crate) fn note(&mut self, text: impl Into<String>) {
        self.lines(&[Line {
            source: "launcher",
            text: text.into(),
        }]);
    }
}
