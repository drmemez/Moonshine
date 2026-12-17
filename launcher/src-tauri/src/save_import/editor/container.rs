//! The game's ASAV story-save container: a 0x170-byte header, then
//! AES-256-CTR over the PKCS#7-padded raw LZ4 block of the JSAV, then a
//! 32-byte trailer, SHA-256 resumed from two fixed mid-states (an HMAC with
//! its pad blocks already absorbed). The header alone is readable without
//! the key, which is what the save list shows.
//!
//! Layout as documented by Save Garage's xboxsave.py, itself partly ported
//! from gta6-ps5-to-victory (MIT); see licenses/save-garage.

use aes::Aes256;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use anyhow::{Result, bail, ensure};
use serde::Serialize;

use super::keys::Keys;

pub const HDR: usize = 0x170;
const TAG: usize = 32;
const SEED: u32 = 0x4BF6_72ED;
const STORY_FLAGS: u32 = 0x180;
const STORY_KIND: u32 = 1;
const STORY_MODE: u32 = 3;
const OFF_CLEAR: usize = 0x18;
const OFF_TIME: usize = 0x20;
const OFF_TITLE: usize = 0x28;
const OFF_SLOT: usize = 0x128;
const OFF_AUTOSAVE: usize = 0x150;
const OFF_LIST: usize = 0x154;
const OFF_PERCENT: usize = 0x158;
const OFF_INDEX: usize = 0x15C;
const OFF_CHECKSUM: usize = 0x160;
const OFF_END: usize = 0x168;
pub const MAX_FILE: usize = 32 << 20;
const MAX_JSAV: usize = 64 << 20;
const BODY_MAGIC: &[u8] = b"{\"CodeSaveBlocks\":[";
pub const SGH_SIZE: usize = 0x128;
const SGH_VERSION: u32 = 6;

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// Jenkins one-at-a-time over signed bytes, as the game hashes.
pub fn joaat_signed(data: &[u8], seed: u32) -> u32 {
    let mut x = seed;
    for &c in data {
        x = x.wrapping_add(c as i8 as i32 as u32);
        x = x.wrapping_add(x << 10);
        x ^= x >> 6;
    }
    x = x.wrapping_add(x << 3);
    x ^= x >> 11;
    x.wrapping_add(x << 15)
}

fn header_checksum(raw: &[u8]) -> u32 {
    let mut h = raw[..HDR].to_vec();
    h[OFF_CHECKSUM..OFF_CHECKSUM + 4].fill(0);
    joaat_signed(&h, SEED)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    #[serde(rename = "formatVersion")]
    pub version: u32,
    pub slot: String,
    pub title: String,
    pub saved_at: u64,
    pub percent: Option<f32>,
    pub index: u32,
    pub autosave: bool,
    #[serde(skip)]
    clear: usize,
    #[serde(skip)]
    decoded: usize,
    #[serde(skip)]
    end: usize,
}

/// The header of a story save, checked the way the game writes one.
pub fn parse_header(raw: &[u8]) -> Result<Header> {
    ensure!(raw.len() >= HDR && &raw[..4] == b"ASAV", "This file is not a GTA VI save.");
    let version = u32_at(raw, 4);
    ensure!(matches!(version, 1 | 2), "Unknown save version {version}.");
    ensure!(u32_at(raw, 0x14) as usize == HDR, "The save header is damaged.");
    let title: Vec<u16> = raw[OFF_TITLE..OFF_SLOT]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    let slot: String = raw[OFF_SLOT..OFF_AUTOSAVE]
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as char)
        .collect();
    let story = u32_at(raw, 8) == STORY_KIND
        && slot.len() == 8
        && slot.starts_with("SARC")
        && slot[4..].bytes().all(|c| c.is_ascii_digit());
    ensure!(story, "Only story saves can be opened.");
    ensure!(
        u32_at(raw, 0x10) == STORY_FLAGS && u32_at(raw, 0x0C) == STORY_MODE,
        "This save is not laid out the way the game writes one."
    );
    ensure!(
        u32_at(raw, OFF_CHECKSUM) == header_checksum(raw),
        "The save header checksum does not match."
    );
    let percent = f32::from_le_bytes(raw[OFF_PERCENT..OFF_PERCENT + 4].try_into().unwrap());
    Ok(Header {
        version,
        title: String::from_utf16_lossy(&title),
        saved_at: u64::from_le_bytes(raw[OFF_TIME..OFF_TIME + 8].try_into().unwrap()),
        percent: percent.is_finite().then_some(percent),
        index: u32_at(raw, OFF_INDEX),
        autosave: u32_at(raw, OFF_AUTOSAVE) != 0,
        clear: u32_at(raw, OFF_CLEAR) as usize,
        decoded: u32_at(raw, OFF_CLEAR + 4) as usize,
        end: u32_at(raw, OFF_END) as usize,
        slot,
    })
}

