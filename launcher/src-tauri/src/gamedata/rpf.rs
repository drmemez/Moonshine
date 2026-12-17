//! RPF9 archives: a 0x40-byte header, an encrypted table of contents laid
//! out as columns (name hash, location, file cipher, chunk table, ...), and
//! the file data. Archives nest; a nested archive is read in place.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::{DeflateDecoder, ZlibDecoder};

use super::cipher::{Ciphers, TOC_IV_ALT, TOC_IV_MAIN};

const MAGIC: &[u8; 4] = b"9FPR";
const MAX_TOC: usize = 256 << 20;
const MAX_FILE: u64 = 1 << 30;

const COL_NAME: u64 = 0x73BC_B72D_CE74_F11F;
const COL_LOCATION: u64 = 0x33F7_0DFA_F2C5_0989;
const COL_RESOURCE: u64 = 0xBA18_0AFB_232D_1B4B;
const COL_LOCATION16: u64 = 0x4EAA_16DD_8299_95BC;
const COL_CIPHER: u64 = 0x2860_30A3_58A7_89FB;
const COL_CHUNKS: u64 = 0xE0C1_2D7A_5D48_84C5;

const FILE_CIPHER_ALG: u16 = 0x11;
const CODEC_ZLIB: u64 = 3;

struct Column {
    hash: u64,
    offset: usize,
    stride: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Location {
    pub(crate) offset: u64,
    pub(crate) stored: u64,
    pub(crate) size: u64,
    pub(crate) deflate: bool,
    resource: bool,
}

pub(crate) struct Archive<'a> {
    ciphers: &'a Ciphers<'a>,
    file: Arc<Mutex<File>>,
    base: u64,
    toc: Vec<u8>,
    trailer: Vec<u8>,
    entries: usize,
    index_width: usize,
    main_columns: usize,
    trailer_columns: usize,
    columns: Vec<Column>,
    d_at: usize,
    e_at: usize,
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

impl<'a> Archive<'a> {
    pub(crate) fn open(ciphers: &'a Ciphers<'a>, path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::at(ciphers, Arc::new(Mutex::new(file)), 0)
    }

    fn at(ciphers: &'a Ciphers<'a>, file: Arc<Mutex<File>>, base: u64) -> Result<Self> {
        let mut head = [0u8; 0x40];
        {
            let mut f = file.lock().unwrap();
            f.seek(SeekFrom::Start(base))?;
            f.read_exact(&mut head).context("reading the archive header")?;
        }
        ensure!(&head[..4] == MAGIC, "not an RPF9 archive");
        let total = u32_at(&head, 4) as usize;
        let toc_end = u32_at(&head, 8) as usize;
        let a_count = u16_at(&head, 0x1a) as usize;
        let b_size = u32_at(&head, 0x1c) as usize;
        let columns = u16_at(&head, 0x20) as usize;
        let trailer_columns = u16_at(&head, 0x22) as usize;
        let entries = u32_at(&head, 0x24) as usize;
        let index_width = head[0x2c] as usize;
        let cipher = head[0x2e];
        let b_left = u32_at(&head, 0x30) as usize;
        ensure!(total <= MAX_TOC && toc_end <= total && toc_end >= 0x40, "archive table of contents is out of range");
        ensure!(matches!(index_width, 1 | 2 | 4) && trailer_columns <= columns, "unknown archive layout");

        let mut raw = vec![0u8; total];
        {
            let mut f = file.lock().unwrap();
            f.seek(SeekFrom::Start(base))?;
            f.read_exact(&mut raw).context("reading the archive table of contents")?;
        }
        let a_end = 0x40 + ((a_count * 8 + 15) & !15);
        let first_end = a_end + b_size - b_left;
        ensure!(first_end <= toc_end && (first_end - 0x40).is_multiple_of(16), "archive table of contents is out of range");
        let (key, iv_rva) = match cipher >> 1 {
            4 => (0x1000_0001, TOC_IV_MAIN),
            1 => (1, TOC_IV_ALT),
            other => bail!("unknown archive cipher {other}"),
        };
        let iv: [u8; 16] = ciphers.exe.read_rva(iv_rva, 16)?.try_into().unwrap();
        ciphers.decrypt(key)?.cbc_decrypt(&mut raw[0x40..first_end], &iv);

        let mut chunk_one = None;
        for i in 0..a_count {
            let id = u16_at(&raw, 0x40 + 8 * i);
            let off = u32_at(&raw, 0x40 + 8 * i + 4) as usize;
            if id == 1 {
                chunk_one = Some(a_end + off);
            }
        }
        if let Some(at) = chunk_one {
            let key2 = u32_at(&raw, at);
            let iv2: [u8; 16] = raw[at + 6..at + 22].try_into().unwrap();
            let block = ciphers.decrypt(key2)?;
            let (rest_toc, trailer) = raw.split_at_mut(toc_end);
            let rest_toc = &mut rest_toc[first_end..];
            ensure!(rest_toc.len() % 16 == 0 && trailer.len() % 16 == 0, "archive table of contents is not block aligned");
            block.cbc_decrypt(rest_toc, &iv2);
            block.cbc_decrypt(trailer, &iv2);
        }

        let c_at = (a_end + b_size + 15) & !15;
        let mut cols = Vec::with_capacity(columns);
        for i in 0..columns {
            let o = c_at + 24 * i;
            ensure!(o + 24 <= toc_end, "archive columns are out of range");
            cols.push(Column { hash: u64_at(&raw, o), offset: u32_at(&raw, o + 12) as usize, stride: u16_at(&raw, o + 16) as usize });
        }
        let d_at = c_at + 24 * columns;
        let main_columns = columns - trailer_columns;
        let e_at = (d_at + entries * main_columns * index_width + 7) & !7;
        let trailer = raw[toc_end..].to_vec();
        raw.truncate(toc_end);
        Ok(Self { ciphers, file, base, toc: raw, trailer, entries, index_width, main_columns, trailer_columns, columns: cols, d_at, e_at })
    }

