//! Story points: a copy of each story save Moonshine has seen, so a new
//! profile can start from any of them. A point is the slot's current version
//! and nothing else; the save's own title and progress name it. Points come
//! from the active saves, the other profiles and the backups, and two saves
//! with the same title and progress are one point.

use super::*;

const DIR: &str = "story-points-v1";
const RECORD: &str = "point.json";
const KEEP: usize = 300;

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

/// Adds a point for every story save not seen before. Returns how many were added.
pub(super) fn record(title: &Path) -> Result<usize> {
    let dir = root(title);
    let mut added = 0;
    for saves in sources(title) {
        for (user, game, slot_dir, current, header) in scan(&saves) {
            let id = point_id(&header);
            let target = dir.join(&id);
            if target.try_exists()? {
                continue;
            }
            fs::create_dir_all(&dir)?;
            let staging = tempfile::tempdir_in(&dir)?;
            let folder = slot_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            fs::create_dir(staging.path().join("slot"))?;
            copy_tree(&current.path, &staging.path().join("slot").join("v1"))?;
            let point = Point {
                id: id.clone(),
                title: header.title.clone(),
                percent: header.percent,
                saved_at: header.saved_at,
                slot: header.slot.clone(),
                container: format!("{user}/{game}/{folder}"),
                created: now_seconds(),
            };
            fs::write(staging.path().join(RECORD), serde_json::to_vec_pretty(&point)?)?;
            if fs::rename(staging.keep(), &target).is_ok() {
                added += 1;
            }
        }
    }
    if added > 0 {
        prune(title)?;
    }
    Ok(added)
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
        if point.id == entry.file_name().to_string_lossy() && plain_dir(&entry.path().join("slot")) {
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
    all.sort_by(|a, b| b.created.cmp(&a.created));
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
    let game = saves.join(parts[0]).join(parts[1]);
    let active_game = saves_dir(title).join(parts[0]).join(parts[1]);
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
    copy_tree(&root(title).join(&point.id).join("slot"), &game.join(parts[2]))?;
    Ok(())
}
