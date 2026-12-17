//! The stats tables. Each group holds rows of one value type; a row is
//! (base name, qualifier, owner) as indexes into three hash tables, and its
//! value. Owner 0 is the game-wide total, 1 Lucia, 2 Jason; for counters the
//! game keeps total = Lucia + Jason.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{Result, bail};
use serde_json::{Value, json};

use super::doc::{Doc, SEC_STATS};
use super::err::{self, EditError};
use super::hash::joaat;
use super::tree::{J, fmt_float};

pub const K_BASE: &str = "$0x92f37a48";
pub const K_QUAL: &str = "$0x4d20ff5b";
pub const K_OWNER: &str = "$0x46be9d78";
pub const K_VAL: &str = "$0x450ce2f0";
pub const T_BASE: &str = "$0x50983a95";
pub const T_QUAL: &str = "$0x592f1d24";
pub const T_OWNER: &str = "$0xe93457ea";
pub const MONEY_GROUP: &str = "$0x97232209";
pub const STORY: &str = "story000";

/// Group key and its value type, in the order the save lists them.
pub const GROUPS: [(&str, Kind); 9] = [
    ("$0x085ee24c", Kind::Int32),
    ("$0x0d49085d", Kind::Float),
    ("$0x77096582", Kind::Bool),
    ("$0x21b27639", Kind::Bool),
    ("$0x456ae73c", Kind::U8),
    ("$0xa17a2c2b", Kind::Int16),
    ("$0x40ee3695", Kind::U32),
    ("$0x97232209", Kind::Int64),
    ("$0x35e4daa8", Kind::Int64),
];

/// Money earned in all: rises with every source of money, so a change to a
/// source moves it too.
const LIFETIME_EARNED: u32 = 0xd518_8146;
const EARN_SOURCES: [u32; 5] = [joaat("tasks"), joaat("robberies"), joaat("safe"), joaat("till"), joaat("pickups")];

/// The money mirrors money.rs keeps in step: (name, index used when a save's
/// name table doesn't reach that far).
const MONEY_STATS: [(&str, usize); 5] = [
    ("moneyownednowbank", 262),
    ("moneyownednow", 274),
    ("moneyownednowsavings", 275),
    ("moneyownednowpocket", 265),
    ("moneyownednowstash", 266),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Int32,
    Float,
    Bool,
    U8,
    Int16,
    U32,
    Int64,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Int32 => "int32",
            Kind::Float => "float",
            Kind::Bool => "bool",
            Kind::U8 => "u8",
            Kind::Int16 => "int16",
            Kind::U32 => "u32",
            Kind::Int64 => "int64",
        }
    }

    /// The highest value the slot holds (values are never set below zero).
    pub fn max(self) -> f64 {
        match self {
            Kind::Int32 => i32::MAX as f64,
            Kind::U32 => u32::MAX as f64,
            Kind::Int64 => i64::MAX as f64,
            Kind::Int16 => i16::MAX as f64,
            Kind::U8 => 255.0,
            Kind::Float => 1e12,
            Kind::Bool => 1.0,
        }
    }
}

/// A stat value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum V {
    Int(i64),
    Float(f64),
    Bool(bool),
}

impl V {
    pub fn f(self) -> f64 {
        match self {
            V::Int(i) => i as f64,
            V::Float(f) => f,
            V::Bool(b) => b as i64 as f64,
        }
    }

    pub fn i(self) -> i64 {
        match self {
            V::Int(i) => i,
            V::Float(f) => f as i64,
            V::Bool(b) => b as i64,
        }
    }

    pub fn json(self) -> Value {
        match self {
            V::Int(i) => json!(i),
            V::Float(f) => json!(f),
            V::Bool(b) => json!(b),
        }
    }

    fn token(self, kind: Kind) -> J {
        match (kind, self) {
            (Kind::Bool, v) => J::Bool(v.f() != 0.0),
            (Kind::Float, v) => J::Num(fmt_float(v.f())),
            (_, v) => J::int(v.i()),
        }
    }

    fn of(kind: Kind, j: &J) -> Result<V> {
        Ok(match kind {
            Kind::Bool => V::Bool(j.as_bool().ok_or_else(|| anyhow::Error::from(err::code("verify_failed")))?),
            Kind::Float => V::Float(j.as_f64().ok_or_else(|| anyhow::Error::from(err::code("verify_failed")))?),
            _ => V::Int(j.as_i64().ok_or_else(|| anyhow::Error::from(err::code("verify_failed")))?),
        })
    }
}

