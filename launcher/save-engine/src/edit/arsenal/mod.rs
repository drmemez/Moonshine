//! Money, ammo, pocket items and weapons.

use anyhow::Result;
use serde_json::Value;

use super::{Ctx, Doc, Log, err};

fn todo() -> anyhow::Error {
    err::code("not_ready").into()
}

pub fn read_money(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_ammo(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_missing_ammo(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_consumables(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

pub fn read_guns(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

/// Categories: money, ammo-*, supplies-*, guns-*, variants-*, standout-guns.
pub fn rows(_doc: &mut Doc, _ctx: &Ctx) -> Result<Vec<Value>> {
    Ok(Vec::new())
}

/// The money one-tap: [{inv, idx, value, newValue, stacks?}].
pub fn money_targets(_doc: &mut Doc, _ctx: &Ctx, _stacks: bool) -> Result<Vec<Value>> {
    Err(todo())
}

/// The ammo one-tap: [{inv, idx, value, newValue}] for types not full.
pub fn ammo_targets(_doc: &mut Doc, _ctx: &Ctx) -> Result<Vec<Value>> {
    Err(todo())
}

/// The weapon ids each character can be given (Lucia, Jason).
pub fn offered_guns(_doc: &mut Doc, _ctx: &Ctx) -> Result<[Vec<String>; 2]> {
    Err(todo())
}

/// The weapons, kits and parts each character holds, to check none is lost.
pub fn held_weapons(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Ok(Value::Null)
}

pub fn check_kept(_doc: &mut Doc, _ctx: &Ctx, _held: &Value) -> Result<()> {
    Ok(())
}

pub fn apply_ammo(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_money(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_guns(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_fix_variants(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_consumables(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}

pub fn apply_missing_ammo(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}
