//! A decrypted save (JSAV) open for editing: an index of sections, each one
//! JSON object, with the bytes between them kept as they are. Sections are
//! parsed only when a change asks for them and written back only when changed.

use anyhow::{Result, bail};

use super::err;
use super::tree::J;

/// The section that holds both characters' inventories (and the storages).
pub const SEC_INVENTORY: u32 = 0xd3f5_9a5e;
/// The stats tables.
pub const SEC_STATS: u32 = 0x0635_cbd9;
/// Every section's JSON sits under this key, then under the section's own hash.
pub const K_ROOT: &str = "$0x7a47cb05";

enum Body {
    Raw,
    Parsed(J),
    Changed(J),
}

struct Section {
    hash: u32,
    entry: [u32; 5],
    raw: Vec<u8>,
    body: Body,
}

pub struct Doc {
    head: Vec<u8>,
    sections: Vec<Section>,
    gaps: Vec<Vec<u8>>,
    tail: Vec<u8>,
    /// A rebuilt file is never shorter than the file the edit started from.
    min_len: usize,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// The zero bytes after the JSON: a NUL, then up to the next 16-byte boundary
/// (2 to 17 in all), as the game writes them.
pub fn padding(body_end: usize) -> usize {
    2 + (16 - (body_end + 2) % 16) % 16
}

impl Doc {
    pub fn parse(b: &[u8]) -> Result<Doc> {
        if b.len() < 16 || &b[..4] != b"JSAV" {
            bail!(err::code("not_jsav"));
        }
        let n = u32_at(b, 8) as usize + u32_at(b, 12) as usize;
        if n == 0 || 16 + 20 * n > b.len() {
            bail!(err::layout("The save index is damaged."));
        }
        let mut sections: Vec<Section> = Vec::with_capacity(n);
        for k in 0..n {
            let at = 16 + 20 * k;
            let entry = std::array::from_fn(|i| u32_at(b, at + 4 * i));
            let (off, size) = (entry[3] as usize, entry[4] as usize);
            if off + size > b.len() || sections.last().is_some_and(|s| off < (s.entry[3] + s.entry[4]) as usize) {
                bail!(err::layout("The save index is damaged."));
            }
            sections.push(Section { hash: entry[0], entry, raw: b[off..off + size].to_vec(), body: Body::Raw });
        }
        let gaps = sections
            .windows(2)
            .map(|w| b[(w[0].entry[3] + w[0].entry[4]) as usize..w[1].entry[3] as usize].to_vec())
            .collect();
        let first = sections[0].entry[3] as usize;
        let last = sections.last().unwrap();
        let end = (last.entry[3] + last.entry[4]) as usize;
        let tail = b[end..(end + 4).min(b.len())].to_vec();
        Ok(Doc { head: b[..first].to_vec(), sections, gaps, tail, min_len: b.len() })
    }

    fn at(&self, hash: u32) -> Result<usize> {
        self.sections.iter().position(|s| s.hash == hash).ok_or_else(|| {
            err::layout(format!("This save has no {hash:08x} section; its layout is not one Moonshine knows.")).into()
        })
    }

    pub fn has(&self, hash: u32) -> bool {
        self.sections.iter().any(|s| s.hash == hash)
    }

    /// Section hashes in file order.
    pub fn hashes(&self) -> Vec<u32> {
        self.sections.iter().map(|s| s.hash).collect()
    }

    fn load(&mut self, i: usize) -> Result<()> {
        let s = &mut self.sections[i];
        if matches!(s.body, Body::Raw) {
            s.body = Body::Parsed(J::parse(&s.raw)?);
        }
        Ok(())
    }

    /// The parsed section.
    pub fn tree(&mut self, hash: u32) -> Result<&J> {
        let i = self.at(hash)?;
        self.load(i)?;
        Ok(match &self.sections[i].body {
            Body::Parsed(j) | Body::Changed(j) => j,
            Body::Raw => unreachable!(),
        })
    }

    /// The parsed section, to change; it is written back when the file is built.
    pub fn tree_mut(&mut self, hash: u32) -> Result<&mut J> {
        let i = self.at(hash)?;
        self.load(i)?;
        let s = &mut self.sections[i];
        if let Body::Parsed(_) = s.body {
            let Body::Parsed(j) = std::mem::replace(&mut s.body, Body::Raw) else { unreachable!() };
            s.body = Body::Changed(j);
        }
        Ok(match &mut s.body {
            Body::Changed(j) => j,
            _ => unreachable!(),
        })
    }

    /// The section's own object: `root[K_ROOT]["$0x<hash>"]`.
    pub fn root(&mut self, hash: u32) -> Result<&J> {
        let key = format!("$0x{hash:08x}");
        self.tree(hash)?.path(&[K_ROOT, &key])
    }

