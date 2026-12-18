//! Story moves the running game carries out itself. ViceHook (MIT, github.com/0x000NULL/vicehook) drives the
//! game's own story runner from its console; its control pipe takes the same console lines from here. A jump or
//! pass done this way runs the missions' own scripts, so safehouses, phone apps, contacts and objectives come out
//! the way playing would leave them, and the game writes the save itself.

use super::commands::{change, read};
use crate::config::Config;
use crate::Launcher;
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use tauri::State;

mod starts;
mod storylist;

const PIPE: &str = r"\\.\pipe\ViceHook";
const VERSION: &str = "0.14.2";
const ZIP_URL: &str =
    "https://github.com/0x000NULL/vicehook/releases/download/v0.14.2/ViceHook-0.14.2-windows-x64.zip";
const ZIP_SHA256: &str = "4f49292fbbd9d245a2abe21ee5958385a3c66d6228f0fe56c822621a4e96fc9e";
const ZIP_MAX: u64 = 32 * 1024 * 1024;
/// Files taken from the release zip, and where they go in the mods folder. Only the hook: the launcher is its
/// menu, so ViceMenu (a few ms a frame in game) is left out.
const FILES: &[(&str, &str)] = &[
    ("bin/ViceHook.dll", "ViceHook.dll"),
    ("LICENSE", "ViceHook-licence/LICENSE"),
    ("NOTICE.md", "ViceHook-licence/NOTICE.md"),
];
const NOT_RUNNING: &str = "The game isn't running with the game link yet. Start the game with Play, load your save and wait until you can move.";
const ANSWER_WAIT: Duration = Duration::from_secs(20);

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkStatus {
    /// ViceHook.dll is in the mods folder the game loads.
    installed: bool,
    /// ViceHook.ini has its control pipe on.
    link_on: bool,
    /// The running game answered on the pipe.
    connected: bool,
    /// The game's story runner was found.
    story_ready: bool,
    /// Story nodes running now, as ViceHook prints them (8 hex digits).
    active: Vec<String>,
    /// A story jump is still running.
    busy: bool,
    /// Why the game couldn't be reached or read, when it couldn't.
    problem: Option<String>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Answer {
    ok: bool,
    lines: Vec<String>,
}

fn mods_dir(config: &Config) -> Result<PathBuf> {
    crate::mods::default_dir(config)
}

fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(name))
    })
}

/// Whether the ini turns the pipe on: `on = 1` inside `[pipe]`.
fn pipe_on(ini: &str) -> bool {
    let mut section = String::new();
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_matches(|c| c == '[' || c == ']').trim().to_ascii_lowercase();
        } else if section == "pipe" {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case("on") {
                    return v.trim() == "1";
                }
            }
        }
    }
    false
}

/// The ini with `[pipe] on = 1`, keeping every other line.
fn with_pipe_on(ini: &str) -> String {
    let mut out = Vec::new();
    let mut done = false;
    let mut in_pipe = false;
    for line in ini.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            if in_pipe && !done {
                out.push("on = 1".to_owned());
                done = true;
            }
            in_pipe = t.trim_matches(|c| c == '[' || c == ']').trim().eq_ignore_ascii_case("pipe");
            out.push(line.to_owned());
            continue;
        }
        if in_pipe && t.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("on")) {
            if !done {
                out.push("on = 1".to_owned());
                done = true;
            }
            continue;
        }
        out.push(line.to_owned());
    }
    if in_pipe && !done {
        out.push("on = 1".to_owned());
        done = true;
    }
    if !done {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push("[pipe]".to_owned());
        out.push("on = 1".to_owned());
    }
    out.join("\r\n") + "\r\n"
}

fn turn_link_on(dir: &Path) -> Result<()> {
    let path = find(dir, "ViceHook.ini").unwrap_or_else(|| dir.join("ViceHook.ini"));
    let old = fs::read_to_string(&path).unwrap_or_default();
    if pipe_on(&old) {
        return Ok(());
    }
    fs::write(&path, with_pipe_on(&old)).with_context(|| format!("Could not write {}", path.display()))
}

fn download() -> Result<Vec<u8>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("Moonshine")
        .build()?;
    let response = client
        .get(ZIP_URL)
        .send()
        .context("Could not reach GitHub. Check your connection and try again.")?;
    if !response.status().is_success() {
        bail!("GitHub answered {}. Try again later.", response.status());
    }
    let mut body = Vec::new();
    response.take(ZIP_MAX + 1).read_to_end(&mut body)?;
    ensure!(
        format!("{:x}", Sha256::digest(&body)) == ZIP_SHA256,
        "The downloaded file is not the expected ViceHook {VERSION}, so it was not used."
    );
    Ok(body)
}