/// Whether two values are the same for a stat of this kind.
pub fn same(kind: Kind, a: V, b: V) -> bool {
    match kind {
        Kind::Bool => (a.f() != 0.0) == (b.f() != 0.0),
        Kind::Float => (a.f() - b.f()).abs() <= 1e-6f64.max(b.f().abs() * 1e-6),
        _ => a.i() == b.i(),
    }
}

/// A new value checked against the stat's type and range.
pub fn coerce(kind: Kind, v: &Value) -> Result<V> {
    if kind == Kind::Bool {
        return match v {
            Value::Bool(b) => Ok(V::Bool(*b)),
            Value::Number(n) if n.as_i64() == Some(0) || n.as_i64() == Some(1) => Ok(V::Bool(n.as_i64() == Some(1))),
            _ => bail!(err::code("bad_value")),
        };
    }
    let Some(f) = v.as_f64().filter(|_| !v.is_boolean()) else { bail!(err::code("bad_value")) };
    if kind == Kind::Float {
        if !f.is_finite() || !(0.0..=kind.max()).contains(&f) {
            bail!(err::code("out_of_range"));
        }
        return Ok(V::Float(f));
    }
    let i = match v.as_i64() {
        Some(i) => i,
        None if f.fract() == 0.0 && f.abs() < 9.3e18 => f as i64,
        None if f.fract() != 0.0 => bail!(err::code("bad_value")),
        None => bail!(err::code("out_of_range")),
    };
    if i < 0 || i as f64 > kind.max() {
        bail!(err::code("out_of_range"));
    }
    Ok(V::Int(i))
}

pub fn coerce_v(kind: Kind, v: V) -> Result<V> {
    coerce(kind, &v.json())
}

#[derive(Debug, Clone)]
pub struct Group {
    pub key: &'static str,
    pub kind: Kind,
    pub base: Vec<usize>,
    pub qual: Vec<usize>,
    pub owner: Vec<usize>,
    pub value: Vec<V>,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub group: &'static str,
    pub row: usize,
    pub kind: Kind,
    pub base: usize,
    pub qual: usize,
    pub owner: usize,
    pub value: V,
}

/// The stats of one save, with changes queued until `apply`.
#[derive(Debug, Clone)]
pub struct Stats {
    pub groups: Vec<Group>,
    pub base_names: Vec<u32>,
    pub qual_names: Vec<u32>,
    pub owner_names: Vec<u32>,
    where_: HashMap<(u32, u32, u32), (usize, usize)>,
    changes: BTreeMap<(usize, usize), Change>,
}

/// One stat change: the row as read and the value it should get.
#[derive(Debug, Clone)]
pub struct Change {
    pub group: String,
    pub row: usize,
    pub base: usize,
    pub qual: usize,
    pub owner: usize,
    pub value: V,
    pub new_value: Value,
    pub label: String,
}

fn hashes(v: Option<&J>) -> Vec<u32> {
    v.map(|x| x.items().iter().map(|h| h.as_i64().unwrap_or(0) as u32).collect()).unwrap_or_default()
}

impl Stats {
    pub fn read(doc: &mut Doc) -> Result<Stats> {
        let root = doc.root(SEC_STATS)?;
        let mut groups = Vec::new();
        for (key, kind) in GROUPS {
            let Some(g) = root.get(key).filter(|g| g.is_obj()) else { continue };
            let cols: Vec<&[J]> = [K_BASE, K_QUAL, K_OWNER, K_VAL].iter().map(|k| g.get(k).map_or(&[][..], J::items)).collect();
            if cols.iter().any(|c| c.len() != cols[0].len()) {
                bail!(err::layout("A stats group has columns of different lengths."));
            }
            let idx = |c: &[J]| c.iter().map(|x| x.as_i64().unwrap_or(0) as usize).collect::<Vec<_>>();
            let value = cols[3].iter().map(|x| V::of(kind, x)).collect::<Result<Vec<_>>>()?;
            groups.push(Group { key, kind, base: idx(cols[0]), qual: idx(cols[1]), owner: idx(cols[2]), value });
        }
        let base_names = hashes(root.get(T_BASE));
        let qual_names = hashes(root.get(T_QUAL));
        let owner_names = hashes(root.get(T_OWNER));
        let mut where_ = HashMap::new();
        for (gi, g) in groups.iter().enumerate() {
            for r in 0..g.value.len() {
                let k = (
                    base_names.get(g.base[r]).copied().unwrap_or(0),
                    qual_names.get(g.qual[r]).copied().unwrap_or(0),
                    owner_names.get(g.owner[r]).copied().unwrap_or(0),
                );
                where_.insert(k, (gi, r));
            }
        }
        Ok(Stats { groups, base_names, qual_names, owner_names, where_, changes: BTreeMap::new() })
    }

