//! The launcher's and the game's settings in one file, to carry to a new
//! install or another PC, with the key binds when they could be read. Folders
//! and file paths stay with the PC they were picked on, so the file holds none
//! and an import keeps the current ones.
//!
//! Named profiles are the same files without the key binds, kept in
//! `profiles/` beside the launcher's config and named after the profile:
//! loading a graphics profile never moves keys.
use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    bindings::{self, Bindings},
    config::{self, Appearance, Config, LaunchOptions, Theme},
    settings::{self, Values},
};

const FORMAT: u32 = 1;
/// A settings file is a few kilobytes; anything far larger is something else.
const LIMIT: u64 = 256 * 1024;
const NOT_SETTINGS: &str = "Not a Moonshine settings file.";
const BAD_NAME: &str = "Name a profile with up to 40 letters, digits, spaces, hyphens or underscores.";
const PROFILES: &str = "profiles";
const NAME_LIMIT: usize = 40;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Bundle {
    #[serde(alias = "memezSettings")]
    moonshine_settings: u32,
    launch: LaunchOptions,
    theme: Theme,
    /// Missing from files saved before there were layouts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    appearance: Option<Appearance>,
    language: String,
    #[serde(default)]
    game: Values,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keys: Option<Bindings>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub config: Config,
    pub game: Values,
    /// The file's key binds when it has some this build accepts.
    pub keys: Option<Bindings>,
}

pub fn export(path: &Path, config: &Config, keys: Option<Bindings>) -> Result<()> {
    let game = config::data_dir(&config.paths.data_dir)
        .and_then(|dir| settings::load(&dir))
        .unwrap_or_default();
    let bundle = Bundle {
        moonshine_settings: FORMAT,
        launch: LaunchOptions {
            mfg_unlocker: Default::default(),
            ..config.launch.clone()
        },
        theme: config.theme.clone(),
        appearance: Some(config.appearance.clone()),
        language: config.language.clone(),
        game,
        keys,
    };
    let mut bytes = serde_json::to_vec_pretty(&bundle)?;
    bytes.push(b'\n');
    settings::atomic_write(path, &bytes).with_context(|| format!("Could not write {}", path.display()))
}

/// `current` with the file's options, theme and language, and the game
/// settings from the file this build knows. Nothing is saved here.
pub fn import(path: &Path, current: &Config) -> Result<Imported> {
    let size = fs::metadata(path)
        .with_context(|| format!("Could not read {}", path.display()))?
        .len();
    ensure!(size <= LIMIT, NOT_SETTINGS);
    let text = fs::read_to_string(path).with_context(|| format!("Could not read {}", path.display()))?;
    read(&text, current)
}

fn read(text: &str, current: &Config) -> Result<Imported> {
    let bundle: Bundle = serde_json::from_str(text.trim_start_matches('\u{feff}')).context(NOT_SETTINGS)?;
    ensure!(bundle.moonshine_settings == FORMAT, NOT_SETTINGS);
    let mut config = current.clone();
    config.launch = LaunchOptions {
        mfg_unlocker: current.launch.mfg_unlocker.clone(),
        ..bundle.launch
    };
    config.theme = bundle.theme;
    if let Some(appearance) = bundle.appearance {
        config.appearance = appearance;
    }
    config.language = bundle.language;
    config.validate()?;
    let keys = bundle.keys.and_then(|keys| bindings::validate_and_normalize(keys).ok());
    Ok(Imported { config, game: settings::known_changes(&bundle.game), keys })
}

fn profile_path(base: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    let count = name.chars().count();
    ensure!(
        (1..=NAME_LIMIT).contains(&count)
            && name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            && !reserved(name),
        BAD_NAME
    );
    Ok(base.join(PROFILES).join(format!("{name}.json")))
}

/// Windows refuses these as file names whatever the extension.
fn reserved(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            upper.strip_prefix(prefix).is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
        })
}

/// Saved profiles by name, in alphabetical order. A file that is not a
/// profile name is left out, so one dropped there by hand does no harm.
pub fn profiles(base: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(base.join(PROFILES)) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if !path.is_file() || path.extension()? != "json" {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_owned();
            if name != name.trim() {
                return None;
            }
            profile_path(base, &name).ok()?;
            Some(name)
        })
        .collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}

pub fn save_profile(base: &Path, name: &str, config: &Config) -> Result<Vec<String>> {
    let path = profile_path(base, name)?;
    fs::create_dir_all(base.join(PROFILES)).with_context(|| format!("Could not create {}", base.join(PROFILES).display()))?;
    export(&path, config, None)?;
    Ok(profiles(base))
}

pub fn load_profile(base: &Path, name: &str, current: &Config) -> Result<Imported> {
    import(&profile_path(base, name)?, current)
}