fn install_from(zip: &[u8], dir: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))?;
    let present = find(dir, "ViceHook.dll").is_some();
    for (inside, to) in FILES {
        let dest = dir.join(to);
        // A ViceHook the player already has (maybe newer, maybe another mod's) is kept as it is.
        if present && to.eq_ignore_ascii_case("ViceHook.dll") {
            continue;
        }

        let mut entry = archive.by_name(inside).with_context(|| format!("{inside} is missing from the download"))?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let part = dest.with_extension("part");
        fs::write(&part, &bytes)?;
        fs::rename(&part, &dest).with_context(|| format!("Could not put {} in the mods folder", dest.display()))?;
    }
    turn_link_on(dir)
}

/// The runtime's folder, where it reads the status it shows over the game (`story-status.txt`).
static RUNTIME_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn remember_runtime(config: &Config) {
    if let Some(dir) = Path::new(&config.paths.larp_exe).parent().filter(|d| !d.as_os_str().is_empty()) {
        *RUNTIME_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.to_path_buf());
    }
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    state: String,
    title: String,
    lines: Vec<String>,
    at: u64,
}

static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);

/// What a story move or a restore is doing, for the launcher and for the panel in the game. `state` is working,
/// done or failed; `line` is added to the log, `title` replaces the heading when it isn't empty.
pub(crate) fn report(state: &str, title: &str, line: Option<&str>) {
    let mut guard = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    let p = guard.get_or_insert_with(Progress::default);
    if state == "working" && p.state != "working" {
        p.lines.clear();
    }
    p.state = state.to_owned();
    if !title.is_empty() {
        p.title = title.chars().take(120).collect();
    }
    if let Some(line) = line {
        p.lines.push(line.chars().filter(|c| !c.is_control()).take(200).collect());
        let over = p.lines.len().saturating_sub(40);
        p.lines.drain(..over);
    }
    p.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let shown = p.clone();
    drop(guard);
    let dir = RUNTIME_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(dir) = dir {
        let mut text = format!("{}\n{}\n{}\n", shown.state, shown.at, shown.title);
        for line in &shown.lines {
            text.push_str(line);
            text.push('\n');
        }
        let part = dir.join("story-status.part");
        if fs::write(&part, text).is_ok() {
            let _ = fs::rename(&part, dir.join("story-status.txt"));
        }
    }
}

#[tauri::command]
pub(crate) fn live_progress() -> Option<Progress> {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub(crate) fn live_report(config: Config, state: String, title: String, line: Option<String>) {
    remember_runtime(&config);
    report(&state, &title, line.as_deref());
}

/// Where ViceHook.dll was last found; the folder its console reads `ViceConsole.run` from.
static CONSOLE_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn remember_console(dir: &Path) {
    if let Some(dll) = find(dir, "ViceHook.dll") {
        *CONSOLE_DIR.lock().unwrap_or_else(|e| e.into_inner()) = dll.parent().map(Path::to_path_buf);
    }
}

/// ViceHook's own commands run from the pipe. A game function does not: the pipe is served on the game's update
/// thread but outside any script, and ViceHook refuses natives there ("called outside a script fiber"). Its console
/// script does run lines from `ViceConsole.run` inside a script, so natives go that way and their answers are read
/// back from `ViceConsole.log`.
fn call(line: &str) -> Result<Answer> {
    if line.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case("flow")) {
        call_pipe(line)
    } else {
        call_in_script(line)
    }
}

fn call_in_script(line: &str) -> Result<Answer> {
    let dir = CONSOLE_DIR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .context("Check the game link first, so Moonshine knows where ViceHook is.")?;
    let log = dir.join("ViceConsole.log");
    let from = fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
    fs::write(dir.join("ViceConsole.run"), format!("{line}\n")).context("Could not hand the line to ViceHook")?;
    let asked = format!("> {line}");
    let deadline = std::time::Instant::now() + ANSWER_WAIT;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(lines) = answer_in_log(&log, from, &asked) {
            // A call can print more than one line in the same frame.
            std::thread::sleep(Duration::from_millis(150));
            let lines = answer_in_log(&log, from, &asked).unwrap_or(lines);
            return Ok(Answer { ok: !lines.iter().any(|l| l.contains("refused") || l.starts_with("unknown")), lines });
        }
        if std::time::Instant::now() > deadline {
            bail!("The game didn't run the line. Unpause it and make sure it isn't loading, then try again.");
        }
    }
}

