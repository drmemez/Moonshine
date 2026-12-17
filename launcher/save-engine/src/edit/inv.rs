//! The inventories: one per character and storage, each a set of column
//! tables. Row r of the main table is the r-th element of every column; an
//! item sits under the row whose Guid is listed at its parent index.

use std::collections::HashSet;

use anyhow::{Result, bail};

use super::doc::{Doc, SEC_INVENTORY};
use super::err::{self, EditError};
use super::tree::J;

pub const K_LIST: &str = "$0x789bdd41";
pub const K_MAIN: &str = "$0xfc8f2620";
pub const K_GUID: &str = "$0xb4bfeab1";
pub const K_PARENT: &str = "$0xc5730137";
pub const K_ITEM: &str = "$0xbe8e255c";
pub const K_SLOT: &str = "$0x12ae4287";
pub const K_QTY: &str = "$0xe3fead7a";
pub const K_FLAG: &str = "$0x63b44f39";
/// One entry per main-table row: `(row << 4) | 1`.
pub const K_ITEMS: &str = "$0xabb1e011";
pub const K_PARENTS: &str = "$0xd558e4da";
pub const K_VEHICLES: &str = "$0x6ebbccb1";
pub const K_WEAPONS: &str = "$0xc500ddf4";
pub const K_WEARABLES: &str = "$0x9098d12e";
pub const K_CHARACTER: &str = "$0x1085013f";
pub const SUBLISTS: [&str; 4] = [K_VEHICLES, K_WEAPONS, K_WEARABLES, K_CHARACTER];

pub const LUCIA: usize = 0;
pub const JASON: usize = 1;
pub const WHO: [&str; 2] = ["lucia", "jason"];

/// Items entries a character inventory is known to load with on the console.
pub const ITEM_MAX: usize = 5492;
/// How far past that an edit may go.
pub const ITEM_HEADROOM: usize = 300;

/// The inventory list, read-only.
pub fn list(doc: &mut Doc) -> Result<&Vec<J>> {
    doc.root(SEC_INVENTORY)?
        .key(K_LIST)?
        .as_arr()
        .ok_or_else(|| err::layout("The inventory list is not a list.").into())
}

/// The inventory list, to change.
pub fn list_mut(doc: &mut Doc) -> Result<&mut Vec<J>> {
    doc.root_mut(SEC_INVENTORY)?
        .key_mut(K_LIST)?
        .as_arr_mut()
        .ok_or_else(|| err::layout("The inventory list is not a list.").into())
}

pub fn who(nth: usize) -> Option<&'static str> {
    WHO.get(nth).copied()
}

pub fn nth_of(who: &str) -> Option<usize> {
    WHO.iter().position(|w| *w == who)
}

/// Items entries of every inventory, by position.
pub fn item_counts(doc: &mut Doc) -> Vec<usize> {
    list(doc).map(|l| l.iter().map(|inv| inv.get(K_ITEMS).map_or(0, |x| x.items().len())).collect()).unwrap_or_default()
}

/// A column of a table in one inventory.
pub fn col<'a>(inv: &'a J, table: &str, key: &str) -> &'a [J] {
    inv.get(table).and_then(|t| t.get(key)).map_or(&[], J::items)
}

fn col_mut<'a>(inv: &'a mut J, table: &str, key: &str) -> Result<&'a mut Vec<J>> {
    let t = inv.key_mut(table)?;
    if t.get(key).is_none() {
        bail!(err::layout(format!("The inventory table {table} has no {key} column.")));
    }
    t.get_mut(key).unwrap().items_mut()
}

/// A read-only view of one inventory's main table.
pub struct Main<'a> {
    pub inv: &'a J,
}

impl<'a> Main<'a> {
    pub fn new(inv: &'a J) -> Self {
        Self { inv }
    }

    fn num(&self, key: &str, r: usize) -> i64 {
        col(self.inv, K_MAIN, key).get(r).and_then(J::as_i64).unwrap_or(0)
    }

    pub fn rows(&self) -> usize {
        col(self.inv, K_MAIN, K_GUID).len()
    }