pub fn delete_profile(base: &Path, name: &str) -> Result<Vec<String>> {
    let path = profile_path(base, name)?;
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("Could not remove {}", path.display())),
    }
    Ok(profiles(base))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current() -> Config {
        let mut config = Config::default();
        config.paths.game_dir = PathBuf::from(r"C:\Games\here");
        config.launch.mfg_unlocker = PathBuf::from(r"C:\Tools\here.dll");
        config
    }

    #[test]
    fn a_file_carries_options_and_game_settings_but_no_paths() {
        let dir = tempfile::tempdir().unwrap();
        let mut from = current();
        from.paths.data_dir = dir.path().to_path_buf();
        from.launch.menu_fps = 45;
        from.launch.mfg_unlocker = PathBuf::from(r"D:\elsewhere.dll");
        from.theme.preset = "chalk".into();
        from.appearance.layout = "sidebar".into();
        settings::save(dir.path(), &Values::from([("frame_rate".into(), "120".into())])).unwrap();
        let file = dir.path().join("Moonshine settings.json");
        export(&file, &from, None).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(!text.contains("elsewhere") && !text.contains("paths") && !text.contains("gameDir"));
        assert!(!text.contains("keys"));

        let imported = import(&file, &current()).unwrap();
        assert_eq!(imported.config.launch.menu_fps, 45);
        assert_eq!(imported.config.theme.preset, "chalk");
        assert_eq!(imported.config.appearance.layout, "sidebar");
        assert_eq!(imported.config.paths.game_dir, PathBuf::from(r"C:\Games\here"));
        assert_eq!(imported.config.launch.mfg_unlocker, PathBuf::from(r"C:\Tools\here.dll"));
        assert_eq!(imported.game.get("frame_rate").map(String::as_str), Some("120"));
        assert!(imported.keys.is_none());
    }

    #[test]
    fn key_binds_travel_in_the_file_and_bad_ones_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut keys = Bindings::default();
        keys.keys.insert("Horn".into(), vec!["H".into()]);
        keys.mouse_steering = true;
        let file = dir.path().join("Moonshine settings.json");
        export(&file, &current(), Some(keys.clone())).unwrap();
        let imported = import(&file, &current()).unwrap();
        assert_eq!(imported.keys, Some(bindings::validate_and_normalize(keys).unwrap()));

        let bad = r#"{"moonshineSettings":1,"launch":{},"theme":{},"language":"en",
            "keys":{"sensitivity":0.1,"keys":{"Horn":["NoSuchKey"]}}}"#;
        let imported = read(bad, &current()).unwrap();
        assert!(imported.keys.is_none());
    }

    #[test]
    fn other_files_and_unknown_values_are_refused_or_left_out() {
        let here = current();
        for text in ["", "{}", "[1]", r#"{"moonshineSettings":2,"launch":{},"theme":{},"language":"en"}"#] {
            assert_eq!(read(text, &here).unwrap_err().to_string(), NOT_SETTINGS, "{text}");
        }
        let bad_cap = r#"{"moonshineSettings":1,"launch":{"menuFps":7},"theme":{},"language":"en"}"#;
        assert!(read(bad_cap, &here).is_err());
        let game = r#"{"memezSettings":1,"launch":{},"theme":{},"language":"en",
            "game":{"frame_rate":"120","frame_generation":"9x","no_such_setting":"on","resolution":"1920x1080"}}"#;
        let imported = read(game, &here).unwrap();
        assert_eq!(imported.game, Values::from([("frame_rate".into(), "120".into())]));
    }

    #[test]
    fn profiles_are_saved_listed_loaded_and_deleted_by_name() {
        let base = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let mut from = current();
        from.paths.data_dir = data.path().to_path_buf();
        assert!(profiles(base.path()).is_empty());

        from.launch.menu_fps = 45;
        assert_eq!(save_profile(base.path(), " Quiet nights ", &from).unwrap(), ["Quiet nights"]);
        from.launch.menu_fps = 30;
        save_profile(base.path(), "competitive_120", &from).unwrap();
        fs::write(base.path().join(PROFILES).join("notes.txt"), "mine").unwrap();
        fs::write(base.path().join(PROFILES).join("a.b.json"), "{}").unwrap();
        assert_eq!(profiles(base.path()), ["competitive_120", "Quiet nights"]);

        assert_eq!(load_profile(base.path(), "Quiet nights", &current()).unwrap().config.launch.menu_fps, 45);
        assert_eq!(load_profile(base.path(), "competitive_120", &current()).unwrap().config.launch.menu_fps, 30);
        assert!(load_profile(base.path(), "missing", &current()).is_err());

        assert_eq!(delete_profile(base.path(), "Quiet nights").unwrap(), ["competitive_120"]);
        assert_eq!(delete_profile(base.path(), "Quiet nights").unwrap(), ["competitive_120"]);
        assert!(base.path().join(PROFILES).join("notes.txt").exists());
    }

    #[test]
    fn a_profile_name_cannot_leave_the_folder_or_name_a_device() {
        let base = Path::new(r"C:\launcher");
        for name in ["", "   ", "../up", r"..\up", "a/b", "a.b", "C:", "con", "Com1", "LPT9", "nul", &"x".repeat(41)] {
            assert_eq!(profile_path(base, name).unwrap_err().to_string(), BAD_NAME, "{name:?}");
        }
        for name in ["Quiet", "Ultra 4K", "名前", "com10", "x".repeat(40).as_str()] {
            assert!(profile_path(base, name).is_ok(), "{name:?}");
        }
    }
}
