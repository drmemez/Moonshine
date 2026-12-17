//! The save editor. Moonshine decrypts a story save itself (container.rs),
//! hands the plain save to the bundled engine (engine.rs), and writes the
//! result back as a new version of the slot, the way the runtime commits one.
//! Every write takes a backup of the whole saves folder first and reads the
//! new version back before it reports success.

use super::*;

pub(crate) mod commands;
mod engine;
mod points;
mod values;

use moonshine_save::{container, keys};
use container::Header;

const DATA_BLOB: &str = "Save Game Data";
const HEADER_BLOB: &str = "Save Game Header";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditableSave {
    /// `<user>/<title>/<slot>` under the saves folder; never a full path.
    id: String,
    #[serde(flatten)]
    header: Header,
    version: u64,
    modified: Option<u64>,
}

fn saves_dir(title: &Path) -> PathBuf {
    title.join("saves")
}

/// The slot's container folder, resolved only from names found on disk.
fn container_of(title: &Path, id: &str) -> Result<PathBuf> {
    let parts: Vec<&str> = id.split('/').collect();
    ensure!(
        parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && !p.contains(['\\', ':']) && *p != "." && *p != ".."),
        "Invalid save id"
    );
    ensure!(
        parts[2].starts_with("SARC") && parts[2].len() == 8,
        "Only story saves can be edited"
    );
    let dir = save_layout::container_dir(&saves_dir(title).join(parts[0]).join(parts[1]), parts[2]);
    ensure!(plain_dir(&dir), "That save no longer exists");
    Ok(dir)
}

fn version_of(path: &Path) -> u64 {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(save_layout::version_number)
        .unwrap_or(0)
}

struct Current {
    path: PathBuf,
    manifest: save_layout::Manifest,
}

impl Current {
    fn open(dir: &Path) -> Result<Self> {
        let (path, manifest) = current_version(dir)
            .with_context(|| format!("Reading {}", dir.display()))?
            .context("That slot has no complete save yet")?;
        Ok(Self { path, manifest })
    }

    fn blob(&self, name: &str) -> Result<Vec<u8>> {
        let i = self
            .manifest
            .blobs
            .iter()
            .position(|b| b == name)
            .with_context(|| format!("The slot has no {name}"))?;
        let file = self.path.join(i.to_string());
        let meta = fs::symlink_metadata(&file)?;
        ensure!(
            meta.is_file() && meta.len() as usize <= container::MAX_FILE,
            "The save file is not readable"
        );
        Ok(fs::read(file)?)
    }
}

/// Every complete story slot under a saves tree: (user folder, game folder,
/// the slot's container, its current version, the header).
fn scan(saves: &Path) -> Vec<(String, String, PathBuf, Current, Header)> {
    let mut out = Vec::new();
    if !plain_dir(saves) {
        return out;
    }
    for user in entries(saves).filter(|e| plain_dir(&e.path())) {
        for game in entries(&user.path()).filter(|e| plain_dir(&e.path())) {
            for slot in entries(&game.path()) {
                let Some(name) = versioned_name(&slot.path()).map(str::to_owned) else {
                    continue;
                };
                if !name.starts_with("SARC") || !plain_dir(&slot.path()) {
                    continue;
                }
                let Ok(current) = Current::open(&slot.path()) else { continue };
                let Ok(data) = current.blob(DATA_BLOB) else { continue };
                let Ok(header) = container::parse_header(&data) else { continue };
                if header.slot != current.manifest.name {
                    continue;
                }
                out.push((
                    user.file_name().to_string_lossy().into_owned(),
                    game.file_name().to_string_lossy().into_owned(),
                    slot.path(),
                    current,
                    header,
                ));
            }
        }
    }
    out
}

pub(super) fn list(title: &Path) -> Result<Vec<EditableSave>> {
    let mut out: Vec<EditableSave> = scan(&saves_dir(title))
        .into_iter()
        .map(|(user, game, _, current, header)| EditableSave {
            id: format!("{user}/{game}/{}", header.slot),
            version: version_of(&current.path),
            modified: modified_seconds(&current.path.join(save_layout::MANIFEST)),
            header,
        })
        .collect();
    out.sort_by(|a, b| b.header.saved_at.cmp(&a.header.saved_at).then(a.id.cmp(&b.id)));
    Ok(out)
}