    pub fn root_mut(&mut self, hash: u32) -> Result<&mut J> {
        let key = format!("$0x{hash:08x}");
        self.tree_mut(hash)?.path_mut(&[K_ROOT, &key])
    }

    /// The section's text as it stands now.
    pub fn text(&self, hash: u32) -> Result<Vec<u8>> {
        let s = &self.sections[self.at(hash)?];
        Ok(match &s.body {
            Body::Changed(j) => j.to_bytes(),
            _ => s.raw.clone(),
        })
    }

    /// Replaces a section's text. It must be JSON.
    pub fn set_text(&mut self, hash: u32, text: Vec<u8>) -> Result<()> {
        J::parse(&text)?;
        let i = self.at(hash)?;
        let s = &mut self.sections[i];
        s.raw = text;
        s.body = Body::Raw;
        Ok(())
    }

    fn natural_len(&self) -> usize {
        let body: usize = self.sections.iter().map(|s| self.len_of(s)).sum::<usize>()
            + self.gaps.iter().map(Vec::len).sum::<usize>()
            + self.head.len()
            + self.tail.len();
        body + padding(body)
    }

    fn len_of(&self, s: &Section) -> usize {
        match &s.body {
            Body::Changed(j) => j.to_bytes().len(),
            _ => s.raw.len(),
        }
    }

    /// Marks the end of one part of an edit: the file the next part starts
    /// from is never shorter than this one, as when each part is written out.
    pub fn checkpoint(&mut self) {
        self.min_len = self.min_len.max(self.natural_len());
    }

    /// The file with every change in it.
    pub fn build(&self) -> Vec<u8> {
        let mut out = self.head.clone();
        let mut entries = Vec::with_capacity(self.sections.len());
        for (i, s) in self.sections.iter().enumerate() {
            let text = match &s.body {
                Body::Changed(j) => std::borrow::Cow::Owned(j.to_bytes()),
                _ => std::borrow::Cow::Borrowed(&s.raw),
            };
            let mut e = s.entry;
            e[3] = out.len() as u32;
            e[4] = text.len() as u32;
            entries.push(e);
            out.extend_from_slice(&text);
            if let Some(g) = self.gaps.get(i) {
                out.extend_from_slice(g);
            }
        }
        out.extend_from_slice(&self.tail);
        for (k, e) in entries.iter().enumerate() {
            for (j, v) in e.iter().enumerate() {
                out[16 + 20 * k + 4 * j..16 + 20 * k + 4 * j + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        let pad = padding(out.len());
        out.resize(out.len() + pad, 0);
        if out.len() < self.min_len {
            out.resize(self.min_len, 0);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jsav(sections: &[(u32, &[u8])]) -> Vec<u8> {
        let n = sections.len();
        let mut b = b"JSAV".to_vec();
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(n as u32).to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        let mut off = 16 + 20 * n;
        for (h, t) in sections {
            for v in [*h, 1, 0, off as u32, t.len() as u32] {
                b.extend_from_slice(&v.to_le_bytes());
            }
            off += t.len() + 1;
        }
        for (_, t) in sections {
            b.extend_from_slice(t);
            b.push(0);
        }
        b.extend_from_slice(&[0, 0, 0]);
        let pad = padding(b.len());
        b.resize(b.len() + pad, 0);
        b
    }

    #[test]
    fn untouched_and_read_sections_rebuild_the_same_file() {
        let b = jsav(&[(1, br#"{"a":1.000000}"#), (2, br#"{"b":[1,2]}"#)]);
        let mut d = Doc::parse(&b).unwrap();
        d.tree(1).unwrap();
        assert_eq!(d.build(), b);
    }

    #[test]
    fn a_changed_section_moves_the_ones_after_it() {
        let b = jsav(&[(1, br#"{"a":1}"#), (2, br#"{"b":[1,2]}"#)]);
        let mut d = Doc::parse(&b).unwrap();
        d.tree_mut(1).unwrap().set("a", J::int(12345)).unwrap();
        let out = Doc::parse(&d.build()).unwrap();
        assert_eq!(out.text(1).unwrap(), br#"{"a":12345}"#);
        assert_eq!(out.text(2).unwrap(), br#"{"b":[1,2]}"#);
    }

    #[test]
    fn a_shorter_file_keeps_its_length() {
        let b = jsav(&[(1, br#"{"a":123456789012}"#)]);
        let mut d = Doc::parse(&b).unwrap();
        d.tree_mut(1).unwrap().set("a", J::int(1)).unwrap();
        assert_eq!(d.build().len(), b.len());
    }
}
