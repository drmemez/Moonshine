//! The game's English text table: a hash map from a 32-bit key to a string
//! index, followed by the strings themselves, NUL-terminated, in index order
//! across a few pages. The file is a resource whose pages sit at their
//! virtual address minus `BASE`.

use std::collections::HashMap;

use anyhow::{bail, ensure, Context, Result};

const BASE: u64 = 0x5000_0000;
const TABLE_VA: u64 = BASE + 0x60;
const TABLE_FLAGS: u32 = 0x101;
const PAGE_FLAGS: u32 = 0x10;
const GROUP: usize = 16 + 16 * 16;
/// A slot's low 24 bits say what kind of entry it is; 1 is a plain string.
const PLAIN: u64 = 1;

pub(crate) struct Text {
    strings: HashMap<u32, String>,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// (flags, size, file offset) of each page, from the page list near the end.
fn pages(b: &[u8]) -> Result<Vec<(u32, usize, usize)>> {
    let start = (0..b.len().saturating_sub(16))
        .step_by(8)
        .find(|&at| u32_at(b, at) == TABLE_FLAGS && u64_at(b, at + 8) == TABLE_VA)
        .context("The game's text table has no page list.")?;
    let mut out = Vec::new();
    let mut at = start;
    while at + 16 <= b.len() {
        let flags = u32_at(b, at);
        if !out.is_empty() && flags != PAGE_FLAGS {
            break;
        }
        let size = u32_at(b, at + 4) as usize;
        let offset = u64_at(b, at + 8)
            .checked_sub(BASE)
            .context("A text page points outside the file.")? as usize;
        ensure!(offset + size <= b.len(), "A text page runs past the file.");
        out.push((flags, size, offset));
        at += 16;
    }
    ensure!(out.len() >= 2, "The game's text table has no strings.");
    Ok(out)
}

impl Text {
    pub(crate) fn parse(b: &[u8]) -> Result<Self> {
        let pages = pages(b)?;
        let (_, table_size, table_at) = pages[0];
        ensure!(table_size % GROUP == 0, "The game's text table has an odd size.");
        let mut index = Vec::new();
        for g in 0..table_size / GROUP {
            let at = table_at + g * GROUP;
            for slot in 0..16 {
                if b[at + slot] & 0x80 != 0 {
                    continue;
                }
                let s = at + 16 + slot * 16;
                let (key, v) = (u32_at(b, s), u64_at(b, s + 8));
                if v & 0xff_ffff == PLAIN {
                    index.push((key, (v >> 24) as usize));
                }
            }
        }
        let mut list: Vec<&[u8]> = Vec::new();
        for &(_, size, at) in &pages[1..] {
            let page = &b[at..at + size];
            let mut parts: Vec<&[u8]> = page.split(|&c| c == 0).collect();
            parts.pop();
            list.extend(parts);
        }
        let mut strings = HashMap::with_capacity(index.len());
        for (key, i) in index {
            let Some(s) = list.get(i) else {
                bail!("The game's text table points past its strings.");
            };
            strings.insert(key, String::from_utf8_lossy(s).into_owned());
        }
        Ok(Self { strings })
    }

    pub(crate) fn get(&self, key: u32) -> Option<&str> {
        self.strings.get(&key).map(String::as_str).filter(|s| !s.is_empty())
    }
}