/// The lines printed after `asked` in what the log gained since `from`, once there is at least one.
fn answer_in_log(log: &Path, from: u64, asked: &str) -> Option<Vec<String>> {
    let bytes = fs::read(log).ok()?;
    let from = if (bytes.len() as u64) < from { 0 } else { from as usize };
    let text = String::from_utf8_lossy(&bytes[from..]);
    answer_after(&text, asked)
}

fn answer_after(text: &str, asked: &str) -> Option<Vec<String>> {
    let body = |l: &str| match l.strip_prefix('[') {
        Some(rest) => rest.split_once("] ").map_or(l.to_owned(), |(_, b)| b.to_owned()),
        None => l.to_owned(),
    };
    let lines: Vec<String> = text.lines().map(body).collect();
    let at = lines.iter().position(|l| l == asked)?;
    let answer: Vec<String> = lines[at + 1..].iter().take_while(|l| !l.starts_with("> ")).cloned().collect();
    (!answer.is_empty()).then_some(answer)
}

/// One console line over the pipe, answered with ViceHook's one line of JSON.
fn call_pipe(line: &str) -> Result<Answer> {
    let line = line.to_owned();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(call_now(&line));
    });
    rx.recv_timeout(ANSWER_WAIT)
        .unwrap_or_else(|_| Err(anyhow!("The game didn't answer. Unpause it and make sure it isn't loading, then try again.")))
}

fn call_now(line: &str) -> Result<Answer> {
    const PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    let pipe = loop {
        match fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(PIPE_BUSY) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => bail!(NOT_RUNNING),
        }
    };
    (&pipe).write_all(format!("{line}\n").as_bytes())?;
    (&pipe).flush()?;
    let mut text = String::new();
    BufReader::new(&pipe).read_line(&mut text)?;
    parse_answer(&text)
}

fn parse_answer(text: &str) -> Result<Answer> {
    let v: serde_json::Value =
        serde_json::from_str(text.trim()).context("The game link sent an answer Moonshine can't read")?;
    Ok(Answer {
        ok: v["ok"].as_bool().unwrap_or(false),
        lines: v["lines"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
    })
}

/// The node ids `flow active` lists: its lines of 8-digit hex ids after the two header lines.
fn active_nodes(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| !l.is_empty() && l.split_whitespace().all(|w| w.len() == 8 && w.chars().all(|c| c.is_ascii_hexdigit())))
        .flat_map(|l| l.split_whitespace().map(str::to_ascii_uppercase))
        .collect()
}

/// `busy N` on the `flow ctl` line, when the controller could be read.
fn busy_of(lines: &[String]) -> Option<bool> {
    lines.iter().find_map(|l| {
        let rest = l.strip_prefix("controller ")?;
        let after = rest.split("  busy ").nth(1)?;
        after.split_whitespace().next()?.parse::<u8>().ok().map(|b| b != 0)
    })
}

/// A story step as the launcher's `m{node}` mission id (decimal) or as ViceHook's 8 hex digits; ViceHook takes the
/// hex form.
fn node_of(mission: &str) -> Result<String> {
    let n: Option<u32> = match mission.strip_prefix('m') {
        Some(d) => d.parse().ok(),
        None if mission.len() == 8 => u32::from_str_radix(mission, 16).ok(),
        None => None,
    };
    let n = n.with_context(|| format!("{mission} is not a story mission"))?;
    Ok(format!("{n:08X}"))
}

/// Story steps ViceHook sends the discovery and stats messages for itself when it passes them (its `contentName`
/// table, the chain from Lab Fees to chapter 2). The launcher sends them for every other step.
const NAMED_BY_VICEHOOK: [u32; 20] = [
    0xBE16EF50, 0x3A0F4AB6, 0x8D1D5CB9, 0x2BDCBCCF, 0xCF59487D, 0x82F71C77, 0x76020812, 0x286E9662, 0x018E507B,
    0xEA7EAE22, 0xCD5BE500, 0x9958F01A, 0x8A13EAEB, 0xC0247E09, 0x25012A4D, 0xC86B8CD3, 0x57992DCC, 0x9FD70CAD,
    0x553AED00, 0xA03CE927,
];
/// What the game's own story jump sends for a passed mission (17CA1D94 f_124BBA): the Discovery bit, which fills in
/// the map and the mission's entry, then the stats bus, whose result follows a frame later.
const DISCOVERY: &str = "0xF7049FB4CE6EA969";
const STATS_PASS: &str = "0xB3482A05B38622A2";
const STATS_RESULT: &str = "0xD247C0815238CA93";
/// CHANGE_PLAYER_PED: the game's own lead switch moves the player into the other lead this way.
const CHANGE_PLAYER_PED: &str = "_0x0AB768C90340657C";

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoryStep {
    node: String,
    title: &'static str,
    kind: &'static str,
    /// Chapter as the game's own list counts it: the prologue is chapter 1.
    chapter: u8,
    order: u16,
    /// It starts the moment its node comes on, so it has to be armed before the pass that leads to it.
    self_start: bool,
    /// Where the mission starts in the world, when known.
    start: Option<[f32; 3]>,
}

