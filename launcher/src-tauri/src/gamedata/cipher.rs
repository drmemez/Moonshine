//! The archive cipher. The game runs AES-256 as table lookups: an input byte
//! table per position, sixteen round tables, the round keys of each key blob,
//! and per-key output tables for the last round. Both directions are built
//! here from those tables as they sit in the player's executable.

use std::collections::HashMap;

use anyhow::{Context, Result, ensure};

use super::Exe;

const BLOB_LEN: usize = 0x10F4;
const DECRYPT_MAGIC: u32 = 0x4E3B_9B8E;
const ENCRYPT_MAGIC: u32 = 0x2718_CE5D;

// Build 1.0.2.1 addresses (RVA).
const KEY_TABLE: u32 = 0x066E_5900 - 24;
const KEY_TABLE_LEN: usize = 26;
const DEC_INPUT: u32 = 0x0603_6F30;
const DEC_ROUNDS: u32 = 0x0603_7F30;
const ENC_INPUT: u32 = 0x0604_0F30;
const ENC_ROUNDS: u32 = 0x0604_1F30;
pub(crate) const TOC_IV_MAIN: u32 = 0x062F_D470;
pub(crate) const TOC_IV_ALT: u32 = 0x062F_D460;

/// One direction of one key.
pub(crate) struct Block {
    input: [[u8; 256]; 16],
    rounds: Box<[[u32; 256]; 16]>,
    keys: [u32; 60],
    output: [[u8; 256]; 16],
    inverse: bool,
}

type Tables = ([[u8; 256]; 16], Box<[[u32; 256]; 16]>);

fn tables(exe: &Exe, input_rva: u32, rounds_rva: u32) -> Result<Tables> {
    let raw = exe.read_rva(input_rva, 16 * 256)?;
    let mut input = [[0u8; 256]; 16];
    for (i, t) in input.iter_mut().enumerate() {
        t.copy_from_slice(&raw[i * 256..(i + 1) * 256]);
    }
    let raw = exe.read_rva(rounds_rva, 16 * 1024)?;
    let mut rounds = Box::new([[0u32; 256]; 16]);
    for (i, t) in rounds.iter_mut().enumerate() {
        for (j, w) in t.iter_mut().enumerate() {
            let o = i * 1024 + j * 4;
            *w = u32::from_le_bytes(raw[o..o + 4].try_into().unwrap());
        }
    }
    Ok((input, rounds))
}

impl Block {
    fn new(exe: &Exe, blob: &[u8], inverse: bool) -> Result<Self> {
        ensure!(blob.len() == BLOB_LEN, "bad key blob");
        let (input, rounds) = if inverse { tables(exe, DEC_INPUT, DEC_ROUNDS)? } else { tables(exe, ENC_INPUT, ENC_ROUNDS)? };
        let mut keys = [0u32; 60];
        for (i, k) in keys.iter_mut().enumerate() {
            *k = u32::from_le_bytes(blob[4 + 4 * i..8 + 4 * i].try_into().unwrap());
        }
        let mut output = [[0u8; 256]; 16];
        for (i, t) in output.iter_mut().enumerate() {
            let o = 244 + 256 * i;
            t.copy_from_slice(&blob[o..o + 256]);
        }
        Ok(Self { input, rounds, keys, output, inverse })
    }

