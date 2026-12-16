//! The last session's frame log (`LARP_FRAME_LOG`: one row per presented
//! frame) read back into the summary the Play page shows once the game has
//! closed: how fast it ran, how often a frame came late, and which of the
//! runtime's measured waits each late frame spent its extra time in.
//!
//! The figures follow `scripts/bench.ps1`, so a recorded run and the Play
//! page agree: the 1% low is the 99th-percentile frame time, a late frame
//! is one over twice the median, and the cap set the pace of a frame when
//! the limiter or Reflex waited at least half a millisecond in it.
//!
//! The graphics card's power draw and temperature come from the launcher's
//! own readings while the game ran (`session-gpu.json`), where the driver
//! gives them.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "session-frames.csv";
const GPU_FILE: &str = "session-gpu.json";
/// Readings that ended this far from the frame log belong to another session.
const GPU_SAME_SESSION_MS: u64 = 120_000;

/// Under this much play there is too little to judge a session by.
const MIN_PLAY_MS: f64 = 30_000.0;

/// A late frame is put down to the wait that covers at least this share of
/// its time over the median; otherwise to the game's own work.
const EXPLAINED: f64 = 0.5;

/// The late-frame strip covers at most a day; a time past that is a damaged row.
const MAX_MINUTES: usize = 24 * 60;