fn check_sizes(h: &Header, len: usize) -> Result<()> {
    ensure!(
        h.end >= HDR + 16 + TAG && (h.end - HDR - TAG).is_multiple_of(16) && h.end <= len,
        "The save is cut short or damaged."
    );
    ensure!(
        HDR < h.clear && h.clear <= h.end - TAG && HDR < h.decoded && h.decoded <= HDR + MAX_JSAV,
        "The save header sizes are damaged."
    );
    Ok(())
}

fn ctr_crypt(keys: &Keys, data: &mut [u8]) {
    let cipher = Aes256::new(GenericArray::from_slice(&keys.key));
    let mut counter = u128::from_be_bytes(keys.counter);
    for chunk in data.chunks_mut(16) {
        let mut block = GenericArray::clone_from_slice(&counter.to_be_bytes());
        cipher.encrypt_block(&mut block);
        for (b, k) in chunk.iter_mut().zip(block.iter()) {
            *b ^= k;
        }
        counter = counter.wrapping_add(1);
    }
}

fn sha256_resume(state: &[u32; 8], message: &[u8]) -> [u8; 32] {
    let total = 64 + message.len();
    let mut padded = message.to_vec();
    padded.push(0x80);
    padded.resize(padded.len() + (55usize.wrapping_sub(total) % 64), 0);
    padded.extend_from_slice(&((total as u64) * 8).to_be_bytes());
    debug_assert_eq!(padded.len() % 64, 0);
    let mut st = *state;
    let blocks: Vec<GenericArray<u8, _>> = padded
        .chunks_exact(64)
        .map(GenericArray::clone_from_slice)
        .collect();
    sha2::compress256(&mut st, &blocks);
    let mut out = [0; 32];
    for (o, w) in out.chunks_exact_mut(4).zip(st) {
        o.copy_from_slice(&w.to_be_bytes());
    }
    out
}

fn save_tag(keys: &Keys, covered: &[u8]) -> [u8; 32] {
    sha256_resume(&keys.outer, &sha256_resume(&keys.inner, covered))
}

fn lz4_len(src: &[u8], i: &mut usize, mut v: usize) -> Result<usize> {
    loop {
        let Some(&b) = src.get(*i) else { bail!("damaged") };
        *i += 1;
        v += b as usize;
        if b != 255 {
            return Ok(v);
        }
    }
}

fn lz4_decompress(src: &[u8], limit: usize) -> Result<Vec<u8>> {
    let damaged = || anyhow::anyhow!("The packed save data is damaged.");
    let mut out = Vec::with_capacity(limit);
    let mut i = 0;
    while i < src.len() {
        let t = src[i];
        i += 1;
        let mut lit = (t >> 4) as usize;
        if lit == 15 {
            lit = lz4_len(src, &mut i, lit).map_err(|_| damaged())?;
        }
        if i + lit > src.len() || out.len() + lit > limit {
            return Err(damaged());
        }
        out.extend_from_slice(&src[i..i + lit]);
        i += lit;
        if i == src.len() {
            break;
        }
        let off = *src.get(i).ok_or_else(damaged)? as usize | (*src.get(i + 1).ok_or_else(damaged)? as usize) << 8;
        i += 2;
        let mut m = (t & 15) as usize;
        if m == 15 {
            m = lz4_len(src, &mut i, m).map_err(|_| damaged())?;
        }
        m += 4;
        if off == 0 || off > out.len() || out.len() + m > limit {
            return Err(damaged());
        }
        let start = out.len() - off;
        for k in 0..m {
            out.push(out[start + k]);
        }
    }
    Ok(out)
}

