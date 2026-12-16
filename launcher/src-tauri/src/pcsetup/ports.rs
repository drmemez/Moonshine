//! Where other GTA VI ports keep their `data` folder (the one holding
//! `7952987A\saves`). They all write the same save layout as this runtime,
//! so finding the folder is all an import needs. XCL is the exception: it
//! keeps saves in its own container format and is not listed.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// The folders a search starts from.
pub struct Roots {
    pub roaming: Option<PathBuf>,
    pub local: Option<PathBuf>,
    /// Folders a portable copy is usually unpacked to: Desktop, Downloads,
    /// Documents, Games.
    pub places: Vec<PathBuf>,
}

/// Port names as they appear in folder names, for portable copies.
const PORT_WORDS: &[&str] = &[
    "americas", "avatar", "bandaid", "darling", "darner", "gimzzy", "gta", "justcity", "kestrel", "larp", "leila",
    "leonida", "mandy", "minixs", "nerr", "ocean", "revive", "tequila", "victory", "vodka", "whiskey",
];

/// Environment variables ports read their data folder from, and whether
/// the variable names the install's home (its `data` below it).
const PORT_VARS: &[(&str, &str, bool)] = &[
    ("LARP_DATA_DIR", "LARP_DATA_DIR", false),
    ("VICTORY_DATA_DIR", "Victory", false),
    ("VICTORY_HOME", "Victory", true),
    ("LEONIDA_DATA_DIR", "Mandy (Leonida)", false),
    ("KN_DATA_DIR", "kestrel-next", false),
    ("DARNER_DATA_DIR", "Darner", false),
    ("DARNER_HOME", "Darner", true),
    ("LEILA_DATA_DIR", "Leila", false),
    ("VICTORYX_DATA_DIR", "ReVive", false),
    ("WHISKEY_DATA_DIR", "Whiskey", false),
];

/// Data folders under `%LOCALAPPDATA%`, by port.
const LOCAL_DIRS: &[(&str, &str)] = &[
    ("VODKA/data", "VODKA"),
    ("larp/data", "LarpCity (AppData)"),
    ("victory/data", "Victory"),
    ("VIctoryBogdy/data", "victory-bogdy"),
    ("revictory/data", "ReVIctory"),
    ("Leonida/d3d12/data", "Mandy (Leonida)"),
    ("kestrel-next/data", "kestrel-next"),
    ("darner/data", "Darner"),
    ("JustCity/data", "JustCity"),
    ("Leila/data", "Leila"),
    ("VictoryX/game/data", "ReVive"),
    ("VictoryX/larp/data", "ReVive"),
    ("VictoryX/data", "ReVive"),
    ("DarlingLucia/data", "DarlingLucia"),
    ("whiskey/data", "Whiskey"),
];

fn json(path: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn json_path(value: &serde_json::Value, keys: &[&str]) -> Option<PathBuf> {
    keys.iter()
        .try_fold(value, |value, key| value.get(key))?
        .as_str()
        .filter(|text| !text.is_empty())
        .map(PathBuf::from)
}

/// A `key = "value"` line of a TOML file, without a TOML parser.
fn toml_path(path: &Path, key: &str) -> Option<PathBuf> {
    fs::read_to_string(path).ok()?.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches(|c| c == '"' || c == '\'').replace("\\\\", "\\"))
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    })
}

/// Data folders named in other ports' own launcher settings.
fn configured(roots: &Roots) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    if let Some(roaming) = &roots.roaming {
        for (app, label) in [("app.skuza.vodka", "VODKA (AppData)"), ("app.vglalala.vodka-rdna", "vodka-rdna")] {
            let dir = roaming.join(app);
            if let Some(data) = json(&dir.join("launcher-config.json")).and_then(|v| json_path(&v, &["paths", "dataDir"])) {
                found.push((data, label.to_owned()));
            }
            found.push((dir.join("data"), label.to_owned()));
        }
        if let Some(home) = json(&roaming.join("Leila").join("config.json")).and_then(|v| json_path(&v, &["install_dir"])) {
            found.push((home.join("data"), "Leila".to_owned()));
        }
    }
    if let Some(local) = &roots.local {
        if let Some(data) = toml_path(&local.join("VictoryX").join("launcher.toml"), "game_data_dir") {
            found.push((data, "ReVive".to_owned()));
        }
        if let Some(settings) = json(&local.join("DarlingLucia").join("launcher-settings.json")) {
            if let Some(saves) = json_path(&settings, &["savesDir"]) {
                found.push((saves, "DarlingLucia".to_owned()));
            }
            if let Some(data) = json_path(&settings, &["dataDir"]) {
                found.push((data.join("data"), "DarlingLucia".to_owned()));
                found.push((data, "DarlingLucia".to_owned()));
            }
        }
        for (dir, label) in LOCAL_DIRS {
            found.push((dir.split('/').fold(local.clone(), |path, part| path.join(part)), (*label).to_owned()));
        }
    }
    found
}

