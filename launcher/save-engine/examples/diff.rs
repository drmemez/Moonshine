//! Checks the engine against the earlier one on saved test cases.
//!
//!   cargo run --release --example diff -- [--save john_auto] [--area guns-lucia,money] [--id row.money.000]
//!                                          [--read] [--keys money,guns] [--limit N] [--show N]
//!
//! MOONSHINE_DIFF: the folder with corpus/<save>.jsav, cases-<save>.json and
//! oracle.py (default: the private dev notes folder). MOONSHINE_GAME_DIR: the
//! game folder. The earlier engine runs from the repo's third_party folder.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use moonshine_save::edit::{self, Doc, Game};
use serde_json::{Value, json};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn list(v: Option<String>) -> Option<HashSet<String>> {
    v.map(|s| s.split(',').map(str::to_owned).filter(|x| !x.is_empty()).collect())
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn diff_dir() -> PathBuf {
    std::env::var_os("MOONSHINE_DIFF")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Users/jglot/Downloads/Moonshine/notes/dev/save-diff"))
}

fn oracle(req: &Value, out: &Path) {
    let dir = diff_dir();
    let req_path = out.join("request.json");
    std::fs::write(&req_path, serde_json::to_vec(req).unwrap()).unwrap();
    let r = repo();
    let status = Command::new("python")
        .arg("-I")
        .arg(dir.join("oracle.py"))
        .arg(r.join("launcher/save-editor"))
        .arg(r.join("third_party/save-garage/engine"))
        .arg(&req_path)
        .arg(out)
        .status()
        .expect("python");
    assert!(status.success(), "the earlier engine failed");
}

/// Every UUID in `out` that `input` doesn't have, numbered by first use.
fn normalize(input: &[u8], out: &[u8]) -> Vec<u8> {
    let is_hex = |c: u8| c.is_ascii_hexdigit();
    let shape = |w: &[u8]| {
        w.len() == 36
            && w.iter().enumerate().all(|(i, &c)| if [8, 13, 18, 23].contains(&i) { c == b'-' } else { is_hex(c) })
    };
    let mut known: HashSet<&[u8]> = HashSet::new();
    for i in 0..input.len().saturating_sub(36) {
        if input[i] == b'"' && shape(&input[i + 1..i + 37]) {
            known.insert(&input[i + 1..i + 37]);
        }
    }
    let mut seen: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
    let mut res = Vec::with_capacity(out.len());
    let mut i = 0;
    while i < out.len() {
        if out[i] == b'"' && i + 37 <= out.len() && shape(&out[i + 1..i + 37]) && !known.contains(&out[i + 1..i + 37]) {
            let n = seen.len();
            let k = *seen.entry(out[i + 1..i + 37].to_vec()).or_insert(n);
            res.push(b'"');
            res.extend_from_slice(format!("new-uuid-{k:026}").as_bytes());
            i += 37;
            continue;
        }
        res.push(out[i]);
        i += 1;
    }
    res
}

fn first_difference(a: &[u8], b: &[u8]) -> String {
    let (Ok(mut da), Ok(mut db)) = (Doc::parse(a), Doc::parse(b)) else { return "not readable".into() };
    for h in da.hashes() {
        let (ta, tb) = (da.text(h).unwrap(), db.text(h).unwrap_or_default());
        if ta != tb {
            let i = ta.iter().zip(&tb).position(|(x, y)| x != y).unwrap_or(ta.len().min(tb.len()));
            let ctx = |t: &[u8]| String::from_utf8_lossy(&t[i.saturating_sub(100)..(i + 120).min(t.len())]).into_owned();
            let _ = (&mut da, &mut db);
            return format!(
                "section {h:08x} at {i} (old {} bytes, new {} bytes)\n      old: …{}…\n      new: …{}…",
                ta.len(),
                tb.len(),
                ctx(&ta),
                ctx(&tb)
            );
        }
    }
    format!("same sections, file length old {} new {}", a.len(), b.len())
}

/// Fields the earlier engine kept for its own developers; the page never reads them.
const IGNORED: [&str; 5] = ["tested", "seen", "unverified", "crashWarn", "crashWarnCall"];

fn json_diff(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    if out.len() >= 12 {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                if IGNORED.contains(&k.as_str()) {
                    continue;
                }
                json_diff(&format!("{path}.{k}"), x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                json_diff(&format!("{path}[{i}]"), p, q, out);
            }
        }
        (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => {}
        _ if a == b => {}
        _ => {
            let s = |v: &Value| {
                let t = v.to_string();
                if t.len() > 160 { format!("{}… ({} chars)", &t[..160], t.len()) } else { t }
            };
            out.push(format!("{path}: old {} | new {}", s(a), s(b)));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    unsafe { std::env::set_var("MOONSHINE_FIXED_CLOCK", "1") };
    let dir = diff_dir();
    let saves: Vec<String> = arg(&args, "--save")
        .map(|s| s.split(',').map(str::to_owned).collect())
        .unwrap_or_else(|| vec!["john_auto".into(), "freeroam".into()]);
    let areas = list(arg(&args, "--area"));
    let ids = list(arg(&args, "--id"));
    let keys = list(arg(&args, "--keys"));
    let limit: usize = arg(&args, "--limit").and_then(|x| x.parse().ok()).unwrap_or(usize::MAX);
    let show: usize = arg(&args, "--show").and_then(|x| x.parse().ok()).unwrap_or(5);
    let game_dir = std::env::var_os("MOONSHINE_GAME_DIR").map(PathBuf::from);
    let game = Game::open(game_dir.as_deref());
    let (mut pass, mut fail) = (0usize, 0usize);
    for save in &saves {
        let path = dir.join("corpus").join(format!("{save}.jsav"));
        let input = std::fs::read(&path).unwrap();
        let tmp = std::env::temp_dir().join(format!("moonshine-diff-{save}-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        if args.iter().any(|a| a == "--read") {
            oracle(&json!({"save": path, "read": true}), &tmp);
            let old: Value = serde_json::from_slice(&std::fs::read(tmp.join("read.json")).unwrap()).unwrap();
            let new = edit::read(&input, &game).unwrap();
            for k in old.as_object().unwrap().keys() {
                if keys.as_ref().is_some_and(|ks| !ks.contains(k)) {
                    continue;
                }
                if k == "rows" {
                    let by_key = |v: &Value| -> BTreeMap<String, Value> {
                        v.as_array()
                            .into_iter()
                            .flatten()
                            .map(|c| (c["key"].as_str().unwrap_or_default().to_owned(), c.clone()))
                            .collect()
                    };
                    let (o, n) = (by_key(&old["rows"]), by_key(&new["rows"]));
                    for (ck, oc) in &o {
                        if areas.as_ref().is_some_and(|a| !a.contains(ck)) {
                            continue;
                        }
                        let mut d = Vec::new();
                        json_diff(&format!("rows[{ck}]"), oc, n.get(ck).unwrap_or(&Value::Null), &mut d);
                        if d.is_empty() { pass += 1 } else {
                            fail += 1;
                            println!("[{save}] rows {ck}: differs\n  {}", d.join("\n  "));
                        }
                    }
                    let order = |v: &Value| -> Vec<String> {
                        v.as_array().into_iter().flatten().map(|c| c["key"].as_str().unwrap_or_default().to_owned()).collect()
                    };
                    if areas.is_none() && order(&old["rows"]) != order(&new["rows"]) {
                        println!("[{save}] rows: category order differs");
                    }
                    continue;
                }
                let mut d = Vec::new();
                json_diff(k, &old[k], &new[k], &mut d);
                if d.is_empty() { pass += 1 } else {
                    fail += 1;
                    println!("[{save}] read {k}: differs\n  {}", d.join("\n  "));
                }
            }
            continue;
        }
        let cases: Vec<Value> =
            serde_json::from_slice(&std::fs::read(dir.join(format!("cases-{save}.json"))).unwrap()).unwrap();
        let pick: Vec<Value> = cases
            .into_iter()
            .filter(|c| areas.as_ref().is_none_or(|a| a.contains(c["area"].as_str().unwrap_or_default())))
            .filter(|c| ids.as_ref().is_none_or(|i| i.contains(c["id"].as_str().unwrap_or_default())))
            .take(limit)
            .collect();
        if pick.is_empty() {
            continue;
        }
        oracle(&json!({"save": path, "cases": pick}), &tmp);
        let mut shown = 0;
        for c in &pick {
            let id = c["id"].as_str().unwrap();
            let old: Value = serde_json::from_slice(&std::fs::read(tmp.join(format!("{id}.json"))).unwrap()).unwrap();
            let old_bytes = std::fs::read(tmp.join(format!("{id}.jsav"))).unwrap_or_else(|_| input.clone());
            let steps = c["steps"].as_array().unwrap();
            let (new_bytes, new_res) = match edit::apply(&input, steps, &game) {
                Ok(x) => x,
                Err(e) => (input.clone(), vec![json!({"ok": false, "error": {"code": edit::err::of(&e).code}})]),
            };
            let codes = |rs: &Value| -> Vec<String> {
                rs.as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| {
                        if r["ok"].as_bool() == Some(true) { "ok".into() } else { r["error"]["code"].as_str().unwrap_or("?").into() }
                    })
                    .collect()
            };
            let (oc, nc) = (codes(&old["results"]), codes(&Value::Array(new_res.clone())));
            let (on, nn) = (normalize(&input, &old_bytes), normalize(&input, &new_bytes));
            if oc == nc && on == nn {
                pass += 1;
                continue;
            }
            fail += 1;
            if shown < show {
                shown += 1;
                println!("[{save}] {id}: results old {oc:?} new {nc:?}");
                if on != nn {
                    println!("    {}", first_difference(&on, &nn));
                }
                for r in &new_res {
                    if r["ok"].as_bool() != Some(true) {
                        println!("    new error: {}", r["error"]);
                    }
                }
            } else if shown == show {
                shown += 1;
                println!("[{save}] … more failures not shown (--show N)");
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
    println!("{pass} same, {fail} different");
    if fail > 0 {
        std::process::exit(1);
    }
}
