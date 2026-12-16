//! `LARP_CONTROL_DUMP=<folder>` records the title's input actions: the control
//! table once (`controls.tsv`), then every distinct set of active mappings the
//! game switches to (`active.tsv`), so each mode's actions and their controller
//! sources are known. Read only, and off unless the variable is set.
//!
//! Names come from known `INPUT_*` action names (`control_names.txt`, matched by
//! hash); an action this game added under a new name shows its hash only.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::native_actions::{ActiveMapping, joaat};

const NAMES: &str = include_str!("control_names.txt");
/// Mapping sets written at most. A session meets a few dozen; this bounds a
/// script that toggles controls every frame.
const MOST_SETS: usize = 400;
const ACTIVE_HEADER: &str = "set\tt_s\tmode\tsource\tchord\tcontrol\thash\tname\tenabled\n";

struct Dump {
    start: Instant,
    jobs: Sender<Job>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    table: Option<(u64, usize)>,
    seen: HashSet<u64>,
    sets: usize,
}

enum Job {
    Table(String),
    Active(String),
}

fn dump() -> Option<&'static Dump> {
    static DUMP: OnceLock<Option<Dump>> = OnceLock::new();
    DUMP.get_or_init(|| {
        let dir = PathBuf::from(std::env::var_os("LARP_CONTROL_DUMP").filter(|v| !v.is_empty())?);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            tracing::warn!(dir = %dir.display(), %error, "control dump: cannot create the folder; off");
            return None;
        }
        let (jobs, rx) = channel();
        let writer_dir = dir.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("larp-control-dump".into())
            .spawn(move || write_jobs(&writer_dir, rx))
        {
            tracing::warn!(%error, "control dump: no writer thread; off");
            return None;
        }
        tracing::info!(dir = %dir.display(), "control dump: on");
        Some(Dump { start: Instant::now(), jobs, state: Mutex::default() })
    })
    .as_ref()
}

fn state(dump: &Dump) -> std::sync::MutexGuard<'_, State> {
    dump.state.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn on() -> bool {
    dump().is_some()
}

/// Whether this control table (by address and length) is new to the dump.
pub(crate) fn wants_table(cptr: u64, count: usize) -> bool {
    dump().is_some_and(|d| state(d).table != Some((cptr, count)))
}

/// Records the control table if one is given, and the active mappings if this
/// set of them has not been seen before.
pub(crate) fn record(mode: &str, table: Option<(u64, Vec<(u32, bool)>)>, active: &[ActiveMapping]) {
    let Some(d) = dump() else {
        return;
    };
    let mut st = state(d);
    if let Some((cptr, rows)) = table {
        st.table = Some((cptr, rows.len()));
        let _ = d.jobs.send(Job::Table(format_table(&rows)));
    }
    if active.is_empty() || st.sets >= MOST_SETS || !st.seen.insert(fingerprint(active)) {
        return;
    }
    st.sets += 1;
    let set = st.sets;
    drop(st);
    let text = format_set(set, d.start.elapsed().as_secs_f64(), mode, active);
    let _ = d.jobs.send(Job::Active(text));
    if set == MOST_SETS {
        tracing::info!(sets = MOST_SETS, "control dump: set limit reached; no more sets written");
    }
}

fn write_jobs(dir: &Path, rx: Receiver<Job>) {
    let active_path = dir.join("active.tsv");
    let mut active: Option<BufWriter<File>> = None;
    for job in rx {
        let result = match job {
            Job::Table(text) => std::fs::write(dir.join("controls.tsv"), text),
            Job::Active(text) => {
                if active.is_none() {
                    match OpenOptions::new().create(true).write(true).truncate(true).open(&active_path) {
                        Ok(file) => {
                            let mut w = BufWriter::new(file);
                            let _ = w.write_all(ACTIVE_HEADER.as_bytes());
                            active = Some(w);
                        }
                        Err(error) => {
                            tracing::warn!(path = %active_path.display(), %error, "control dump: cannot write");
                            return;
                        }
                    }
                }
                let w = active.as_mut().expect("opened above");
                w.write_all(text.as_bytes()).and_then(|()| w.flush())
            }
        };
        if let Err(error) = result {
            tracing::warn!(dir = %dir.display(), %error, "control dump: write failed; off");
            return;
        }
    }
}

/// The set's identity: which controls are mapped from which sources.
/// Enable flags are left out, so scripts toggling an action do not make new sets.
fn fingerprint(active: &[ActiveMapping]) -> u64 {
    let mut keys: Vec<(u32, Option<u32>, u16)> = active.iter().map(|m| (m.source, m.chord, m.ctl)).collect();
    keys.sort_unstable();
    let mut h = DefaultHasher::new();
    keys.hash(&mut h);
    h.finish()
}

