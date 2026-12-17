//! Name hashes the game keys its data by.

/// Jenkins one-at-a-time over the bytes as given (the game lower-cases most
/// names before hashing; pass them that way).
pub const fn joaat(name: &str) -> u32 {
    let b = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        h = h.wrapping_add(b[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// `"$0x%08x"`, the way section JSON names its keys.
pub fn key(h: u32) -> String {
    format!("$0x{h:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_hashes() {
        assert_eq!(joaat("currency_cash"), 2_084_597_891);
        assert_eq!(joaat("slotid_currency_cash_20000"), 4_163_145_158);
        assert_eq!(key(0x0635cbd9), "$0x0635cbd9");
    }
}
