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
    /// Which reading of the story the fields above come from; older ones
    /// are read again.
    #[serde(default)]
    read_with: u32,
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
    /// Why the game's story could not be read, when it could not.
    pub story_error: Option<String>,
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
        read_with: 0,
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

/// Unpacks a .rar or .7z with the tar that ships with Windows, which refuses
/// entries that would land outside `into`. The listing must read in full and
/// stay under the zip limits, and the unpack is stopped as soon as what it has
/// written goes over them, since an archive's listed sizes can lie.
#[cfg(windows)]
fn unpack_archive(file: &Path, into: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let tar = std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("System32")
        .join("tar.exe");
    let list = Command::new(&tar)
        .arg("-tvf")
        .arg(file)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("Windows' tar could not be started")?;
    ensure!(list.status.success(), "That file is not an archive Moonshine can open");
    let text = String::from_utf8_lossy(&list.stdout);
    let mut total = 0u64;
    let mut count = 0usize;
    for line in text.lines() {
        let size = line.split_whitespace().nth(4).and_then(|s| s.parse::<u64>().ok());
        let size = size.ok_or_else(|| anyhow::anyhow!("That archive's contents could not be read"))?;
        total = total.saturating_add(size);
        count += 1;
    }
    ensure!(count <= MAX_ZIP_ENTRIES && total <= MAX_ZIP_BYTES, "That archive is too large to be a save pack");
    let mut child = Command::new(&tar)
        .arg("-xf")
        .arg(file)
        .arg("-C")
        .arg(into)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("Windows' tar could not be started")?;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "That archive could not be unpacked");
            break;
        }
        if written(into, 0) > MAX_ZIP_BYTES {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("That archive is too large to be a save pack");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    ensure!(written(into, 0) <= MAX_ZIP_BYTES, "That archive is too large to be a save pack");
    Ok(())
}

#[cfg(windows)]
fn written(dir: &Path, depth: usize) -> u64 {
    if depth > 64 {
        return u64::MAX;
    }
    fs::read_dir(dir).into_iter().flatten().flatten().fold(0u64, |sum, e| {
        let size = match e.file_type() {
            Ok(t) if t.is_dir() => written(&e.path(), depth + 1),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        };
        sum.saturating_add(size)
    })
}

#[cfg(not(windows))]
fn unpack_archive(_file: &Path, _into: &Path) -> Result<()> {
    anyhow::bail!("Unpack the archive first, then add its folder")
}