fn open_jsav(data_dir: &Path, title: &Path, id: &str) -> Result<(Vec<u8>, Vec<u8>, keys::Keys)> {
    let keys = keys::load(data_dir)?.context("Get the save key first (Saves → Edit a save).")?;
    let raw = Current::open(&container_of(title, id)?)?.blob(DATA_BLOB)?;
    let (jsav, _) = container::decode(&raw, &keys)?;
    Ok((raw, jsav, keys))
}

/// Writes `asav` as the next version of the slot and reads it back.
fn commit(dir: &Path, asav: &[u8], keys: &keys::Keys) -> Result<u64> {
    let current = Current::open(dir)?;
    let mut names = current.manifest.blobs.clone();
    if !names.iter().any(|n| n == HEADER_BLOB) {
        names.push(HEADER_BLOB.into());
        names.sort();
    }
    let sgh = container::save_game_header(asav)?;
    let mut data = Vec::new();
    for name in &names {
        data.push(match name.as_str() {
            DATA_BLOB => asav.to_vec(),
            HEADER_BLOB => sgh.clone(),
            other => current.blob(other)?,
        });
    }
    let mut highest = version_of(&current.path);
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let base = name.strip_suffix(".new").unwrap_or(&name);
        highest = highest.max(save_layout::version_number(base).unwrap_or(0));
    }
    let number = highest + 1;
    let staged = dir.join(format!("v{number}.new"));
    let done = dir.join(format!("v{number}"));
    fs::create_dir(&staged).with_context(|| format!("Creating {}", staged.display()))?;
    let write = || -> Result<()> {
        use std::io::Write;
        let put = |name: &str, bytes: &[u8]| -> Result<()> {
            let mut f = fs::File::create(staged.join(name))?;
            f.write_all(bytes)?;
            f.sync_all()?;
            Ok(())
        };
        for (i, bytes) in data.iter().enumerate() {
            put(&i.to_string(), bytes)?;
        }
        put(save_layout::BLOB_COUNT, &(names.len() as u32).to_le_bytes())?;
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        put(
            save_layout::MANIFEST,
            &save_layout::manifest(&current.manifest.name, &current.manifest.display, &refs),
        )?;
        fs::rename(&staged, &done)?;
        Ok(())
    };
    if let Err(error) = write() {
        let _ = fs::remove_dir_all(&staged);
        return Err(error.context("Writing the edited save"));
    }
    let back = Current::open(dir)?;
    ensure!(
        back.path == done && back.blob(DATA_BLOB)? == asav,
        "The edited save did not read back. The backup taken before the edit has the old one."
    );
    container::decode(asav, keys)?;
    Ok(number)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    results: serde_json::Value,
    changed: bool,
    backup: Option<String>,
    save: Option<EditableSave>,
}

pub(super) fn apply(
    data_dir: &Path,
    title: &Path,
    id: &str,
    steps: serde_json::Value,
) -> Result<Applied> {
    let (raw, jsav, keys) = open_jsav(data_dir, title, id)?;
    let engine = engine::Engine::locate(data_dir)?;
    let scratch = engine.scratch()?;
    let input = scratch.path().join("in.jsav");
    let output = scratch.path().join("out.jsav");
    fs::write(&input, &jsav)?;
    let reply = engine.call(serde_json::json!({
        "op": "apply", "jsav": input, "out": output, "steps": steps,
    }))?;
    let changed = reply["changed"].as_bool().unwrap_or(false);
    let results = reply["results"].clone();
    if !changed {
        return Ok(Applied { results, changed, backup: None, save: None });
    }
    let edited = fs::read(&output).context("Reading the edited save")?;
    let asav = container::encode(&edited, &raw, &keys)?;
    let slot = id.rsplit('/').next().unwrap_or(id).to_owned();
    let backup = backup::snapshot(title, Reason::Edit(slot))?;
    commit(&container_of(title, id)?, &asav, &keys)?;
    let save = list(title)?.into_iter().find(|s| s.id == id);
    Ok(Applied { results, changed, backup: Some(backup.id), save })
}

pub(super) fn read(data_dir: &Path, title: &Path, id: &str) -> Result<serde_json::Value> {
    let (_, jsav, _) = open_jsav(data_dir, title, id)?;
    let engine = engine::Engine::locate(data_dir)?;
    let scratch = engine.scratch()?;
    let input = scratch.path().join("in.jsav");
    fs::write(&input, &jsav)?;
    engine.call(serde_json::json!({"op": "read", "jsav": input}))
}

