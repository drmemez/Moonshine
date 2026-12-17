//! Named save profiles: separate playthroughs that take turns being the
//! game's `saves` folder. The active one lives at <data>/7952987A/saves as
//! always; the others wait in <data>/7952987A/save-profiles-v1/<id>/saves.
//!
//! A switch is three renames on one volume, journaled in profiles.json
//! before the first one, so a switch cut short by a crash or power loss is
//! finished (or found not to have started) the next time profiles are read.

use super::*;

const DIR: &str = "save-profiles-v1";
const STATE: &str = "profiles.json";
const INCOMING: &str = "saves-incoming";
const MAIN: &str = "main";
const NAME_MAX: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Entry {
    id: String,
    name: String,
    created: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Switch {
    from: String,
    to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct State {
    active: String,
    profiles: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    switching: Option<Switch>,
}

impl State {
    fn initial() -> Self {
        Self {
            active: MAIN.into(),
            profiles: vec![Entry {
                id: MAIN.into(),
                name: "Main".into(),
                created: now().as_secs(),
            }],
            switching: None,
        }
    }

    fn find(&self, id: &str) -> Result<&Entry> {
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .context("That save profile no longer exists")
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    id: String,
    name: String,
    created: u64,
    active: bool,
    slots: usize,
    newest: Option<u64>,
    label: Option<String>,
}

fn now() -> std::time::Duration {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
}

fn root(title: &Path) -> PathBuf {
    title.join(DIR)
}

fn stored(title: &Path, id: &str) -> PathBuf {
    root(title).join(id).join("saves")
}

fn read(title: &Path) -> Result<State> {
    let file = root(title).join(STATE);
    if !data_file(&file) {
        return Ok(State::initial());
    }
    let state: State = serde_json::from_slice(
        &fs::read(&file).with_context(|| format!("Reading {}", file.display()))?,
    )
    .with_context(|| format!("Invalid save profiles at {}", file.display()))?;
    ensure!(
        state.profiles.iter().any(|p| p.id == state.active),
        "Save profiles at {} name no active profile",
        file.display()
    );
    Ok(state)
}

fn write(title: &Path, state: &State) -> Result<()> {
    let dir = root(title);
    fs::create_dir_all(&dir).with_context(|| format!("Creating {}", dir.display()))?;
    let staging = tempfile::NamedTempFile::new_in(&dir)?;
    fs::write(staging.path(), serde_json::to_vec_pretty(state)?)?;
    staging
        .persist(dir.join(STATE))
        .map_err(|e| e.error)
        .with_context(|| format!("Saving {}", dir.join(STATE).display()))?;
    Ok(())
}

fn valid_id(id: &str) -> bool {
    id == MAIN
        || id
            .strip_prefix("p-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn clean_name(state: &State, name: &str, except: Option<&str>) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "Give the profile a name.");
    ensure!(
        name.chars().count() <= NAME_MAX,
        "Keep the name to {NAME_MAX} characters."
    );
    ensure!(
        !name.chars().any(char::is_control),
        "The name cannot contain control characters."
    );
    ensure!(
        !state
            .profiles
            .iter()
            .any(|p| Some(p.id.as_str()) != except && p.name.to_lowercase() == name.to_lowercase()),
        "A profile named {name} already exists."
    );
    Ok(name.to_owned())
}

/// Finishes a switch that was cut short, from what is on disk.
fn recover(title: &Path, mut state: State) -> Result<State> {
    let Some(Switch { from, to }) = state.switching.clone() else {
        return Ok(state);
    };
    let active = title.join("saves");
    let incoming = title.join(INCOMING);
    if regular_directory(&incoming)? {
        // The target is out of its slot; the old saves may still be active.
        if regular_directory(&active)? {
            fs::rename(&active, stored(title, &from))
                .with_context(|| format!("Putting away {}", active.display()))?;
        }
        fs::rename(&incoming, &active)
            .with_context(|| format!("Activating {}", incoming.display()))?;
        state.active = to;
    } else if regular_directory(&stored(title, &to))? {
        // Nothing moved yet.
        state.active = from;
    } else {
        state.active = to;
    }
    state.switching = None;
    write(title, &state)?;
    Ok(state)
}

fn load(title: &Path) -> Result<State> {
    recover(title, read(title)?)
}

fn describe(title: &Path, state: &State) -> Vec<Profile> {
    state
        .profiles
        .iter()
        .map(|p| {
            let active = p.id == state.active;
            let saves = if active {
                title.join("saves")
            } else {
                stored(title, &p.id)
            };
            let found = inventory(&saves);
            Profile {
                id: p.id.clone(),
                name: p.name.clone(),
                created: p.created,
                active,
                slots: found.slots.len(),
                newest: found.newest,
                label: found.label,
            }
        })
        .collect()
}

pub(super) fn list(title: &Path) -> Result<Vec<Profile>> {
    Ok(describe(title, &load(title)?))
}

/// A new profile, not yet active: empty, or a copy of the active saves.
pub(super) fn create(title: &Path, name: &str, copy_current: bool) -> Result<Vec<Profile>> {
    create_with(title, name, |saves| {
        let current = title.join("saves");
        if copy_current && regular_directory(&current)? {
            copy_tree(&current, saves).with_context(|| format!("Copying {}", current.display()))?;
        } else {
            fs::create_dir(saves)?;
        }
        Ok(())
    })
}

/// A new, inactive profile whose saves folder `fill` creates.
pub(crate) fn create_with(title: &Path, name: &str, fill: impl FnOnce(&Path) -> Result<()>) -> Result<Vec<Profile>> {
    let mut state = load(title)?;
    let name = clean_name(&state, name, None)?;
    let id = format!("p-{}", now().as_nanos());
    ensure!(
        !root(title).join(&id).try_exists()?,
        "Please try again."
    );
    fs::create_dir_all(root(title))?;
    let staging = tempfile::tempdir_in(root(title))?;
    let saves = staging.path().join("saves");
    fill(&saves)?;
    fs::rename(staging.keep(), root(title).join(&id))
        .with_context(|| format!("Creating the profile {name}"))?;
    state.profiles.push(Entry {
        id,
        name,
        created: now().as_secs(),
    });
    write(title, &state)?;
    Ok(describe(title, &state))
}

pub(super) fn rename(title: &Path, id: &str, name: &str) -> Result<Vec<Profile>> {
    let mut state = load(title)?;
    state.find(id)?;
    let name = clean_name(&state, name, Some(id))?;
    if let Some(entry) = state.profiles.iter_mut().find(|p| p.id == id) {
        entry.name = name;
    }
    write(title, &state)?;
    Ok(describe(title, &state))
}

pub(super) fn switch(title: &Path, id: &str) -> Result<Vec<Profile>> {
    ensure!(valid_id(id), "Invalid save profile");
    let mut state = load(title)?;
    let name = state.find(id)?.name.clone();
    if state.active == id {
        return Ok(describe(title, &state));
    }
    let from = state.active.clone();
    let target = stored(title, id);
    ensure!(
        regular_directory(&target)?,
        "The saves for this profile are missing at {}",
        target.display()
    );
    let active = title.join("saves");
    let incoming = title.join(INCOMING);
    ensure!(
        !incoming.try_exists()?,
        "Remove {} before switching profiles",
        incoming.display()
    );
    fs::create_dir_all(root(title).join(&from))?;
    if !regular_directory(&active)? {
        fs::create_dir(&active)?;
    }

    state.switching = Some(Switch {
        from: from.clone(),
        to: id.into(),
    });
    write(title, &state)?;
    fs::rename(&target, &incoming)
        .with_context(|| format!("Taking out {}", target.display()))?;
    if let Err(error) = fs::rename(&active, stored(title, &from)) {
        fs::rename(&incoming, &target).ok();
        state.switching = None;
        write(title, &state)?;
        return Err(error).with_context(|| format!("Putting away {}", active.display()));
    }
    fs::rename(&incoming, &active)
        .with_context(|| format!("Activating the saves for {name}"))?;
    state.active = id.into();
    state.switching = None;
    write(title, &state)?;
    Ok(describe(title, &state))
}

/// Removes an inactive profile. Its saves become a backup, so the Backups
/// list can still bring them back.
pub(super) fn remove(title: &Path, id: &str) -> Result<Vec<Profile>> {
    ensure!(valid_id(id), "Invalid save profile");
    let mut state = load(title)?;
    let name = state.find(id)?.name.clone();
    ensure!(state.active != id, "Switch to another profile before removing this one.");
    let saves = stored(title, id);
    if regular_directory(&saves)? && story_slots(&saves).0 > 0 {
        backup::keep(title, &saves, Reason::Removed(name.clone()))?;
    }
    let dir = root(title).join(id);
    if dir.try_exists()? {
        fs::remove_dir_all(&dir).with_context(|| format!("Removing {}", dir.display()))?;
    }
    state.profiles.retain(|p| p.id != id);
    write(title, &state)?;
    Ok(describe(title, &state))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(saves: &Path, marker: &str) {
        let file = saves.join("user/title/marker");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, marker).unwrap();
    }

    fn marker(saves: &Path) -> Option<String> {
        fs::read_to_string(saves.join("user/title/marker")).ok()
    }

    #[test]
    fn profiles_take_turns_as_the_active_saves() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path();
        save(&title.join("saves"), "story");

        let listed = list(title).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].active && listed[0].name == "Main");

        let made = create(title, "Free roam", false).unwrap();
        let free = made.iter().find(|p| p.name == "Free roam").unwrap().id.clone();
        assert!(create(title, " free ROAM ", false).is_err());
        assert!(create(title, "  ", false).is_err());

        switch(title, &free).unwrap();
        assert_eq!(marker(&title.join("saves")), None);
        save(&title.join("saves"), "chaos");
        assert_eq!(marker(&stored(title, MAIN)).as_deref(), Some("story"));

        switch(title, MAIN).unwrap();
        assert_eq!(marker(&title.join("saves")).as_deref(), Some("story"));
        assert_eq!(marker(&stored(title, &free)).as_deref(), Some("chaos"));
        assert!(!title.join(INCOMING).exists());

        let copy = create(title, "Copy", true).unwrap();
        let copy = copy.iter().find(|p| p.name == "Copy").unwrap().id.clone();
        assert_eq!(marker(&stored(title, &copy)).as_deref(), Some("story"));

        rename(title, &copy, "Second run").unwrap();
        assert!(rename(title, &copy, "main").is_err());
        assert!(remove(title, MAIN).is_err());
        let left = remove(title, &copy).unwrap();
        assert_eq!(left.len(), 2);
        assert!(!root(title).join(&copy).exists());
    }

    #[test]
    fn a_switch_cut_short_is_finished_on_the_next_read() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path();
        save(&title.join("saves"), "story");
        let made = create(title, "Free roam", false).unwrap();
        let free = made.iter().find(|p| !p.active).unwrap().id.clone();
        save(&stored(title, &free), "chaos");

        // Cut after the target was taken out.
        let mut state = read(title).unwrap();
        state.switching = Some(Switch { from: MAIN.into(), to: free.clone() });
        write(title, &state).unwrap();
        fs::create_dir_all(root(title).join(MAIN)).unwrap();
        fs::rename(stored(title, &free), title.join(INCOMING)).unwrap();
        let listed = list(title).unwrap();
        assert!(listed.iter().find(|p| p.id == free).unwrap().active);
        assert_eq!(marker(&title.join("saves")).as_deref(), Some("chaos"));
        assert_eq!(marker(&stored(title, MAIN)).as_deref(), Some("story"));

        // Journaled, but nothing moved.
        let mut state = read(title).unwrap();
        state.switching = Some(Switch { from: free.clone(), to: MAIN.into() });
        write(title, &state).unwrap();
        let listed = list(title).unwrap();
        assert!(listed.iter().find(|p| p.id == free).unwrap().active);
        assert_eq!(marker(&title.join("saves")).as_deref(), Some("chaos"));
    }
}
