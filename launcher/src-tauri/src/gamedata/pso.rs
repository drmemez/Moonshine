//! The game's binary metadata files ("PSIN" plus a schema). The data is a
//! list of typed blocks; pointers are a 1-based block number in the low 20
//! bits and a byte offset above them. The schema (LSCH) gives each struct's
//! size and members, so any file can be turned into JSON without knowing it.

use std::collections::HashMap;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};

const FILL: u64 = 0xAAAA_AAAA_AAAA_AAAA;
const ANON: u32 = 0x100;
const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Member {
    hash: u32,
    offset: usize,
    kind: u8,
    sub: u8,
    extra: usize,
    r1: u16,
    r2: u16,
}

impl Member {
    fn struct_ref(&self) -> u32 {
        (self.r2 as u32) << 16 | self.r1 as u32
    }
}

#[derive(Debug)]
struct Struct {
    size: usize,
    members: Vec<Member>,
}

pub(crate) struct Doc<'d> {
    d: &'d [u8],
    structs: HashMap<u32, Struct>,
    blocks: Vec<(u32, usize, usize)>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn sections(d: &[u8]) -> HashMap<[u8; 4], (usize, usize)> {
    let mut out = HashMap::new();
    let mut o = 0;
    while o + 8 <= d.len() {
        let tag: [u8; 4] = d[o..o + 4].try_into().unwrap();
        let n = u32::from_be_bytes(d[o + 4..o + 8].try_into().unwrap()) as usize;
        if n < 8 || o + n > d.len() {
            break;
        }
        out.insert(tag, (o, n));
        o += n;
    }
    out
}

impl<'d> Doc<'d> {
    pub(crate) fn parse(d: &'d [u8]) -> Result<Self> {
        let secs = sections(d);
        ensure!(secs.contains_key(b"PSIN"), "not a game metadata file");
        let &(so, sn) = secs.get(b"LSCH").context("metadata file has no schema")?;
        let end = so + sn;
        let mut p = so + 8;
        let mut heads = Vec::new();
        while p + 32 <= end && u64_at(d, p + 16) == FILL {
            let e = u64_at(d, p + 24);
            heads.push((u64_at(d, p) as u32, (e & 0xffff_ffff) as usize, (e >> 48) as usize));
            p += 32;
        }
        let mut members = Vec::new();
        while p + 16 <= end {
            members.push(Member {
                hash: u32_at(d, p),
                offset: u32_at(d, p + 4) as usize,
                kind: d[p + 8],
                sub: d[p + 9],
                extra: u16_at(d, p + 10) as usize,
                r1: u16_at(d, p + 12),
                r2: u16_at(d, p + 14),
            });
            p += 16;
        }
        let mut structs = HashMap::new();
        let mut k = 0;
        for (key, size, count) in heads {
            ensure!(k + count <= members.len(), "metadata schema is truncated");
            structs.insert(key, Struct { size, members: members[k..k + count].to_vec() });
            k += count;
        }
        let mut blocks = Vec::new();
        let mut p = 8;
        while p + 16 <= d.len() && u64_at(d, p + 8) == FILL {
            blocks.push((u32_at(d, p), u32_at(d, p + 4) as usize, 0));
            p += 16;
        }
        let mut o = p;
        for b in &mut blocks {
            o = (o + 15) & !15;
            b.2 = o;
            o += b.1;
        }
        ensure!(o <= secs[b"PSIN"].1, "metadata blocks run past their section");
        Ok(Self { d, structs, blocks })
    }

    fn ptr(&self, v: u64) -> Option<(u32, usize)> {
        let b = (v & 0xfffff) as usize;
        if b == 0 || b > self.blocks.len() {
            return None;
        }
        let (kind, size, start) = self.blocks[b - 1];
        let off = (v >> 20) as usize;
        (off <= size).then_some((kind, start + off))
    }

    /// The first block of type `key`, decoded.
    pub(crate) fn root(&self, key: u32) -> Result<Value> {
        let &(_, _, at) = self.blocks.iter().find(|b| b.0 == key).with_context(|| format!("no {key:08x} block"))?;
        self.decode_struct(key, at, 0)
    }

    fn decode_struct(&self, key: u32, at: usize, depth: usize) -> Result<Value> {
        ensure!(depth < MAX_DEPTH, "metadata nests too deep");
        let st = self.structs.get(&key).with_context(|| format!("unknown struct {key:08x}"))?;
        ensure!(at + st.size <= self.d.len(), "struct runs past the file");
        let mut out = Map::new();
        for m in &st.members {
            if m.hash == ANON {
                continue;
            }
            out.insert(format!("{:08x}", m.hash), self.member(st, m, at + m.offset, depth)?);
        }
        Ok(Value::Object(out))
    }

