//! Backups live beside the active tree on the same filesystem:
//! <data>/7952987A/saves-backup-v1-<Unix nanoseconds>/{backup.json,saves/}.
//! Old saves-backup-<Unix nanoseconds> directories contain the tree directly.
//! Only successfully published v1 manual backups participate in automatic
//! retention: one taken before an import, a restore or an update can be the
//! only copy of the saves it replaced, so it stays until the player removes it.

use super::*;
use std::time::Duration;

const PREFIX: &str = "saves-backup-v1-";
const LEGACY: &str = "saves-backup-";
const RECORD: &str = "backup.json";
const KEEP: usize = 10;
/// Backups taken at each Play that are kept, newest first.
const KEEP_PLAYS: usize = 5;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    id: String,
    reason: String,
    slots: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub(super) id: String,
    pub(super) path: PathBuf,
    pub(super) created: u64,
    pub(super) slots: usize,
    pub(super) reason: String,
}

fn timestamp(id: &str) -> Option<u64> {
    let stamp = id
        .strip_prefix(PREFIX)
        .or_else(|| id.strip_prefix(LEGACY))?;
    let nanos = stamp.parse::<u64>().ok()?;
    (nanos.to_string() == stamp).then_some(nanos)
}

pub(super) fn lookup(title: &Path, id: &str) -> Result<Backup> {
    // Validate before joining. In particular, never accept a path from the UI.
    let nanos = timestamp(id).context("Invalid save backup ID")?;
    let root = title.join(id);
    ensure!(
        regular_directory(&root)?,
        "Backup no longer exists at {}",
        root.display()
    );
    let (path, slots, reason) = if id.starts_with(PREFIX) {
        let path = root.join("saves");
        let file = root.join(RECORD);
        ensure!(
            regular_directory(&path)? && data_file(&file),
            "Incomplete backup at {}",
            root.display()
        );
        let record: Record = serde_json::from_slice(
            &fs::read(&file).with_context(|| format!("Reading {}", file.display()))?,
        )
        .with_context(|| format!("Invalid backup record at {}", file.display()))?;
        ensure!(record.id == id, "Backup ID mismatch at {}", root.display());
        (path, record.slots, record.reason)
    } else {
        let slots = story_slots(&root).0;
        (root, slots, "Before import".into())
    };
    Ok(Backup {
        id: id.into(),
        path,
        created: nanos / 1_000_000_000,
        slots,
        reason,
    })
}

/// Removes one backup for good. The id is checked the same way as for a restore.
pub(super) fn delete(title: &Path, id: &str) -> Result<()> {
    lookup(title, id)?;
    let root = title.join(id);
    let doomed = title.join(format!("{id}.deleting"));
    fs::rename(&root, &doomed).with_context(|| format!("Removing backup {}", root.display()))?;
    fs::remove_dir_all(&doomed).with_context(|| format!("Removing backup {}", root.display()))?;
    Ok(())
}