fn names() -> &'static HashMap<u32, &'static str> {
    static NAMES_BY_HASH: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    NAMES_BY_HASH.get_or_init(|| NAMES.split_whitespace().map(|name| (joaat(name), name)).collect())
}

pub(crate) fn name(hash: u32) -> Option<&'static str> {
    names().get(&hash).copied()
}

/// Controller sources `0x3000..=0x3013` in the title's order; anything else by number.
fn source_name(source: u32) -> String {
    const PAD: [&str; 20] = [
        "DPAD_UP", "DPAD_RIGHT", "DPAD_DOWN", "DPAD_LEFT", "Y", "B", "A", "X", "LB", "LT", "LS", "RB", "RT", "RS",
        "VIEW", "MENU", "LEFT_X", "LEFT_Y", "RIGHT_X", "RIGHT_Y",
    ];
    match source.checked_sub(0x3000).and_then(|i| PAD.get(i as usize)) {
        Some(name) => (*name).to_owned(),
        None => format!("{source:#06x}"),
    }
}

fn format_table(rows: &[(u32, bool)]) -> String {
    let mut out = String::from("index\thash\tname\tenabled\n");
    for (i, &(hash, enabled)) in rows.iter().enumerate() {
        let _ = writeln!(out, "{i}\t{hash:#010x}\t{}\t{}", name(hash).unwrap_or(""), u8::from(enabled));
    }
    out
}

fn format_set(set: usize, t_s: f64, mode: &str, active: &[ActiveMapping]) -> String {
    let mut out = String::new();
    for m in active {
        let chord = m.chord.map(source_name).unwrap_or_default();
        let (hash, label) = match m.hash {
            Some(h) => (format!("{h:#010x}"), name(h).unwrap_or("")),
            None => (String::new(), ""),
        };
        let _ = writeln!(
            out,
            "{set}\t{t_s:.1}\t{mode}\t{}\t{chord}\t{}\t{hash}\t{label}\t{}",
            source_name(m.source),
            m.ctl,
            u8::from(m.enabled),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping(source: u32, chord: Option<u32>, ctl: u16, hash: Option<u32>) -> ActiveMapping {
        ActiveMapping { source, chord, ctl, hash, enabled: true }
    }

    #[test]
    fn known_names_resolve_by_hash() {
        assert_eq!(name(joaat("INPUT_JUMP")), Some("INPUT_JUMP"));
        assert_eq!(name(0xd9d0_e1c0), Some("INPUT_JUMP"));
        assert_eq!(name(joaat("INPUT_VEH_HORN")), Some("INPUT_VEH_HORN"));
        assert_eq!(name(0), None);
    }

    #[test]
    fn the_name_list_has_no_two_names_with_one_hash() {
        let listed = NAMES.split_whitespace().count();
        assert!(listed > 900);
        assert_eq!(names().len(), listed);
    }

    #[test]
    fn controller_sources_are_named_in_the_titles_order() {
        assert_eq!(source_name(0x3000), "DPAD_UP");
        assert_eq!(source_name(0x3006), "A");
        assert_eq!(source_name(0x300f), "MENU");
        assert_eq!(source_name(0x3013), "RIGHT_Y");
        assert_eq!(source_name(0x3014), "0x3014");
        assert_eq!(source_name(0x1020), "0x1020");
    }

    #[test]
    fn a_set_is_one_row_per_mapping() {
        let jump = joaat("INPUT_JUMP");
        let rows = [mapping(0x3007, None, 22, Some(jump)), mapping(0x3006, Some(0x300a), 501, Some(0x1234_5678))];
        assert_eq!(
            format_set(3, 12.34, "on foot", &rows),
            "3\t12.3\ton foot\tX\t\t22\t0xd9d0e1c0\tINPUT_JUMP\t1\n\
             3\t12.3\ton foot\tA\tLS\t501\t0x12345678\t\t1\n"
        );
    }

    #[test]
    fn the_same_mappings_in_another_order_are_one_set() {
        let a = [mapping(0x3007, None, 22, None), mapping(0x3006, None, 21, None)];
        let b = [mapping(0x3006, None, 21, None), mapping(0x3007, None, 22, None)];
        let c = [mapping(0x3006, None, 21, None), mapping(0x3007, Some(0x300a), 22, None)];
        assert_eq!(fingerprint(&a), fingerprint(&b));
        assert_ne!(fingerprint(&a), fingerprint(&c));
    }

    #[test]
    fn the_table_lists_every_control_with_its_name() {
        let sprint = joaat("INPUT_SPRINT");
        assert_eq!(
            format_table(&[(sprint, true), (0xdead_beef, false)]),
            format!("index\thash\tname\tenabled\n0\t{sprint:#010x}\tINPUT_SPRINT\t1\n1\t0xdeadbeef\t\t0\n")
        );
    }
}
