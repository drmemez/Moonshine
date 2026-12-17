//! Story points: a copy of each story save Moonshine has seen, so a new
//! profile can start from any of them. A point is the slot's current version
//! and nothing else; the save's own title and progress name it. Points come
//! from the active saves, the other profiles and the backups, and two saves
//! with the same title and progress are one point. Saves from elsewhere (a
//! folder or a zip of another install's or another player's saves) can be
//! added too.
//!
//! Where a point stands in the story (chapter, next mission, missions done)
//! is read once with the editor's engine and kept beside it. The story itself
//! cannot be set by hand: it is the game's flow state, hundreds of script
//! steps, so a point is always a save the game wrote.

use super::*;

const DIR: &str = "story-points-v1";
const RECORD: &str = "point.json";
const MISSIONS: &str = "missions.json";
const KEEP: usize = 300;
const IMPORT_DEPTH: usize = 8;
const MAX_ZIP_BYTES: u64 = 2 << 30;
const MAX_ZIP_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub id: String,
    pub title: String,
    pub percent: Option<f32>,
    pub saved_at: u64,
    pub slot: String,
    /// The slot's container under `saves`, as `<user>/<game>/<folder>`.
    container: String,
    pub created: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_next: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<Vec<String>>,
    /// Why the story position could not be read; it is not tried again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<String>,
    #[serde(default)]
    pub imported: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub points: Vec<Point>,
    /// Every story mission in play order, when the engine has listed them.
    pub missions: Vec<serde_json::Value>,
    /// Story positions are only read once the save key is there.
    pub needs_key: bool,
    /// Points that are the active profile's own saves right now.
    pub active: Vec<String>,
}

fn root(title: &Path) -> PathBuf {
    title.join(DIR)
}

fn point_id(header: &Header) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let key = format!("{}|{:.2}", header.title, header.percent.unwrap_or(-1.0));
    for b in key.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("pt-{hash:016x}")
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sources(title: &Path) -> Vec<PathBuf> {
    let mut out = vec![saves_dir(title)];
    for dir in [title.join("save-profiles-v1")] {
        if plain_dir(&dir) {
            out.extend(entries(&dir).map(|e| e.path().join("saves")).filter(|p| plain_dir(p)));
        }
    }
    if let Ok(backups) = backup::list(title) {
        out.extend(backups.into_iter().map(|b| b.path));
    }
    out
}

fn add_point(
    dir: &Path,
    container: String,
    slot_dir: &Path,
    header: &Header,
    imported: bool,
) -> Result<bool> {
    let id = point_id(header);
    let target = dir.join(&id);
    if target.try_exists()? {
        return Ok(false);
    }
    let current = Current::open(slot_dir)?;
    fs::create_dir_all(dir)?;
    let staging = tempfile::tempdir_in(dir)?;
    // Kept under the slot's own container name: a version is only complete
    // inside a folder of that name.
    let kept = save_layout::container_dir(&staging.path().join("slot"), &header.slot);
    fs::create_dir_all(&kept)?;
    copy_tree(&current.path, &kept.join("v1"))?;
    let point = Point {
        id,
        title: header.title.clone(),
        percent: header.percent,
        saved_at: header.saved_at,
        slot: header.slot.clone(),
        container,
        created: now_seconds(),
        chapter: None,
        up_next: None,
        done: None,
        unreadable: None,
        imported,
    };
    fs::write(staging.path().join(RECORD), serde_json::to_vec_pretty(&point)?)?;
    Ok(fs::rename(staging.keep(), &target).is_ok())
}

/// Adds a point for every story save not seen before. Returns how many were added.
pub(super) fn record(title: &Path) -> Result<usize> {
    let dir = root(title);
    let mut added = 0;
    for saves in sources(title) {
        for (user, game, slot_dir, _, header) in scan(&saves) {
            let folder = slot_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if add_point(&dir, format!("{user}/{game}/{folder}"), &slot_dir, &header, false)? {
                added += 1;
            }
        }
    }
    if added > 0 {
        prune(title)?;
    }
    Ok(added)
}

/// The story slots anywhere under `dir`: another install's data folder, a
/// saves folder, a copied slot or an unpacked save pack.
fn find_slots(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, Header)>) {
    if depth > IMPORT_DEPTH || !plain_dir(dir) {
        return;
    }
    if versioned_name(dir).is_some_and(|n| n.starts_with("SARC")) {
        if let Ok(current) = Current::open(dir)
            && let Ok(data) = current.blob(DATA_BLOB)
            && let Ok(header) = container::parse_header(&data)
        {
            out.push((dir.to_owned(), header));
        }
        return;
    }
    for entry in entries(dir) {
        find_slots(&entry.path(), depth + 1, out);
    }
}