/// How long a step on the way may wait by itself before its exit is taken for it: the game's own steps (a switch,
/// a schedule, a join) finish within a few frames, and the ones still waiting after this are gates such as a drive,
/// a text or the time of day.
const PATIENCE: Duration = Duration::from_secs(4);
const STEP_LIMIT: Duration = Duration::from_secs(40);

/// Takes the story from `from` (active, just jumped to) to `to` through every step that has to finish first, so the
/// game runs what a jump would skip: the lead switch, the schedules, the place. A join waits for all its branches,
/// so every branch that leads into `to` is followed, not only the shortest. A step that keeps waiting gets its exits
/// posted, as it does itself when it completes.
#[tauri::command]
pub(crate) async fn live_story_drive(config: Config, from: String, to: String) -> crate::Reply<Answer> {
    read(move || {
        let story = crate::story::load(&config.paths.game_dir)?;
        let from = u32::from_str_radix(&node_of(&from)?, 16)?;
        let to = u32::from_str_radix(&node_of(&to)?, 16)?;
        let needed = story.needed(from, to);
        ensure!(!needed.is_empty(), "The game's story has no way from that mission to this one.");
        report("working", "", Some(&format!("{} steps lead into it", needed.len())));
        // Missions on the way that start by themselves would pause the story mid-move: armed, ViceHook passes each
        // the frame it comes on, before it starts. It drops the steps that aren't missions.
        let arm: Vec<String> = needed.iter().map(|n| format!("{:08X}", n.0)).collect();
        let _ = call(&format!("flow arm {}", arm.join(" ")));
        let result = drive(from, &needed, to, active_set);
        let _ = call("flow arm clear");
        result
    })
    .await
}

/// joaat("completed"), the exit a mission takes when it is passed.
const COMPLETED: u32 = 0x362E_5B2F;

fn active_set() -> Result<HashSet<u32>> {
    let answer = call("flow active 3000")?;
    ensure!(answer.ok, "{}", answer.lines.last().cloned().unwrap_or_default());
    Ok(active_nodes(&answer.lines).iter().filter_map(|h| u32::from_str_radix(h, 16).ok()).collect())
}

fn drive(
    from: u32,
    needed: &[(u32, Vec<u32>)],
    to: u32,
    active: impl Fn() -> Result<HashSet<u32>>,
) -> Result<Answer> {
    let mut lines = Vec::new();
    let mut first_seen: HashMap<u32, std::time::Instant> = HashMap::new();
    let mut posted: HashSet<u32> = HashSet::new();
    let mut moved = std::time::Instant::now();
    let mut last: Vec<u32> = Vec::new();
    let total = needed.len();
    loop {
        let now = active()?;
        if now.contains(&to) {
            report("working", "", Some(&format!("Reached the mission after {} of {total} steps were moved on", posted.len())));
            return Ok(Answer { ok: true, lines });
        }
        let mut waiting: Vec<u32> = needed.iter().map(|n| n.0).filter(|n| now.contains(n)).collect();
        waiting.sort_unstable();
        if waiting != last {
            last = waiting.clone();
            moved = std::time::Instant::now();
        }
        first_seen.retain(|n, _| now.contains(n));
        for (node, ports) in needed {
            if !now.contains(node) || posted.contains(node) {
                continue;
            }
            let since = *first_seen.entry(*node).or_insert_with(std::time::Instant::now);
            if *node != from && since.elapsed() < PATIENCE {
                continue;
            }
            // A mission on the way is passed as a mission end passes it (its stats and map entry come with it), when
            // its way on is "completed"; anything else gets its exits posted.
            let passed = ports.contains(&COMPLETED) && call(&format!("flow pass {node:08X} 0"))?.ok;
            let mut went = passed;
            if !passed {
                for port in ports {
                    let answer = call(&format!("flow post {node:08X} 0x{port:08X}"))?;
                    if paused(&answer.lines) {
                        bail!(MISSION_RUNNING);
                    }
                    went |= answer.ok;
                }
            }
            if !went {
                // Refused for now (the runner was between ticks or on another script thread): tried again next look.
                continue;
            }
            posted.insert(*node);
            let done = format!("{node:08X} {} ({} of {total})", if passed { "passed" } else { "moved on" }, posted.len());
            report("working", "", Some(&done));
            lines.push(done);
        }
        ensure!(
            moved.elapsed() < STEP_LIMIT,
            "The story stopped at {} and did not go on.",
            last.iter().map(|n| format!("{n:08X}")).collect::<Vec<_>>().join(", ")
        );
        std::thread::sleep(Duration::from_millis(1000));
    }
}

