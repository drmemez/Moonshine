//! The story parts of a decrypted save (JSAV). The file is an index of
//! sections followed by the sections themselves, each one JSON object, with
//! the separators between them kept as they are. Edits replace the text of one
//! JSON value and leave every other byte alone, so numbers and key order stay
//! the way the game wrote them.

use std::collections::BTreeMap;
use std::ops::Range;

use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;

use super::flow::State;

const FLOW: u32 = 0xd985_1844;
const TAGS: u32 = 0x8496_351d;
const COMPLETION: u32 = 0x5299_e475;
const STATS: u32 = 0x0635_cbd9;

const K_ACTIVE: &str = "$0xaabfe8db";
const K_FINISHED: &str = "$0xe528edb8";
const K_UNLOCKED: &str = "$0x93206268";
const K_ID: &str = "$0xe30a73b2";
const K_COUNT: &str = "$0xfd24cf9c";
const K_BITS: &str = "$0x7c27f103";
const K_GUID: &str = "$0x7ba4461c";
const K_TAG_LIST: &str = "$0x87fcfc4b";
const K_TAG: &str = "$0x964561c1";
const K_RECORDS: &str = "$0x7ed0c5af";
const K_RECORD_ID: &str = "$0xea0ddfb4";
const K_RECORD_TYPE: &str = "$0x56a4ee91";
const K_FLOATS_GROUP: &str = "$0x0d49085d";
const K_FLOATS: &str = "$0x450ce2f0";
/// The stat the game shows as overall completion.
const PROGRESS_STAT: usize = 1330;
const PLAYER: u32 = 0xe528_fe31;
const SPAWN: u32 = 0xec2a_7ce9;
const K_PED_POS: &str = "$0x0c928991";
const K_SPAWN_POS: &str = "$0x2118c848";
const SCHEDULE: u32 = 0xf749_54e3;
const K_SCHEDULES: &str = "$0xbffc3ef4";
const K_WHO: &str = "$0x66434d1d";
const K_WHAT: &str = "$0x65b74cd1";
const NO_GUID: &str = "00000000-0000-0000-0000-000000000000";

struct Section {
    at: usize,
    hash: u32,
    range: Range<usize>,
}

pub struct Jsav {
    bytes: Vec<u8>,
    sections: Vec<Section>,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// The end of the JSON value starting at `at`.
fn value_end(t: &[u8], at: usize) -> Result<usize> {
    match t.get(at) {
        Some(b'"') => {
            let mut i = at + 1;
            while i < t.len() {
                match t[i] {
                    b'\\' => i += 2,
                    b'"' => return Ok(i + 1),
                    _ => i += 1,
                }
            }
        }
        Some(b'{' | b'[') => {
            let (mut depth, mut i, mut in_string) = (0usize, at, false);
            while i < t.len() {
                let c = t[i];
                if in_string {
                    if c == b'\\' {
                        i += 1;
                    } else if c == b'"' {
                        in_string = false;
                    }
                } else {
                    match c {
                        b'"' => in_string = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                return Ok(i + 1);
                            }
                        }
                        _ => {}
                    }
                }
                i += 1;
            }
        }
        Some(_) => {
            let mut i = at;
            while i < t.len() && !matches!(t[i], b',' | b'}' | b']') {
                i += 1;
            }
            return Ok(i);
        }
        None => {}
    }
    bail!("A save value runs past its section.")
}

/// The span of the value of `key`, which must appear once in `t`.
fn span(t: &[u8], key: &str) -> Result<Range<usize>> {
    let needle = format!("\"{key}\":");
    let n = needle.as_bytes();
    let hits: Vec<usize> = t.windows(n.len()).enumerate().filter(|(_, w)| *w == n).map(|(i, _)| i).collect();
    ensure!(hits.len() == 1, "The save does not have exactly one {key}.");
    let at = hits[0] + n.len();
    Ok(at..value_end(t, at)?)
}

/// The text of each element of a JSON array.
fn elements(t: &[u8]) -> Result<Vec<&[u8]>> {
    ensure!(t.first() == Some(&b'[') && t.last() == Some(&b']'), "A save list is not a list.");
    let mut out = Vec::new();
    let mut at = 1;
    while at < t.len() - 1 {
        let end = value_end(t, at)?;
        out.push(&t[at..end]);
        at = end;
        if t.get(at) == Some(&b',') {
            at += 1;
        }
    }
    Ok(out)
}

fn signed(x: u32) -> i32 {
    x as i32
}

