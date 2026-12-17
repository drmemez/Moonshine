//! Vehicles, garages and homes.

use anyhow::Result;
use serde_json::Value;

use super::{Ctx, Doc, Log, err};

fn todo() -> anyhow::Error {
    err::code("not_ready").into()
}

pub fn read(_doc: &mut Doc, _ctx: &Ctx) -> Result<Value> {
    Err(todo())
}

/// Categories: cars, bikes, more-vehicles, car-*, standouts, police, armed,
/// edition, homes, my-cars, finish.
pub fn rows(_doc: &mut Doc, _ctx: &Ctx) -> Result<Vec<Value>> {
    Ok(Vec::new())
}

/// A standout asked for `"spot": "indoor"` gets the next free indoor spot of
/// a garage the save owns.
pub fn indoor_spots(_doc: &mut Doc, _ctx: &Ctx, _garage: &mut Value) -> Result<()> {
    Ok(())
}

pub fn apply(_doc: &mut Doc, _ctx: &Ctx, _v: &Value) -> Result<Log> {
    Err(todo())
}