    pub fn group(&self, key: &str) -> Option<(usize, &Group)> {
        self.groups.iter().enumerate().find(|(_, g)| g.key == key)
    }

    fn locate(&self, base: u32, qual: u32, owner: u32) -> Option<(usize, usize)> {
        self.where_.get(&(base, qual, owner)).copied()
    }

    pub fn row_at(&self, gi: usize, r: usize) -> Row {
        let g = &self.groups[gi];
        let value = self.changes.get(&(gi, r)).and_then(|c| coerce(g.kind, &c.new_value).ok()).unwrap_or(g.value[r]);
        Row { group: g.key, row: r, kind: g.kind, base: g.base[r], qual: g.qual[r], owner: g.owner[r], value }
    }

    /// The row named by hashes; `qual` 0 is no qualifier, `owner` is a
    /// hash such as joaat("story000").
    pub fn row(&self, base: u32, qual: u32, owner: u32) -> Option<Row> {
        self.locate(base, qual, owner).map(|(g, r)| self.row_at(g, r))
    }

    pub fn value(&self, base: u32, qual: u32, owner: u32) -> Option<V> {
        self.row(base, qual, owner).map(|r| r.value)
    }

    /// Queues a change; false when the save has no such row.
    pub fn set(&mut self, base: u32, qual: u32, owner: u32, new: V, label: &str) -> bool {
        let Some((gi, r)) = self.locate(base, qual, owner) else { return false };
        let g = &self.groups[gi];
        let old = g.value[r];
        let new = if g.kind == Kind::Float { V::Float(new.f() as f32 as f64) } else { new };
        if same(g.kind, old, new) {
            self.changes.remove(&(gi, r));
            return true;
        }
        self.changes.insert(
            (gi, r),
            Change {
                group: g.key.into(),
                row: r,
                base: g.base[r],
                qual: g.qual[r],
                owner: g.owner[r],
                value: old,
                new_value: new.json(),
                label: label.into(),
            },
        );
        true
    }

    pub fn pending(&self) -> Vec<Change> {
        self.changes.values().cloned().collect()
    }

    /// Writes the queued changes. Returns the log.
    pub fn apply(&mut self, doc: &mut Doc) -> Result<Vec<Value>> {
        let changes = std::mem::take(&mut self.changes);
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        apply_changes(doc, &changes.into_values().collect::<Vec<_>>())
    }

    /// The base indexes of the money mirrors, which only money.rs changes.
    pub fn money_bases(&self) -> Vec<usize> {
        let mut first: HashMap<u32, usize> = HashMap::new();
        for (i, h) in self.base_names.iter().enumerate() {
            first.entry(*h).or_insert(i);
        }
        MONEY_STATS
            .iter()
            .filter_map(|(name, usual)| {
                first.get(&joaat(name)).copied().or(if *usual >= self.base_names.len() { Some(*usual) } else { None })
            })
            .collect()
    }
}