fn hex_data(v: &Value) -> Option<u32> {
    u32::from_str_radix(v["$data"].as_str()?.trim_start_matches("0x"), 16).ok()
}

/// The way the game prints a float: six decimals with trailing zeros cut.
pub fn game_float(v: f32) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s.into()
    }
}

pub struct Records {
    /// id -> completion type (1 story, 2 optional, 3 both), sorted as the game keeps them.
    pub list: Vec<(u32, u32)>,
}

impl Jsav {
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.len() >= 16 && &bytes[..4] == b"JSAV", "The save content is not readable.");
        let n = u32_at(&bytes, 8) as usize + u32_at(&bytes, 12) as usize;
        ensure!(n > 0 && 16 + 20 * n <= bytes.len(), "The save index is damaged.");
        let mut sections = Vec::with_capacity(n);
        let mut last = 16 + 20 * n;
        for k in 0..n {
            let at = 16 + 20 * k;
            let (off, size) = (u32_at(&bytes, at + 12) as usize, u32_at(&bytes, at + 16) as usize);
            ensure!(off >= last && off + size <= bytes.len(), "The save index is damaged.");
            last = off + size;
            sections.push(Section { at, hash: u32_at(&bytes, at), range: off..off + size });
        }
        Ok(Self { bytes, sections })
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    fn section(&self, hash: u32) -> Result<&[u8]> {
        let s = self
            .sections
            .iter()
            .find(|s| s.hash == hash)
            .with_context(|| format!("This save has no {hash:08x} section; its layout is not one Moonshine knows."))?;
        Ok(&self.bytes[s.range.clone()])
    }

    fn json(&self, hash: u32) -> Result<Value> {
        serde_json::from_slice(self.section(hash)?).context("A save section is not readable.")
    }

    /// Replaces `range` inside section `hash` and moves every later section.
    fn splice(&mut self, hash: u32, range: Range<usize>, text: &[u8]) -> Result<()> {
        let i = self.sections.iter().position(|s| s.hash == hash).context("The save section is gone.")?;
        let base = self.sections[i].range.start;
        let (from, to) = (base + range.start, base + range.end);
        let delta = text.len() as isize - (to - from) as isize;
        self.bytes.splice(from..to, text.iter().copied());
        for (k, s) in self.sections.iter_mut().enumerate() {
            if k == i {
                s.range.end = (s.range.end as isize + delta) as usize;
            } else if k > i {
                s.range = (s.range.start as isize + delta) as usize..(s.range.end as isize + delta) as usize;
            }
        }
        for s in &self.sections {
            let (off, size) = (s.range.start as u32, s.range.len() as u32);
            self.bytes[s.at + 12..s.at + 16].copy_from_slice(&off.to_le_bytes());
            self.bytes[s.at + 16..s.at + 20].copy_from_slice(&size.to_le_bytes());
        }
        serde_json::from_slice::<serde::de::IgnoredAny>(&self.bytes[self.sections[i].range.clone()])
            .context("An edit left a save section unreadable.")?;
        Ok(())
    }

    /// Each section's id and size, in file order.
    pub fn section_ids(&self) -> Vec<(u32, usize)> {
        self.sections.iter().map(|s| (s.hash, s.range.len())).collect()
    }

    pub fn section_at(&self, index: usize) -> Result<Value> {
        let s = self.sections.get(index).context("The save section is gone.")?;
        serde_json::from_slice(&self.bytes[s.range.clone()]).context("A save section is not readable.")
    }

    /// Replaces the value at `path` in section `index` with `text`, a JSON
    /// value, leaving every other byte as it was.
    pub fn replace_at(&mut self, index: usize, path: &[Step], text: &str) -> Result<()> {
        ensure!(!path.is_empty(), "A whole section cannot be replaced.");
        let s = self.sections.get(index).context("The save section is gone.")?;
        let range = locate(&self.bytes[s.range.clone()], path)?;
        let hash = s.hash;
        ensure!(
            self.sections.iter().filter(|x| x.hash == hash).count() == 1,
            "This save has the same section twice; Moonshine leaves it alone."
        );
        self.splice(hash, range, text.as_bytes())
    }

    fn set(&mut self, hash: u32, key: &str, text: String) -> Result<()> {
        let range = span(self.section(hash)?, key)?;
        self.splice(hash, range, text.as_bytes())
    }

    /// The zero bytes after the JSON: a NUL, then up to the next 16-byte
    /// boundary, as the game writes them.
    pub fn repad(&mut self) {
        let end = self.bytes.iter().rposition(|&c| c != 0).map_or(0, |e| e + 1);
        self.bytes.truncate(end);
        let pad = 2 + (16 - (end + 2) % 16) % 16;
        self.bytes.resize(end + pad, 0);
    }

    pub fn flow(&self) -> Result<(State, Vec<String>)> {
        let v = self.json(FLOW)?;
        let f = find(&v, K_ACTIVE).context("This save has no story state.")?;
        let mut st = State::default();
        for c in f[K_ACTIVE].as_array().into_iter().flatten() {
            let id = c[K_ID].as_i64().context("A running story step has no id.")? as i32 as u32;
            let count = c[K_COUNT].as_u64().unwrap_or(1) as u32;
            let bits = c[K_BITS].as_u64().unwrap_or(0) as u32;
            st.active.insert(id, (count, bits));
        }
        for c in f[K_FINISHED].as_array().into_iter().flatten() {
            st.finished.insert(c[K_ID].as_i64().context("A finished story step has no id.")? as i32 as u32);
        }
        let guids = f[K_UNLOCKED]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g[K_GUID]["$data"].as_str().map(str::to_owned))
            .filter(|g| g != NO_GUID)
            .collect();
        Ok((st, guids))
    }

    pub fn set_flow(
        &mut self,
        active: &BTreeMap<u32, (u32, u32)>,
        finished: &std::collections::BTreeSet<u32>,
        guids: &[String],
    ) -> Result<()> {
        let mut a: Vec<_> = active.iter().map(|(&id, &(c, b))| (signed(id), c, b)).collect();
        a.sort_unstable();
        let text: Vec<String> =
            a.iter().map(|(id, c, b)| format!("{{\"{K_ID}\":{id},\"{K_COUNT}\":{c},\"{K_BITS}\":{b}}}")).collect();
        self.set(FLOW, K_ACTIVE, format!("[{}]", text.join(",")))?;
        let mut f: Vec<i32> = finished.iter().filter(|x| !active.contains_key(x)).map(|&x| signed(x)).collect();
        f.sort_unstable();
        let text: Vec<String> = f.iter().map(|id| format!("{{\"{K_ID}\":{id}}}")).collect();
        self.set(FLOW, K_FINISHED, format!("[{}]", text.join(",")))?;
        let list: Vec<&str> = if guids.is_empty() { vec![NO_GUID] } else { guids.iter().map(String::as_str).collect() };
        let text: Vec<String> = list.iter().map(|g| format!("{{\"{K_GUID}\":{{\"$data\":\"{g}\"}}}}")).collect();
        self.set(FLOW, K_UNLOCKED, format!("[{}]", text.join(",")))
    }

    pub fn tags(&self) -> Result<Vec<u32>> {
        let v = self.json(TAGS)?;
        let list = find(&v, K_TAG_LIST).context("This save has no content tags.")?;
        Ok(list[K_TAG_LIST].as_array().into_iter().flatten().filter_map(|e| hex_data(&e[K_TAG])).collect())
    }

    /// Keeps the entries of tags still in `tags` as the game wrote them and
    /// adds the rest after them.
    pub fn set_tags(&mut self, tags: &[u32]) -> Result<()> {
        let section = self.section(TAGS)?;
        let range = span(section, K_TAG_LIST)?;
        let mut kept: Vec<(u32, String)> = Vec::new();
        for e in elements(&section[range.clone()])? {
            let v: Value = serde_json::from_slice(e).context("A content tag is not readable.")?;
            let tag = hex_data(&v[K_TAG]).context("A content tag has no id.")?;
            if tags.contains(&tag) && !kept.iter().any(|(t, _)| *t == tag) {
                kept.push((tag, String::from_utf8_lossy(e).into_owned()));
            }
        }
        let mut out: Vec<String> = kept.iter().map(|(_, s)| s.clone()).collect();
        for &t in tags {
            if !kept.iter().any(|(k, _)| *k == t) {
                out.push(format!("{{\"{K_TAG}\":{{\"$data\":\"0x{t:08x}\"}},\"$0xc4a17a2d\":0,\"$0x75ccd129\":0}}"));
            }
        }
        self.set(TAGS, K_TAG_LIST, format!("[{}]", out.join(",")))
    }

    pub fn records(&self) -> Result<Records> {
        let v = self.json(COMPLETION)?;
        let list = find(&v, K_RECORDS).context("This save has no completion records.")?;
        let mut out = Vec::new();
        for r in list[K_RECORDS].as_array().into_iter().flatten() {
            let id = hex_data(&r[K_RECORD_ID]).context("A completion record has no id.")?;
            out.push((id, r[K_RECORD_TYPE].as_u64().unwrap_or(1) as u32));
        }
        Ok(Records { list: out })
    }

    pub fn set_records(&mut self, records: &Records) -> Result<()> {
        let mut list = records.list.clone();
        list.sort_by_key(|(id, _)| signed(*id));
        let text: Vec<String> = list
            .iter()
            .map(|(id, t)| format!("{{\"{K_RECORD_ID}\":{{\"$data\":\"0x{id:08x}\"}},\"{K_RECORD_TYPE}\":{t}}}"))
            .collect();
        self.set(COMPLETION, K_RECORDS, format!("[{}]", text.join(",")))
    }

    /// Where the player loads in: the player's own position and the spawn
    /// script's last one, which the game keeps within a couple of metres.
    pub fn position(&self) -> Result<Option<[f32; 3]>> {
        if !self.sections.iter().any(|s| s.hash == PLAYER) {
            return Ok(None);
        }
        let ped = self.json(PLAYER)?;
        let Some(p) = find(&ped, K_PED_POS).map(|o| &o[K_PED_POS]) else { return Ok(None) };
        let axis = |k: &str| p[k].as_f64().map(|v| v as f32);
        Ok(match (axis("$x"), axis("$y"), axis("$z")) {
            (Some(x), Some(y), Some(z)) if (x, y, z) != (0.0, 0.0, 0.0) => Some([x, y, z]),
            _ => None,
        })
    }

    /// Moves where the player loads in. False, with nothing written, for a
    /// save that has no player yet (both copies are needed).
    /// (character, schedule) for each playable character, in the save's order.
    pub fn schedules(&self) -> Result<Option<Vec<(u32, u32)>>> {
        if !self.sections.iter().any(|s| s.hash == SCHEDULE) {
            return Ok(None);
        }
        let t = self.section(SCHEDULE)?;
        let Ok(range) = span(t, K_SCHEDULES) else { return Ok(None) };
        let mut out = Vec::new();
        for e in elements(&t[range])? {
            let v: Value = serde_json::from_slice(e).context("A save section is not readable.")?;
            match (hex_data(&v[K_WHO]), hex_data(&v[K_WHAT])) {
                (Some(who), Some(what)) => out.push((who, what)),
                _ => return Ok(None),
            }
        }
        Ok(Some(out))
    }

    pub fn set_schedules(&mut self, list: &[(u32, u32)]) -> Result<()> {
        let items: Vec<String> = list
            .iter()
            .map(|(who, what)| format!("{{\"{K_WHO}\":{{\"$data\":\"0x{who:08x}\"}},\"{K_WHAT}\":{{\"$data\":\"0x{what:08x}\"}}}}"))
            .collect();
        self.set(SCHEDULE, K_SCHEDULES, format!("[{}]", items.join(",")))
    }

    pub fn set_position(&mut self, at: [f32; 3]) -> Result<bool> {
        if self.position()?.is_none() || !self.sections.iter().any(|s| s.hash == SPAWN) {
            return Ok(false);
        }
        if span(self.section(PLAYER)?, K_PED_POS).is_err() || span(self.section(SPAWN)?, K_SPAWN_POS).is_err() {
            return Ok(false);
        }
        let text = format!("{{\"$x\":{:.6},\"$y\":{:.6},\"$z\":{:.6}}}", at[0], at[1], at[2]);
        self.set(PLAYER, K_PED_POS, text.clone())?;
        self.set(SPAWN, K_SPAWN_POS, text)?;
        Ok(true)
    }

    /// Sets the overall completion stat when it holds `old` (the save's own
    /// header value), so a stat that means something else is never touched.
    pub fn set_progress(&mut self, old: f32, new: f32) -> Result<bool> {
        let section = self.section(STATS)?;
        let group = span(section, K_FLOATS_GROUP)?;
        let inner = &section[group.clone()];
        let floats = span(inner, K_FLOATS)?;
        let data = span(&inner[floats.clone()], "$data")?;
        let base = group.start + floats.start + data.start;
        let list = &section[base..base + data.len()];
        let items = elements(list)?;
        let Some(item) = items.get(PROGRESS_STAT) else { return Ok(false) };
        let current: f32 = std::str::from_utf8(item).ok().and_then(|s| s.parse().ok()).unwrap_or(f32::NAN);
        if (current - old).abs() > 0.006 {
            return Ok(false);
        }
        let start = item.as_ptr() as usize - list.as_ptr() as usize;
        let range = base + start..base + start + item.len();
        self.splice(STATS, range, game_float(new).as_bytes())?;
        Ok(true)
    }
}

