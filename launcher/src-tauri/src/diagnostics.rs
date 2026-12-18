//! A local, opt-in report. Never send logs, paths or settings in the issue URL.
mod redact;
#[cfg(test)]
mod tests;

use crate::{
    Config, Launcher, Reply, budget, hardware,
    process::{self, Kind, Line, crash::Crash},
    runtimes, settings, updater,
};
use redact::Redactor;
use serde::Serialize;
use std::{
    collections::VecDeque,
    fmt::Write,
    fs,
    io::{Read, Seek, SeekFrom, Write as _},
    path::{Path, PathBuf},
};
use tauri::{State, async_runtime};

// The repository disables blank issues. Use the bug form's actual field IDs.
pub(crate) const ISSUE_URL: &str = concat!(
    "https://github.com/drmemez/Moonshine/issues/new?template=bug_report.yml",
    "&title=The%20game%20closed%20unexpectedly",
    "&what=The%20game%20closed%20unexpectedly.%20See%20diagnostics%20below.",
    "&logs=Review%20and%20paste%20the%20copied%20diagnostics%20here."
);

const MAX_LINES: usize = 100;
const MAX_LINE_BYTES: usize = 4096;
const SOURCE_BYTES: usize = 12 * 1024;
const REPORT_BYTES: usize = 48 * 1024;
const UNKNOWN: &str = "unknown";

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Category {
    Launcher,
    Game,
    Shaders,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Info,
    Warn,
    Error,
}

// Keep stdout/stderr for older clients. Category identifies the product source.
#[derive(Clone, Serialize)]
pub(crate) struct LogEvent<'a> {
    #[serde(flatten)]
    line: &'a Line,
    category: Category,
    level: Level,
}

impl<'a> LogEvent<'a> {
    pub(crate) fn new(line: &'a Line, kind: Kind, failed: bool) -> Self {
        let text = line.text.trim_start();
        let trace = text
            .split_once(' ')
            .filter(|(stamp, _)| {
                stamp.ends_with('Z') && stamp.starts_with(|c: char| c.is_ascii_digit())
            })
            .map_or(text, |(_, rest)| rest.trim_start());
        let mut fields = trace.split_whitespace();
        let first = fields.next().unwrap_or("").trim_matches(['[', ']', ':']);
        let target = fields.next().unwrap_or("");
        let category = if line.source == "launcher" || kind == Kind::Profile {
            Category::Launcher
        } else if kind == Kind::Shaders
            || matches!(
                first,
                "PROGRESS" | "programs" | "containers" | "DXIL" | "replaced"
            )
            || target.starts_with("larp_shader")
            || target.starts_with("larp_gpu::shader")
            || target.starts_with("larp_gpu::pipeline")
        {
            Category::Shaders
        } else {
            Category::Game
        };
        // Tracing sends informational messages to stderr as well.
        let level = if failed
            || first.eq_ignore_ascii_case("error")
            || first.eq_ignore_ascii_case("fatal")
            || text.contains("panicked at ")
            || text.starts_with("Reading process output:")
            || text.starts_with("LLVM ERROR:")
            || text.starts_with("larp: unhandled exception ")
            || text.starts_with("larp: host GPU failure:")
            || text.starts_with("larp: windows commit limit reached")
            || text.starts_with("larp: unimplemented import ")
        {
            Level::Error
        } else if first.eq_ignore_ascii_case("warn")
            || first.eq_ignore_ascii_case("warning")
            || text.starts_with("larp: first-chance exception ")
            || (line.source == "launcher"
                && (text.starts_with("Skipped ") || text.contains(" is missing.")))
        {
            Level::Warn
        } else {
            Level::Info
        };
        Self {
            line,
            category,
            level,
        }
    }
}

// moonshine.log combines sessions and loses the operation kind. Retain bounded
// tails at the event producer so a busy source cannot evict another's errors.
#[derive(Clone, Default)]
pub(crate) struct History {
    lines: [VecDeque<String>; 3],
    crash: Option<Crash>,
}

impl History {
    pub(crate) fn last_crash(&self) -> Option<&Crash> {
        self.crash.as_ref()
    }

