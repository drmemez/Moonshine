//! The characters and the world: health, armour, skills, levels, growth,
//! the relationship, stats, the map (fog, radio, news, contacts) and the
//! story position the editor shows.

use std::collections::HashSet;

use anyhow::Result;
use serde_json::Value;

use super::{Ctx, Doc, Log, err};

fn todo() -> anyhow::Error {
    err::code("not_ready").into()
}

pub fn read_player(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_levels(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_growth(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_world(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_map(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_stats(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_story(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

/// Categories: boosts, skills-*, world, contacts, profile-*, stats-*.
pub fn rows(_doc: &mut Doc, _ctx: &Ctx) -> Result<Vec<Value>> {
    Ok(Vec::new())
}

/// Items the story still gives each character (Lucia, Jason), as 8-digit
/// hex ids, which the one-tap adds leave alone.
pub fn story_pending(_doc: &mut Doc, _ctx: &Ctx) -> Result<[HashSet<String>; 2]> {
    Err(todo())
}

/// Stat changes made against the save as the page read it: one an earlier
/// step already moved is aimed at the value now in the save.
pub fn restale_stats(_doc: &mut Doc, _orig: &[u8], changes: &[Value]) -> Result<Vec<Value>> {
    Ok(changes.to_vec())
}

/// The stat changes for stunt jumps, base jumps and bridge flights.
pub fn stunt_edits(_doc: &mut Doc, _ctx: &Ctx, _which: &Value) -> Result<Vec<Value>> {
    Err(todo())
}

pub fn apply_stats(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

/// The world's parts in order: time, health and armour, the characters,
/// levels, growth, fog, radio, contacts, news. Each part is its own step
/// (call `Doc::checkpoint` after each).
pub fn apply_world(_doc: &mut Doc, _ctx: &Ctx, _v: &Value, _log: &mut Log) -> Result<()> {
    Err(todo())
}

pub fn relationship_lock(_doc: &mut Doc, _ctx: &Ctx, _lock: bool) -> Result<Log> {
    Err(todo())
}