pub(super) fn list(title: &Path) -> Result<Vec<Backup>> {
    if !title.try_exists()? {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    for entry in fs::read_dir(title).with_context(|| format!("Reading {}", title.display()))? {
        let entry = entry?;
        let id = entry.file_name();
        // Leave foreign, incomplete or damaged backups alone. One unreadable
        // record must not prevent recovery from another backup.
        if let Some(id) = id.to_str()
            && timestamp(id).is_some()
            && let Ok(backup) = lookup(title, id)
        {
            backups.push(backup);
        }
    }
    backups.sort_by_cached_key(|b| std::cmp::Reverse(timestamp(&b.id)));
    Ok(backups)
}

fn prune(title: &Path, now: Duration, protected: &str) -> Result<()> {
    // Best effort, only after success. Never age out an old-format backup,
    // the newest backup, one younger than a day (including clock rollback),
    // or one taken before the saves were replaced.
    let manual = Reason::Manual.description();
    let play = Reason::Play.description();
    let story = Reason::StoryMove.description();
    for backup in list(title)?
        .into_iter()
        .filter(|b| b.id.starts_with(PREFIX) && b.reason == play)
        .skip(KEEP_PLAYS)
    {
        let root = title.join(&backup.id);
        if backup.id != protected && fs::read_dir(&root)?.count() == 2 {
            fs::remove_dir_all(&root)?;
        }
    }
    for backup in list(title)?
        .into_iter()
        .filter(|b| b.id.starts_with(PREFIX))
        .skip(KEEP)
        .filter(|b| b.reason == manual || b.reason == story || b.reason.starts_with(EDIT_PREFIX))
    {
        let stamp = Duration::from_nanos(timestamp(&backup.id).unwrap());
        if backup.id == protected || now.saturating_sub(stamp) < DAY {
            continue;
        }
        let root = title.join(&backup.id);
        if fs::read_dir(&root)?.count() == 2 {
            fs::remove_dir_all(&root)?;
        }
    }
    Ok(())
}

fn prepare(title: &Path, reason: Reason, slots: usize, copy: Option<&Path>) -> Result<Backup> {
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?;
    let id = format!("{PREFIX}{}", stamp.as_nanos());
    let root = title.join(&id);
    ensure!(!root.try_exists()?, reason.collision());
    let reason = reason.description();
    let record = Record {
        id: id.clone(),
        reason: reason.clone(),
        slots,
    };
    let staging = tempfile::tempdir_in(title)?;
    if let Some(current) = copy {
        copy_tree(current, &staging.path().join("saves"))
            .with_context(|| format!("Backing up {}", current.display()))?;
    }
    fs::write(staging.path().join(RECORD), serde_json::to_vec(&record)?)
        .with_context(|| format!("Writing backup record for {}", root.display()))?;
    fs::rename(staging.path(), &root)
        .with_context(|| format!("Creating backup at {}", root.display()))?;
    Ok(Backup {
        id,
        path: root.join("saves"),
        created: stamp.as_secs(),
        slots,
        reason,
    })
}

fn finish(title: &Path, backup: &Backup) {
    if let Ok(now) = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)
        && let Err(error) = prune(title, now, &backup.id)
    {
        // A completed import must not look like a failed one and prompt a retry.
        eprintln!("Could not remove old save backups: {error:#}");
    }
}

