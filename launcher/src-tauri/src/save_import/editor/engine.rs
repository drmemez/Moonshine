//! Runs the bundled save engine: `python bridge.py <engine dir>`, one JSON
//! request on stdin and one reply on stdout. Windows builds ship their own
//! Python next to the app; Linux uses the system's python3.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};

// A save with every item picked runs a thousand or so changes, each a full pass over the save.
const TIMEOUT: Duration = Duration::from_secs(600);

pub struct Engine {
    python: PathBuf,
    python_args: Vec<String>,
    bridge: PathBuf,
    engine: PathBuf,
    cache: PathBuf,
    pyc: Option<PathBuf>,
}

fn bundled() -> Option<(PathBuf, PathBuf, Option<PathBuf>)> {
    let exe = std::env::current_exe().ok()?;
    let root = exe.parent()?.join("save-editor");
    let bridge = root.join("bridge.py");
    if bridge.is_file() {
        let python = root.join("python").join(if cfg!(windows) { "python.exe" } else { "bin/python3" });
        return Some((bridge, root.join("engine"), python.is_file().then_some(python)));
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bridge = repo.join("../save-editor/bridge.py");
    let engine = repo.join("../../third_party/save-garage/engine");
    (cfg!(debug_assertions) || std::env::var_os("MOONSHINE_SAVE_ENGINE_DEV").is_some())
        .then_some(())
        .filter(|_| bridge.is_file() && engine.is_dir())
        .map(|_| (bridge, engine, None))
}

fn system_pythons() -> Vec<(PathBuf, Vec<String>)> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("MOONSHINE_PYTHON") {
        out.push((PathBuf::from(p), Vec::new()));
    }
    if cfg!(windows) {
        out.push(("py".into(), vec!["-3".into()]));
        out.push(("python".into(), Vec::new()));
    } else {
        out.push(("python3".into(), Vec::new()));
    }
    out
}

/// Python's compiled-code cache. It trusts any file whose timestamps match the
/// source, so it lives in a folder only this user writes to, never in the data
/// folder, which may be on a shared drive. With no per-user folder to use,
/// nothing is cached.
fn pyc_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Moonshine"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .map(|d| d.join("moonshine"))
    };
    base.map(|b| b.join("save-editor-pyc"))
}

impl Engine {
    pub fn locate(data_dir: &Path) -> Result<Self> {
        let (bridge, engine, python) = bundled().context(
            "The save editor files are missing from this install. Reinstall Moonshine to get them back.",
        )?;
        let cache = data_dir.join("save-editor-cache");
        std::fs::create_dir_all(&cache)?;
        let _ = std::fs::remove_dir_all(cache.join("pyc"));
        let pyc = pyc_dir();
        let candidates = match python {
            Some(p) => vec![(p, Vec::new())],
            None => system_pythons(),
        };
        let mut last = None;
        for (python, python_args) in candidates {
            let probe = Self {
                python,
                python_args,
                bridge: bridge.clone(),
                engine: engine.clone(),
                cache: cache.clone(),
                pyc: pyc.clone(),
            };
            match probe.hello() {
                Ok(_) => return Ok(probe),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| anyhow::anyhow!("No Python found")).context(if cfg!(windows) {
            "The save editor could not start its Python. Reinstall Moonshine."
        } else {
            "The save editor needs Python 3.10 or newer. Install python3 from your distribution."
        }))
    }

    pub fn scratch(&self) -> Result<tempfile::TempDir> {
        Ok(tempfile::tempdir_in(&self.cache)?)
    }

    pub fn hello(&self) -> Result<serde_json::Value> {
        let reply = self.call(serde_json::json!({"op": "hello"}))?;
        let version = reply["python"].as_str().unwrap_or("");
        let mut parts = version.split('.').filter_map(|p| p.parse::<u32>().ok());
        let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        ensure!(major == 3 && minor >= 10, "Python {version} is too old; 3.10 or newer is needed.");
        Ok(reply)
    }

    pub fn call(&self, request: serde_json::Value) -> Result<serde_json::Value> {
        let mut cmd = Command::new(&self.python);
        cmd.args(&self.python_args)
            .arg("-I")
            .arg("-X")
            .arg("utf8")
            .args(match &self.pyc {
                Some(dir) => vec!["-X".into(), format!("pycache_prefix={}", dir.display())],
                None => vec!["-B".to_string()],
            })
            .arg(&self.bridge)
            .arg(&self.engine)
            .current_dir(&self.cache)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().with_context(|| format!("Starting {}", self.python.display()))?;
        child
            .stdin
            .take()
            .context("no stdin")?
            .write_all(&serde_json::to_vec(&request)?)?;
        let mut stdout = child.stdout.take().context("no stdout")?;
        let mut stderr = child.stderr.take().context("no stderr")?;
        let out = std::thread::spawn(move || {
            let mut b = Vec::new();
            stdout.read_to_end(&mut b).map(|_| b)
        });
        let err = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = stderr.read_to_end(&mut b);
            b
        });
        let start = Instant::now();
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if start.elapsed() > TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                bail!("The save editor took too long and was stopped. Nothing was written.");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let stdout = out.join().map_err(|_| anyhow::anyhow!("reader failed"))??;
        let stderr = err.join().unwrap_or_default();
        let reply: serde_json::Value = serde_json::from_slice(&stdout).with_context(|| {
            format!(
                "The save editor stopped unexpectedly: {}",
                String::from_utf8_lossy(&stderr).lines().last().unwrap_or("no output")
            )
        })?;
        if reply["ok"].as_bool() == Some(true) {
            return Ok(reply["result"].clone());
        }
        let e = &reply["error"];
        bail!(
            "{} ({})",
            e["detail"].as_str().unwrap_or("The save editor refused this change"),
            e["code"].as_str().unwrap_or("error")
        )
    }
}