    fn size_of(&self, m: &Member) -> Result<usize> {
        Ok(match m.kind {
            0x01 | 0x11 => 1,
            0x14 | 0x4a | 0x62 | 0x21 => 4,
            0x16 | 0x4f => 8,
            0x33 | 0x0d | 0x5c | 0x75 => 16,
            0x71 => 24,
            0x05 => self.structs.get(&m.struct_ref()).context("unknown struct")?.size,
            k => bail!("unknown member type {k:#x}"),
        })
    }

    fn member(&self, st: &Struct, m: &Member, a: usize, depth: usize) -> Result<Value> {
        let d = self.d;
        ensure!(a < d.len(), "member runs past the file");
        Ok(match m.kind {
            0x01 => json!(d[a] != 0),
            0x11 => json!(d[a]),
            0x14 => json!(u32_at(d, a)),
            0x4a | 0x62 => json!(format!("{:08x}", u32_at(d, a))),
            0x21 => json!(f32::from_le_bytes(d[a..a + 4].try_into().unwrap())),
            0x16 => json!(format!("{:016x}", u64_at(d, a))),
            0x4f => {
                let v = u64_at(d, a);
                if m.sub == 0x0a {
                    json!(format!("{v:016x}"))
                } else {
                    match self.ptr(v) {
                        Some((_, p)) => {
                            let e = d[p..].iter().position(|&c| c == 0).map_or(d.len(), |n| p + n);
                            json!(String::from_utf8_lossy(&d[p..e]))
                        }
                        None => Value::Null,
                    }
                }
            }
            0x33 => {
                let f = |i: usize| f32::from_le_bytes(d[a + 4 * i..a + 4 * i + 4].try_into().unwrap());
                json!([f(0), f(1), f(2), f(3)])
            }
            0x0d => json!(guid(&d[a..a + 16])),
            0x05 => self.decode_struct(m.struct_ref(), a, depth + 1)?,
            0x5c => {
                let count = u32_at(d, a) as usize;
                let em = *st.members.get(m.extra).context("array element is missing")?;
                let Some((_, p)) = self.ptr(u64_at(d, a + 8)) else { return Ok(json!([])) };
                let sz = self.size_of(&em)?;
                ensure!(p + count * sz <= d.len(), "array runs past the file");
                let mut v = Vec::with_capacity(count);
                for i in 0..count {
                    v.push(self.member(st, &em, p + i * sz, depth + 1)?);
                }
                Value::Array(v)
            }
            0x71 => {
                let count = u16_at(d, a + 16) as usize;
                let Some((kind, p)) = self.ptr(u64_at(d, a + 8)) else { return Ok(json!({})) };
                let node = self.structs.get(&kind).context("unknown map node")?;
                let (km, vm) = (node.members[0], *node.members.last().unwrap());
                ensure!(p + count * node.size <= d.len(), "map runs past the file");
                let mut out = Map::new();
                for i in 0..count {
                    let r = p + i * node.size;
                    out.insert(key_text(self.member(node, &km, r + km.offset, depth + 1)?), self.member(node, &vm, r + vm.offset, depth + 1)?);
                }
                Value::Object(out)
            }
            0x75 => {
                let groups = u32_at(d, a) as usize;
                let Some((kind, p)) = self.ptr(u64_at(d, a + 8)) else { return Ok(json!({})) };
                let group = self.structs.get(&kind).context("unknown map group")?;
                let slot = self.structs.get(&ANON).context("unknown map slot")?;
                let (km, vm) = (slot.members[0], slot.members[1]);
                ensure!(p + groups * group.size <= d.len(), "map runs past the file");
                let mut out = Map::new();
                for g in 0..groups {
                    let ga = p + g * group.size;
                    for j in 0..16 {
                        if d[ga + j] & 0x80 != 0 {
                            continue;
                        }
                        let r = ga + 16 + j * slot.size;
                        out.insert(key_text(self.member(slot, &km, r + km.offset, depth + 1)?), self.member(slot, &vm, r + vm.offset, depth + 1)?);
                    }
                }
                Value::Object(out)
            }
            0x50 => Value::Null,
            k => bail!("unknown member type {k:#x}"),
        })
    }
}

fn key_text(v: Value) -> String {
    match v {
        Value::String(s) => s,
        other => other.to_string(),
    }
}

/// A GUID in the usual text form, with the first three groups little-endian.
pub(crate) fn guid(b: &[u8]) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        u32_at(b, 0),
        u16_at(b, 4),
        u16_at(b, 6),
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}
