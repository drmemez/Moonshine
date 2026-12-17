//! 100% completion: collectibles, challenges, cheats, awards, gyms, hoops,
//! robberies, fencing, activities, ranges, places, the compendium, gangs,
//! tasks, and the trophy list.

use anyhow::Result;
use serde_json::Value;

use super::{Ctx, Doc, Log, err};

fn todo() -> anyhow::Error {
    err::code("not_ready").into()
}

pub fn read(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_trophies(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

/// Categories: challenges, activities, ranges, robberies, robbery-spots,
/// gyms, hoops, places, regions, compendium-*, collectibles, cheats,
/// trophies, awards.
pub fn rows(_doc: &mut Doc, _ctx: &Ctx) -> Result<Vec<Value>> {
    Ok(Vec::new())
}

/// Every completion part asked for, in the game's order, then the overall
/// figure worked out again. Each part is its own step (call
/// `Doc::checkpoint` after each).
pub fn apply(_doc: &mut Doc, _ctx: &Ctx, _v: &Value, _log: &mut Log) -> Result<()> {
    Err(todo())
}