/// Every story step in story order, the list the in-game tools work from.
#[tauri::command]
pub(crate) fn live_story_list() -> Vec<StoryStep> {
    storylist::STORY
        .iter()
        .map(|&(node, title, kind, chapter, order, self_start)| StoryStep {
            node: format!("{node:08X}"),
            title,
            kind,
            chapter,
            order,
            self_start,
            start: start_of(title),
        })
        .collect()
}

fn start_of(title: &str) -> Option<[f32; 3]> {
    if title.is_empty() {
        return None;
    }
    starts::STARTS.iter().find(|s| s.0.eq_ignore_ascii_case(title)).map(|&(_, x, y, z)| [x, y, z])
}

/// The story steps the game has finished, 8 hex digits each.
#[tauri::command]
pub(crate) async fn live_story_finished() -> crate::Reply<Vec<String>> {
    read(|| {
        let answer = call("flow finished 100000")?;
        ensure!(answer.ok, "{}", answer.lines.last().cloned().unwrap_or_default());
        Ok(active_nodes(&answer.lines))
    })
    .await
}

/// Sends the discovery and stats messages for passed story steps ViceHook doesn't name, so the map and the
/// mission entries fill in as if each had been played. Returns how many steps got them.
#[tauri::command]
pub(crate) async fn live_story_reveal(config: Config, missions: Vec<String>) -> crate::Reply<usize> {
    read(move || {
        let story = crate::story::load(&config.paths.game_dir)?;
        let names = reveal_names(&missions, |node| story.content_name(node))?;
        for &name in &names {
            call(&format!("call {DISCOVERY} {name} 7"))?;
            call(&format!("call {STATS_PASS} {name}"))?;
        }
        if !names.is_empty() {
            // The stats result goes a frame after the pass message, as the game's jump sends it.
            std::thread::sleep(Duration::from_millis(250));
        }
        for &name in &names {
            call(&format!("call {STATS_RESULT} {name} 1 0"))?;
        }
        Ok(names.len())
    })
    .await
}