fn names_a_port(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    PORT_WORDS.iter().any(|word| name.contains(word))
}

fn dirs(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten().filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
}

/// Portable copies: a folder named after a port in one of `places` (or
/// under `%LOCALAPPDATA%`), its `data` beside the executables or one level
/// down (`runner\data`, `game\data`, `runtime\data`).
fn portable(roots: &Roots) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let places = roots.places.iter().chain(roots.local.iter());
    for place in places {
        for entry in dirs(place).filter(|entry| names_a_port(&entry.file_name().to_string_lossy())) {
            let label = entry.file_name().to_string_lossy().into_owned();
            found.push((entry.path().join("data"), label.clone()));
            for sub in dirs(&entry.path()) {
                found.push((sub.path().join("data"), label.clone()));
                for deeper in dirs(&sub.path()) {
                    found.push((deeper.path().join("data"), label.clone()));
                }
            }
        }
    }
    found
}

/// Every place another port may keep its data folder, most specific first.
/// Missing ones are dropped by the caller, which also skips the current
/// install and the same folder reached twice.
pub fn data_dirs(roots: &Roots, var: impl Fn(&str) -> Option<PathBuf>) -> Vec<(PathBuf, String)> {
    let mut found: Vec<(PathBuf, String)> = PORT_VARS
        .iter()
        .filter_map(|(name, label, home)| {
            let dir = var(name).filter(|dir| !dir.as_os_str().is_empty())?;
            Some((if *home { dir.join("data") } else { dir }, (*label).to_owned()))
        })
        .collect();
    found.extend(configured(roots));
    found.extend(portable(roots));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save_tree(data: &Path) {
        fs::create_dir_all(data.join("7952987A").join("saves")).unwrap();
    }

    #[test]
    fn known_folders_settings_files_and_portable_copies_are_all_listed() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let roaming = root.join("Roaming");
        let local = root.join("Local");
        let downloads = root.join("Downloads");
        let custom = root.join("elsewhere").join("data");
        fs::create_dir_all(roaming.join("app.vglalala.vodka-rdna")).unwrap();
        fs::write(
            roaming.join("app.vglalala.vodka-rdna").join("launcher-config.json"),
            format!("\u{feff}{{\"paths\":{{\"dataDir\":{}}}}}", serde_json::to_string(&custom).unwrap()),
        )
        .unwrap();
        fs::create_dir_all(local.join("VictoryX")).unwrap();
        fs::write(local.join("VictoryX").join("launcher.toml"), "game_data_dir = \"D:\\\\Saves\\\\data\"\n").unwrap();
        save_tree(&local.join("victory").join("data"));
        save_tree(&downloads.join("Tequila-v0.1.0").join("runner").join("data"));
        fs::create_dir_all(downloads.join("Holiday photos").join("data")).unwrap();

        let roots = Roots { roaming: Some(roaming.clone()), local: Some(local.clone()), places: vec![downloads.clone()] };
        let found = data_dirs(&roots, |name| (name == "VICTORY_HOME").then(|| root.join("vhome")));
        let has = |path: &Path, label: &str| found.iter().any(|(p, l)| p == path && l == label);
        assert!(has(&root.join("vhome").join("data"), "Victory"));
        assert!(has(&custom, "vodka-rdna"));
        assert!(has(Path::new("D:\\Saves\\data"), "ReVive"));
        assert!(has(&local.join("victory").join("data"), "Victory"));
        assert!(has(&downloads.join("Tequila-v0.1.0").join("runner").join("data"), "Tequila-v0.1.0"));
        assert!(!found.iter().any(|(p, _)| p.starts_with(downloads.join("Holiday photos"))));
    }

    #[test]
    fn unreadable_settings_files_only_drop_their_own_entry() {
        let temp = tempfile::tempdir().unwrap();
        let local = temp.path().join("Local");
        fs::create_dir_all(local.join("DarlingLucia")).unwrap();
        fs::write(local.join("DarlingLucia").join("launcher-settings.json"), "{ not json").unwrap();
        let roots = Roots { roaming: None, local: Some(local.clone()), places: Vec::new() };
        let found = data_dirs(&roots, |_| None);
        assert!(found.iter().any(|(p, l)| p == &local.join("DarlingLucia").join("data") && l == "DarlingLucia"));
    }
}