/// Writes stat changes made against the save as read, keeping each
/// game-wide total equal to Lucia + Jason where it was before, and the
/// money-earned totals in step with the sources changed.
pub fn apply_changes(doc: &mut Doc, changes: &[Change]) -> Result<Vec<Value>> {
    let st = Stats::read(doc)?;
    let prot = st.money_bases();
    let mut fin: BTreeMap<(usize, usize), V> = BTreeMap::new();
    let mut explicit_total = HashSet::new();
    let mut log = Vec::new();
    for ch in changes {
        let Some((gi, g)) = st.group(&ch.group) else { bail!(err::code("stale_item")) };
        let r = ch.row;
        if r >= g.value.len() || (g.base[r], g.qual[r], g.owner[r]) != (ch.base, ch.qual, ch.owner) {
            bail!(err::code("stale_item"));
        }
        if !same(g.kind, g.value[r], ch.value) {
            bail!(err::code("stale_item"));
        }
        if g.key == MONEY_GROUP && prot.contains(&g.base[r]) {
            bail!(err::code("protected_stat"));
        }
        let nv = coerce(g.kind, &ch.new_value)?;
        if same(g.kind, nv, g.value[r]) {
            continue;
        }
        fin.insert((gi, r), nv);
        if g.owner[r] == 0 {
            explicit_total.insert((gi, r));
        }
        log.push(json!({"what": "stat", "group": g.key, "row": r, "label": ch.label, "from": g.value[r].json(), "to": nv.json()}));
    }

    let mut at: HashMap<(usize, usize, usize, usize), usize> = HashMap::new();
    for (gi, g) in st.groups.iter().enumerate() {
        for r in 0..g.value.len() {
            at.insert((gi, g.base[r], g.qual[r], g.owner[r]), r);
        }
    }
    for (gi, r) in fin.keys().copied().collect::<Vec<_>>() {
        let g = &st.groups[gi];
        if g.kind == Kind::Bool || !(g.owner[r] == 1 || g.owner[r] == 2) {
            continue;
        }
        let k = |o| at.get(&(gi, g.base[r], g.qual[r], o)).copied();
        let (Some(r0), Some(r1), Some(r2)) = (k(0), k(1), k(2)) else { continue };
        if explicit_total.contains(&(gi, r0)) {
            continue;
        }
        let (v0, v1, v2) = (g.value[r0], g.value[r1], g.value[r2]);
        if !same(g.kind, v0, sum(g.kind, v1, v2)) {
            continue;
        }
        let total = coerce_v(g.kind, sum(g.kind, *fin.get(&(gi, r1)).unwrap_or(&v1), *fin.get(&(gi, r2)).unwrap_or(&v2)))?;
        if !same(g.kind, total, v0) {
            fin.insert((gi, r0), total);
            log.push(json!({"what": "stat_total", "group": g.key, "row": r0, "from": v0.json(), "to": total.json()}));
        }
    }

    let (a, q) = (&st.base_names, &st.qual_names);
    let mut delta = [0i64; 3];
    for (&(gi, r), nv) in &fin {
        let g = &st.groups[gi];
        if a.get(g.base[r]) == Some(&LIFETIME_EARNED)
            && g.qual[r] != 0
            && q.get(g.qual[r]).is_some_and(|h| EARN_SOURCES.contains(h))
            && (g.owner[r] == 1 || g.owner[r] == 2)
        {
            delta[g.owner[r]] += nv.i() - g.value[r].i();
        }
    }
    if delta[1] != 0 || delta[2] != 0 {
        for (gi, g) in st.groups.iter().enumerate() {
            for r in 0..g.value.len() {
                if a.get(g.base[r]) != Some(&LIFETIME_EARNED) || g.qual[r] != 0 || fin.contains_key(&(gi, r)) {
                    continue;
                }
                let o = g.owner[r];
                let add = if o == 0 { delta[1] + delta[2] } else { delta.get(o).copied().unwrap_or(0) };
                if add != 0 {
                    let nv = coerce_v(g.kind, V::Int((g.value[r].i() + add).max(0)))?;
                    fin.insert((gi, r), nv);
                    log.push(json!({"what": "stat_total", "group": g.key, "row": r, "from": g.value[r].json(), "to": nv.json()}));
                }
            }
        }
    }

    let root = doc.root_mut(SEC_STATS)?;
    for ((gi, r), nv) in fin {
        let g = &st.groups[gi];
        let vals = root.key_mut(g.key)?.key_mut(K_VAL)?.items_mut()?;
        if vals.len() != g.value.len() {
            bail!(err::layout("A stats group changed length."));
        }
        if !same(g.kind, V::of(g.kind, &vals[r])?, g.value[r]) {
            bail!(err::code("verify_failed"));
        }
        vals[r] = nv.token(g.kind);
    }
    Ok(log)
}

fn sum(kind: Kind, a: V, b: V) -> V {
    match kind {
        Kind::Float => V::Float(a.f() + b.f()),
        _ => V::Int(a.i() + b.i()),
    }
}

/// A change as the page sends it: {group, row, base, qual, owner, value, newValue, label}.
pub fn change_of(v: &Value) -> Result<Change> {
    let bad = || anyhow::Error::from(EditError::new("bad_request").part("stats"));
    let num = |k: &str| v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).ok_or_else(bad);
    let value = match v.get("value") {
        Some(Value::Bool(b)) => V::Bool(*b),
        Some(x) if x.is_i64() || x.is_u64() => V::Int(x.as_i64().unwrap_or(i64::MAX)),
        Some(x) if x.is_f64() => V::Float(x.as_f64().unwrap()),
        _ => return Err(bad()),
    };
    Ok(Change {
        group: v.get("group").and_then(Value::as_str).ok_or_else(bad)?.into(),
        row: num("row")? as usize,
        base: num("base")? as usize,
        qual: num("qual")? as usize,
        owner: num("owner")? as usize,
        value,
        new_value: v.get("newValue").cloned().ok_or_else(bad)?,
        label: v.get("label").and_then(Value::as_str).unwrap_or_default().into(),
    })
}