/// Adds every story save found in a folder or a zip. Returns how many points
/// were new; saves already on the timeline are skipped.
pub(super) fn import(title: &Path, from: &Path) -> Result<usize> {
    let scratch;
    let ext = from.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    let dir = if let Some(ext @ ("zip" | "rar" | "7z")) = ext.as_deref() {
        fs::create_dir_all(root(title))?;
        scratch = tempfile::tempdir_in(root(title))?;
        if ext == "zip" { unzip(from, scratch.path())? } else { unpack_archive(from, scratch.path())? }
        scratch.path().to_owned()
    } else {
        ensure!(plain_dir(from), "Choose a folder, or a .zip, .rar or .7z file");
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

/// How many story missions a kept save needs done to count as the end of the
/// story: the finished-story saves seen have 91.
const FULL_WORLD_DONE: usize = 85;

/// The kept save furthest into the story, as its container: what a save that
/// starts in the 100% world is made from.
pub(super) fn furthest(title: &Path, keys: &keys::Keys, story: &crate::story::Story) -> Result<Vec<u8>> {
    let mut best: Option<(usize, Vec<u8>)> = None;
    for point in list(title)? {
        let Ok(current) = Current::open(&kept_slot(title, &point)) else { continue };
        let Ok(raw) = current.blob(DATA_BLOB) else { continue };
        let Ok((jsav, _)) = container::decode(&raw, keys) else { continue };
        let Ok(at) = story.position(&jsav) else { continue };
        if best.as_ref().is_none_or(|(done, _)| at.done.len() > *done) {
            best = Some((at.done.len(), raw));
        }
    }
    match best {
        Some((done, raw)) if done >= FULL_WORLD_DONE => Ok(raw),
        _ => anyhow::bail!("Add a finished-story save to your story points first (Add a save pack)."),
    }
}

pub(super) const USER_FOLDER: &str = "0009000000000001";
pub(super) const GAME_FOLDER: &str = "00000000-0000-0000-0000-00007952987a";

const READ_WITH: u32 = 2;

/// Reads where in the story every point not read yet stands and keeps it
/// beside the point. Without the save key nothing is read.
fn describe(data_dir: &Path, title: &Path, story: &crate::story::Story, points: &mut [Point]) -> Result<bool> {
    let todo: Vec<usize> = (0..points.len()).filter(|&i| points[i].read_with != READ_WITH).collect();
    if todo.is_empty() {
        return Ok(false);
    }
    let Some(keys) = keys::load(data_dir)? else {
        return Ok(true);
    };
    let main: std::collections::HashSet<&str> =
        story.missions().iter().filter(|m| !m.optional).map(|m| m.id.as_str()).collect();
    for &i in &todo {
        let point = &mut points[i];
        let read = Current::open(&kept_slot(title, point))
            .and_then(|c| c.blob(DATA_BLOB))
            .and_then(|raw| container::decode(&raw, &keys))
            .and_then(|(jsav, _)| story.position(&jsav));
        point.read_with = READ_WITH;
        match read {
            Ok(at) => {
                point.chapter = Some(at.chapter);
                point.up_next = at.up_next.iter().find(|m| main.contains(m.as_str())).or(at.up_next.first()).cloned();
                point.done = Some(at.done);
                point.unreadable = None;
            }
            Err(error) => {
                point.chapter = None;
                point.up_next = None;
                point.done = None;
                point.unreadable = Some(format!("{error:#}"));
            }
        }
        save_point(title, point)?;
    }
    Ok(false)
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
pub(super) fn timeline(data_dir: &Path, title: &Path, game: &Path) -> Result<Timeline> {
    record(title)?;
    let mut points = list(title)?;
    // Without the story, points still start profiles; they just have no chapter.
    let (missions, needs_key, story_error) = match crate::story::load(game) {
        Ok(story) => {
            let needs_key = describe(data_dir, title, &story, &mut points)?;
            let missions = story.missions().iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
            (missions, needs_key, None)
        }
        Err(error) => (Vec::new(), false, Some(format!("{error:#}"))),
    };
    let active: Vec<String> = scan(&saves_dir(title)).iter().map(|(.., header)| point_id(header)).collect();
    Ok(Timeline { points, missions, needs_key, story_error, active })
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
    copy_account(title, &user, parts[1], &game)?;
    copy_tree(&kept_slot(title, &point), &save_layout::container_dir(&game, &point.slot))?;
    Ok(())
}

/// Creates `game` with the active profile's own containers (settings, player)
/// in it, so a new profile keeps them.
pub(super) fn copy_account(title: &Path, user: &str, game_folder: &str, game: &Path) -> Result<()> {
    let active_game = saves_dir(title).join(user).join(game_folder);
    fs::create_dir_all(game)?;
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
    #[cfg(windows)]
    #[test]
    fn a_7z_is_unpacked_and_checked_like_a_zip() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path().join("7952987A");
        fs::create_dir_all(title.join("x")).unwrap();
        let src = temp.path().join("src");
        fs::create_dir_all(src.join("saves")).unwrap();
        fs::write(src.join("saves").join("readme.txt"), b"x").unwrap();
        let file = temp.path().join("pack.7z");
        let ok = std::process::Command::new("tar").arg("-a").arg("-cf").arg(&file).arg("-C").arg(&src).arg("saves").status().unwrap();
        assert!(ok.success());
        let error = import(&title, &file).unwrap_err().to_string();
        assert!(error.contains("No PC story saves"), "{error}");
        assert!(import(&title, &temp.path().join("pack.rar")).is_err());
    }

    /// MOONSHINE_PACK=<a .rar/.7z/.zip save pack> cargo test -- --ignored imports_a_real_pack
    #[test]
    #[ignore]
    fn imports_a_real_pack() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path().join("7952987A");
        fs::create_dir_all(&title).unwrap();
        let added = import(&title, Path::new(&std::env::var("MOONSHINE_PACK").unwrap())).unwrap();
        let points = list(&title).unwrap();
        eprintln!("{added} added: {:?}", points.iter().map(|p| &p.title).collect::<Vec<_>>());
        assert!(added > 0 && points.len() == added);
    }
}
