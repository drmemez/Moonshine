//! The save editor: reads a decrypted save into what the editor page shows,
//! works out the one-tap plans, and applies the changes the page asks for.
//!
//! An apply is a list of steps. Each step lands whole or not at all; one
//! that is refused is reported with its reason and the others go on.

pub mod doc;
pub mod err;
pub mod game;
pub mod hash;
pub mod inv;
pub mod stats;
pub mod tree;

pub mod arsenal;
pub mod character;
pub mod completion;
pub mod garage;
pub mod wardrobe;

use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

pub use doc::Doc;
pub use err::EditError;
pub use game::Game;

/// One line of what a change did.
pub type Log = Vec<Value>;

/// What one apply knows besides the save: the game data and the item counts
/// each character's inventory had when the step began.
pub struct Ctx<'g> {
    pub game: &'g Game,
    pub cap: inv::ItemCap,
    /// Seconds since 1970, for anything the game stamps with a time.
    pub now: f64,
    ids: std::cell::Cell<u128>,
}

impl<'g> Ctx<'g> {
    pub fn new(game: &'g Game) -> Self {
        if let Some((now, seed)) = fixed_clock() {
            return Self { game, cap: inv::ItemCap::default(), now, ids: std::cell::Cell::new(seed) };
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let seed = u128::from_le_bytes(std::array::from_fn(|i| {
            let x = (now.to_bits() as u128).wrapping_mul(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835) >> (i * 3);
            (x as u8) ^ (std::process::id() as u8).rotate_left(i as u32)
        }));
        Self { game, cap: inv::ItemCap::default(), now, ids: std::cell::Cell::new(seed) }
    }

    /// A new UUID in the form the save writes them.
    pub fn new_uuid(&self) -> String {
        let n = self.ids.get().wrapping_add(1);
        self.ids.set(n);
        let x = (n & !(0xf << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
        let h = format!("{x:032x}");
        format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
    }
}

/// A fixed clock and id seed, for checking results against known ones.
fn fixed_clock() -> Option<(f64, u128)> {
    std::env::var_os("MOONSHINE_FIXED_CLOCK")?;
    Some((1_765_000_000.0, 0x5eed << 96))
}

/// Edit kinds the page sends. Anything else is refused.
const KNOWN: [&str; 20] = [
    "ammo",
    "money",
    "stats",
    "stunts",
    "removeClothing",
    "garage",
    "guns",
    "items",
    "fixVariants",
    "consumables",
    "missingAmmo",
    "outfits",
    "barber",
    "completion",
    "world",
    "relationshipLock",
    "removeItems",
    "nails",
    "tattoos",
    "storyHair",
];

fn problem(e: &anyhow::Error) -> Value {
    let x = err::of(e);
    json!({"problem": x.code, "detail": x.detail})
}

/// Everything the editor page shows for one save.
pub fn read(jsav: &[u8], game: &Game) -> Result<Value> {
    let mut doc = Doc::parse(jsav)?;
    let ctx = Ctx::new(game);
    let mut out = Map::new();
    let mut put = |k: &str, v: Result<Value>| {
        out.insert(k.into(), v.unwrap_or_else(|e| problem(&e)));
    };
    put("money", arsenal::read_money(&mut doc, &ctx));
    put("player", character::read_player(&mut doc, &ctx));
    put("levels", character::read_levels(&mut doc, &ctx));
    put("growth", character::read_growth(&mut doc, &ctx));
    put("world", character::read_world(&mut doc, &ctx));
    put("ammo", arsenal::read_ammo(&mut doc, &ctx));
    put("missingAmmo", arsenal::read_missing_ammo(&mut doc, &ctx));
    put("consumables", arsenal::read_consumables(&mut doc, &ctx));
    put("guns", arsenal::read_guns(&mut doc, &ctx));
    put("wardrobe", wardrobe::read(&mut doc, &ctx));
    put("garage", garage::read(&mut doc, &ctx));
    put("map", character::read_map(&mut doc, &ctx));
    put("completion", completion::read(&mut doc, &ctx));
    put("trophies", completion::read_trophies(&mut doc, &ctx));
    put("stats", character::read_stats(&mut doc, &ctx));
    put("story", character::read_story(&mut doc, &ctx));
    let rows = rows(&mut doc, &ctx);
    out.insert("rows".into(), Value::Array(rows));
    Ok(Value::Object(out))
}

/// The Everything tab: every category of rows, in the page's order.
fn rows(doc: &mut Doc, ctx: &Ctx) -> Vec<Value> {
    let mut cats: Vec<Value> = Vec::new();
    let parts: [fn(&mut Doc, &Ctx) -> Result<Vec<Value>>; 5] =
        [character::rows, arsenal::rows, wardrobe::rows, garage::rows, completion::rows];
    for f in parts {
        if let Ok(c) = f(doc, ctx) {
            cats.extend(c);
        }
    }
    cats.sort_by_key(|c| order_of(c["key"].as_str().unwrap_or_default()));
    cats
}

/// Where a category sits on the page: quick boosts, money and inventory per
/// character, the barber and outfits, cars and homes, the map, profiles,
/// collectibles, completion, trophies, then stats.
fn order_of(key: &str) -> (u32, u32, String) {
    let who = |k: &str| if k.ends_with("-jason") { 1 } else { 0 };
    let inv = |k: &str| -> u32 {
        let base = k.trim_end_matches("-lucia").trim_end_matches("-jason");
        match base {
            "ammo" => 0,
            "supplies" => 1,
            "guns" => 2,
            "variants" => 3,
            "skills" => 4,
            _ if base.starts_with("clothes-watches") => 20,
            _ if base.starts_with("clothes-") => 10,
            "tools" => 30,
            _ if base.starts_with("look-") => 40,
            _ => 50,
        }
    };
    let (group, sub) = match key {
        "boosts" => (0, 0),
        "money" => (1, 0),
        "standout-guns" => (3, 0),
        "wardrobe-tools" => (6, 0),
        "cars" => (7, 0),
        "bikes" => (7, 1),
        "more-vehicles" => (7, 2),
        "standouts" => (7, 4),
        "police" => (7, 5),
        "armed" => (7, 6),
        "edition" => (7, 7),
        "homes" => (7, 8),
        "my-cars" => (7, 9),
        "finish" => (7, 10),
        "world" => (8, 0),
        "contacts" => (8, 1),
        "collectibles" => (10, 0),
        "challenges" => (11, 0),
        "activities" => (11, 1),
        "ranges" => (11, 2),
        "robberies" => (11, 3),
        "robbery-spots" => (11, 4),
        "gyms" => (11, 5),
        "hoops" => (11, 6),
        "places" => (11, 7),
        "regions" => (11, 8),
        "cheats" => (12, 0),
        "trophies" => (12, 1),
        "awards" => (12, 2),
        k if k.starts_with("car-") => (7, 3),
        k if k.starts_with("barber-") => (4, who(k)),
        k if k.starts_with("outfits-") => (5, who(k)),
        k if k.starts_with("profile-") => (9, who(k)),
        k if k.starts_with("compendium-") => (11, 9),
        k if k.starts_with("stats-") => (13, 0),
        k => (2, who(k) * 100 + inv(k)),
    };
    (group, sub, String::new())
}

/// The item list the page offers by name (clothes, tools, looks).
pub fn catalog(game: &Game) -> Result<Value> {
    wardrobe::catalog(&Ctx::new(game))
}

// ---------------------------------------------------------------- one-tap plans

pub const ACTIONS: [&str; 9] =
    ["money", "ammo", "characters", "weapons", "clothes", "map", "completion", "trophies", "relationship"];

/// The steps each one-tap action stands for on this save. Each step is
/// applied on its own.
pub fn plan(jsav: &[u8], actions: &[String], options: &Value, game: &Game) -> Result<Value> {
    let mut doc = Doc::parse(jsav)?;
    let ctx = Ctx::new(game);
    let keep_story = options.get("keepStory").and_then(Value::as_bool).unwrap_or(true);
    let stacks = options.get("moneyStacks").and_then(Value::as_bool).unwrap_or(false);
    let pend: [HashSet<String>; 2] =
        if keep_story { character::story_pending(&mut doc, &ctx).unwrap_or_default() } else { Default::default() };
    let mut steps = Vec::new();
    let mut add = |action: &str, label: String, edits: Value| {
        steps.push(json!({"action": action, "label": label, "edits": edits}));
    };
    for a in actions {
        match a.as_str() {
            "money" => {
                let ch = arsenal::money_targets(&mut doc, &ctx, stacks)?;
                add(a, "Money to the most the game allows".into(), json!({"money": ch}));
            }
            "ammo" => {
                let ch = arsenal::ammo_targets(&mut doc, &ctx)?;
                add(a, "Fill every ammo type carried".into(), json!({"ammo": ch}));
                add(a, "Add missing ammo types".into(), json!({"missingAmmo": {"lucia": "all", "jason": "all"}}));
                add(a, "Fill pocket items".into(), json!({"consumables": {"lucia": "all", "jason": "all"}}));
            }
            "characters" => {
                let caps = ["healthmax", "staminamax", "meleestaminamax", "specialabilitymax"];
                let full: Map<String, Value> = caps.iter().map(|c| (c.to_string(), json!(100))).collect();
                add(a, "Health, stamina and focus bars to full".into(),
                    json!({"world": {"growth": {"lucia": full, "jason": full}}}));
                add(a, "Strength, cardio and focus levels to the top".into(), json!({"world": {"levels": {
                    "lucia": {"muscle": 4, "cardio": 3, "focus": 3}, "jason": {"muscle": 3, "cardio": 3, "focus": 3}}}}));
                add(a, "Skills to 99 and special meter full".into(), json!({"world": {
                    "lucia": {"skills": 99, "meter": "full"}, "jason": {"skills": 99, "meter": "full"}}}));
                add(a, "Health to full".into(), json!({"world": {"health": 250}}));
                add(a, "Armour to full".into(), json!({"world": {"armour": "full"}}));
            }
            "weapons" => {
                let offered = arsenal::offered_guns(&mut doc, &ctx)?;
                let mut pick = Map::new();
                for (nth, who) in inv::WHO.iter().enumerate() {
                    let ids: Vec<&String> = offered[nth].iter().filter(|g| !pend[nth].contains(*g)).collect();
                    if !ids.is_empty() {
                        pick.insert(who.to_string(), json!(ids));
                    }
                }
                add(a, "Every weapon for both characters".into(), json!({"guns": pick}));
                add(a, "Make owned weapon variants usable".into(), json!({"fixVariants": true}));
            }
            "clothes" => {
                for (nth, who) in inv::WHO.iter().enumerate() {
                    let ids: Vec<String> = wardrobe::clothing_ids(&ctx, who, !keep_story, false)?
                        .into_iter()
                        .filter(|i| !pend[nth].contains(i))
                        .collect();
                    let mut name = who.to_string();
                    name[..1].make_ascii_uppercase();
                    add(a, format!("Every outfit piece for {name}"), json!({"items": {"add":
                        ids.iter().map(|i| json!({"owner": who, "item": i})).collect::<Vec<_>>()}}));
                }
                add(a, "Saved outfits for both".into(), json!({"outfits": {"lucia": "all", "jason": "all"}}));
            }
            "map" => {
                add(a, "Reveal the whole map".into(), json!({"world": {"fog": "known"}}));
                add(a, "Unlock every radio station and track".into(),
                    json!({"world": {"radio": {"unlock": "all", "vault": true}}}));
                add(a, "Mark the news read".into(), json!({"world": {"news": {"read": "all"}}}));
            }
            "completion" => {
                let parts = [
                    ("Collectibles", json!({"collectibles": {"categories": "all", "card_items": "give",
                        "card_character": "lucia", "watch_items": "skip"}})),
                    ("Challenges", json!({"challenges": {"categories": "all"}})),
                    ("Gym memberships", json!({"gyms": {"gyms": "all"}})),
                    ("Basketball hoops", json!({"hoops": {"hoops": "all"}})),
                    ("Robberies", json!({"robberies": {"lines": "all"}})),
                    ("Fencing", json!({"fencing": {"lines": "all", "character": "jason"}})),
                    ("Activities", json!({"activities2": {"lines": "all", "level": "full", "unverified_ok": true}})),
                    ("Places discovered", json!({"discovery": {"categories": "all"}})),
                    ("Compendium", json!({"compendium": {"groups": ["animals", "weapons", "vehicles"], "unverified_ok": true}})),
                    ("Vehicles studied", json!({"vehicles": {"count": "all"}})),
                    ("Gang operations", json!({"gangs": {"counter_only": true}})),
                    ("Optional tasks", json!({"tasks": {"counter_only": true}})),
                    ("Shooting range rewards", json!({"rangeRewards": {"experimental": true, "give": "all"}})),
                ];
                for (label, c) in parts {
                    add(a, label.into(), json!({"completion": c}));
                }
                add(a, "Stunt jumps, base jumps and flights".into(), json!({"stunts": ["jumps", "base", "bridges"]}));
            }
            "trophies" => {
                add(a, "Every profile award".into(), json!({"completion": {"awards": {"awards": "all"}}}));
                let early = options.get("cheatsEarly").and_then(Value::as_bool).unwrap_or(false);
                add(a, "Every cheat".into(), json!({"completion": {"cheats": {"cheats": "all", "story_flag": early}}}));
            }
            "relationship" => add(a, "Relationship to the top and locked there".into(), json!({"relationshipLock": true})),
            other => bail!(EditError::detail("bad_request", format!("unknown action {other:?}"))),
        }
    }
    Ok(json!({"steps": steps, "heldBack": {"lucia": pend[0].len(), "jason": pend[1].len()}}))
}

// ---------------------------------------------------------------- apply

/// Refusals that mean every later car add would be refused the same way.
const GARAGE_FULL: [&str; 3] = ["no_free_spot", "parking_only", "vehicle_limit"];

/// ("indoor" or "any", experimental) for a step that only adds vehicles.
fn car_add_kind(parts: &[Map<String, Value>]) -> Option<(&'static str, bool)> {
    let mut adds = Vec::new();
    let mut exp = false;
    for p in parts {
        let g = p.get("garage")?.as_object()?;
        if p.len() != 1 || !g.keys().all(|k| k == "add" || k == "experimental") {
            return None;
        }
        adds.extend(g.get("add")?.as_array()?.iter().cloned());
        exp |= g.get("experimental").and_then(Value::as_bool).unwrap_or(false);
    }
    if adds.is_empty() {
        return None;
    }
    let indoor = adds.iter().all(|a| a.get("spot").and_then(Value::as_str) == Some("indoor"));
    Some((if indoor { "indoor" } else { "any" }, exp))
}

/// Applies `steps` (each `{"label", "edits"}`) to a save. Returns the new
/// save and one result per step.
pub fn apply(jsav: &[u8], steps: &[Value], game: &Game) -> Result<(Vec<u8>, Vec<Value>)> {
    let mut b = jsav.to_vec();
    let orig = jsav.to_vec();
    let mut results = Vec::new();
    let mut full: HashMap<(&'static str, bool), Value> = HashMap::new();
    for st in steps {
        let label = st.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut edits = st.get("edits").and_then(Value::as_object).cloned().unwrap_or_default();
        let parts: Vec<Map<String, Value>> = match edits.remove("each") {
            Some(Value::Array(a)) => a.into_iter().filter_map(|x| x.as_object().cloned()).collect(),
            _ => vec![edits],
        };
        let kind = car_add_kind(&parts);
        if let Some((k, exp)) = kind {
            let known = full
                .get(&(k, exp))
                .or_else(|| full.get(&("any", true)))
                .or_else(|| if k == "indoor" { full.get(&("any", exp)) } else { None });
            if let Some(e) = known {
                results.push(json!({"label": label, "ok": false, "error": e}));
                continue;
            }
        }
        let mut log = Vec::new();
        let mut done = b.clone();
        let mut failed = None;
        for part in &parts {
            match apply_one(&done, part.clone(), &mut log, &orig, game) {
                Ok(next) => done = next,
                Err(e) => {
                    failed = Some(err::of(&e));
                    break;
                }
            }
        }
        let bought = parts.iter().any(|p| {
            p.get("garage").and_then(|g| g.get("properties")).is_some_and(|x| !x.is_null() && x != &json!(false))
        });
        if bought && failed.is_none() {
            full.clear();
        }
        if let Some(e) = failed {
            let e = json!(e);
            if let Some((k, exp)) = kind {
                let code = e["code"].as_str().unwrap_or_default();
                if GARAGE_FULL.contains(&code) {
                    full.insert(if code == "vehicle_limit" { ("any", true) } else { (k, exp) }, e.clone());
                }
            }
            results.push(json!({"label": label, "ok": false, "error": e}));
            continue;
        }
        b = done;
        let short: Vec<Value> = log
            .iter()
            .take(200)
            .map(|x| {
                let mut m = Map::new();
                for k in ["what", "label", "from", "to"] {
                    if let Some(v) = x.get(k).filter(|v| !v.is_null()) {
                        m.insert(k.into(), v.clone());
                    }
                }
                Value::Object(m)
            })
            .collect();
        results.push(json!({"label": label, "ok": true, "changes": log.len(), "log": short}));
    }
    Ok((b, results))
}

/// One part of a step: what it needs in the save first, then the edit,
/// then the relationship lock last so it holds a value just set.
fn apply_one(b: &[u8], mut edits: Map<String, Value>, log: &mut Log, orig: &[u8], game: &Game) -> Result<Vec<u8>> {
    let mut b = b.to_vec();
    if let Some(Value::Object(first)) = edits.remove("first") {
        b = apply_one(&b, first, log, orig, game)?;
    }
    let bad: Vec<&String> = edits.keys().filter(|k| !KNOWN.contains(&k.as_str())).collect();
    if !bad.is_empty() {
        bail!(EditError::detail("not_offered", bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let mut doc = Doc::parse(&b)?;
    let mut ctx = Ctx::new(game);
    if let Some(Value::Array(changes)) = edits.get("stats") {
        let fresh = character::restale_stats(&mut doc, orig, changes)?;
        edits.insert("stats".into(), Value::Array(fresh));
    }
    if let Some(which) = edits.remove("stunts") {
        let more = character::stunt_edits(&mut doc, &ctx, &which)?;
        let mut all = edits.get("stats").and_then(Value::as_array).cloned().unwrap_or_default();
        all.extend(more);
        edits.insert("stats".into(), Value::Array(all));
    }
    let lock = edits.remove("relationshipLock");
    if let Some(g) = edits.get_mut("garage") {
        garage::indoor_spots(&mut doc, &ctx, g)?;
    }
    if !edits.is_empty() {
        ctx.cap = inv::ItemCap { start: inv::item_counts(&mut doc) };
        apply_edits(&mut doc, &mut ctx, &edits, log)?;
        b = doc.build();
    }
    if let Some(lock) = lock {
        let mut doc = Doc::parse(&b)?;
        log.extend(character::relationship_lock(&mut doc, &ctx, lock.as_bool().unwrap_or(false))?);
        b = doc.build();
    }
    Ok(b)
}

/// Runs one area's part of an edit, naming the part in a refusal.
fn part(name: &str, doc: &mut Doc, log: &mut Log, f: impl FnOnce(&mut Doc) -> Result<Log>) -> Result<()> {
    match f(doc) {
        Ok(l) => {
            log.extend(l);
            doc.checkpoint();
            Ok(())
        }
        Err(e) => {
            let mut x = err::of(&e);
            if x.part.is_none() {
                x.part = Some(name.into());
            }
            Err(x.into())
        }
    }
}

/// The parts of one edit, in the order they must run: quantities first
/// (they name rows by index), then what takes rows out, then what adds them,
/// then the looks, completion and the world.
fn apply_edits(doc: &mut Doc, ctx: &mut Ctx, edits: &Map<String, Value>, log: &mut Log) -> Result<()> {
    let held = arsenal::held_weapons(doc, ctx)?;
    let get = |k: &str| edits.get(k).filter(|v| !v.is_null() && *v != &json!(false));
    let mut money_log = Vec::new();
    let mut ammo_log = Vec::new();
    let mut stats_log = Vec::new();
    if let Some(v) = get("ammo") {
        part("ammo", doc, &mut ammo_log, |d| arsenal::apply_ammo(d, ctx, v))?;
    }
    if let Some(v) = get("money") {
        part("money", doc, &mut money_log, |d| arsenal::apply_money(d, ctx, v))?;
    }
    if let Some(v) = get("stats") {
        part("stats", doc, &mut stats_log, |d| character::apply_stats(d, ctx, v))?;
    }
    log.extend(money_log);
    log.extend(ammo_log);
    log.extend(stats_log);
    if let Some(v) = get("removeItems") {
        part("removeItems", doc, log, |d| wardrobe::apply_remove_items(d, ctx, v))?;
    }
    if let Some(v) = get("removeClothing") {
        part("removeClothing", doc, log, |d| wardrobe::apply_remove_clothing(d, ctx, v))?;
    }
    if let Some(v) = get("garage") {
        part("garage", doc, log, |d| garage::apply(d, ctx, v))?;
    }
    if let Some(v) = get("guns") {
        part("guns", doc, log, |d| arsenal::apply_guns(d, ctx, v))?;
    }
    if let Some(v) = get("items") {
        part("items", doc, log, |d| wardrobe::apply_items(d, ctx, v))?;
    }
    if let Some(v) = get("nails") {
        part("nails", doc, log, |d| wardrobe::apply_nails(d, ctx, v))?;
    }
    if let Some(v) = get("fixVariants") {
        part("fixVariants", doc, log, |d| arsenal::apply_fix_variants(d, ctx, v))?;
    }
    if let Some(v) = get("consumables") {
        part("consumables", doc, log, |d| arsenal::apply_consumables(d, ctx, v))?;
    }
    if let Some(v) = get("missingAmmo") {
        part("missingAmmo", doc, log, |d| arsenal::apply_missing_ammo(d, ctx, v))?;
    }
    if let Some(v) = get("outfits") {
        part("outfits", doc, log, |d| wardrobe::apply_outfits(d, ctx, v))?;
    }
    if let Some(v) = get("storyHair") {
        part("storyHair", doc, log, |d| wardrobe::apply_story_hair(d, ctx, v))?;
    }
    if let Some(v) = get("barber") {
        part("barber", doc, log, |d| wardrobe::apply_barber(d, ctx, v))?;
    }
    if let Some(v) = get("tattoos") {
        part("tattoos", doc, log, |d| wardrobe::apply_tattoos(d, ctx, v))?;
    }
    if let Some(v) = get("completion") {
        completion::apply(doc, ctx, v, log)?;
    }
    if let Some(v) = get("world") {
        character::apply_world(doc, ctx, v, log)?;
    }
    if let Some(v) = get("outfits") {
        if !log.is_empty() {
            log.extend(wardrobe::retired_outfit_picks(v));
        }
    }
    arsenal::check_kept(doc, ctx, &held)?;
    if !log.is_empty() {
        log.extend(item_note(&ctx.cap.start, &inv::item_counts(doc)));
    }
    Ok(())
}

/// A log line for each character whose inventory an edit took past the
/// count known to load and past what it had.
fn item_note(before: &[usize], after: &[usize]) -> Log {
    let mut out = Vec::new();
    for (nth, (who, name)) in [("lucia", "Lucia"), ("jason", "Jason")].iter().enumerate() {
        let (Some(&n0), Some(&n1)) = (before.get(nth), after.get(nth)) else { continue };
        if n1 > n0.max(inv::ITEM_MAX) {
            let most = n0.max(inv::ITEM_MAX);
            out.push(json!({"what": "items", "step": "item_headroom", "character": who, "from": n0, "to": n1,
                "experimental": true,
                "label": format!("Inventory slots ({name}), past the {} a console save is known to have loaded",
                    thousands(most))}));
        }
    }
    out
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