fn push_len(out: &mut Vec<u8>, mut v: usize) {
    while v >= 255 {
        out.push(255);
        v -= 255;
    }
    out.push(v as u8);
}

/// Greedy, one candidate per 4-byte key, within the block format's end rules.
/// The game's packing is tighter; any valid block loads.
fn lz4_compress(src: &[u8]) -> Vec<u8> {
    let n = src.len();
    let mut out = Vec::with_capacity(n / 2);
    let (mut anchor, mut p) = (0usize, 0usize);
    let last_match = n.saturating_sub(12);
    let end_match = n.saturating_sub(5);
    let mut table: std::collections::HashMap<[u8; 4], usize> = std::collections::HashMap::new();
    let key = |at: usize| -> [u8; 4] { src[at..at + 4].try_into().unwrap() };
    while p < last_match {
        let k = key(p);
        let candidate = table.insert(k, p);
        let Some(c) = candidate.filter(|&c| p - c <= 65535) else {
            p += 1;
            continue;
        };
        let cap = end_match - p;
        let mut ml = 4;
        while ml < cap && src[c + ml] == src[p + ml] {
            ml += 1;
        }
        let lit = p - anchor;
        out.push(((lit.min(15) as u8) << 4) | (ml - 4).min(15) as u8);
        if lit >= 15 {
            push_len(&mut out, lit - 15);
        }
        out.extend_from_slice(&src[anchor..p]);
        out.extend_from_slice(&((p - c) as u16).to_le_bytes());
        if ml - 4 >= 15 {
            push_len(&mut out, ml - 19);
        }
        p += ml;
        anchor = p;
        if p - 2 < last_match {
            table.insert(key(p - 2), p - 2);
        }
    }
    let lit = n - anchor;
    out.push((lit.min(15) as u8) << 4);
    if lit >= 15 {
        push_len(&mut out, lit - 15);
    }
    out.extend_from_slice(&src[anchor..]);
    out
}

/// The structural checks the game's JSAV allows without parsing every block.
pub fn check_jsav(b: &[u8]) -> Result<()> {
    ensure!(b.len() >= 16 && &b[..4] == b"JSAV", "The save content is not readable.");
    ensure!(u32_at(b, 4) == 3, "Unknown save content version.");
    let n = u32_at(b, 8) as usize + u32_at(b, 12) as usize;
    ensure!(n > 0 && n <= 4096 && 16 + 20 * n <= b.len(), "The save index is damaged.");
    for k in 0..n {
        let at = 16 + 20 * k;
        let (off, size) = (u32_at(b, at + 12) as usize, u32_at(b, at + 16) as usize);
        ensure!(off >= 16 + 20 * n && off + size <= b.len(), "The save index is damaged.");
    }
    let body = b
        .windows(BODY_MAGIC.len())
        .position(|w| w == BODY_MAGIC)
        .ok_or_else(|| anyhow::anyhow!("The save body is missing."))?;
    let end = b.iter().rposition(|&c| c != 0).map_or(body, |e| e + 1);
    serde_json::from_slice::<serde::de::IgnoredAny>(&b[body..end])
        .map_err(|_| anyhow::anyhow!("The save body is damaged."))?;
    Ok(())
}

/// The JSAV inside a story save, with every check the format allows.
pub fn decode(raw: &[u8], keys: &Keys) -> Result<(Vec<u8>, Header)> {
    ensure!(raw.len() <= MAX_FILE, "The save is too big.");
    let h = parse_header(raw)?;
    check_sizes(&h, raw.len())?;
    ensure!(
        save_tag(keys, &raw[..h.end - TAG]) == raw[h.end - TAG..h.end],
        "The save's integrity check failed: it is damaged or was not written by the game."
    );
    let mut body = raw[HDR..h.end - TAG].to_vec();
    ctr_crypt(keys, &mut body);
    let pad = *body.last().unwrap_or(&0) as usize;
    ensure!(
        (1..=16).contains(&pad) && body[body.len() - pad..].iter().all(|&c| c as usize == pad),
        "The save could not be decrypted with this key."
    );
    body.truncate(body.len() - pad);
    ensure!(HDR + body.len() == h.clear, "The packed save size does not match its header.");
    let jsav = lz4_decompress(&body, h.decoded - HDR)?;
    ensure!(HDR + jsav.len() == h.decoded, "The save size does not match its header.");
    check_jsav(&jsav)?;
    Ok((jsav, h))
}