/// A log named in the launcher's own environment (`bench.ps1` sets one).
fn inherited() -> Option<PathBuf> {
    std::env::var_os("LARP_FRAME_LOG")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// The log the launcher names for the game, when it names one: an
/// inherited log is left to reach the game as it is.
pub(crate) fn own_log(cache_dir: &Path) -> Option<PathBuf> {
    inherited().is_none().then(|| cache_dir.join(FILE))
}

/// The log the last session wrote, whoever named it.
fn frames_path(cache_dir: &Path) -> PathBuf {
    inherited().unwrap_or_else(|| cache_dir.join(FILE))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Causes {
    /// Waiting for graphics pipelines to be built.
    pub pipelines: u64,
    /// Waiting for the graphics card, or for the present to be taken.
    pub gpu: u64,
    /// The runtime translating and sending the game's graphics work.
    pub translation: u64,
    /// None of the measured waits: the game's own work.
    pub game: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReport {
    /// When the log was last written, in milliseconds since the Unix epoch.
    pub ended_ms: u64,
    pub seconds: f64,
    pub frames: u64,
    pub avg_fps: f64,
    pub low_fps: f64,
    pub median_ms: f64,
    /// Share of frames whose pace the cap set.
    pub capped: f64,
    /// Frames over twice the median.
    pub late: u64,
    pub causes: Causes,
    /// Late frames in each minute from the first counted frame.
    pub minutes: Vec<u32>,
    /// False when this build could not tell play from menus, so every frame counts.
    pub play_known: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuReadings>,
}

/// The graphics card while the game ran, from readings every two seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuReadings {
    pub avg_watts: Option<f64>,
    pub max_watts: Option<f64>,
    pub avg_celsius: Option<f64>,
    pub max_celsius: Option<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GpuFile {
    ended_ms: u64,
    #[serde(flatten)]
    readings: GpuReadings,
}

#[derive(Clone, Copy, Default)]
struct Spread {
    sum: f64,
    max: f64,
    count: u32,
}

impl Spread {
    fn add(&mut self, value: Option<f64>) {
        if let Some(value) = value.filter(|v| v.is_finite() && *v >= 0.0) {
            self.sum += value;
            self.max = self.max.max(value);
            self.count += 1;
        }
    }

    fn average(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }

    fn most(&self) -> Option<f64> {
        (self.count > 0).then_some(self.max)
    }
}

/// Readings as they come in, while the game runs.
#[derive(Clone, Copy, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct GpuLog {
    watts: Spread,
    celsius: Spread,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl GpuLog {
    pub(crate) fn add(&mut self, watts: Option<f64>, celsius: Option<f64>) {
        self.watts.add(watts);
        self.celsius.add(celsius);
    }

    fn readings(&self) -> Option<GpuReadings> {
        let readings = GpuReadings {
            avg_watts: self.watts.average(),
            max_watts: self.watts.most(),
            avg_celsius: self.celsius.average(),
            max_celsius: self.celsius.most(),
        };
        (readings.avg_watts.is_some() || readings.avg_celsius.is_some()).then_some(readings)
    }
}

/// Keeps a session's readings for its report. With none, an older file is
/// removed, so it cannot be shown against this session.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn save_gpu(cache_dir: &Path, log: &GpuLog) {
    let path = cache_dir.join(GPU_FILE);
    let Some(readings) = log.readings() else {
        let _ = std::fs::remove_file(path);
        return;
    };
    let ended_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    if let Ok(bytes) = serde_json::to_vec(&GpuFile { ended_ms, readings }) {
        let _ = crate::settings::atomic_write(&path, &bytes);
    }
}

fn gpu_for(cache_dir: &Path, ended_ms: u64) -> Option<GpuReadings> {
    let text = std::fs::read(cache_dir.join(GPU_FILE)).ok()?;
    let file: GpuFile = serde_json::from_slice(&text).ok()?;
    (file.ended_ms.abs_diff(ended_ms) <= GPU_SAME_SESSION_MS).then_some(file.readings)
}

#[derive(Clone, Copy, Default)]
struct Frame {
    t_ms: f64,
    frame_ms: f64,
    pipelines: f64,
    gpu: f64,
    translation: f64,
    paced: bool,
}

/// Column positions from the header; a column this build does not write reads as zero.
struct Columns {
    count: usize,
    t: usize,
    frame: usize,
    prep: Option<usize>,
    pre_prep: Option<usize>,
    present: Option<usize>,
    gpu_wait: Option<usize>,
    thin_wait: Option<usize>,
    reflex: Option<usize>,
    frame_wait: Option<usize>,
    pso_wait: Option<usize>,
    heapfeed: Option<usize>,
    in_play: Option<usize>,
}

impl Columns {
    fn read(header: &str) -> Option<Self> {
        let names: Vec<&str> = header.trim().split(',').collect();
        let at = |name: &str| names.iter().position(|n| *n == name);
        Some(Self {
            count: names.len(),
            t: at("t_ms")?,
            frame: at("frame_ms")?,
            prep: at("prep_ms"),
            pre_prep: at("pre_prep_ms"),
            present: at("present_ms"),
            gpu_wait: at("gpu_wait_ms"),
            thin_wait: at("thin_wait_ms"),
            reflex: at("reflex_ms"),
            frame_wait: at("frame_wait_ms"),
            pso_wait: at("pso_wait_ms"),
            heapfeed: at("heapfeed_ms"),
            in_play: at("in_play"),
        })
    }

    /// A row and whether it was in play (`None`: not known); `None` for a
    /// row that does not read, such as one cut short by a crash.
    fn row(&self, line: &str) -> Option<(Frame, Option<bool>)> {
        let cells: Vec<&str> = line.trim_end().split(',').collect();
        if cells.len() < self.count {
            return None;
        }
        let number = |at: usize| cells.get(at)?.parse::<f64>().ok().filter(|v| v.is_finite());
        let wait = |at: Option<usize>| at.and_then(number).unwrap_or(0.0).max(0.0);
        let frame_ms = number(self.frame)?;
        if frame_ms <= 0.0 {
            return None;
        }
        let play = match self.in_play.and_then(|at| cells.get(at).copied()) {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        };
        Some((
            Frame {
                t_ms: number(self.t)?,
                frame_ms,
                pipelines: wait(self.pso_wait),
                gpu: wait(self.gpu_wait) + wait(self.present),
                translation: wait(self.prep)
                    + wait(self.pre_prep)
                    + wait(self.thin_wait)
                    + wait(self.heapfeed),
                paced: wait(self.frame_wait) >= 0.5 || wait(self.reflex) >= 0.5,
            },
            play,
        ))
    }
}

/// `bench.ps1`'s `Get-Percentile`: the value at rank ceil(q * n) of the sorted values.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

/// The strip's minute for a time since the first frame, if the strip reaches it.
fn minute_of(since_ms: f64) -> Option<usize> {
    let minute = since_ms.max(0.0) / 60_000.0;
    (minute < MAX_MINUTES as f64).then_some(minute as usize)
}

pub(crate) fn summarize(text: impl BufRead, ended_ms: u64) -> Option<SessionReport> {
    // A damaged byte spoils its own row, not the rest of the log.
    let mut lines = text
        .split(b'\n')
        .map_while(Result::ok)
        .map(|line| String::from_utf8_lossy(&line).into_owned());
    let columns = Columns::read(&lines.next()?)?;
    let rows: Vec<(Frame, Option<bool>)> = lines.filter_map(|line| columns.row(&line)).collect();
    let play_known = rows.iter().any(|(_, play)| play.is_some());
    let frames: Vec<Frame> = rows
        .into_iter()
        .filter(|(_, play)| !play_known || *play == Some(true))
        .map(|(frame, _)| frame)
        .collect();
    let total_ms: f64 = frames.iter().map(|f| f.frame_ms).sum();
    if total_ms < MIN_PLAY_MS {
        return None;
    }
    let mut sorted: Vec<f64> = frames.iter().map(|f| f.frame_ms).collect();
    sorted.sort_by(f64::total_cmp);
    let median = percentile(&sorted, 0.5);
    let start = frames[0].t_ms;
    let mut causes = Causes::default();
    let mut minutes: Vec<u32> = Vec::new();
    let mut late = 0;
    for frame in frames.iter().filter(|f| f.frame_ms > 2.0 * median) {
        late += 1;
        let over = frame.frame_ms - median;
        let (wait, count) = [
            (frame.pipelines, &mut causes.pipelines),
            (frame.gpu, &mut causes.gpu),
            (frame.translation, &mut causes.translation),
        ]
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
        if wait >= EXPLAINED * over {
            *count += 1;
        } else {
            causes.game += 1;
        }
        if let Some(minute) = minute_of(frame.t_ms - start) {
            if minutes.len() <= minute {
                minutes.resize(minute + 1, 0);
            }
            minutes[minute] += 1;
        }
    }
    let last_minute = minute_of(frames[frames.len() - 1].t_ms - start).unwrap_or(0);
    minutes.resize(minutes.len().max(last_minute + 1), 0);
    let count = frames.len() as f64;
    Some(SessionReport {
        ended_ms,
        seconds: total_ms / 1000.0,
        frames: frames.len() as u64,
        avg_fps: 1000.0 / (total_ms / count),
        low_fps: 1000.0 / percentile(&sorted, 0.99),
        median_ms: median,
        capped: frames.iter().filter(|f| f.paced).count() as f64 / count,
        late,
        causes,
        minutes,
        play_known,
        gpu: None,
    })
}

type Seen = (PathBuf, u64, SystemTime);

/// The report of the file as it last was, so the Play page can ask again
/// without the whole log being read again.
static LAST: Mutex<Option<(Seen, Option<SessionReport>)>> = Mutex::new(None);

pub(crate) fn last(cache_dir: &Path) -> Option<SessionReport> {
    let mut report = frames_report(cache_dir)?;
    report.gpu = gpu_for(cache_dir, report.ended_ms);
    Some(report)
}

fn frames_report(cache_dir: &Path) -> Option<SessionReport> {
    let path = frames_path(cache_dir);
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    let seen = (path, meta.len(), modified);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((known, report)) = last.as_ref()
        && *known == seen
    {
        return report.clone();
    }
    let ended_ms = modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let report = std::fs::File::open(&seen.0)
        .ok()
        .and_then(|file| summarize(BufReader::new(file), ended_ms));
    *last = Some((seen, report.clone()));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "t_ms,frame_ms,prep_ms,pre_prep_ms,present_ms,gpu_wait_ms,thin_wait_ms,\
reflex_ms,frame_wait_ms,pso_wait_ms,heapfeed_ms,draws,pipelines_making,in_play";

    fn row(t: f64, frame: f64, prep: f64, gpu: f64, limiter: f64, pso: f64, play: &str) -> String {
        format!("{t},{frame},{prep},0,0,{gpu},0,0,{limiter},{pso},0,2600,0,{play}")
    }

    /// A minute at 8 ms a frame (cap-paced), with the given late frames in it.
    fn session(late: &[String]) -> String {
        let mut text = vec![HEADER.to_owned()];
        let mut t = 0.0;
        for _ in 0..7500 {
            t += 8.0;
            text.push(row(t, 8.0, 2.0, 0.5, 1.0, 0.0, "1"));
        }
        text.extend(late.iter().cloned());
        text.join("\n")
    }

    #[test]
    fn figures_match_the_benchmark_definitions() {
        let report = summarize(session(&[]).as_bytes(), 7).unwrap();
        assert_eq!(report.frames, 7500);
        assert_eq!(report.seconds, 60.0);
        assert_eq!(report.avg_fps, 125.0);
        assert_eq!(report.low_fps, 125.0);
        assert_eq!(report.median_ms, 8.0);
        assert_eq!(report.capped, 1.0);
        assert_eq!(report.late, 0);
        assert_eq!(report.ended_ms, 7);
        assert!(report.play_known);
        assert_eq!(report.minutes, vec![0]);
    }

    #[test]
    fn a_log_with_the_cpu_columns_reads_the_same() {
        let text = session(&[row(61_000.0, 60.0, 2.0, 0.5, 0.0, 50.0, "1")]);
        let wide: Vec<String> = text
            .lines()
            .enumerate()
            .map(|(at, line)| match at {
                0 => format!("{line},cpu_ms,cycles,title_cycles,layer_cycles,submit_on_title_ms"),
                at if at % 120 == 1 => format!("{line},1000.0,5000,2000,500,3.000"),
                _ => format!("{line},,,,,"),
            })
            .collect();
        let report = summarize(text.as_bytes(), 7);
        assert!(report.is_some());
        assert_eq!(summarize(wide.join("\n").as_bytes(), 7), report);
    }

    #[test]
    fn each_late_frame_goes_to_the_wait_that_covers_its_extra_time() {
        let late = [
            row(61_000.0, 60.0, 2.0, 0.5, 0.0, 50.0, "1"),
            row(61_100.0, 40.0, 2.0, 30.0, 0.0, 0.0, "1"),
            row(61_200.0, 30.0, 20.0, 1.0, 0.0, 0.0, "1"),
            // 32 ms over the median, of which no wait covers half.
            row(130_000.0, 40.0, 4.0, 4.0, 0.0, 4.0, "1"),
        ];
        let report = summarize(session(&late).as_bytes(), 0).unwrap();
        assert_eq!(report.late, 4);
        assert_eq!(
            report.causes,
            Causes {
                pipelines: 1,
                gpu: 1,
                translation: 1,
                game: 1
            }
        );
        assert_eq!(report.minutes, vec![0, 3, 1]);
    }

    #[test]
    fn menus_and_short_sessions_are_left_out() {
        let mut text = session(&[]);
        for i in 0..1000 {
            text.push('\n');
            text.push_str(&row(
                70_000.0 + f64::from(i),
                100.0,
                0.0,
                0.0,
                0.0,
                0.0,
                "0",
            ));
        }
        let report = summarize(text.as_bytes(), 0).unwrap();
        assert_eq!(report.frames, 7500);
        assert_eq!(report.late, 0);

        let short: String = std::iter::once(HEADER.to_owned())
            .chain((0..100).map(|i| row(f64::from(i) * 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, "1")))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(summarize(short.as_bytes(), 0).is_none());
        assert!(summarize("".as_bytes(), 0).is_none());
        assert!(summarize("nothing,here\n1,2".as_bytes(), 0).is_none());
    }

    #[test]
    fn an_unknown_play_state_counts_every_frame_and_a_cut_row_is_skipped() {
        let text: Vec<String> = std::iter::once(HEADER.to_owned())
            .chain((1..=7500).map(|i| row(f64::from(i) * 8.0, 8.0, 2.0, 0.5, 1.0, 0.0, "")))
            .chain(std::iter::once("60008.000,8.1".to_owned()))
            .collect();
        let report = summarize(text.join("\n").as_bytes(), 0).unwrap();
        assert!(!report.play_known);
        assert_eq!(report.frames, 7500);
    }

    #[test]
    fn a_damaged_time_or_byte_spoils_one_row_not_the_report() {
        let far = row(1e15, 60.0, 2.0, 0.5, 0.0, 50.0, "1");
        let report = summarize(session(std::slice::from_ref(&far)).as_bytes(), 0).unwrap();
        assert_eq!(report.late, 1);
        assert_eq!(report.minutes, vec![0]);
        let huge = row(1e300, 60.0, 2.0, 0.5, 0.0, 50.0, "1");
        assert_eq!(
            summarize(session(&[huge]).as_bytes(), 0).unwrap().minutes,
            vec![0]
        );

        let mut bytes = session(&[]).into_bytes();
        let middle = bytes.len() / 2;
        let line = middle + bytes[middle..].iter().position(|&b| b == b'\n').unwrap() + 1;
        bytes[line] = 0xFF;
        let report = summarize(bytes.as_slice(), 0).unwrap();
        assert_eq!(report.frames, 7499);
    }

    #[test]
    fn gpu_readings_average_what_came_and_belong_only_to_their_session() {
        let mut log = GpuLog::default();
        assert_eq!(log.readings(), None);
        log.add(Some(200.0), Some(60.0));
        log.add(Some(300.0), None);
        log.add(None, Some(70.0));
        log.add(Some(f64::NAN), Some(-1.0));
        let readings = log.readings().unwrap();
        assert_eq!(readings, GpuReadings {
            avg_watts: Some(250.0),
            max_watts: Some(300.0),
            avg_celsius: Some(65.0),
            max_celsius: Some(70.0),
        });

        let dir = tempfile::tempdir().unwrap();
        save_gpu(dir.path(), &log);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        assert_eq!(gpu_for(dir.path(), now), Some(readings));
        assert_eq!(gpu_for(dir.path(), now - 10 * 60_000), None);

        let mut temperature_only = GpuLog::default();
        temperature_only.add(None, Some(55.0));
        save_gpu(dir.path(), &temperature_only);
        assert_eq!(gpu_for(dir.path(), now).unwrap().avg_watts, None);

        save_gpu(dir.path(), &GpuLog::default());
        assert!(!dir.path().join(GPU_FILE).exists());
    }

    #[test]
    fn a_log_the_environment_names_is_not_replaced() {
        let dir = Path::new(r"C:\cache");
        if inherited().is_none() {
            assert_eq!(own_log(dir), Some(dir.join(FILE)));
            assert_eq!(frames_path(dir), dir.join(FILE));
        } else {
            assert_eq!(own_log(dir), None);
            assert_ne!(frames_path(dir), dir.join(FILE));
        }
    }
}