    pub(crate) fn record(&mut self, events: &[LogEvent<'_>], crash: Option<&Crash>) {
        if let Some(crash) = crash {
            self.crash = Some(crash.clone());
        }
        for event in events {
            let lines = &mut self.lines[event.category as usize];
            if lines.len() == MAX_LINES {
                lines.pop_front();
            }
            let line = event.line;
            let text = if line.text.len() > MAX_LINE_BYTES {
                "[oversized line omitted]"
            } else {
                &line.text
            };
            lines.push_back(format!("[{}] {text}", line.source));
        }
    }

    fn append_logs(&self, report: &mut String, scrub: &Redactor, count: usize) {
        for (name, lines) in ["Launcher", "Game", "Shaders"].into_iter().zip(&self.lines) {
            let _ = writeln!(report, "\n{name} (current session)");
            let mut remaining = SOURCE_BYTES;
            let mut tail = Vec::new();
            for text in lines.iter().rev().take(count.min(MAX_LINES)) {
                let line = scrub.line(text);
                if line.len() + 1 > remaining {
                    break;
                }
                remaining -= line.len() + 1;
                tail.push(line);
            }
            for line in tail.iter().rev() {
                let _ = writeln!(report, "{line}");
            }
        }
    }
}

#[tauri::command]
pub(crate) async fn build_diagnostics(
    state: State<'_, Launcher>,
    config: Config,
    lines_per_source: Option<usize>,
) -> Reply<String> {
    let base = state.base.clone();
    let history = state.runner.history.lock().unwrap().clone();
    async_runtime::spawn_blocking(move || {
        report(
            &config,
            &base,
            &history,
            lines_per_source.unwrap_or(40),
            &hardware::for_diagnostics(),
        )
    })
    .await
    .map_err(|_| "Could not build diagnostics.".to_owned())
}

/// How much of each log a support file keeps, from the end.
const SUPPORT_LOG_BYTES: u64 = 1 << 20;

/// The last `limit` bytes of a text file, from the first whole line.
fn tail_text(path: &Path, limit: u64) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(limit);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if start == 0 {
        return Some(text);
    }
    text.split_once('\n').map(|(_, rest)| rest.to_owned())
}

/// One zip with the report and the ends of the launcher and crash logs,
/// every line passed through the same redaction as copied diagnostics.
fn support_zip(config: &Config, base: &Path, history: &History, hw: &hardware::Hardware) -> anyhow::Result<PathBuf> {
    let scrub = Redactor::new(&config.paths, base);
    let logs = base.join("logs");
    fs::create_dir_all(&logs)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let path = logs.join(format!("moonshine-support-{stamp}.zip"));
    let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("diagnostics.txt", options)?;
    zip.write_all(report(config, base, history, MAX_LINES, hw).as_bytes())?;
    let data = &config.paths.data_dir;
    let sources = [
        ("moonshine.log", Some(logs.join("moonshine.log"))),
        ("crashes.log", data.is_absolute().then(|| data.join(crate::save_import::TITLE).join("crashes.log"))),
    ];
    for (name, source) in sources {
        let Some(text) = source.and_then(|path| tail_text(&path, SUPPORT_LOG_BYTES)) else {
            continue;
        };
        zip.start_file(name, options)?;
        for line in text.lines() {
            writeln!(zip, "{}", scrub.line(line))?;
        }
    }
    zip.finish()?;
    Ok(path)
}

#[tauri::command]
pub(crate) async fn save_support_file(state: State<'_, Launcher>, config: Config) -> Reply<String> {
    let base = state.base.clone();
    let history = state.runner.history.lock().unwrap().clone();
    async_runtime::spawn_blocking(move || {
        let path = support_zip(&config, &base, &history, &hardware::for_diagnostics()).map_err(|e| format!("{e:#}"))?;
        crate::open_directory(path.parent().unwrap_or(&base)).map_err(|e| format!("{e:#}"))?;
        Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    })
    .await
    .map_err(|_| "Could not save the support file.".to_owned())?
}

fn runtime_version<'a>(build: Option<&str>, launcher_build: &str, version: &'a str) -> &'a str {
    // Only a paired release stamp identifies the runtime's release version.
    if build == Some(launcher_build) && launcher_build != "dev" {
        version
    } else {
        UNKNOWN
    }
}