/// A container holding `jsav`, keeping the template's title, slot, time,
/// percentage and slot number. Decoded again and compared before returning.
pub fn encode(jsav: &[u8], template: &[u8], keys: &Keys) -> Result<Vec<u8>> {
    let th = parse_header(template)?;
    check_jsav(jsav)?;
    ensure!(jsav.len() <= MAX_JSAV, "The edited save is too big.");
    let comp = lz4_compress(jsav);
    let mut head = template[..HDR].to_vec();
    put_u32(&mut head, OFF_CLEAR, (HDR + comp.len()) as u32);
    put_u32(&mut head, OFF_CLEAR + 4, (HDR + jsav.len()) as u32);
    let pad = 16 - comp.len() % 16;
    let mut body = comp;
    body.resize(body.len() + pad, pad as u8);
    ctr_crypt(keys, &mut body);
    put_u32(&mut head, OFF_END, (HDR + body.len() + TAG) as u32);
    let sum = header_checksum(&head);
    put_u32(&mut head, OFF_CHECKSUM, sum);
    let mut out = head;
    out.extend_from_slice(&body);
    let tag = save_tag(keys, &out);
    out.extend_from_slice(&tag);
    let (back, bh) = decode(&out, keys)?;
    ensure!(
        back == jsav && bh.version == th.version && bh.slot == th.slot,
        "The new save did not read back the same."
    );
    Ok(out)
}

/// The same save under another slot (and slot number), sealed again: the
/// header checksum and the trailer both cover the slot name.
pub fn retitle(raw: &[u8], keys: &Keys, slot: Option<&str>, index: Option<u32>) -> Result<Vec<u8>> {
    let (jsav, _) = decode(raw, keys)?;
    let mut template = raw[..HDR].to_vec();
    if let Some(slot) = slot {
        ensure!(slot.len() == 8 && slot.starts_with("SARC"), "Invalid save slot {slot}.");
        template[OFF_SLOT..OFF_AUTOSAVE].fill(0);
        template[OFF_SLOT..OFF_SLOT + 8].copy_from_slice(slot.as_bytes());
        let autosave = slot == "SARC0015";
        put_u32(&mut template, OFF_AUTOSAVE, if autosave { 0x10000 } else { 0 });
    }
    if let Some(index) = index {
        put_u32(&mut template, OFF_INDEX, index);
    }
    let sum = header_checksum(&template);
    put_u32(&mut template, OFF_CHECKSUM, sum);
    encode(&jsav, &template, keys)
}

/// A new container for `jsav` laid out like `head`, in `slot` as save `index`,
/// saved at `time` (Unix seconds).
pub fn fresh(jsav: &[u8], head: &[u8], keys: &Keys, slot: &str, index: u32, time: u64, title: &str, percent: f32) -> Result<Vec<u8>> {
    ensure!(head.len() >= HDR, "The new save's header is damaged.");
    ensure!(slot.len() == 8 && slot.starts_with("SARC"), "Invalid save slot {slot}.");
    let mut template = head[..HDR].to_vec();
    template[OFF_SLOT..OFF_AUTOSAVE].fill(0);
    template[OFF_SLOT..OFF_SLOT + 8].copy_from_slice(slot.as_bytes());
    put_u32(&mut template, OFF_AUTOSAVE, if slot == "SARC0015" { 0x10000 } else { 0 });
    put_u32(&mut template, OFF_INDEX, index);
    template[OFF_TIME..OFF_TIME + 8].copy_from_slice(&time.to_le_bytes());
    let sum = header_checksum(&template);
    put_u32(&mut template, OFF_CHECKSUM, sum);
    reseal(jsav, &template, keys, title, percent)
}