/// Every file under DIR, by path and contents, so two trees with the same saves compare equal.
fn tree_digest(dir: &Path) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    fn walk(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
        for entry in fs::read_dir(dir).with_context(|| format!("Reading {}", dir.display()))? {
            let path = entry?.path();
            if fs::symlink_metadata(&path)?.is_dir() {
                walk(root, &path, files)?;
            } else {
                files.push(path.strip_prefix(root)?.to_path_buf());
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    files.sort();
    let mut hash = Sha256::new();
    for rel in files {
        let bytes = fs::read(dir.join(&rel))?;
        hash.update(rel.to_string_lossy().replace('\\', "/").as_bytes());
        hash.update([0]);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    Ok(hash.finalize().into())
}

/// The newest backup when it already holds exactly these saves: a second copy would add nothing.
fn same_as_newest(title: &Path, current: &Path) -> Option<Backup> {
    let newest = list(title).ok()?.into_iter().find(|b| b.id.starts_with(PREFIX))?;
    if !regular_directory(&newest.path).ok()? {
        return None;
    }
    (tree_digest(&newest.path).ok()? == tree_digest(current).ok()?).then_some(newest)
}

pub(super) fn snapshot(title: &Path, reason: Reason) -> Result<Backup> {
    let current = title.join("saves");
    ensure!(
        regular_directory(&current)?,
        "No saves to back up at {}",
        current.display()
    );
    if let Some(mut same) = same_as_newest(title, &current) {
        // Play backups age out after a few launches; one standing in for a longer-kept kind takes that kind.
        let wanted = reason.description();
        if same.reason == Reason::Play.description() && wanted != same.reason {
            let record = Record { id: same.id.clone(), reason: wanted.clone(), slots: same.slots };
            fs::write(title.join(&same.id).join(RECORD), serde_json::to_vec(&record)?)?;
            same.reason = wanted;
        }
        return Ok(same);
    }
    let backup = prepare(title, reason, story_slots(&current).0, Some(&current))?;
    finish(title, &backup);
    Ok(backup)
}

/// A copy of the active profile's saves as the game starts, so a bad
/// session or a broken save can be undone from Backups.
pub(crate) fn before_play(config: &crate::config::Config) -> Result<()> {
    let dir = &config.paths.data_dir;
    if dir.as_os_str().is_empty() {
        return Ok(());
    }
    let title = crate::config::absolute(dir)?.join(TITLE);
    if regular_directory(&title.join("saves"))? {
        snapshot(&title, Reason::Play)?;
    }
    Ok(())
}

pub(crate) fn before_update(base: &Path, version: &str) -> Result<()> {
    use crate::config::Config;
    let config = Config::read_saved(base)?.unwrap_or_else(|| Config::initial(base));
    let dir = config.paths.data_dir;
    if dir.as_os_str().is_empty() {
        return Ok(());
    }
    let title = crate::config::absolute(&dir)?.join(TITLE);
    if regular_directory(&title.join("saves"))? {
        crate::config::data_dir(&dir)?;
        snapshot(&title, Reason::Update(version.into()))?;
    }
    Ok(())
}

// Only remove the record if we know no displaced saves remain. Never entrust
// a live backup to a TempDir destructor: rollback itself can fail.
fn discard_empty(title: &Path, backup: &Backup) {
    let root = title.join(&backup.id);
    if matches!(fs::symlink_metadata(&backup.path), Err(e) if e.kind() == io::ErrorKind::NotFound) {
        let _ = fs::remove_file(root.join(RECORD));
        let _ = fs::remove_dir(root);
    }
}

pub(super) fn install(staged: &Path, title: &Path, reason: Reason) -> Result<Option<Backup>> {
    let action = if matches!(reason, Reason::Restore) {
        "Installing the restored saves"
    } else {
        "Installing the imported saves"
    };
    let active = title.join("saves");
    let backup = if regular_directory(&active)? {
        let backup = prepare(title, reason, story_slots(&active).0, None)?;
        if let Err(error) = fs::rename(&active, &backup.path) {
            discard_empty(title, &backup);
            return Err(error).with_context(|| format!("Backing up {}", active.display()));
        }
        Some(backup)
    } else {
        None
    };
    let result = install_or_restore(
        staged,
        &active,
        backup.as_ref().map(|b| b.path.as_path()),
        action,
    );
    if let Some(b) = &backup {
        if result.is_ok() {
            finish(title, b);
        } else {
            discard_empty(title, b);
        }
    }
    result?;
    Ok(backup)
}

/// Moves a saves tree into a new backup instead of copying it.
pub(super) fn keep(title: &Path, saves: &Path, reason: Reason) -> Result<Backup> {
    let backup = prepare(title, reason, story_slots(saves).0, None)?;
    if let Err(error) = fs::rename(saves, &backup.path) {
        discard_empty(title, &backup);
        return Err(error).with_context(|| format!("Backing up {}", saves.display()));
    }
    Ok(backup)
}

pub(super) fn restore(title: &Path, id: &str) -> Result<Option<String>> {
    let backup = lookup(title, id)?;
    let staging = tempfile::tempdir_in(title)?;
    let staged = staging.path().join("saves");
    copy_tree(&backup.path, &staged)
        .with_context(|| format!("Copying backup from {}", backup.path.display()))?;
    validate_staged_saves(&staged)?;
    let slots = story_slots(&staged).0;
    ensure!(
        slots == backup.slots && (slots > 0 || id.starts_with(PREFIX)),
        "Backup at {} is incomplete. Expected {} slots, found {}.",
        backup.path.display(),
        backup.slots,
        slots
    );
    Ok(install(&staged, title, Reason::Restore)
        .with_context(|| format!("Restoring backup from {}", backup.path.display()))?
        .map(|b| b.id))
}

#[test]
fn retention_only_removes_managed_backups_outside_both_protections() {
    let temp = tempfile::tempdir().unwrap();
    let title = temp.path();
    let made = |stamp: Duration, reason: &str| {
        let id = format!("{PREFIX}{}", stamp.as_nanos());
        let root = title.join(&id);
        fs::create_dir_all(root.join("saves")).unwrap();
        let record = Record {
            id,
            slots: 0,
            reason: reason.into(),
        };
        fs::write(root.join(RECORD), serde_json::to_vec(&record).unwrap()).unwrap();
        root
    };
    let make = |stamp: Duration| made(stamp, "Manual backup");
    let now = DAY * 30;
    let old = make(DAY);
    let before_import = made(DAY + Duration::from_secs(1), "Before import from another install");
    let before_restore = made(DAY + Duration::from_secs(2), "Before restore");
    let legacy = title.join("saves-backup-1234");
    fs::create_dir(&legacy).unwrap();
    let foreign = make(DAY * 2);
    fs::write(foreign.join("notes"), b"personal").unwrap();
    let damaged = make(DAY * 3);
    fs::write(damaged.join(RECORD), b"torn").unwrap();
    let recent = make(now - DAY + Duration::from_secs(1));
    for i in 0..KEEP {
        make(now + Duration::from_secs(i as u64));
    }
    prune(title, now, "").unwrap();
    assert!(!old.exists());
    assert!(legacy.exists() && foreign.exists() && damaged.exists() && recent.exists());
    assert!(before_import.exists() && before_restore.exists());
    assert_eq!(list(title).unwrap().len(), KEEP + 5);
    prune(title, now + DAY * 2, "").unwrap();
    assert!(!recent.exists());
    assert!(before_import.exists() && before_restore.exists());
    assert_eq!(list(title).unwrap().len(), KEEP + 4);
}

#[test]
fn a_backup_of_unchanged_saves_is_not_made_twice() {
    let temp = tempfile::tempdir().unwrap();
    let title = temp.path();
    fs::create_dir_all(title.join("saves/sub")).unwrap();
    fs::write(title.join("saves/sub/a.bin"), b"one").unwrap();
    let first = snapshot(title, Reason::Play).unwrap();
    let again = snapshot(title, Reason::Manual).unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(again.reason, Reason::Manual.description());
    assert_eq!(list(title).unwrap()[0].reason, Reason::Manual.description());
    fs::write(title.join("saves/sub/a.bin"), b"two").unwrap();
    let changed = snapshot(title, Reason::Play).unwrap();
    assert_ne!(changed.id, first.id);
    assert_eq!(list(title).unwrap().len(), 2);
}

#[test]
fn only_the_newest_play_backups_are_kept() {
    let temp = tempfile::tempdir().unwrap();
    let title = temp.path();
    let play = Reason::Play.description();
    let made: Vec<_> = (0..KEEP_PLAYS + 3)
        .map(|i| {
            let id = format!("{PREFIX}{}", (DAY + Duration::from_secs(i as u64)).as_nanos());
            let root = title.join(&id);
            fs::create_dir_all(root.join("saves")).unwrap();
            let record = Record { id, slots: 0, reason: play.clone() };
            fs::write(root.join(RECORD), serde_json::to_vec(&record).unwrap()).unwrap();
            root
        })
        .collect();
    let protected = made[0].file_name().unwrap().to_str().unwrap().to_owned();
    prune(title, DAY * 2, &protected).unwrap();
    assert!(made[0].exists());
    assert!(made[KEEP_PLAYS + 2].exists() && made[3].exists());
    assert!(!made[1].exists() && !made[2].exists());
    assert_eq!(list(title).unwrap().iter().filter(|b| b.reason == play).count(), KEEP_PLAYS + 1);
}
