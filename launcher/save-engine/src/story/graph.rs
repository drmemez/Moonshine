//! The story flow graph from the game's story archive, and what each content
//! step is (its name and kind) from the content database beside it.
//!
//! A step has ports; firing a port starts the steps on its start list and
//! stops the ones on its stop list. Which step types sit and wait once
//! started was worked out from real saves: a type that is ever found waiting
//! without conditions waits by nature, and a type found waiting only when it
//! carries conditions waits only when it has some.

use std::collections::{HashMap, HashSet};

use anyhow::{ensure, Context, Result};
use serde_json::Value;

pub const JOIN: u64 = 0x1868_b8dd_8cac_6a0d;
pub const MERGE: u64 = 0xd65a_6753_fd8f_adc9;
/// The port a join or merge fires once it has its inputs.
pub const DONE: u32 = 0x304d_4edd;
/// A step that adds its tag while it runs.
const TAG_WHILE: (&str, &str) = ("16262cbf", "7bf6dc5f");
/// A step that adds its tag for good.
const TAG_SET: (&str, &str) = ("16262cbf", "6e4a88bf");
const NEED: (&str, &str) = ("b9d2406c", "ced85689");
const GUID: (&str, &str) = ("b35dbac1", "f22c0512");
/// Steps that set a playable character's schedule: which character, and the schedule.
const SCHEDULE_STEP: u64 = 0x8b17_2459_2757_5616;
const SCHEDULE_WHO: (&str, &str) = ("16262cbf", "4f31c2d3");
const SCHEDULE_WHAT: (&str, &str) = ("16262cbf", "a2f96997");
/// Steps that unlock content; the save lists every one that has run.
const UNLOCK: u32 = 0x5877_65de;

/// Mission steps, by the high half of their type. A mission ends through one
/// of its result ports; the first one present is the normal pass.
const CONTENT: [u32; 5] = [0x35d4_c724, 0x5ccd_7730, 0x16a2_ba4b, 0x3a48_571f, 0xb5da_cfe6];
pub const RESULTS: [u32; 6] = [0x362e_5b2f, 0xbc3b_aa01, 0xce76_4e76, 0x3574_9c75, 0x46dd_3f46, 0xf9c1_a50c];

const WAITS: [u64; 34] = [
    0x16a2ba4ba3d0c830, 0x17ccc125edf2c9d2, 0x1868b8dd8cac6a0d, 0x23bc0e2067bbcb8d, 0x3110876715756af4,
    0x35a6102bac061a71, 0x35d4c7240a9e5aac, 0x3a48571f839379a0, 0x3b9bf9ead06717c1, 0x3d9916a23dde7511,
    0x40836152c8480d3c, 0x46a3aa4ee113f19b, 0x49269997b11e4efd, 0x5a8957fac7b14108, 0x5b5fb3449de98c07,
    0x5ccd7730774944e5, 0x72d5b19ecf23049c, 0x86ea4bc735b566c9, 0x8ea8f71f7cf3a042, 0x9e78a8055536758e,
    0xa4a8db73c5e77119, 0xb41c7b269b7295ea, 0xb5dacfe62a7d6ea8, 0xb891afdcc2dd5a3d, 0xcb534cdb70184ca5,
    0xcb860fb089452b43, 0xce3f76348cf58517, 0xdc63277907ca3439, 0xdd87b432a17b1797, 0xe3f0759d28b5f6a0,
    0xe49121b971ae5889, 0xf05743e8f22560af, 0xf7d90ee0b8418288, 0xfc588bad7d923fff,
];
const WAITS_WHEN_GATED: [u64; 5] =
    [0x2f5a98ef235161ae, 0xa46faa0e1aff04c3, 0xb72f3453a67d7d8a, 0xcb62622b63524b29, 0xe9eb8af7845fcf13];

pub struct Port {
    pub id: u32,
    pub start: Vec<u32>,
    pub stop: Vec<u32>,
}

pub struct Node {
    pub kind: u64,
    pub ports: Vec<Port>,
    pub gated: bool,
}

#[derive(Clone, Copy)]
pub struct Content {
    pub name: u32,
    pub kind: u32,
}

pub struct Graph {
    pub nodes: HashMap<u32, Node>,
    /// target -> (source, port) for every start link.
    pub preds: HashMap<u32, Vec<(u32, u32)>>,
    pub succs: HashMap<u32, Vec<u32>>,
    pub need: HashMap<u32, u32>,
    pub tag_while: HashMap<u32, u32>,
    pub tag_set: HashMap<u32, u32>,
    pub guid: HashMap<u32, String>,
    pub content: HashMap<u32, Content>,
    /// (step, character, schedule) for each step that makes a character playable.
    pub schedules: Vec<(u32, u32, u32)>,
    /// The step a new game starts from.
    pub start: u32,
    waits: HashSet<u64>,
    waits_gated: HashSet<u64>,
}

fn hex32(v: &Value) -> Option<u32> {
    match v {
        Value::String(s) => u32::from_str_radix(s, 16).ok(),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

fn ids(v: &Value) -> Vec<u32> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_u64().and_then(|n| u32::try_from(n).ok())).collect())
        .unwrap_or_default()
}

fn column<'a>(props: &'a Value, col: (&str, &str)) -> impl Iterator<Item = (u32, &'a Value)> {
    props[col.0][col.1]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.parse().ok()?, v)))
}