/// The object holding `key`, searched depth first.
/// One step into a JSON value: an object key or a list position.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Step {
    Index(usize),
    Key(String),
}

fn skip_ws(t: &[u8], mut i: usize) -> usize {
    while t.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

fn trimmed_end(t: &[u8], at: usize) -> Result<usize> {
    let mut end = value_end(t, at)?;
    while end > at && t[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    Ok(end)
}

/// The span of the value at `path` in the JSON text `t`, found without
/// parsing the rest.
fn locate(t: &[u8], path: &[Step]) -> Result<Range<usize>> {
    let mut at = skip_ws(t, 0);
    for step in path {
        let open = t.get(at).copied();
        match (open, step) {
            (Some(b'{'), Step::Key(_)) | (Some(b'['), Step::Index(_)) => {}
            _ => bail!("That value is not in the save."),
        }
        let mut i = skip_ws(t, at + 1);
        let mut n = 0usize;
        let found = loop {
            if matches!(t.get(i), None | Some(b'}' | b']')) {
                break None;
            }
            let key = if open == Some(b'{') {
                let end = value_end(t, i)?;
                let key: String = serde_json::from_slice(&t[i..end]).context("A save key is not readable.")?;
                i = skip_ws(t, end);
                ensure!(t.get(i) == Some(&b':'), "A save section is not readable.");
                i = skip_ws(t, i + 1);
                Some(key)
            } else {
                None
            };
            let hit = match (step, &key) {
                (Step::Key(k), Some(key)) => k == key,
                (Step::Index(x), None) => *x == n,
                _ => false,
            };
            if hit {
                break Some(i);
            }
            n += 1;
            i = skip_ws(t, value_end(t, i)?);
            if t.get(i) == Some(&b',') {
                i = skip_ws(t, i + 1);
            }
        };
        at = found.context("That value is not in the save.")?;
    }
    Ok(at..trimmed_end(t, at)?)
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => {
            if m.contains_key(key) {
                return Some(v);
            }
            m.values().find_map(|x| find(x, key))
        }
        Value::Array(a) => a.iter().find_map(|x| find(x, key)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_elements_are_found_without_parsing() {
        let t = br#"{"a":{"$0x1":[{"x":"]},"},{"x":2}],"b":-3,"c":"q"}}"#;
        let r = span(t, "$0x1").unwrap();
        assert_eq!(&t[r.clone()], br#"[{"x":"]},"},{"x":2}]"#);
        let e = elements(&t[r]).unwrap();
        assert_eq!(e, vec![&br#"{"x":"]},"}"#[..], &br#"{"x":2}"#[..]]);
        let b = span(t, "b").unwrap();
        assert_eq!(&t[b], b"-3");
        let c = span(t, "c").unwrap();
        assert_eq!(&t[c], b"\"q\"");
        assert!(span(t, "x").is_err());
    }

    #[test]
    fn values_are_found_by_path_and_replaced_in_place() {
        let t = br#"{"a":[1, {"b":"x","c":2.5}],"d":{"e":true}}"#;
        let at = |path: &[Step]| {
            let r = locate(t, path).unwrap();
            std::str::from_utf8(&t[r]).unwrap().to_owned()
        };
        assert_eq!(at(&[Step::Key("a".into()), Step::Index(0)]), "1");
        assert_eq!(at(&[Step::Key("a".into()), Step::Index(1), Step::Key("c".into())]), "2.5");
        assert_eq!(at(&[Step::Key("d".into()), Step::Key("e".into())]), "true");
        assert!(locate(t, &[Step::Key("a".into()), Step::Index(2)]).is_err());
        assert!(locate(t, &[Step::Key("d".into()), Step::Index(0)]).is_err());
        let path: Vec<Step> = serde_json::from_str(r#"["a",1,"b"]"#).unwrap();
        assert_eq!(at(&path), "\"x\"");
    }

    #[test]
    fn floats_print_the_way_the_game_prints_them() {
        assert_eq!(game_float(2.97), "2.97");
        assert_eq!(game_float(34.65), "34.650002");
        assert_eq!(game_float(0.0), "0");
        assert_eq!(game_float(100.0), "100");
    }
}