    pub fn guid(&self, r: usize) -> i64 {
        self.num(K_GUID, r)
    }

    pub fn parent(&self, r: usize) -> i64 {
        self.num(K_PARENT, r)
    }

    pub fn item(&self, r: usize) -> u32 {
        self.num(K_ITEM, r) as u32
    }

    pub fn slot(&self, r: usize) -> u32 {
        self.num(K_SLOT, r) as u32
    }

    pub fn qty(&self, r: usize) -> i64 {
        self.num(K_QTY, r)
    }

    pub fn equipped(&self, r: usize) -> bool {
        col(self.inv, K_MAIN, K_FLAG).get(r).and_then(J::as_bool).unwrap_or(false)
    }

    pub fn parents(&self) -> Vec<i64> {
        self.inv.get(K_PARENTS).map(J::ints).unwrap_or_default()
    }

    pub fn items_n(&self) -> usize {
        self.inv.get(K_ITEMS).map_or(0, |x| x.items().len())
    }

    /// Rows directly under row `row`.
    pub fn children(&self, row: usize) -> Vec<usize> {
        let g = self.guid(row);
        let Some(p) = self.parents().iter().position(|x| *x == g) else { return Vec::new() };
        (0..self.rows()).filter(|&r| r != row && self.parent(r) == p as i64).collect()
    }

    /// Every Guid in use: the main table's, the parent list's and each table's.
    pub fn used(&self) -> HashSet<i64> {
        let mut used: HashSet<i64> = col(self.inv, K_MAIN, K_GUID).iter().filter_map(J::as_i64).collect();
        used.extend(self.parents());
        for t in SUBLISTS {
            used.extend(col(self.inv, t, K_GUID).iter().filter_map(J::as_i64));
        }
        used
    }
}

/// Adds rows to one inventory, handing out Guids the way the game numbers
/// them: one past the highest in the main table, skipping any in use.
pub struct Rows<'a> {
    pub inv: &'a mut J,
    used: HashSet<i64>,
    next: i64,
}

impl<'a> Rows<'a> {
    pub fn new(inv: &'a mut J) -> Self {
        let m = Main::new(inv);
        let used = m.used();
        let next = col(inv, K_MAIN, K_GUID).iter().filter_map(J::as_i64).max().map_or(1, |g| g + 1);
        Self { inv, used, next }
    }

    pub fn main(&self) -> Main<'_> {
        Main::new(self.inv)
    }

    /// A Guid nobody uses yet, marked used.
    pub fn fresh_guid(&mut self) -> Result<i64> {
        let mut g = self.next;
        while self.used.contains(&g) {
            g = g.checked_add(1).ok_or_else(|| anyhow::Error::from(err::code("out_of_range")))?;
        }
        self.used.insert(g);
        self.next = g + 1;
        Ok(g)
    }

    /// Marks a Guid used (one written into a table other than the main one).
    pub fn mark_used(&mut self, g: i64) {
        self.used.insert(g);
    }

    /// The index of `guid` in the parent list, added at the end when missing.
    pub fn parent_index(&mut self, guid: i64) -> Result<usize> {
        let parents = self.inv.key_mut(K_PARENTS)?.items_mut()?;
        if let Some(i) = parents.iter().position(|x| x.as_i64() == Some(guid)) {
            return Ok(i);
        }
        parents.push(J::int(guid));
        self.used.insert(guid);
        Ok(parents.len() - 1)
    }

    /// A main-table row, registered in the Items list. Returns (row, Guid).
    pub fn add(&mut self, parent: usize, item: u32, slot: u32, qty: i64, equipped: bool) -> Result<(usize, i64)> {
        let g = self.fresh_guid()?;
        let row = self.main().rows();
        col_mut(self.inv, K_MAIN, K_GUID)?.push(J::int(g));
        col_mut(self.inv, K_MAIN, K_PARENT)?.push(J::int(parent as i64));
        col_mut(self.inv, K_MAIN, K_ITEM)?.push(J::uint(item as u64));
        col_mut(self.inv, K_MAIN, K_SLOT)?.push(J::uint(slot as u64));
        col_mut(self.inv, K_MAIN, K_QTY)?.push(J::int(qty));
        col_mut(self.inv, K_MAIN, K_FLAG)?.push(J::Bool(equipped));
        self.inv.key_mut(K_ITEMS)?.items_mut()?.push(J::int(((row as i64) << 4) | 1));
        if self.next <= g {
            self.next = g + 1;
        }
        Ok((row, g))
    }

    /// Sets a main-table cell.
    pub fn set(&mut self, key: &str, row: usize, value: J) -> Result<()> {
        let c = col_mut(self.inv, K_MAIN, key)?;
        let cell = c.get_mut(row).ok_or_else(|| anyhow::Error::from(err::code("stale_item")))?;
        *cell = value;
        Ok(())
    }
}