fn report(
    config: &Config,
    base: &Path,
    history: &History,
    count: usize,
    hw: &hardware::Hardware,
) -> String {
    let scrub = Redactor::new(&config.paths, base);
    let exe = &config.paths.larp_exe;
    let root = process::runtime_dir(exe).ok();
    let build = root.as_ref().and_then(|_| updater::installed_build_id(exe));
    let launcher_build = env!("MOONSHINE_BUILD_ID");
    let version = updater::CURRENT_VERSION;
    let runtime = runtime_version(build.as_deref(), launcher_build, version);
    let mut text = format!(
        "Moonshine diagnostics\nLauncher {version} (build {launcher_build})\nRuntime {runtime} (build {})\n\
         OS: {}\nGPU: {}\nVRAM (MiB): {}\nDriver: {}\nLogical cores: {}\nBattery: {}\n",
        build.as_deref().unwrap_or(UNKNOWN),
        scrub.line(&hw.os),
        scrub.line(hw.gpu.as_deref().unwrap_or(UNKNOWN)),
        hw.vram_bytes
            .map(|v| (v >> 20).to_string())
            .as_deref()
            .unwrap_or(UNKNOWN),
        hw.driver.as_deref().unwrap_or(UNKNOWN),
        hw.logical_cores,
        if hw.battery { "yes" } else { "no" },
    );
    // Never serialize Config or free-form paths. Launch choice strings must
    // pass the same allow-lists as Play. settings::load returns known choices.
    let data = &config.paths.data_dir;
    let saved = data
        .is_absolute()
        .then(|| settings::load(data).ok())
        .flatten();
    if config.validate().is_ok() {
        let opt = &config.launch;
        let fit = budget::evaluate_config_fit(
            hw,
            config,
            saved.as_ref().unwrap_or(&settings::Values::new()),
        );
        if fit.verdict != "fits" {
            let mut active = Vec::new();
            for segment in &fit.segments {
                let key = segment.id;
                let value = match key {
                    "console" => Some(&opt.console),
                    "resolution" => Some(&opt.resolution),
                    _ => saved.as_ref().and_then(|s| s.get(key)),
                };
                #[cfg(target_os = "linux")]
                let value = config.linux.pins.get(key).or(value);
                active.push(match value.map_or("default", String::as_str) {
                    "on" => key.to_owned(),
                    value => format!("{key}={value}"),
                });
            }
            if fit.flagged_controls.contains(&"dlssPreset") {
                active.push(format!("dlss_preset={}", opt.dlss_preset));
            }
            if fit.flagged_controls.contains(&"dlssInt8") {
                active.push(format!("dlss_int8={}", opt.dlss_int8));
            }
            let memory = format!(
                "est. {} / {} GB usable on {} GB",
                fit.estimated_gb, fit.budget_gb, fit.total_vram_gb
            );
            let _ = writeln!(
                text,
                "Config fit: {} ({memory} {}; active: {})",
                fit.verdict,
                fit.arch,
                active.join(", ")
            );
        }
        let launch = serde_json::json!({
            "configFit": fit,
            "console": opt.console, "resolution": opt.resolution, "rt": opt.rt,
            "dlssPreset": opt.dlss_preset, "dlssInt8": opt.dlss_int8,
            "useMfgUnlocker": opt.use_mfg_unlocker, "asyncCompute": opt.async_compute,
            "disableNativeMods": opt.disable_native_mods, "prepareMode": opt.prepare_mode,
            "lazyPipelines": opt.lazy_pipelines, "gpuCrashDiagnostics": opt.gpu_crash_diagnostics,
            "vsync": opt.vsync, "allowTearing": opt.allow_tearing, "ultrawide": opt.ultrawide,
            "mipBias": opt.mip_bias, "streamBudget": opt.stream_budget, "cardBudget": opt.card_budget,
            "keptMipsMb": opt.kept_mips_mb, "subrenderWorkers": opt.subrender_workers,
            "menuFps": opt.menu_fps, "backgroundFps": opt.background_fps, "frameQueue": opt.frame_queue, "inputWake": opt.input_wake, "antiLag2": opt.anti_lag2, "oneDie": opt.one_die, "amdGlass": opt.amd_glass, "keepPipelines": opt.keep_pipelines,
        });
        let _ = writeln!(text, "Current launch settings: {launch}");
    } else {
        text.push_str("Current launch settings: unavailable\n");
    }
    let saved = saved.and_then(|values| serde_json::to_string(&values).ok());
    let _ = writeln!(
        text,
        "Saved game overrides: {}",
        saved.as_deref().unwrap_or(UNKNOWN)
    );
    text.push_str("Runtime verification:\n");
    if let Some(root) = root {
        for status in runtimes::list(Some(&root)) {
            let _ = writeln!(text, "{}", status.verification());
        }
    } else {
        text.push_str("unavailable\n");
    }
    let crash = history
        .last_crash()
        .and_then(|c| serde_json::to_string(c).ok());
    let _ = writeln!(
        text,
        "Last Play failure (current session): {}",
        crash.map(|c| scrub.line(&c)).as_deref().unwrap_or("none")
    );
    history.append_logs(&mut text, &scrub, count);
    text.truncate(text.floor_char_boundary(REPORT_BYTES));
    text
}