impl Graph {
    /// `root` is the flow graph document; `db` the content database, records
    /// of {GUID, name hash, kind}.
    pub fn build(root: &Value, db: &[u8]) -> Result<Self> {
        let raw = root["e492ee45"].as_object().context("The story graph has no steps.")?;
        let mut nodes = HashMap::with_capacity(raw.len());
        let mut preds: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        let mut succs: HashMap<u32, Vec<u32>> = HashMap::new();
        for (key, v) in raw {
            let id: u32 = key.parse().context("A story step has a bad id.")?;
            let kind = v["3165b05d"]
                .as_str()
                .and_then(|s| u64::from_str_radix(s, 16).ok())
                .context("A story step has no type.")?;
            let mut ports = Vec::new();
            for (p, links) in v["d9000d42"]["dfa67420"].as_object().into_iter().flatten() {
                let port = u32::from_str_radix(p, 16).context("A story step has a bad port.")?;
                let (start, stop) = (ids(&links["50c89589"]), ids(&links["d8cbfcd9"]));
                for &t in &start {
                    preds.entry(t).or_default().push((id, port));
                    succs.entry(id).or_default().push(t);
                }
                ports.push(Port { id: port, start, stop });
            }
            ports.sort_by_key(|p| p.id);
            let gated = v["e7a3009e"]["e7a3009e"].as_array().is_some_and(|c| !c.is_empty());
            nodes.insert(id, Node { kind, ports, gated });
        }
        for p in preds.values_mut() {
            p.sort_unstable();
        }
        for s in succs.values_mut() {
            s.sort_unstable();
            s.dedup();
        }
        let props = &root["eab9e422"];
        let need = column(props, NEED).filter_map(|(k, v)| Some((k, hex32(v)?))).collect();
        let tag_while = column(props, TAG_WHILE).filter_map(|(k, v)| Some((k, hex32(v)?))).collect();
        let tag_set = column(props, TAG_SET).filter_map(|(k, v)| Some((k, hex32(v)?))).collect();
        let guid: HashMap<u32, String> =
            column(props, GUID).filter_map(|(k, v)| Some((k, v.as_str()?.to_owned()))).collect();
        // The database holds several tables of {GUID, name, kind} records at
        // different 8-byte alignments; a GUID's first appearance is its record.
        ensure!(db.len() >= 24, "The content database is empty.");
        let mut by_guid: HashMap<&[u8], Content> = HashMap::with_capacity(db.len() / 24);
        for at in (0..=db.len() - 24).step_by(8) {
            let r = &db[at..at + 24];
            by_guid.entry(&r[..16]).or_insert(Content {
                name: u32::from_le_bytes(r[16..20].try_into().unwrap()),
                kind: u32::from_le_bytes(r[20..24].try_into().unwrap()),
            });
        }
        let wanted: HashSet<&str> = guid.values().map(String::as_str).collect();
        let by_guid: HashMap<String, Content> = by_guid
            .into_iter()
            .filter_map(|(k, c)| {
                let g = crate::gamedata::pso::guid(k);
                wanted.contains(g.as_str()).then_some((g, c))
            })
            .collect();
        let content = guid.iter().filter_map(|(&n, g)| Some((n, *by_guid.get(g)?))).collect();
        let what: HashMap<u32, u32> = column(props, SCHEDULE_WHAT).filter_map(|(k, v)| Some((k, hex32(v)?))).collect();
        let mut schedules: Vec<(u32, u32, u32)> = column(props, SCHEDULE_WHO)
            .filter(|(k, _)| nodes.get(k).is_some_and(|n: &Node| n.kind == SCHEDULE_STEP))
            .filter_map(|(k, v)| Some((k, hex32(v)?, *what.get(&k)?)))
            .collect();
        schedules.sort_unstable();
        let start = root["671d4ee2"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .context("The story graph has no starting step.")?;
        ensure!(nodes.contains_key(&start), "The story graph's starting step is missing.");
        Ok(Self {
            nodes,
            preds,
            succs,
            need,
            tag_while,
            tag_set,
            guid,
            content,
            schedules,
            start,
            waits: WAITS.into_iter().collect(),
            waits_gated: WAITS_WHEN_GATED.into_iter().collect(),
        })
    }

    pub fn kind(&self, x: u32) -> u64 {
        self.nodes.get(&x).map_or(0, |n| n.kind)
    }

    pub fn is_gate(&self, x: u32) -> bool {
        matches!(self.kind(x), JOIN | MERGE)
    }

    pub fn is_content(&self, x: u32) -> bool {
        CONTENT.contains(&((self.kind(x) >> 32) as u32))
    }

    pub fn is_unlock(&self, x: u32) -> bool {
        (self.kind(x) >> 32) as u32 == UNLOCK
    }

    pub fn waits(&self, x: u32) -> bool {
        let Some(n) = self.nodes.get(&x) else { return false };
        self.waits.contains(&n.kind) || (n.gated && self.waits_gated.contains(&n.kind))
    }

    pub fn indegree(&self, x: u32) -> u32 {
        self.preds.get(&x).map_or(0, |p| p.len() as u32)
    }

    /// Inputs a join or merge needs before it fires.
    pub fn needed(&self, x: u32) -> u32 {
        if self.kind(x) == JOIN {
            self.indegree(x)
        } else {
            self.need.get(&x).copied().unwrap_or(1)
        }
    }

    pub fn port(&self, x: u32, port: u32) -> Option<&Port> {
        self.nodes.get(&x)?.ports.iter().find(|p| p.id == port)
    }

    /// The port a mission step ends through when it is passed normally.
    pub fn pass_port(&self, x: u32) -> Option<u32> {
        let n = self.nodes.get(&x)?;
        RESULTS.into_iter().find(|r| n.ports.iter().any(|p| p.id == *r))
    }

    /// Every tag any step can add, so a rebuilt story can clear the old ones.
    pub fn all_tags(&self) -> HashSet<u32> {
        self.tag_while.values().chain(self.tag_set.values()).copied().collect()
    }
}