/// Unpacks a zip into `into`, keeping only entries with a safe relative path.
fn unzip(file: &Path, into: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(fs::File::open(file).with_context(|| format!("Opening {}", file.display()))?)
        .context("That file is not a zip archive")?;
    ensure!(archive.len() <= MAX_ZIP_ENTRIES, "That zip is too large to be a save pack");
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(name) = entry.enclosed_name() else { continue };
        let target = into.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        // Counted as written: the sizes in a zip's headers can lie.
        let left = MAX_ZIP_BYTES - total;
        let mut out = fs::File::create(&target)?;
        let written = io::copy(&mut io::Read::take(&mut entry, left + 1), &mut out)?;
        ensure!(written <= left, "That zip is too large to be a save pack");
        total += written;
    }
    Ok(())
}

/// Adds every story save found in a folder or a zip. Returns how many points
/// were new; saves already on the timeline are skipped.
pub(super) fn import(title: &Path, from: &Path) -> Result<usize> {
    let scratch;
    let dir = if from.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        fs::create_dir_all(root(title))?;
        scratch = tempfile::tempdir_in(root(title))?;
        unzip(from, scratch.path())?;
        scratch.path().to_owned()
    } else {
        ensure!(plain_dir(from), "Choose a folder or a .zip file");
        from.to_owned()
    };
    let mut slots = Vec::new();
    find_slots(&dir, 0, &mut slots);
    ensure!(
        !slots.is_empty(),
        "No PC story saves were found there. Saves copied from a PS5 or an Xbox console need converting first."
    );
    let mut added = 0;
    for (slot_dir, header) in slots {
        let parent = slot_dir.parent();
        let game = parent.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        let user = parent.and_then(Path::parent).and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        let folder = slot_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // A loose slot keeps the layout every port uses.
        let (user, game) = match (user, game) {
            (Some(u), Some(g)) if g.eq_ignore_ascii_case(GAME_FOLDER) => (u, g),
            _ => (USER_FOLDER.to_owned(), GAME_FOLDER.to_owned()),
        };
        if add_point(&root(title), format!("{user}/{game}/{folder}"), &slot_dir, &header, true)? {
            added += 1;
        }
    }
    if added > 0 {
        prune(title)?;
    }
    Ok(added)
}

const USER_FOLDER: &str = "0009000000000001";
const GAME_FOLDER: &str = "00000000-0000-0000-0000-00007952987a";