/// An edited save sealed with the old one's header, showing `title` and
/// `percent` on the load screen.
pub fn reseal(jsav: &[u8], raw: &[u8], keys: &Keys, title: &str, percent: f32) -> Result<Vec<u8>> {
    parse_header(raw)?;
    let mut template = raw[..HDR].to_vec();
    let units: Vec<u16> = title.encode_utf16().take((OFF_SLOT - OFF_TITLE) / 2 - 1).collect();
    template[OFF_TITLE..OFF_SLOT].fill(0);
    for (i, u) in units.iter().enumerate() {
        template[OFF_TITLE + 2 * i..OFF_TITLE + 2 * i + 2].copy_from_slice(&u.to_le_bytes());
    }
    template[OFF_PERCENT..OFF_PERCENT + 4].copy_from_slice(&percent.to_le_bytes());
    let sum = header_checksum(&template);
    put_u32(&mut template, OFF_CHECKSUM, sum);
    encode(jsav, &template, keys)
}

fn sgh_chain(b: &[u8]) -> u32 {
    let mut x = 0;
    for (lo, hi) in [(0x10, 0x18), (0x24, 0x124), (0x18, 0x1C), (0x1C, 0x20), (0x20, 0x24), (0x08, 0x0C)] {
        x = joaat_signed(&b[lo..hi], x);
    }
    x
}

