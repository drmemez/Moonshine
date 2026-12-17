//! Clothes, looks, tools, the barber and saved outfits, and the item list
//! the page offers by name.

use anyhow::Result;
use serde_json::Value;

use super::{Ctx, Doc, Log, err};

fn todo() -> anyhow::Error {
    err::code("not_ready").into()
}

pub fn read(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn catalog(_ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

/// Categories: clothes-*, tools-*, look-*, barber-*, outfits-*,
/// wardrobe-tools.
pub fn rows(_doc: &mut Doc, _ctx: &Ctx) -> Result<Vec<Value>> {
    Ok(Vec::new())
}

/// The clothing item ids (8-digit hex) the one-tap gives `who`.
pub fn clothing_ids(_ctx: &Ctx, _who: &str, _story: bool, _watches: bool) -> Result<Vec<String>> {
    Err(todo())
}

pub fn apply_remove_items(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_remove_clothing(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_items(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_nails(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_outfits(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_story_hair(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_barber(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_tattoos(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

/// Log lines for saved outfits an earlier version offered, picked then.
pub fn retired_outfit_picks(_v: &Value) -> Log {
    Vec::new()
}