/// Reads where in the story every point not read yet stands, in one engine
/// call, and keeps it beside the point. Without the save key nothing is read.
fn describe(data_dir: &Path, title: &Path, points: &mut [Point]) -> Result<(Vec<serde_json::Value>, bool)> {
    let cached: Vec<serde_json::Value> = fs::read(root(title).join(MISSIONS))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let todo: Vec<usize> = (0..points.len())
        .filter(|&i| points[i].chapter.is_none() && points[i].unreadable.is_none())
        .collect();
    if todo.is_empty() && !cached.is_empty() {
        return Ok((cached, false));
    }
    let Some(keys) = keys::load(data_dir)? else {
        return Ok((cached, true));
    };
    let engine = engine::Engine::locate(data_dir)?;
    let scratch = engine.scratch()?;
    let mut saves = serde_json::Map::new();
    for &i in &todo {
        let point = &mut points[i];
        let decoded = Current::open(&kept_slot(title, point))
            .and_then(|c| c.blob(DATA_BLOB))
            .and_then(|raw| container::decode(&raw, &keys));
        match decoded {
            Ok((jsav, _)) => {
                let file = scratch.path().join(format!("{}.jsav", point.id));
                fs::write(&file, jsav)?;
                saves.insert(point.id.clone(), file.to_string_lossy().into_owned().into());
            }
            Err(error) => {
                point.unreadable = Some(format!("{error:#}"));
                save_point(title, point)?;
            }
        }
    }
    let reply = engine.call(serde_json::json!({"op": "story", "saves": saves}))?;
    for &i in &todo {
        let point = &mut points[i];
        let Some(found) = reply["saves"].get(&point.id) else { continue };
        if let Some(error) = found["error"].as_str() {
            point.unreadable = Some(error.to_owned());
        } else {
            point.chapter = Some(found["chapter"].as_u64().unwrap_or(0) as u32);
            point.up_next = found["upNext"].as_str().map(str::to_owned);
            point.done = Some(
                found["done"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default(),
            );
        }
        save_point(title, point)?;
    }
    let missions = reply["missions"].as_array().cloned().unwrap_or_default();
    if !missions.is_empty() {
        fs::write(root(title).join(MISSIONS), serde_json::to_vec(&missions)?)?;
    }
    Ok((if missions.is_empty() { cached } else { missions }, false))
}

fn kept_slot(title: &Path, point: &Point) -> PathBuf {
    save_layout::container_dir(&root(title).join(&point.id).join("slot"), &point.slot)
}

fn save_point(title: &Path, point: &Point) -> Result<()> {
    let file = root(title).join(&point.id).join(RECORD);
    let temp = file.with_extension("json.new");
    fs::write(&temp, serde_json::to_vec_pretty(point)?)?;
    fs::rename(temp, file)?;
    Ok(())
}

/// Records new points, reads where each stands, and marks the active saves.
pub(super) fn timeline(data_dir: &Path, title: &Path) -> Result<Timeline> {
    record(title)?;
    let mut points = list(title)?;
    // The engine is optional for the timeline: points still start profiles.
    let (missions, needs_key) = describe(data_dir, title, &mut points).unwrap_or_default();
    let active: Vec<String> = scan(&saves_dir(title)).iter().map(|(.., header)| point_id(header)).collect();
    Ok(Timeline { points, missions, needs_key, active })
}

pub(super) fn list(title: &Path) -> Result<Vec<Point>> {
    let dir = root(title);
    let mut out = Vec::new();
    if !plain_dir(&dir) {
        return Ok(out);
    }
    for entry in entries(&dir) {
        let path = entry.path().join(RECORD);
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(point) = serde_json::from_slice::<Point>(&bytes) else { continue };
        if point.id == entry.file_name().to_string_lossy() && plain_dir(&kept_slot(title, &point)) {
            out.push(point);
        }
    }
    out.sort_by(|a, b| {
        a.percent
            .unwrap_or(0.0)
            .total_cmp(&b.percent.unwrap_or(0.0))
            .then(a.saved_at.cmp(&b.saved_at))
    });
    Ok(out)
}

/// Keeps the newest points when there are too many; a point is a few hundred KB.
fn prune(title: &Path) -> Result<()> {
    let mut all = list(title)?;
    if all.len() <= KEEP {
        return Ok(());
    }
    all.sort_by_key(|p| std::cmp::Reverse(p.created));
    for old in &all[KEEP..] {
        let _ = fs::remove_dir_all(root(title).join(&old.id));
    }
    Ok(())
}

pub(super) fn remove(title: &Path, id: &str) -> Result<()> {
    let point = list(title)?.into_iter().find(|p| p.id == id).context("That story point no longer exists")?;
    fs::remove_dir_all(root(title).join(&point.id))?;
    Ok(())
}

/// Fills a new profile's saves tree: the point's slot, plus the active saves'
/// other containers (player profile and settings) so controls carry over.
pub(super) fn fill(title: &Path, id: &str, saves: &Path) -> Result<()> {
    let point = list(title)?.into_iter().find(|p| p.id == id).context("That story point no longer exists")?;
    let parts: Vec<&str> = point.container.split('/').collect();
    ensure!(
        parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && *p != ".." && *p != "." && !p.contains(['\\', ':'])),
        "That story point is damaged"
    );
    // This install's own user folder wins, so a save from elsewhere loads here.
    let user = scan(&saves_dir(title)).into_iter().next().map(|(user, ..)| user).unwrap_or_else(|| parts[0].to_owned());
    let game = saves.join(&user).join(parts[1]);
    let active_game = saves_dir(title).join(&user).join(parts[1]);
    fs::create_dir_all(&game)?;
    if plain_dir(&active_game) {
        for entry in entries(&active_game) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("SARC") || !plain_dir(&entry.path()) {
                continue;
            }
            if let Ok(Some((current, _))) = current_version(&entry.path()) {
                fs::create_dir(game.join(&name))?;
                copy_tree(&current, &game.join(&name).join("v1"))?;
            }
        }
    }
    copy_tree(&kept_slot(title, &point), &save_layout::container_dir(&game, &point.slot))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_zip_without_story_saves_is_refused_and_cannot_write_outside() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path().join("7952987A");
        fs::create_dir_all(&title).unwrap();
        let file = temp.path().join("pack.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&file).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("../escaped.txt", options).unwrap();
        zip.write_all(b"x").unwrap();
        zip.start_file("saves/readme.txt", options).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        let error = import(&title, &file).unwrap_err().to_string();
        assert!(error.contains("No PC story saves"), "{error}");
        assert!(!temp.path().join("escaped.txt").exists() && !title.join("escaped.txt").exists());
        assert!(list(&title).unwrap().is_empty());
    }
}
