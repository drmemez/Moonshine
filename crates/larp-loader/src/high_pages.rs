//! Zeroed pages from the top of the address space, for tests that stand a
//! buffer in for part of a mapped title image. Those tests take the image
//! base as the buffer's address minus a fixed RVA (often 100+ MB); a heap or
//! stack buffer low in the address space would put that base below zero.

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
};

const MEM_TOP_DOWN: u32 = 0x0010_0000;

pub struct HighPages {
    at: *mut u8,
    len: usize,
}

impl HighPages {
    /// At least `len` zeroed bytes, page aligned.
    pub fn new(len: usize) -> Self {
        // SAFETY: a fresh private allocation, owned by the returned value.
        let at = unsafe {
            VirtualAlloc(std::ptr::null(), len, MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN, PAGE_READWRITE)
        };
        assert!(!at.is_null(), "VirtualAlloc failed for {len} bytes");
        Self { at: at.cast(), len }
    }

    pub fn addr(&self) -> usize {
        self.at as usize
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: `len` committed bytes, alive until drop.
        unsafe { std::slice::from_raw_parts_mut(self.at, self.len) }
    }

    /// The pages as `u64`s (`len` rounded down to whole words).
    pub fn words(&mut self) -> &mut [u64] {
        // SAFETY: page aligned and committed, alive until drop.
        unsafe { std::slice::from_raw_parts_mut(self.at.cast(), self.len / 8) }
    }
}

impl Drop for HighPages {
    fn drop(&mut self) {
        // SAFETY: the base of the allocation made in `new`.
        unsafe { VirtualFree(self.at.cast(), 0, MEM_RELEASE) };
    }
}