    fn column(&self, hash: u64) -> Option<usize> {
        self.columns.iter().position(|c| c.hash == hash)
    }

    fn index(&self, buf: &[u8], at: usize) -> Option<usize> {
        let w = self.index_width;
        let v = match w {
            1 => buf[at] as usize,
            2 => u16_at(buf, at) as usize,
            _ => u32_at(buf, at) as usize,
        };
        (v != (1usize << (8 * w)) - 1).then_some(v)
    }

    /// The value address of column `ci` for `entry`, in the TOC or trailer.
    fn value(&self, ci: usize, entry: usize) -> Option<(&[u8], usize)> {
        let col = &self.columns[ci];
        if ci < self.main_columns {
            let idx = self.index(&self.toc, self.d_at + (entry * self.main_columns + ci) * self.index_width)?;
            let at = self.e_at + col.offset + col.stride * idx;
            (at + col.stride <= self.toc.len()).then_some((&self.toc[..], at))
        } else {
            let tj = ci - self.main_columns;
            let idx = self.index(&self.trailer, (entry * self.trailer_columns + tj) * self.index_width)?;
            let base = (self.entries * self.trailer_columns * self.index_width + 7) & !7;
            let at = base + col.offset + col.stride * idx;
            (at + col.stride <= self.trailer.len()).then_some((&self.trailer[..], at))
        }
    }

    pub(crate) fn names(&self) -> Vec<u64> {
        let Some(ci) = self.column(COL_NAME) else { return Vec::new() };
        (0..self.entries).filter_map(|e| self.value(ci, e).map(|(b, at)| u64_at(b, at))).collect()
    }

    fn find(&self, name: u64) -> Result<usize> {
        let ci = self.column(COL_NAME).context("archive has no names")?;
        (0..self.entries)
            .find(|&e| self.value(ci, e).is_some_and(|(b, at)| u64_at(b, at) == name))
            .with_context(|| format!("{name:016x} is not in the archive"))
    }

    pub(crate) fn location(&self, entry: usize) -> Result<Location> {
        if let Some((b, at)) = self.column(COL_LOCATION).and_then(|ci| self.value(ci, entry)) {
            return Ok(Location {
                offset: (u64_at(b, at) & ((1 << 40) - 1)) << 4,
                stored: (u64_at(b, at + 8) & ((1 << 40) - 1)) << 4,
                size: u64_at(b, at + 16) & ((1 << 44) - 1),
                deflate: b[at + 6] != 0,
                resource: false,
            });
        }
        if let Some((b, at)) = self.column(COL_RESOURCE).and_then(|ci| self.value(ci, entry)) {
            let w = |i: usize| u32_at(b, at + 4 * i) as u64;
            return Ok(Location { offset: w(3) << 4, stored: w(2) << 4, size: (w(1) & !0xF) + (w(0) & 0x7FFF_FFF0), deflate: false, resource: true });
        }
        if let Some((b, at)) = self.column(COL_LOCATION16).and_then(|ci| self.value(ci, entry)) {
            return Ok(Location {
                offset: (u32_at(b, at + 4) as u64) << 4,
                stored: (u32_at(b, at) as u64) << 4,
                size: u64_at(b, at + 8) & ((1 << 48) - 1),
                deflate: b[at + 0xF] != 0,
                resource: false,
            });
        }
        bail!("archive entry has no location")
    }