pub(super) fn plan(
    data_dir: &Path,
    title: &Path,
    id: &str,
    actions: Vec<String>,
    options: serde_json::Value,
) -> Result<serde_json::Value> {
    let (_, jsav, _) = open_jsav(data_dir, title, id)?;
    let engine = engine::Engine::locate(data_dir)?;
    let scratch = engine.scratch()?;
    let input = scratch.path().join("in.jsav");
    fs::write(&input, &jsav)?;
    engine.call(serde_json::json!({
        "op": "plan", "jsav": input, "actions": actions, "options": options,
    }))
}

/// A copy of one slot's save in another slot of the same game folder, for a
/// starting point the player picks. The copy keeps the original's progress.
pub(super) fn copy_to_slot(data_dir: &Path, title: &Path, id: &str, target: &str) -> Result<()> {
    let n: u32 = target
        .strip_prefix("SARC")
        .filter(|d| d.len() == 4)
        .and_then(|d| d.parse().ok())
        .filter(|n| *n <= 15)
        .context("Pick a slot from 0 to 15")?;
    let (raw, _, keys) = open_jsav(data_dir, title, id)?;
    let moved = container::retitle(&raw, &keys, Some(target), Some(n))?;
    let parts: Vec<&str> = id.split('/').collect();
    let game = saves_dir(title).join(parts[0]).join(parts[1]);
    let dir = save_layout::container_dir(&game, target);
    backup::snapshot(title, Reason::Edit(target.into()))?;
    if !plain_dir(&dir) {
        ensure!(!dir.exists(), "Slot {target} is not a plain folder");
        let staged = dir.with_extension("new");
        fs::create_dir_all(staged.join("v1"))?;
        let sgh = container::save_game_header(&moved)?;
        fs::write(staged.join("v1").join("0"), &moved)?;
        fs::write(staged.join("v1").join("1"), &sgh)?;
        fs::write(staged.join("v1").join(save_layout::BLOB_COUNT), 2u32.to_le_bytes())?;
        fs::write(
            staged.join("v1").join(save_layout::MANIFEST),
            save_layout::manifest(target, target, &[DATA_BLOB, HEADER_BLOB]),
        )?;
        fs::rename(&staged, &dir)?;
        return Ok(());
    }
    commit(&dir, &moved, &keys).map(|_| ())
}