/// The Items-entries limit for one edit: an inventory may end with the
/// larger of the known-safe count plus headroom, what it has now, and what
/// it had when the edit began (so removing pieces makes room for adding).
#[derive(Debug, Clone, Default)]
pub struct ItemCap {
    pub start: Vec<usize>,
}

impl ItemCap {
    pub fn cap(&self, nth: usize, n: usize) -> usize {
        (ITEM_MAX + ITEM_HEADROOM).max(n).max(if nth < 2 { self.start.get(nth).copied().unwrap_or(0) } else { 0 })
    }

    pub fn over(&self, nth: usize, n: usize, add: usize) -> bool {
        add > 0 && n + add > self.cap(nth, n)
    }

    /// The refusal for adding `add` entries to inventory `nth` holding `n`.
    pub fn error(&self, nth: usize, n: usize, add: usize) -> EditError {
        let name = who(nth).map_or_else(|| format!("inventory {nth}"), str::to_owned);
        EditError::detail("item_limit", format!("{name}: {n} in use, {add} to add, at most {}", self.cap(nth, n)))
    }

    pub fn check(&self, nth: usize, n: usize, add: usize) -> Result<()> {
        if self.over(nth, n, add) {
            bail!(self.error(nth, n, add));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv() -> J {
        J::parse(
            br#"{"$0xfc8f2620":{"$0xb4bfeab1":{"$content":"int64_array","$data":[5,9]},"$0xc5730137":{"$content":"int_array","$data":[0,0]},"$0xbe8e255c":{"$content":"int_array","$data":[1,2]},"$0x12ae4287":{"$content":"int_array","$data":[3,4]},"$0xe3fead7a":{"$content":"int64_array","$data":[1,1]},"$0x63b44f39":[false,false]},"$0xabb1e011":{"$content":"int_array","$data":[1,17]},"$0xd558e4da":{"$content":"int64_array","$data":[5,10]},"$0xc500ddf4":{"$0xb4bfeab1":{"$content":"int64_array","$data":[11]}}}"#,
        )
        .unwrap()
    }

    #[test]
    fn new_rows_get_the_next_free_guid() {
        let mut v = inv();
        let mut r = Rows::new(&mut v);
        let (row, g) = r.add(0, 7, 8, 1, false).unwrap();
        assert_eq!((row, g), (2, 12));
        let (_, g2) = r.add(1, 7, 8, 1, true).unwrap();
        assert_eq!(g2, 13);
        let m = Main::new(&v);
        assert_eq!(m.rows(), 4);
        assert_eq!(m.items_n(), 4);
        assert_eq!(v.get(K_ITEMS).unwrap().ints(), vec![1, 17, 33, 49]);
        assert!(m.equipped(3));
    }

    #[test]
    fn children_follow_the_parent_list() {
        let v = inv();
        assert_eq!(Main::new(&v).children(0), vec![1]);
    }

    #[test]
    fn the_cap_never_refuses_what_a_save_already_has() {
        let c = ItemCap { start: vec![6000, 0] };
        assert!(!c.over(0, 6000, 0));
        assert!(c.over(1, 5792, 1));
        assert!(!c.over(0, 5900, 50));
    }
}