    pub(crate) fn nested(&self, name: u64) -> Result<Archive<'a>> {
        let loc = self.location(self.find(name)?)?;
        Archive::at(self.ciphers, self.file.clone(), self.base + loc.offset)
    }

    pub(crate) fn read(&self, name: u64) -> Result<Vec<u8>> {
        let entry = self.find(name)?;
        let loc = self.location(entry)?;
        ensure!(loc.stored <= MAX_FILE && loc.size <= MAX_FILE, "archive entry is too large");
        let mut data = vec![0u8; loc.stored as usize];
        {
            let mut f = self.file.lock().unwrap();
            f.seek(SeekFrom::Start(self.base + loc.offset))?;
            f.read_exact(&mut data).context("reading archive data")?;
        }
        if let Some((b, at)) = self.column(COL_CIPHER).and_then(|ci| self.value(ci, entry)) {
            self.decrypt_file(&mut data, &b[at..at + 64])?;
        }
        if let Some((b, at)) = self.column(COL_CHUNKS).and_then(|ci| self.value(ci, entry)) {
            return unchunk(&data, b, at, loc);
        }
        if loc.deflate {
            let mut out = Vec::with_capacity(loc.size as usize);
            DeflateDecoder::new(&data[..]).take(MAX_FILE).read_to_end(&mut out)?;
            return Ok(out);
        }
        data.truncate(loc.size.min(data.len() as u64) as usize);
        Ok(data)
    }

    fn decrypt_file(&self, data: &mut [u8], desc: &[u8]) -> Result<()> {
        let key = u32_at(desc, 0);
        ensure!(u16_at(desc, 4) == FILE_CIPHER_ALG, "unknown file cipher");
        let iv = u128::from_be_bytes(desc[6..22].try_into().unwrap());
        let head = u64_at(desc, 24) as usize;
        let enc = u64_at(desc, 32) as usize;
        let skip = u64_at(desc, 40) as usize;
        let tail = u64_at(desc, 48) as usize;
        let block = self.ciphers.encrypt(key)?;
        let len = data.len();
        let mut spans = vec![(0, head.min(len))];
        let end = len.saturating_sub(tail).max(head).min(len);
        if enc > 0 {
            let mut p = head;
            while p < end {
                spans.push((p, (p + enc).min(end)));
                p += enc + skip;
            }
        }
        if tail > 0 {
            spans.push((len.saturating_sub(tail), len));
        }
        for (a, b) in spans {
            let mut pos = a;
            while pos < b {
                let blk = pos / 16;
                let ks = block.apply(&iv.wrapping_add(blk as u128).to_be_bytes());
                let stop = ((blk + 1) * 16).min(b);
                for p in pos..stop {
                    data[p] ^= ks[p % 16];
                }
                pos = stop;
            }
        }
        Ok(())
    }
}

fn unchunk(data: &[u8], toc: &[u8], at: usize, loc: Location) -> Result<Vec<u8>> {
    let off = u32_at(toc, at) as usize;
    let count = u16_at(toc, at + 4) as usize;
    let format = toc[at + 7];
    let words = at + off;
    ensure!(words + 8 * count <= toc.len(), "chunk table is out of range");
    let mut out = Vec::with_capacity(loc.size as usize);
    let mut pos = if loc.resource { 16 } else { 0 };
    for i in 0..count {
        let d = u64_at(toc, words + 8 * i);
        let (stored, pad, size, codec) = match format {
            3 => (0x10000 - ((d >> 16) & 0xFFFF), (d >> 16) & 0xF, 0x10000 - (d & 0xFFFF), (d >> 60) & 3),
            2 => ((d >> 28) & 0xFFF_FFF0, (d >> 58) & 0xF, (d & 0xFF_FFFF) << 4, d >> 62),
            4 => ((d >> 24) & 0xFFF_FFF0, (d >> 52) & 0xF, d & 0xFFF_FFFF, (d >> 56) & 3),
            other => bail!("unknown chunk format {other}"),
        };
        let (stored, pad, size) = (stored as usize, pad as usize, size as usize);
        ensure!(pos + stored <= data.len(), "chunk is out of range");
        let src = &data[pos..pos + stored];
        if codec == CODEC_ZLIB {
            let before = out.len();
            ZlibDecoder::new(src).take(size as u64 + 1).read_to_end(&mut out).context("inflating a chunk")?;
            ensure!(out.len() - before == size, "chunk inflated to the wrong size");
        } else {
            out.extend_from_slice(&src[..size.min(stored)]);
        }
        pos += stored + pad;
    }
    ensure!(out.len() as u64 == loc.size, "file unpacked to the wrong size");
    Ok(out)
}
