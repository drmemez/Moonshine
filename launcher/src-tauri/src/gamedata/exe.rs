//! Just enough PE reading to fetch bytes by RVA from the game executable.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Mutex,
};

use anyhow::{Context, Result, bail, ensure};

/// The PE timestamp of the one build these readers were made against
/// (title update 1.0.2.1). The table addresses below only hold for it.
pub(crate) const SUPPORTED_BUILD: u32 = 1_794_606_036;

struct Section {
    va: u32,
    vsize: u32,
    raw: u32,
    rsize: u32,
}

pub(crate) struct Exe {
    file: Mutex<File>,
    sections: Vec<Section>,
    pub(crate) image_base: u64,
    pub(crate) timestamp: u32,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

impl Exe {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut head = vec![0; 0x1000];
        file.read_exact(&mut head).context("reading the game executable's header")?;
        ensure!(&head[..2] == b"MZ", "not a Windows executable");
        let pe = u32_at(&head, 0x3c) as usize;
        ensure!(pe + 0x200 < head.len() && &head[pe..pe + 4] == b"PE\0\0", "not a PE executable");
        let timestamp = u32_at(&head, pe + 8);
        let count = u16_at(&head, pe + 6) as usize;
        let optional = u16_at(&head, pe + 20) as usize;
        let image_base = u64::from_le_bytes(head[pe + 48..pe + 56].try_into().unwrap());
        let table = pe + 24 + optional;
        ensure!(table + 40 * count <= head.len(), "PE section table is out of range");
        let sections = (0..count)
            .map(|i| {
                let o = table + 40 * i;
                Section { vsize: u32_at(&head, o + 8), va: u32_at(&head, o + 12), rsize: u32_at(&head, o + 16), raw: u32_at(&head, o + 20) }
            })
            .collect();
        Ok(Self { file: Mutex::new(file), sections, image_base, timestamp })
    }

    pub(crate) fn require_supported(&self) -> Result<()> {
        if self.timestamp != SUPPORTED_BUILD {
            bail!("This game build is not supported for reading game data (expected title update 1.0.2.1).");
        }
        Ok(())
    }

    pub(crate) fn read_rva(&self, rva: u32, len: usize) -> Result<Vec<u8>> {
        let s = self
            .sections
            .iter()
            .find(|s| rva >= s.va && (rva as u64 + len as u64) <= s.va as u64 + s.vsize.max(s.rsize) as u64)
            .with_context(|| format!("address {rva:#x} is outside the executable"))?;
        let off = rva - s.va;
        ensure!(off as u64 + len as u64 <= s.rsize as u64, "address {rva:#x} has no file data");
        let mut out = vec![0; len];
        let mut f = self.file.lock().unwrap();
        f.seek(SeekFrom::Start((s.raw + off) as u64))?;
        f.read_exact(&mut out)?;
        Ok(out)
    }

    pub(crate) fn read_va(&self, va: u64, len: usize) -> Result<Vec<u8>> {
        let rva = va.checked_sub(self.image_base).filter(|r| *r < u32::MAX as u64).context("bad address")?;
        self.read_rva(rva as u32, len)
    }
}