    pub(crate) fn apply(&self, b: &[u8; 16]) -> [u8; 16] {
        let (inp, t, rk, f) = (&self.input, &*self.rounds, &self.keys, &self.output);
        let mut s = [0u32; 4];
        for c in 0..4 {
            s[c] = ((inp[4 * c][b[4 * c] as usize] as u32) << 24
                | (inp[4 * c + 1][b[4 * c + 1] as usize] as u32) << 16
                | (inp[4 * c + 2][b[4 * c + 2] as usize] as u32) << 8
                | inp[4 * c + 3][b[4 * c + 3] as usize] as u32)
                ^ rk[c];
        }
        let x = |v: u32, sh: u32| ((v >> sh) & 0xff) as usize;
        let mut k = 4;
        for _ in 0..13 {
            let [s0, s1, s2, s3] = s;
            s = if self.inverse {
                [
                    t[0][x(s0, 24)] ^ t[13][x(s3, 16)] ^ t[10][x(s2, 8)] ^ t[7][x(s1, 0)] ^ rk[k],
                    t[4][x(s1, 24)] ^ t[1][x(s0, 16)] ^ t[14][x(s3, 8)] ^ t[11][x(s2, 0)] ^ rk[k + 1],
                    t[8][x(s2, 24)] ^ t[5][x(s1, 16)] ^ t[2][x(s0, 8)] ^ t[15][x(s3, 0)] ^ rk[k + 2],
                    t[12][x(s3, 24)] ^ t[9][x(s2, 16)] ^ t[6][x(s1, 8)] ^ t[3][x(s0, 0)] ^ rk[k + 3],
                ]
            } else {
                [
                    t[0][x(s0, 24)] ^ t[5][x(s1, 16)] ^ t[10][x(s2, 8)] ^ t[15][x(s3, 0)] ^ rk[k],
                    t[4][x(s1, 24)] ^ t[9][x(s2, 16)] ^ t[14][x(s3, 8)] ^ t[3][x(s0, 0)] ^ rk[k + 1],
                    t[8][x(s2, 24)] ^ t[13][x(s3, 16)] ^ t[2][x(s0, 8)] ^ t[7][x(s1, 0)] ^ rk[k + 2],
                    t[12][x(s3, 24)] ^ t[1][x(s0, 16)] ^ t[6][x(s1, 8)] ^ t[11][x(s2, 0)] ^ rk[k + 3],
                ]
            };
            k += 4;
        }
        let [s0, s1, s2, s3] = s;
        let pick: [(u32, u32); 16] = if self.inverse {
            [(s0, 24), (s3, 16), (s2, 8), (s1, 0), (s1, 24), (s0, 16), (s3, 8), (s2, 0), (s2, 24), (s1, 16), (s0, 8), (s3, 0), (s3, 24), (s2, 16), (s1, 8), (s0, 0)]
        } else {
            [(s0, 24), (s1, 16), (s2, 8), (s3, 0), (s1, 24), (s2, 16), (s3, 8), (s0, 0), (s2, 24), (s3, 16), (s0, 8), (s1, 0), (s3, 24), (s0, 16), (s1, 8), (s2, 0)]
        };
        let mut out = [0u8; 16];
        for (i, (v, sh)) in pick.into_iter().enumerate() {
            out[i] = f[i][x(v, sh)];
        }
        out
    }

    /// CBC decryption in place; `data` must be a whole number of blocks.
    pub(crate) fn cbc_decrypt(&self, data: &mut [u8], iv: &[u8; 16]) {
        let mut prev = *iv;
        let (blocks, _) = data.as_chunks_mut::<16>();
        for chunk in blocks {
            let c = *chunk;
            let p = self.apply(&c);
            for i in 0..16 {
                chunk[i] = p[i] ^ prev[i];
            }
            prev = c;
        }
    }
}

/// The key blobs of the executable, by key id, made into ciphers on demand.
pub(crate) struct Ciphers<'a> {
    pub(crate) exe: &'a Exe,
    blobs: HashMap<(u32, u32), Vec<u8>>,
    made: std::sync::Mutex<HashMap<(u32, bool), std::sync::Arc<Block>>>,
}

impl<'a> Ciphers<'a> {
    pub(crate) fn load(exe: &'a Exe) -> Result<Self> {
        exe.require_supported()?;
        let raw = exe.read_rva(KEY_TABLE, 24 * KEY_TABLE_LEN)?;
        let mut blobs = HashMap::new();
        let (entries, _) = raw.as_chunks::<24>();
        for e in entries {
            let tag = u64::from_le_bytes(e[..8].try_into().unwrap());
            let ptr = u64::from_le_bytes(e[8..16].try_into().unwrap());
            let len = u64::from_le_bytes(e[16..24].try_into().unwrap());
            if len != BLOB_LEN as u64 {
                continue;
            }
            let blob = exe.read_va(ptr, BLOB_LEN)?;
            let magic = u32::from_le_bytes(blob[..4].try_into().unwrap());
            blobs.insert(((tag >> 32) as u32, magic), blob);
        }
        ensure!(blobs.contains_key(&(0x1000_0001, DECRYPT_MAGIC)), "the archive keys were not found in the game executable");
        Ok(Self { exe, blobs, made: Default::default() })
    }

    fn get(&self, id: u32, inverse: bool) -> Result<std::sync::Arc<Block>> {
        let mut made = self.made.lock().unwrap();
        if let Some(b) = made.get(&(id, inverse)) {
            return Ok(b.clone());
        }
        let magic = if inverse { DECRYPT_MAGIC } else { ENCRYPT_MAGIC };
        let blob = self.blobs.get(&(id, magic)).with_context(|| format!("no key {id:#x} in the game executable"))?;
        let b = std::sync::Arc::new(Block::new(self.exe, blob, inverse)?);
        made.insert((id, inverse), b.clone());
        Ok(b)
    }

    pub(crate) fn decrypt(&self, id: u32) -> Result<std::sync::Arc<Block>> {
        self.get(id, true)
    }

    pub(crate) fn encrypt(&self, id: u32) -> Result<std::sync::Arc<Block>> {
        self.get(id, false)
    }
}