/// Removes one story save. The saves are backed up first, so it can be restored from Backups.
pub(super) fn delete_save(title: &Path, id: &str) -> Result<()> {
    let dir = container_of(title, id)?;
    let slot = id.rsplit('/').next().unwrap_or_default().to_owned();
    backup::snapshot(title, Reason::Deleted(slot))?;
    // Out of the game's sight in one step; a leftover ".deleting" folder is ignored by every listing.
    let doomed = dir.with_extension("deleting");
    fs::rename(&dir, &doomed)?;
    fs::remove_dir_all(&doomed)?;
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryView {
    missions: Vec<crate::story::Mission>,
    position: crate::story::Position,
    title: String,
    percent: Option<f32>,
}

pub(super) fn story_view(data_dir: &Path, title: &Path, game: &Path, id: &str) -> Result<StoryView> {
    let story = crate::story::load(game)?;
    let (raw, jsav, _) = open_jsav(data_dir, title, id)?;
    let header = container::parse_header(&raw)?;
    Ok(StoryView {
        missions: story.missions().to_vec(),
        position: story.position(&jsav)?,
        title: header.title,
        percent: header.percent,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryMoved {
    save: Option<EditableSave>,
    backup: String,
    passed: Vec<String>,
    rebuilt: bool,
    position: crate::story::Position,
    title: String,
    percent: f32,
    placed_at: Option<String>,
}

/// Moves a save's story to a mission, or past the one up next, as a new
/// version of the slot after a backup.
pub(super) fn set_story(
    data_dir: &Path,
    title: &Path,
    game: &Path,
    id: &str,
    mission: &str,
    how: crate::story::Move,
    sides: bool,
) -> Result<StoryMoved> {
    let story = crate::story::load(game)?;
    let (raw, jsav, keys) = open_jsav(data_dir, title, id)?;
    let header = container::parse_header(&raw)?;
    let moved = story.apply(jsav, mission, how, sides, &header.title, header.percent)?;
    let asav = container::reseal(&moved.jsav, &raw, &keys, &moved.title, moved.percent)?;
    let slot = id.rsplit('/').next().unwrap_or(id).to_owned();
    let backup = backup::snapshot(title, Reason::Edit(slot))?;
    commit(&container_of(title, id)?, &asav, &keys)?;
    let save = list(title)?.into_iter().find(|s| s.id == id);
    Ok(StoryMoved {
        save,
        backup: backup.id,
        passed: moved.passed,
        rebuilt: moved.rebuilt,
        position: moved.position,
        title: moved.title,
        percent: moved.percent,
        placed_at: moved.placed_at,
    })
}

/// The save every new save starts from: a story save early in chapter one,
/// stored as its plain header followed by the zlib-packed body.
const STORY_BASE: &[u8] = include_bytes!("../../../save-engine/src/story/base.bin");

fn story_base() -> Result<(Vec<u8>, Vec<u8>)> {
    use std::io::Read;
    let (head, packed) = STORY_BASE.split_at(container::HDR);
    let mut jsav = Vec::new();
    flate2::read::ZlibDecoder::new(packed).read_to_end(&mut jsav)?;
    Ok((head.to_vec(), jsav))
}

/// A new profile holding one save with `mission` up next, made from nothing:
/// the built-in base save with its story moved (or rebuilt from a new game)
/// to the mission and sealed with this install's save key.
pub(super) fn new_save(
    data_dir: &Path,
    title: &Path,
    game: &Path,
    name: &str,
    mission: &str,
    sides: bool,
    full_world: bool,
) -> Result<Vec<super::profiles::Profile>> {
    let keys = keys::load(data_dir)?.context("Get the save key first (Saves → Edit a save).")?;
    let story = crate::story::load(game)?;
    let (head, jsav) = if full_world {
        let raw = points::furthest(title, &keys, &story)?;
        let (jsav, _) = container::decode(&raw, &keys)?;
        (raw[..container::HDR].to_vec(), jsav)
    } else {
        story_base()?
    };
    let header = container::parse_header(&head)?;
    let at = story.position(&jsav)?;
    let (jsav, save_title, percent) = if !sides && at.up_next.iter().any(|id| id == mission) {
        (jsav, header.title.clone(), header.percent.unwrap_or(0.0))
    } else {
        let moved = story.apply(jsav, mission, crate::story::Move::To, sides, &header.title, header.percent)?;
        (moved.jsav, moved.title, moved.percent)
    };
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let slot = "SARC0000";
    let asav = container::fresh(&jsav, &head, &keys, slot, 0, time, &save_title, percent)?;
    let sgh = container::save_game_header(&asav)?;
    let user = scan(&saves_dir(title)).into_iter().next().map(|(user, ..)| user).unwrap_or_else(|| points::USER_FOLDER.to_owned());
    let game_folder = scan(&saves_dir(title)).into_iter().next().map(|(_, g, ..)| g).unwrap_or_else(|| points::GAME_FOLDER.to_owned());
    super::profiles::create_with(title, name, |saves| {
        let game_dir = saves.join(&user).join(&game_folder);
        points::copy_account(title, &user, &game_folder, &game_dir)?;
        let v1 = save_layout::container_dir(&game_dir, slot).join("v1");
        fs::create_dir_all(&v1)?;
        fs::write(v1.join("0"), &asav)?;
        fs::write(v1.join("1"), &sgh)?;
        fs::write(v1.join(save_layout::BLOB_COUNT), 2u32.to_le_bytes())?;
        fs::write(v1.join(save_layout::MANIFEST), save_layout::manifest(slot, slot, &[DATA_BLOB, HEADER_BLOB]))?;
        let made = scan(saves);
        ensure!(made.len() == 1 && made[0].4.title == save_title, "The new save did not read back.");
        Ok(())
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    key_ready: bool,
    key_source: &'static str,
    engine: Option<serde_json::Value>,
    engine_error: Option<String>,
}

pub(super) fn status(data_dir: &Path) -> Result<Status> {
    let key_ready = matches!(keys::load(data_dir), Ok(Some(_)));
    let (engine, engine_error) = match engine::Engine::locate(data_dir).and_then(|e| e.hello()) {
        Ok(v) => (Some(v), None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    Ok(Status { key_ready, key_source: keys::SOURCE_URL, engine, engine_error })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_a_save_backs_it_up_and_leaves_the_others() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path().join(TITLE);
        let game = saves_dir(&title).join("0009000000000001").join("user");
        for (slot, bytes) in [("SARC0003", b"three".as_slice()), ("SARC0015", b"auto".as_slice())] {
            let v1 = save_layout::container_dir(&game, slot).join("v1");
            fs::create_dir_all(&v1).unwrap();
            fs::write(v1.join("0"), bytes).unwrap();
        }
        delete_save(&title, "0009000000000001/user/SARC0003").unwrap();
        assert!(!save_layout::container_dir(&game, "SARC0003").exists());
        assert!(save_layout::container_dir(&game, "SARC0015").join("v1").join("0").is_file());
        let kept = backup::list(&title).unwrap();
        let b = kept.iter().find(|b| b.reason == "Before deleting SARC0003").unwrap();
        let copy = save_layout::container_dir(&title.join(&b.id).join("saves").join("0009000000000001").join("user"), "SARC0003");
        assert_eq!(fs::read(copy.join("v1").join("0")).unwrap(), b"three");
        assert!(delete_save(&title, "0009000000000001/user/SARC0003").is_err());
        assert!(delete_save(&title, "0009000000000001/user/Player").is_err());
        assert!(delete_save(&title, "../user/SARC0015").is_err());
    }

    /// MOONSHINE_SAVE_TREE, MOONSHINE_SAVE_KEY and MOONSHINE_GAME_DIR: moves
    /// the story of a temporary copy forward, past a mission and back again.
    #[test]
    #[ignore = "needs MOONSHINE_SAVE_TREE, MOONSHINE_SAVE_KEY and the Python engine"]
    fn edits_any_value_on_a_real_save_tree() {
        let src = PathBuf::from(std::env::var("MOONSHINE_SAVE_TREE").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        fs::create_dir_all(data.join(TITLE)).unwrap();
        copy_tree(&src.join(TITLE).join("saves"), &data.join(TITLE).join("saves")).unwrap();
        let k = keys::parse(&fs::read(std::env::var("MOONSHINE_SAVE_KEY").unwrap()).unwrap()).unwrap();
        keys::store(data, &k).unwrap();
        let title = data.join(TITLE);
        let first = list(&title).unwrap().into_iter().find(|s| s.header.autosave).unwrap();

        let sections = serde_json::to_value(values::sections(data, &title, &first.id).unwrap()).unwrap();
        let sections = sections.as_array().unwrap();
        assert!(sections.len() > 50);
        let stats = sections.iter().find(|s| s["name"] == "Stats").unwrap()["index"].as_u64().unwrap() as usize;
        let total: u64 = sections.iter().map(|s| s["values"].as_u64().unwrap()).sum();
        let all = serde_json::to_value(values::values(data, &title, &first.id, None, "", 0).unwrap()).unwrap();
        assert_eq!(all["total"].as_u64().unwrap(), total);
        assert_eq!(all["rows"].as_array().unwrap().len(), 200);

        let page = serde_json::to_value(values::values(data, &title, &first.id, Some(stats), "", 0).unwrap()).unwrap();
        let rows = page["rows"].as_array().unwrap();
        let int = rows.iter().find(|r| r["value"].is_i64() && r["value"].as_i64().unwrap() > 0).unwrap().clone();
        let new = int["value"].as_i64().unwrap() + 987_654;
        let mut edits = vec![serde_json::json!({"section": stats, "path": int["path"], "value": new.to_string()})];
        let float = rows.iter().find(|r| r["value"].is_f64()).cloned();
        if let Some(f) = &float {
            edits.push(serde_json::json!({"section": stats, "path": f["path"], "value": "12.5"}));
        }
        let before = crate::story::jsav::Jsav::parse(open_jsav(data, &title, &first.id).unwrap().1).unwrap();
        let edits: Vec<values::ValueEdit> = serde_json::from_value(serde_json::Value::Array(edits)).unwrap();
        let saved = serde_json::to_value(values::set_values(data, &title, &first.id, edits).unwrap()).unwrap();
        assert_eq!(saved["changed"], if float.is_some() { 2 } else { 1 });
        assert_eq!(saved["save"]["version"].as_u64().unwrap(), first.version + 1);

        let found = serde_json::to_value(values::values(data, &title, &first.id, Some(stats), &new.to_string(), 0).unwrap()).unwrap();
        assert!(found["rows"].as_array().unwrap().iter().any(|r| r["path"] == int["path"]), "{found}");
        let after = crate::story::jsav::Jsav::parse(open_jsav(data, &title, &first.id).unwrap().1).unwrap();
        for (i, _) in before.section_ids().iter().enumerate() {
            if i != stats {
                assert_eq!(before.section_at(i).unwrap(), after.section_at(i).unwrap(), "section {i}");
            }
        }
        if let Some(f) = &float {
            let v = serde_json::to_value(values::values(data, &title, &first.id, Some(stats), "12.5", 0).unwrap()).unwrap();
            assert!(v["rows"].as_array().unwrap().iter().any(|r| r["path"] == f["path"]), "{v}");
        }
        read(data, &title, &first.id).unwrap();
        let again: Vec<values::ValueEdit> =
            serde_json::from_value(serde_json::json!([{"section": stats, "path": int["path"], "value": new.to_string()}])).unwrap();
        assert!(values::set_values(data, &title, &first.id, again).is_err());
    }

    #[test]
    #[ignore]
    fn moves_the_story_on_a_real_save_tree() {
        let src = PathBuf::from(std::env::var("MOONSHINE_SAVE_TREE").unwrap());
        let game = PathBuf::from(std::env::var("MOONSHINE_GAME_DIR").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        fs::create_dir_all(data.join(TITLE)).unwrap();
        copy_tree(&src.join(TITLE).join("saves"), &data.join(TITLE).join("saves")).unwrap();
        let k = keys::parse(&fs::read(std::env::var("MOONSHINE_SAVE_KEY").unwrap()).unwrap()).unwrap();
        keys::store(data, &k).unwrap();
        let title = data.join(TITLE);
        let first = list(&title).unwrap().into_iter().find(|s| s.header.autosave).unwrap();
        let view = story_view(data, &title, &game, &first.id).unwrap();
        let by = |t: &str| view.missions.iter().find(|m| m.title == t).unwrap().id.clone();
        eprintln!("{} {:?}% at {:?}", view.title, view.percent, view.position);

        let to = set_story(data, &title, &game, &first.id, &by("Coffee Break"), crate::story::Move::To, false).unwrap();
        let after = to.save.clone().unwrap();
        eprintln!("-> {} {}% v{} passed {}", after.header.title, to.percent, after.version, to.passed.len());
        assert_eq!(after.version, first.version + 1);
        assert_eq!(after.header.title, to.title);
        assert_eq!(after.header.percent, Some(to.percent));
        let again = story_view(data, &title, &game, &first.id).unwrap();
        assert!(again.position.up_next.contains(&by("Coffee Break")), "{:?}", again.position);
        assert_eq!(again.position.chapter, 2);

        let skip = set_story(data, &title, &game, &first.id, &by("Coffee Break"), crate::story::Move::Skip, false).unwrap();
        eprintln!("skip -> {} {}% up next {:?}", skip.title, skip.percent, skip.position.up_next);
        assert!(skip.title.ends_with("Coffee Break"), "{}", skip.title);

        let back = set_story(data, &title, &game, &first.id, &by("Gear Up"), crate::story::Move::To, false).unwrap();
        eprintln!("back -> {} {}%", back.title, back.percent);
        assert!(back.rebuilt);
        assert_eq!(back.percent, view.percent.unwrap());
        let end = story_view(data, &title, &game, &first.id).unwrap();
        assert_eq!(end.position.up_next, view.position.up_next);
        assert_eq!(end.position.done, view.position.done);
        assert!(backup::list(&title).unwrap().iter().filter(|b| b.reason.starts_with(EDIT_PREFIX)).count() >= 3);
        let line = points::timeline(data, &title, &game).unwrap();
        assert!(line.story_error.is_none() && line.missions.len() > 90);
        assert!(line.points.iter().all(|p| p.chapter.is_some() || p.unreadable.is_some()));
        eprintln!("{:?}", line.points.iter().map(|p| (&p.title, p.chapter, &p.up_next)).collect::<Vec<_>>());

        let start = view.missions.iter().find(|m| m.chapter == 3 && !m.optional).unwrap().id.clone();
        let made = new_save(data, &title, &game, "Chapter 3 run", &start, true, false).unwrap();
        let made = serde_json::to_value(&made).unwrap();
        let profile = made.as_array().unwrap().iter().find(|p| p["name"] == "Chapter 3 run").unwrap().clone();
        assert_eq!(profile["slots"], 1);
        assert_eq!(profile["active"], false);
        let before = list(&title).unwrap();
        super::super::profiles::switch(&title, profile["id"].as_str().unwrap()).unwrap();
        let saves = list(&title).unwrap();
        assert_eq!(saves.len(), 1);
        let at = story_view(data, &title, &game, &saves[0].id).unwrap();
        eprintln!("new save: {} {:?}% {:?}", saves[0].header.title, saves[0].header.percent, at.position.up_next);
        assert!(at.position.up_next.contains(&start));
        assert_eq!(at.position.chapter, 3);
        read(data, &title, &saves[0].id).unwrap();
        super::super::profiles::switch(&title, "main").unwrap();
        assert_eq!(list(&title).unwrap().len(), before.len());
    }

    /// MOONSHINE_SAVE_KEY, MOONSHINE_GAME_DIR and MOONSHINE_PACK (a finished-story
    /// save pack): a 100% world save at every main mission.
    #[test]
    #[ignore]
    fn new_saves_in_the_full_world() {
        let game = PathBuf::from(std::env::var("MOONSHINE_GAME_DIR").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let title = data.join(TITLE);
        fs::create_dir_all(&title).unwrap();
        let k = keys::parse(&fs::read(std::env::var("MOONSHINE_SAVE_KEY").unwrap()).unwrap()).unwrap();
        keys::store(data, &k).unwrap();
        assert!(new_save(data, &title, &game, "Too early", "nothing", false, true).is_err());
        points::import(&title, Path::new(&std::env::var("MOONSHINE_PACK").unwrap())).unwrap();
        let story = crate::story::load(&game).unwrap();
        let mut seen = std::collections::HashSet::new();
        for (i, m) in story.missions().iter().filter(|m| !m.optional).enumerate() {
            let name = format!("Full {i}");
            let made = serde_json::to_value(new_save(data, &title, &game, &name, &m.id, false, true).unwrap()).unwrap();
            let id = made.as_array().unwrap().iter().find(|p| p["name"] == name.as_str()).unwrap()["id"].as_str().unwrap().to_owned();
            super::super::profiles::switch(&title, &id).unwrap();
            let saves = list(&title).unwrap();
            assert_eq!(saves.len(), 1);
            let at = story_view(data, &title, &game, &saves[0].id).unwrap();
            assert!(at.position.up_next.contains(&m.id), "{}: {:?}", m.title, at.position.up_next);
            assert_eq!(at.position.chapter, m.chapter, "{}", m.title);
            assert!(saves[0].header.percent.unwrap_or(0.0) <= 100.0);
            if seen.insert(m.chapter) {
                read(data, &title, &saves[0].id).unwrap();
                eprintln!("{}: {} {:?}% chapter {}", m.title, saves[0].header.title, saves[0].header.percent, at.position.chapter);
            }
        }
    }

    /// MOONSHINE_SAVE_KEY and MOONSHINE_GAME_DIR: new saves in a data folder
    /// that has never had one, at the start of every chapter.
    #[test]
    #[ignore]
    fn new_saves_from_nothing() {
        let game = PathBuf::from(std::env::var("MOONSHINE_GAME_DIR").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let title = data.join(TITLE);
        fs::create_dir_all(&title).unwrap();
        let k = keys::parse(&fs::read(std::env::var("MOONSHINE_SAVE_KEY").unwrap()).unwrap()).unwrap();
        keys::store(data, &k).unwrap();
        let story = crate::story::load(&game).unwrap();
        let mut chapters: Vec<u32> = story.missions().iter().map(|m| m.chapter).collect();
        chapters.dedup();
        for chapter in chapters {
            let first = story.missions().iter().find(|m| m.chapter == chapter && !m.optional).unwrap();
            for sides in [false, true] {
                let name = format!("Chapter {chapter} {sides}");
                let made = serde_json::to_value(new_save(data, &title, &game, &name, &first.id, sides, false).unwrap()).unwrap();
                let id = made.as_array().unwrap().iter().find(|p| p["name"] == name.as_str()).unwrap()["id"].as_str().unwrap().to_owned();
                super::super::profiles::switch(&title, &id).unwrap();
                let saves = list(&title).unwrap();
                assert_eq!(saves.len(), 1);
                let at = story_view(data, &title, &game, &saves[0].id).unwrap();
                eprintln!("{name}: {} {:?}% chapter {} next {:?}", saves[0].header.title, saves[0].header.percent, at.position.chapter, at.position.up_next);
                assert!(at.position.up_next.contains(&first.id), "{name}");
                assert_eq!(at.position.chapter, chapter);
                read(data, &title, &saves[0].id).unwrap();
                let moved = set_story(data, &title, &game, &saves[0].id, &first.id, crate::story::Move::Skip, false).unwrap();
                assert!(moved.position.done.contains(&first.id));
            }
        }
    }

    /// MOONSHINE_SAVE_TREE: a copy of a data folder (with 7952987A/saves);
    /// MOONSHINE_SAVE_KEY: the key file. Works on a temporary copy of both.
    #[test]
    #[ignore]
    fn unlock_all_on_a_real_save_tree() {
        let src = PathBuf::from(std::env::var("MOONSHINE_SAVE_TREE").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        fs::create_dir_all(data.join(TITLE)).unwrap();
        copy_tree(&src.join(TITLE).join("saves"), &data.join(TITLE).join("saves")).unwrap();
        let k = keys::parse(&fs::read(std::env::var("MOONSHINE_SAVE_KEY").unwrap()).unwrap()).unwrap();
        keys::store(data, &k).unwrap();
        let title = data.join(TITLE);
        let saves = list(&title).unwrap();
        let first = saves.iter().find(|s| s.header.autosave).unwrap_or(&saves[0]).clone();
        let actions = ["money", "ammo", "characters", "weapons", "clothes", "map", "completion", "trophies", "relationship"]
            .map(String::from)
            .to_vec();
        let p = plan(data, &title, &first.id, actions, serde_json::json!({"keepStory": true})).unwrap();
        let applied = apply(data, &title, &first.id, p["steps"].clone()).unwrap();
        let failed: Vec<_> = applied.results.as_array().unwrap().iter().filter(|r| r["ok"] != true).collect();
        assert!(failed.is_empty(), "{failed:?}");
        let after = applied.save.unwrap();
        assert_eq!(after.version, first.version + 1);
        assert!(backup::list(&title).unwrap().iter().any(|b| b.reason.starts_with(EDIT_PREFIX)));
        let summary = read(data, &title, &first.id).unwrap();
        assert_eq!(summary["player"]["relationship"]["locked"], true);
        assert!(summary["completion"]["overall"]["stored"].as_f64().unwrap() > 40.0);
        copy_to_slot(data, &title, &first.id, "SARC0007").unwrap();
        let copied = list(&title).unwrap();
        let seven = copied.iter().find(|s| s.header.slot == "SARC0007").unwrap();
        assert_eq!(seven.header.title, after.header.title);
        read(data, &title, &seven.id).unwrap();
        let added = points::record(&title).unwrap();
        let all = points::list(&title).unwrap();
        assert!(added >= 2 && all.len() == added, "{added} {}", all.len());
        assert_eq!(points::record(&title).unwrap(), 0);
        let start = all.iter().find(|p| p.title == after.header.title).unwrap();
        let made = crate::save_import::profiles::create_with(&title, "From a point", |saves| points::fill(&title, &start.id, saves)).unwrap();
        let profile = serde_json::to_value(&made).unwrap();
        let profile = profile.as_array().unwrap().iter().find(|p| p["name"] == "From a point").unwrap().clone();
        assert_eq!(profile["slots"], 1);
        let game = PathBuf::from(std::env::var("MOONSHINE_GAME_DIR").unwrap());
        let line = points::timeline(data, &title, &game).unwrap();
        assert!(!line.needs_key && line.missions.len() > 90, "{} {:?}", line.missions.len(), line.story_error);
        assert!(line.points.iter().all(|p| p.chapter.is_some() || p.unreadable.is_some()));
        eprintln!("{:?}", line.points.iter().map(|p| (&p.title, p.chapter, &p.up_next, p.done.as_ref().map(Vec::len), &p.unreadable)).collect::<Vec<_>>());
        assert!(line.points.iter().any(|p| p.up_next.is_some()));
        assert!(!line.active.is_empty());
        // A copied install's data folder imports as points, none new here.
        let other = tempfile::tempdir().unwrap();
        fs::create_dir_all(other.path().join("data").join(TITLE)).unwrap();
        copy_tree(&src.join(TITLE).join("saves"), &other.path().join("data").join(TITLE).join("saves")).unwrap();
        points::import(&title, other.path()).unwrap();
        assert!(points::import(&title, temp.path().join("nothing-here").as_path()).is_err());
        eprintln!("{} -> v{}, copy in {}, {} points, up next {:?}", first.id, after.version, seven.id, all.len(),
            line.points.iter().filter_map(|p| p.up_next.clone()).collect::<Vec<_>>());
    }
}