fn reveal_names(missions: &[String], name_of: impl Fn(u32) -> Option<u32>) -> Result<Vec<u32>> {
    let mut names = Vec::new();
    for m in missions {
        let node = u32::from_str_radix(&node_of(m)?, 16)?;
        if NAMED_BY_VICEHOOK.contains(&node) {
            continue;
        }
        if let Some(name) = name_of(node) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

/// `$N` of a console answer such as `$4 = entity 1:2`, and whether it is an empty entity.
fn result_ref(answer: &Answer) -> Option<(String, bool)> {
    let line = answer.lines.iter().rev().find(|l| l.starts_with('$'))?;
    let (id, value) = line.split_once(" = ")?;
    Some((id.trim().to_owned(), value.trim() == "none"))
}

/// The two leads' character hashes, as `VI_GET_PLAYER_CHARACTER_HASH` gives them and story saves keep them.
const JASON: u32 = 0x072B_3FF4;
const LUCIA: u32 = 0xD058_819F;

/// The value of the last `$N = value` line, an int the console prints signed.
fn result_hash(answer: &Answer) -> Option<u32> {
    let line = answer.lines.iter().rev().find(|l| l.starts_with('$'))?;
    let value = line.split_once(" = ")?.1.trim();
    match value.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => value.parse::<i64>().ok().map(|v| v as u32),
    }
}

fn lead_now() -> Result<u32> {
    let (player, _) = result_ref(&call("GET_PLAYER_INDEX")?).context("The game did not give the player.")?;
    result_hash(&call(&format!("VI_GET_PLAYER_CHARACTER_HASH {player}"))?).context("The game did not say who you are playing.")
}

fn switch_lead() -> Result<Answer> {
    let in_car = call("IS_PED_IN_ANY_VEHICLE me false false false")?;
    ensure!(
        !in_car.lines.iter().any(|l| l.ends_with("= true")),
        "Get out of the vehicle first, then switch."
    );
    let (other, none) = result_ref(&call("VI_GET_SECONDARY_PLAYER_PED")?)
        .context("The game did not say where the other character is.")?;
    ensure!(!none, "The other character isn't in the world right now. The story brings them in when a mission needs them.");
    // The game swaps only to a lead that has finished streaming in; right after a story move that can take a moment.
    for _ in 0..20 {
        let ready = call(&format!("{READY_FOR_SWITCH} {other}"))?;
        if ready.lines.iter().any(|l| l.ends_with("= true")) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let (player, _) = result_ref(&call("GET_PLAYER_INDEX")?).context("The game did not give the player.")?;
    call(&format!("{CHANGE_PLAYER_PED} {player} {other} false false false"))
}

const READY_FOR_SWITCH: &str = "_0x317FC19343F91A7B";

/// Puts the player in the other lead, the way the game's own lead switch does.
#[tauri::command]
pub(crate) async fn live_switch_character() -> crate::Reply<Answer> {
    read(switch_lead).await
}

/// Makes `lead` ("jason" or "lucia") the player, switching only when the other one is playing.
#[tauri::command]
pub(crate) async fn live_set_lead(lead: String) -> crate::Reply<Answer> {
    read(move || {
        let want = match lead.as_str() {
            "jason" => JASON,
            "lucia" => LUCIA,
            _ => bail!("{lead} is not one of the leads"),
        };
        if lead_now()? == want {
            return Ok(Answer { ok: true, lines: vec![format!("already {lead}")] });
        }
        switch_lead()
    })
    .await
}

/// Puts the player at a mission's start point.
#[tauri::command]
pub(crate) async fn live_go_to_start(title: String) -> crate::Reply<Answer> {
    read(move || {
        let [x, y, z] = start_of(&title).with_context(|| format!("Moonshine doesn't know where {title} starts."))?;
        call(&format!("SET_ENTITY_COORDS me {x} {y} {z} false false false false -1.0"))
    })
    .await
}

/// Read-only story tools: the flow's state, the armed list; and clearing what is armed.
#[tauri::command]
pub(crate) async fn live_story_tool(what: String) -> crate::Reply<Answer> {
    read(move || {
        let line = match what.as_str() {
            "status" => "flow",
            "armed" => "flow arm",
            "clear" => "flow arm clear",
            _ => bail!("{what} is not a story tool"),
        };
        call(line)
    })
    .await
}

fn status_now(config: &Config) -> LinkStatus {
    let mut s = LinkStatus::default();
    remember_runtime(config);
    let Ok(dir) = mods_dir(config) else {
        s.problem = Some("Choose the Moonshine core in Settings first.".into());
        return s;
    };
    s.installed = find(&dir, "ViceHook.dll").is_some();
    remember_console(&dir);
    s.link_on = find(&dir, "ViceHook.ini").and_then(|p| fs::read_to_string(p).ok()).is_some_and(|t| pipe_on(&t));
    if !s.installed || !s.link_on {
        return s;
    }
    match call("flow active 3000") {
        Ok(a) => {
            s.connected = true;
            s.story_ready = a.ok;
            s.active = active_nodes(&a.lines);
            if !a.ok {
                s.problem = a.lines.last().cloned();
            }
        }
        Err(e) => s.problem = Some(format!("{e:#}")),
    }
    if s.story_ready {
        if let Ok(a) = call("flow ctl") {
            s.busy = busy_of(&a.lines).unwrap_or(false);
        }
    }
    s
}

#[tauri::command]
pub(crate) async fn live_story_status(config: Config) -> crate::Reply<LinkStatus> {
    read(move || Ok(status_now(&config))).await
}

#[tauri::command]
pub(crate) async fn live_story_install(state: State<'_, Launcher>, config: Config) -> crate::Reply<LinkStatus> {
    change(state, "Close the game before installing the game link.", move || {
        let dir = mods_dir(&config)?;
        fs::create_dir_all(&dir)?;
        if find(&dir, "ViceHook.dll").is_none() {
            install_from(&download()?, &dir)?;
        } else {
            turn_link_on(&dir)?;
        }
        Ok(status_now(&config))
    })
    .await
}

/// Hands the game every mission on the way to a target, to pass each one the moment it is active and waiting,
/// missions that start by themselves included. ViceHook's notes: passing missions in order left a clean save the
/// game wrote itself (Lab Fees to chapter 2), where its `flow jump` dropped older finished steps, reset
/// per-mission stats and could leave the cash at $0. An empty list clears what is armed.
#[tauri::command]
pub(crate) async fn live_story_arm(missions: Vec<String>) -> crate::Reply<Answer> {
    read(move || call(&arm_line(&missions)?)).await
}

fn arm_line(missions: &[String]) -> Result<String> {
    if missions.is_empty() {
        return Ok("flow arm clear".into());
    }
    let nodes = missions.iter().map(|m| node_of(m)).collect::<Result<Vec<_>>>()?;
    Ok(format!("flow arm {}", nodes.join(" ")))
}

/// The page recognises this answer and offers to jump past the running mission instead.
const MISSION_RUNNING: &str = "A mission is running in the game.";

/// A mission in progress pauses the story runner. ViceHook checks that before anything else in a pass, so a pass
/// with a result code no node takes is answered "paused" or refused for its code, and changes nothing either way.
fn mission_running() -> Result<bool> {
    let list = call("flow active 5")?;
    let Some(node) = active_nodes(&list.lines).into_iter().next() else {
        return Ok(false);
    };
    let probe = call(&format!("flow pass {node} 99"))?;
    Ok(paused(&probe.lines))
}

fn paused(lines: &[String]) -> bool {
    lines.iter().any(|l| l.contains("runner is paused"))
}

/// Passes a mission on offer now, as finishing it would.
#[tauri::command]
pub(crate) async fn live_story_pass(mission: String) -> crate::Reply<Answer> {
    read(move || {
        let node = node_of(&mission)?;
        ensure!(!mission_running()?, MISSION_RUNNING);
        call(&format!("flow pass {node} 0"))
    })
    .await
}

/// The game's own story jump to a mission: it runs over a few seconds of frames, sets up everything before it the
/// way the game's chapter select would, and leaves the mission on offer. Passing every mission on the way can't do
/// that, because most missions only start when the player walks into them. From inside a mission the jump still
/// lands, but the old mission's script can keep running until the save the jump leaves behind is loaded, so that
/// needs `anyway`.
#[tauri::command]
pub(crate) async fn live_story_jump(mission: String, anyway: bool) -> crate::Reply<Answer> {
    read(move || {
        let node = node_of(&mission)?;
        ensure!(anyway || !mission_running()?, MISSION_RUNNING);
        call(&format!("flow jump {node}"))
    })
    .await
}

/// The game's own autosave, as its free-roam autosave queues it.
#[tauri::command]
pub(crate) async fn live_save_now() -> crate::Reply<Answer> {
    read(|| call("_QUEUE_SAVEGAME_OPERATION 0")).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pipe_setting_is_found_and_added() {
        assert!(!pipe_on(""));
        assert!(pipe_on("[pipe]\non = 1\n"));
        assert!(!pipe_on("[keys]\non = 1\n[pipe]\non = 0\n"));
        let added = with_pipe_on("; keys\r\n[keys]\r\nmenu = 115\r\n");
        assert!(pipe_on(&added));
        assert!(added.contains("menu = 115"));
        let flipped = with_pipe_on("[pipe]\non = 0\nother = 2\n[keys]\nmenu = 1\n");
        assert!(pipe_on(&flipped));
        assert!(flipped.contains("other = 2") && flipped.contains("menu = 1"));
        assert_eq!(flipped.matches("on = ").count(), 1);
    }

    #[test]
    fn a_drive_that_the_game_runs_by_itself_takes_no_step_for_it() {
        let answer = drive(0xA, &[(0xA, vec![1]), (0xB, vec![2])], 0xC, || Ok(HashSet::from([0xC]))).unwrap();
        assert!(answer.ok);
        assert!(answer.lines.is_empty());
    }

    #[test]
    fn script_answers_are_read_from_the_log() {
        let log = "[2026-12-17 22:00:47] > GET_PLAYER_INDEX\n[2026-12-17 22:00:47] $27 = 0\n[2026-12-17 22:00:47] > VI_GET_SECONDARY_PLAYER_PED\n[2026-12-17 22:00:47] $28 = none\n";
        assert_eq!(answer_after(log, "> GET_PLAYER_INDEX"), Some(vec!["$27 = 0".to_owned()]));
        assert_eq!(answer_after(log, "> VI_GET_SECONDARY_PLAYER_PED"), Some(vec!["$28 = none".to_owned()]));
        assert_eq!(answer_after("[t] > SET_ENTITY_COORDS me 1 2 3\n", "> SET_ENTITY_COORDS me 1 2 3"), None);
    }

    #[test]
    fn answers_are_read() {
        let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let a = parse_answer(r#"{"ok":true,"lines":["a","b"]}"#).unwrap();
        assert!(a.ok && a.lines == ["a", "b"]);
        let act = active_nodes(&lines(&[
            "program 08D17348  runner type rec 1 (hash 2)  state rec 3  provider rec 4",
            "runner 1  state 2  active nodes 3  (runners: 1; the biggest is used)",
            "2C0933CE a0e1218e 00000001 ",
        ]));
        assert_eq!(act, ["2C0933CE", "A0E1218E", "00000001"]);
        assert_eq!(busy_of(&lines(&["controller 7FF  busy 1  +57 0  +58 0  IsRunning true"])), Some(true));
        assert_eq!(busy_of(&lines(&["controller 7FF  busy 0  +57 0"])), Some(false));
        assert_eq!(busy_of(&lines(&["no controller"])), None);
        let answer = |line: &str| Answer { ok: true, lines: lines(&[line]) };
        assert_eq!(result_hash(&answer("$1 = 120274932")), Some(JASON));
        assert_eq!(result_hash(&answer("$2 = -799506017")), Some(LUCIA));
        assert_eq!(result_hash(&answer("$3 = 0xD058819F")), Some(LUCIA));
        assert!(paused(&lines(&["node 1", "the runner is paused (a mission is probably in progress): refused, nothing done"])));
        assert!(!paused(&lines(&["code 99 is not valid for a 0x5CCD7730 node: it would store a result and post no port; refused, nothing done"])));
        assert_eq!(node_of("m738800590").unwrap(), "2C0933CE");
        assert_eq!(arm_line(&[]).unwrap(), "flow arm clear");
        assert_eq!(arm_line(&["m738800590".into(), "m1".into()]).unwrap(), "flow arm 2C0933CE 00000001");
        assert!(arm_line(&["x".into()]).is_err());
        assert_eq!(node_of("2C0933CE").unwrap(), "2C0933CE");
        assert!(node_of("2C0933C").is_err());
        let list = live_story_list();
        assert_eq!(list.len(), 266);
        assert!(list.windows(2).all(|w| w[0].order < w[1].order));
        let breakfast = list.iter().find(|s| s.title == "Breakfast Run").unwrap();
        assert_eq!((breakfast.node.as_str(), breakfast.order), ("2C0933CE", 104));
        assert!(breakfast.start.is_some());
        assert_eq!(start_of("breakfast run"), Some([-5366.9, 3480.4, 66.8]));
        assert_eq!(start_of(""), None);
        // ViceHook names the chapter 2 chain itself; the rest come from the content database, once each.
        let names = reveal_names(&["A03CE927".into(), "m738800590".into(), "2C0933CE".into()], |n| Some(n ^ 1)).unwrap();
        assert_eq!(names, vec![0x2C0933CE ^ 1]);
        let a = Answer { ok: true, lines: vec!["VI_GET_SECONDARY_PLAYER_PED".into(), "$7 = entity 1a:2".into()] };
        assert_eq!(result_ref(&a), Some(("$7".into(), false)));
        let none = Answer { ok: true, lines: vec!["$8 = none".into()] };
        assert_eq!(result_ref(&none), Some(("$8".into(), true)));
        assert!(node_of("x1").is_err());
    }

    #[test]
    fn the_release_files_go_into_mods() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (inside, _) in FILES {
            zip.start_file(*inside, zip::write::SimpleFileOptions::default())?;
            zip.write_all(inside.as_bytes())?;
        }
        let bytes = zip.finish()?.into_inner();
        install_from(&bytes, dir.path())?;
        assert_eq!(fs::read(dir.path().join("ViceHook.dll"))?, b"bin/ViceHook.dll");
        assert!(dir.path().join("ViceHook-licence/LICENSE").is_file());
        assert!(pipe_on(&fs::read_to_string(dir.path().join("ViceHook.ini"))?));
        fs::write(dir.path().join("ViceHook.dll"), b"mine")?;
        install_from(&bytes, dir.path())?;
        assert_eq!(fs::read(dir.path().join("ViceHook.dll"))?, b"mine");
        Ok(())
    }
}