/// The 296-byte "Save Game Header" blob made from a container.
pub fn save_game_header(data: &[u8]) -> Result<Vec<u8>> {
    let h = parse_header(data)?;
    ensure!(data.len() == h.end, "The save does not end where its header says.");
    let mut b = vec![0u8; SGH_SIZE];
    put_u32(&mut b, 0, SGH_VERSION);
    put_u32(&mut b, 4, data.len() as u32);
    put_u32(&mut b, 8, joaat_signed(data, 0));
    b[0x10..0x18].copy_from_slice(&data[OFF_TIME..OFF_TIME + 8]);
    b[0x18..0x1C].copy_from_slice(&data[OFF_LIST..OFF_LIST + 4]);
    b[0x1C..0x24].copy_from_slice(&data[OFF_CLEAR..OFF_CLEAR + 8]);
    b[0x24..0x124].copy_from_slice(&data[OFF_TITLE..OFF_SLOT]);
    let chain = sgh_chain(&b);
    put_u32(&mut b, 0x0C, chain);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(slot: &str) -> Vec<u8> {
        let mut h = vec![0u8; HDR];
        h[..4].copy_from_slice(b"ASAV");
        put_u32(&mut h, 4, 2);
        put_u32(&mut h, 8, STORY_KIND);
        put_u32(&mut h, 0x0C, STORY_MODE);
        put_u32(&mut h, 0x10, STORY_FLAGS);
        put_u32(&mut h, 0x14, HDR as u32);
        for (i, c) in "Gone Fishing".encode_utf16().enumerate() {
            h[OFF_TITLE + 2 * i..OFF_TITLE + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        h[OFF_SLOT..OFF_SLOT + slot.len()].copy_from_slice(slot.as_bytes());
        h[OFF_PERCENT..OFF_PERCENT + 4].copy_from_slice(&2.97f32.to_le_bytes());
        let sum = header_checksum(&h);
        put_u32(&mut h, OFF_CHECKSUM, sum);
        h
    }

    fn jsav() -> Vec<u8> {
        let block = br#"{"$0x00000001":{"$0x00000001":{"a":[1,2,3,4,5,6,7,8,9,1,2,3,4,5,6,7,8,9]}}}"#;
        let body = br#"{"CodeSaveBlocks":[{"x":1}],"ScriptSaveBlocks":[]}"#;
        let mut b = b"JSAV".to_vec();
        for v in [3u32, 1, 0, 1, 0, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let off = (b.len() + 8) as u32;
        b.extend_from_slice(&off.to_le_bytes());
        b.extend_from_slice(&(block.len() as u32).to_le_bytes());
        b.extend_from_slice(block);
        b.extend_from_slice(body);
        b
    }

    fn keys() -> Keys {
        Keys { key: [7; 32], counter: [9; 16], inner: [1, 2, 3, 4, 5, 6, 7, 8], outer: [8, 7, 6, 5, 4, 3, 2, 1] }
    }

    #[test]
    fn signed_joaat_matches_known_values() {
        assert_eq!(joaat_signed(b"", 0), 0);
        assert_eq!(joaat_signed(b"a", 0), 0xCA2E_9442);
    }

    #[test]
    fn lz4_round_trips_repetitive_and_random_data() {
        let mut data = Vec::new();
        for i in 0..20_000u32 {
            data.extend_from_slice(format!("{{\"k{}\":{}}},", i % 97, i).as_bytes());
        }
        let mut x = 0x1234_5678u32;
        for _ in 0..5000 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            data.push(x as u8);
        }
        let packed = lz4_compress(&data);
        assert!(packed.len() < data.len());
        assert_eq!(lz4_decompress(&packed, data.len()).unwrap(), data);
        assert!(lz4_decompress(&packed, data.len() - 1).is_err());
        for tiny in [&b""[..], b"a", b"abcdefghijkl", b"aaaaaaaaaaaaaaaaaaaaaaaa"] {
            assert_eq!(lz4_decompress(&lz4_compress(tiny), 64).unwrap(), tiny);
        }
    }

    #[test]
    fn encode_then_decode_gives_the_same_save() {
        let keys = keys();
        let out = encode(&jsav(), &header("SARC0003"), &keys).unwrap();
        let (back, h) = decode(&out, &keys).unwrap();
        assert_eq!(back, jsav());
        assert_eq!((h.slot.as_str(), h.title.as_str(), h.version), ("SARC0003", "Gone Fishing", 2));
        assert!((h.percent.unwrap() - 2.97).abs() < 1e-6);
        let mut bad = out.clone();
        let last = bad.len() - 40;
        bad[last] ^= 1;
        assert!(decode(&bad, &keys).is_err());
        let other = Keys { key: [8; 32], ..keys };
        assert!(decode(&out, &other).is_err());
    }

    #[test]
    fn a_copy_moves_to_another_slot() {
        let keys = keys();
        let out = encode(&jsav(), &header("SARC0015"), &keys).unwrap();
        let moved = retitle(&out, &keys, Some("SARC0004"), Some(4)).unwrap();
        let h = parse_header(&moved).unwrap();
        assert_eq!((h.slot.as_str(), h.index, h.autosave), ("SARC0004", 4, false));
        assert_eq!(decode(&moved, &keys).unwrap().0, jsav());
    }

    #[test]
    fn save_game_header_chain_covers_its_fields() {
        let out = encode(&jsav(), &header("SARC0000"), &keys()).unwrap();
        let sgh = save_game_header(&out).unwrap();
        assert_eq!(sgh.len(), SGH_SIZE);
        assert_eq!(u32_at(&sgh, 4) as usize, out.len());
        assert_eq!(u32_at(&sgh, 0x0C), sgh_chain(&sgh));
        assert_eq!(&sgh[0x24..0x124], &out[OFF_TITLE..OFF_SLOT]);
    }

    #[test]
    fn headers_from_other_files_are_refused() {
        assert!(parse_header(b"JSAV").is_err());
        let mut h = header("SARC0001");
        h[OFF_PERCENT] ^= 1;
        assert!(parse_header(&h).is_err());
        let mut settings = header("Settings");
        let sum = header_checksum(&settings);
        put_u32(&mut settings, OFF_CHECKSUM, sum);
        assert!(parse_header(&settings).is_err());
    }

    /// Run with MOONSHINE_SAVE_FIXTURE=<dir with 0, 1 and key.json> to check
    /// a real save byte for byte.
    #[test]
    #[ignore]
    fn real_save_round_trips() {
        let dir = std::path::PathBuf::from(std::env::var("MOONSHINE_SAVE_FIXTURE").unwrap());
        let keys = super::super::keys::parse(&std::fs::read(dir.join("key.json")).unwrap()).unwrap();
        let raw = std::fs::read(dir.join("0")).unwrap();
        let (jsav, h) = decode(&raw, &keys).unwrap();
        assert_eq!(save_game_header(&raw).unwrap(), std::fs::read(dir.join("1")).unwrap());
        let again = encode(&jsav, &raw, &keys).unwrap();
        assert_eq!(decode(&again, &keys).unwrap().0, jsav);
        eprintln!("{} {} {:?} {} bytes", h.slot, h.title, h.percent, jsav.len());
    }
}
