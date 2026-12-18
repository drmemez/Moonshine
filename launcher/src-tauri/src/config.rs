use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, DEFAULT, SETTINGS};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const THEME_TOKENS: &[&str] = &[
    "bg",
    "bg-elevated",
    "surface",
    "surface-hover",
    "border",
    "border-strong",
    "fg",
    "fg-muted",
    "fg-subtle",
    "accent",
    "accent-fg",
    "ok",
    "warn",
    "danger",
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paths {
    pub game_dir: PathBuf,
    pub larp_exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub bindings: PathBuf,
    pub shader_replace: PathBuf,
    /// Extra mods folder (`LARP_MODS_DIR`), searched before `mods` beside moonshine-runtime.exe.
    pub mods_dir: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayStationInput {
    #[default]
    Auto,
    Native,
    Sdl,
}

// Read the old checkbox only when the new selection is absent. A serde
// alias would reject configs containing both keys as a duplicate field.
mod ds_input {
    use super::PlayStationInput;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PlayStationInput, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SavedInput {
            ds_input: Option<PlayStationInput>,
            #[serde(default)]
            ds_prefer_native: bool,
        }
        let saved = SavedInput::deserialize(deserializer)?;
        Ok(saved.ds_input.unwrap_or(if saved.ds_prefer_native {
            PlayStationInput::Native
        } else {
            PlayStationInput::Auto
        }))
    }

    pub fn serialize<S: Serializer>(mode: &PlayStationInput, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map([("dsInput", mode)])
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub console: String,
    pub resolution: String,
    pub skip_intro: bool,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub kept_mips_mb: Option<u64>,
    pub ultimate_edition: bool,
    pub vice_city_pack: bool,
    pub dlss_preset: String,
    pub dlss_int8: String,
    pub rt: String,
    pub mip_bias: Option<f32>,
    /// At least this many anisotropic filtering samples on the title's
    /// samplers (`LARP_ANISOTROPY`); zero keeps the title's own.
    pub anisotropy: u32,
    /// Zero lets the runtime choose based on the available CPU threads.
    pub subrender_workers: u8,
    pub lazy_pipelines: bool,
    pub prepare_mode: String,
    pub perf_overlay: bool,
    /// "compact" (frame rate, 1% low, the card's temperature) or "full".
    pub perf_overlay_detail: String,
    pub hide_pipeline_banner: bool,
    /// Most frames a second in menus, pause and loading; 0 is no extra cap.
    pub menu_fps: u32,
    /// Most frames a second while the game is not the focused window.
    pub background_fps: u32,
    /// Presented frames the card may still be working on when a game tick
    /// starts, where Reflex is off; 0 leaves DXGI's own queue.
    pub frame_queue: u8,
    /// Keys and mouse buttons start the game's input read as they change,
    /// instead of waiting for its next one; off is `LARP_INPUT_WAKE=0`.
    pub input_wake: bool,
    /// AMD Anti-Lag 2 before each game tick on Radeon cards
    /// (`LARP_ANTILAG2=1`); where the driver has none, the frame queue
    /// limit acts.
    pub anti_lag2: bool,
    /// On a processor with one die of stacked cache (the two-die Ryzen
    /// X3D parts), the whole game stays on that die (`LARP_ONE_DIE=1`);
    /// on others it does nothing.
    pub one_die: bool,
    /// The car glass shader on AMD cards: "auto" leaves it to the runtime
    /// (and to a `LARP_AMD_GLASS_PREPASS` set by hand), "on" or "off"
    /// force it. It is part of the pipelines' identity: a change prepares
    /// them again.
    pub amd_glass: String,
    /// Graphics pipelines built at startup that stay in RAM instead of
    /// being rebuilt at first draw: off, base, or all (with quad variants).
    pub keep_pipelines: String,
    /// Log every frame of a Play session for the Play page's summary of it.
    pub session_report: bool,
    pub auto_minimize: bool,
    pub game_language: String,
    pub ultrawide: bool,
    pub disable_native_mods: bool,
    pub allow_tearing: bool,
    pub vsync: bool,
    pub async_compute: bool,
    pub weather_fix: bool,
    /// Restore missing rainfall during free roam.
    pub rain_fix: bool,
    pub gpu_crash_diagnostics: bool,
    #[serde(flatten, with = "ds_input")]
    pub ds_input: PlayStationInput,
    pub ds_triggers: bool,
    pub ds_trigger_strength: String,
    pub ds_lightbar: String,
    pub ds_haptics: bool,
    pub dstorage_cache_gb: Option<u64>,
    pub use_mfg_unlocker: bool,
    pub mfg_unlocker: PathBuf,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            console: "series-s".into(),
            resolution: DEFAULT.into(),
            skip_intro: false,
            stream_budget: None,
            card_budget: None,
            kept_mips_mb: None,
            ultimate_edition: false,
            vice_city_pack: false,
            dlss_preset: DEFAULT.into(),
            dlss_int8: "off".into(),
            rt: "hardware".into(),
            mip_bias: None,
            anisotropy: 0,
            subrender_workers: 0,
            lazy_pipelines: false,
            prepare_mode: "full".into(),
            perf_overlay: false,
            perf_overlay_detail: "compact".into(),
            hide_pipeline_banner: false,
            menu_fps: 0,
            background_fps: 30,
            frame_queue: 0,
            input_wake: true,
            anti_lag2: false,
            one_die: true,
            amd_glass: "auto".into(),
            keep_pipelines: "off".into(),
            session_report: true,
            auto_minimize: true,
            game_language: "auto".into(),
            ultrawide: false,
            disable_native_mods: false,
            allow_tearing: true,
            vsync: false,
            async_compute: true,
            weather_fix: false,
            rain_fix: false,
            gpu_crash_diagnostics: false,
            ds_input: PlayStationInput::Auto,
            ds_triggers: true,
            ds_trigger_strength: "strong".into(),
            ds_lightbar: "dynamic".into(),
            ds_haptics: true,
            dstorage_cache_gb: None,
            use_mfg_unlocker: true,
            mfg_unlocker: PathBuf::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Theme {
    pub preset: String,
    pub colors: settings::Values,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "moonlight".into(),
            colors: Default::default(),
        }
    }
}

/// How the window is arranged.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Appearance {
    pub layout: String,
    pub density: String,
    pub banner_art: bool,
    /// The page shown at start: Play, or the one that was open last.
    pub open_on: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            layout: "top".into(),
            density: "comfortable".into(),
            banner_art: true,
            open_on: "play".into(),
        }
    }
}

impl Appearance {
    fn is_valid(&self) -> bool {
        matches!(self.layout.as_str(), "top" | "sidebar" | "focus" | "panel")
            && matches!(self.density.as_str(), "comfortable" | "compact")
            && matches!(self.open_on.as_str(), "play" | "last")
    }
}

pub(crate) use crate::platform::system_language;

fn amd_glass_valid(mode: &str) -> bool {
    matches!(mode, "auto" | "on" | "off")
}

fn keep_pipelines_valid(mode: &str) -> bool {
    matches!(mode, "off" | "base" | "all")
}

/// The runtime holds these caps to 30..=240 and reads 0 as off.
fn quiet_fps_valid(fps: u32) -> bool {
    matches!(fps, 0 | 30..=240)
}

fn default_language() -> String {
    "auto".into()
}

pub const SUPPORTED_LANGUAGES: &[&str] = &[
    "auto", "ar", "en", "zh-CN", "zh-TW", "es", "pt-BR", "fr", "de", "ru", "it", "pl", "tr", "ja", "ko",
];

pub const SUPPORTED_GAME_LANGUAGES: &[&str] = &[
    "auto", "en-US", "fr-FR", "de-DE", "it-IT", "es-ES", "es-MX", "pt-BR", "pt-PT", "ru-RU",
    "pl-PL", "ko-KR", "zh-CN", "zh-TW",
];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    #[cfg(target_os = "linux")]
    pub(crate) linux: crate::platform::Options,
    pub paths: Paths,
    pub launch: LaunchOptions,
    pub theme: Theme,
    pub appearance: Appearance,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(rename = "rememberWindowState")]
    pub remember_window_state: bool,
    /// Check GitHub at startup and install a newer release on the spot.
    #[serde(rename = "autoUpdate")]
    pub auto_update: bool,
    /// Saved as true once an earlier default theme had its chance to give way,
    /// so an Ember picked later is kept.
    #[serde(rename = "themeMigrated")]
    pub theme_migrated: bool,
    /// The same for the Moonshine theme, which replaced the earlier defaults.
    #[serde(rename = "moonshineTheme")]
    pub moonshine_theme: bool,
    /// And for Moonlight, the default since the layouts arrived.
    #[serde(rename = "moonlightTheme")]
    pub moonlight_theme: bool,
    /// Set once the game's own loading screen became the default, so a
    /// later choice to skip it is kept.
    #[serde(rename = "loadingScreenShown")]
    pub loading_screen_shown: bool,
    /// Named sets of settings the player saved, put back in one click.
    #[serde(rename = "settingsProfiles")]
    pub settings_profiles: Vec<SettingsProfile>,
}

/// One saved set: the launch options that shape the picture and every
/// game setting as it was when saved.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct SettingsProfile {
    pub name: String,
    pub launch: serde_json::Map<String, serde_json::Value>,
    pub settings: std::collections::BTreeMap<String, String>,
}

/// The launch options a settings profile keeps. The rest (paths, editions,
/// language, controller) belong to the install, not to a look.
pub const PROFILE_LAUNCH_KEYS: &[&str] = &[
    "console", "resolution", "dlssPreset", "dlssInt8", "rt", "mipBias", "anisotropy", "menuFps",
    "backgroundFps", "frameQueue", "antiLag2", "allowTearing", "vsync", "asyncCompute",
    "streamBudget", "cardBudget", "keptMipsMb", "ultrawide",
];
const MOST_PROFILES: usize = 50;

impl Default for Config {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            linux: Default::default(),
            paths: Paths::default(),
            launch: LaunchOptions::default(),
            theme: Theme::default(),
            appearance: Appearance::default(),
            language: default_language(),
            remember_window_state: true,
            auto_update: true,
            theme_migrated: false,
            moonshine_theme: false,
            moonlight_theme: false,
            loading_screen_shown: false,
            settings_profiles: Vec::new(),
        }
    }
}

impl Config {
    pub fn initial(base: &Path) -> Self {
        Self {
            theme_migrated: true,
            moonshine_theme: true,
            moonlight_theme: true,
            loading_screen_shown: true,
            ..crate::platform::initial(base)
        }
    }

    /// Read saved settings without migrating anything. Updates use this while they
    /// own settings, and window restoration uses it before bootstrap takes the lock.
    pub fn read_saved(base: &Path) -> Result<Option<Self>> {
        let path = base.join("launcher-config.json");
        match fs::read(&path) {
            Ok(bytes) => {
                // serde_json rejects a UTF-8 byte order mark, which Windows editors add.
                let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                serde_json::from_slice(json)
                    .map(Some)
                    .with_context(|| format!("Reading {}", path.display()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("Opening {}", path.display())),
        }
    }

    pub fn load(base: &Path) -> Result<Self> {
        match Self::read_saved(base)? {
            Some(mut config) => {
                #[cfg(target_os = "linux")]
                crate::platform::Environment::capture().populate(&mut config)?;
                let beside = env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_owned));
                let mut dirty = crate::platform::migrate_core(&mut config.paths, beside.as_deref());
                let workers = config.launch.subrender_workers;
                if workers != 0 && !(5..=8).contains(&workers) {
                    config.launch.subrender_workers = workers.clamp(5, 8);
                    dirty = true;
                }
                for (fps, default) in [(&mut config.launch.menu_fps, 0), (&mut config.launch.background_fps, 30)] {
                    if !quiet_fps_valid(*fps) {
                        *fps = default;
                        dirty = true;
                    }
                }
                if config.launch.frame_queue > 2 {
                    config.launch.frame_queue = 0;
                    dirty = true;
                }
                if !keep_pipelines_valid(&config.launch.keep_pipelines) {
                    config.launch.keep_pipelines = "off".into();
                    dirty = true;
                }
                if !amd_glass_valid(&config.launch.amd_glass) {
                    config.launch.amd_glass = "auto".into();
                    dirty = true;
                }
                if config.launch.rt != "hardware" {
                    config.launch.rt = "hardware".into();
                    dirty = true;
                }
                // Earlier builds' own themes are gone: they become Moonshine, with
                // any colours someone set on top of them kept.
                if matches!(config.theme.preset.as_str(), "doomsday" | "memez") {
                    config.theme.preset = "moonshine".into();
                    dirty = true;
                }
                if !config.moonshine_theme {
                    // Ember was only ever the default here; a choice someone
                    // made keeps its colours.
                    if config.theme.preset == "ember" && !config.theme_migrated && config.theme.colors.is_empty() {
                        config.theme.preset = "moonshine".into();
                        dirty = true;
                    }
                    config.theme_migrated = true;
                    config.moonshine_theme = true;
                }
                if !config.moonlight_theme {
                    if config.theme.preset == "moonshine" && config.theme.colors.is_empty() {
                        config.theme.preset = "moonlight".into();
                        dirty = true;
                    }
                    config.moonlight_theme = true;
                }
                if !config.loading_screen_shown {
                    // Kept in memory only: the next save writes both, so a
                    // plain read still leaves the file as it was.
                    config.launch.skip_intro = false;
                    config.loading_screen_shown = true;
                }
                if !config.appearance.is_valid() {
                    config.appearance = Appearance::default();
                    dirty = true;
                }
                if !SUPPORTED_LANGUAGES.contains(&config.language.as_str()) {
                    config.language = default_language();
                    dirty = true;
                }
                if !SUPPORTED_GAME_LANGUAGES.contains(&config.launch.game_language.as_str()) {
                    config.launch.game_language = "auto".into();
                    dirty = true;
                }
                if dirty {
                    let _ = config.save(base);
                }
                Ok(config)
            }
            None => {
                crate::platform::ready(base)?;
                Ok(Self::initial(base))
            },
        }
    }

    pub fn save(&self, base: &Path) -> Result<()> {
        self.validate()?;
        #[cfg(target_os = "linux")]
        let saved = &crate::platform::for_storage(self);
        #[cfg(windows)]
        let saved = self;
        let mut bytes = serde_json::to_vec_pretty(saved)?;
        bytes.push(b'\n');
        settings::atomic_write(&base.join("launcher-config.json"), &bytes)
    }

    pub fn validate(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        self.linux.overrides()?;
        self.validate_settings_profiles()?;
        let options = &self.launch;
        ensure!(
            matches!(options.console.as_str(), "series-x" | "series-s"),
            "Choose a console"
        );
        ensure!(
            options.resolution == DEFAULT
                || SETTINGS.iter().any(|def| {
                    def.key == "resolution"
                        && def
                            .choices
                            .iter()
                            .any(|choice| choice.text == options.resolution)
                }),
            "Choose a supported resolution"
        );
        ensure!(
            matches!(
                options.dlss_preset.as_str(),
                "default" | "M" | "L" | "K" | "J" | "E" | "D" | "C" | "B" | "A"
            ),
            "Choose a supported DLSS preset"
        );
        ensure!(
            matches!(
                options.dlss_int8.as_str(),
                "off"
                    | "auto-precision"
                    | "auto-performance"
                    | "m-int8"
                    | "m-perf"
                    | "l-int8"
                    | "l-perf"
            ),
            "Choose a supported DLSS INT8 mode"
        );
        ensure!(
            matches!(options.rt.as_str(), "hardware" | "off"),
            "Choose a ray tracing mode"
        );
        ensure!(
            SUPPORTED_LANGUAGES.contains(&self.language.as_str()),
            "Choose a supported app language"
        );
        ensure!(
            SUPPORTED_GAME_LANGUAGES.contains(&options.game_language.as_str()),
            "Choose a supported game language"
        );
        ensure!(
            options.mip_bias.is_none_or(f32::is_finite),
            "Mip bias must be a finite number"
        );
        ensure!(
            matches!(options.prepare_mode.as_str(), "full" | "balanced" | "fast"),
            "Choose a supported shader preparation mode"
        );
        ensure!(
            matches!(options.subrender_workers, 0 | 5..=8),
            "Choose Auto to match your CPU or select 5 to 8 rendering threads."
        );
        ensure!(
            quiet_fps_valid(options.menu_fps) && quiet_fps_valid(options.background_fps),
            "Choose Off or a frame-rate cap from 30 to 240."
        );
        ensure!(options.frame_queue <= 2, "Choose Off, 1 or 2 frames.");
        ensure!(
            matches!(options.perf_overlay_detail.as_str(), "compact" | "full"),
            "Choose Compact or Full for the performance overlay."
        );
        ensure!(
            matches!(options.anisotropy, 0 | 2 | 4 | 8 | 16),
            "Choose Default, 2×, 4×, 8× or 16× texture filtering."
        );
        ensure!(
            keep_pipelines_valid(&options.keep_pipelines),
            "Choose Off, Base or All for kept pipelines."
        );
        ensure!(
            amd_glass_valid(&options.amd_glass),
            "Choose Auto, On or Off for the car glass shader."
        );
        for (label, value) in [
            ("Stream budget", options.stream_budget),
            ("Card budget", options.card_budget),
        ] {
            ensure!(
                value.is_none_or(|amount| (1..=(u64::MAX >> 20)).contains(&amount)),
                "{label} must be a positive number of MB"
            );
        }
        ensure!(
            options
                .dstorage_cache_gb
                .is_none_or(|amount| amount <= (u64::MAX >> 30)),
            "DirectStorage cache cap is too large"
        );
        ensure!(
            matches!(
                self.theme.preset.as_str(),
                "moonlight" | "moonshine" | "ember" | "obsidian" | "vice" | "ocean" | "crimson" | "aurora" | "sunset" | "paper" | "zinc" | "chalk"
            ),
            "Unknown theme"
        );
        ensure!(self.appearance.is_valid(), "Unknown layout");
        for (key, value) in &self.theme.colors {
            let digits = value.strip_prefix('#').unwrap_or("");
            ensure!(
                THEME_TOKENS.contains(&key.as_str())
                    && digits.len() == 6
                    && digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
                "Invalid theme color {key}"
            );
        }
        Ok(())
    }
}

pub fn absolute(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "Choose an absolute path");
    // Keep the user-facing Windows path syntax for arguments and environment variables.
    Ok(path.to_owned())
}

fn is_in_source_tree(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.join(".larp-root").is_file())
}

pub fn writable_dir(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    let parent = path
        .ancestors()
        .find(|dir| dir.exists())
        .context("This drive does not exist")?;
    let resolved = parent.canonicalize()?;
    ensure!(resolved.is_dir(), "{} is a file", parent.display());
    ensure!(
        !is_in_source_tree(&resolved),
        "Choose a folder outside the LARP source tree"
    );
    Ok(path)
}

pub fn data_dir(path: &Path) -> Result<PathBuf> {
    ensure!(
        !path.as_os_str().is_empty(),
        "Choose the data directory in Settings → Folders first."
    );
    let dir = writable_dir(path)?;
    writable_dir(&dir.join("7952987A"))?;
    Ok(dir)
}

/// A custom runner may have any name, including in the title directory.
/// Check both the saved name and the file it points at before launching (#1456).
impl Config {
    fn validate_settings_profiles(&self) -> Result<()> {
        let profiles = &self.settings_profiles;
        ensure!(profiles.len() <= MOST_PROFILES, "Keep at most {MOST_PROFILES} settings profiles");
        let mut names = std::collections::HashSet::new();
        for profile in profiles {
            let name = profile.name.trim();
            ensure!(!name.is_empty() && name.chars().count() <= 40, "Give the settings profile a name of 1 to 40 characters");
            ensure!(name == profile.name, "Settings profile names cannot start or end with spaces");
            ensure!(names.insert(name.to_lowercase()), "Two settings profiles are named {name}");
            ensure!(
                profile.launch.keys().all(|key| PROFILE_LAUNCH_KEYS.contains(&key.as_str())),
                "The settings profile {name} holds an option it cannot keep"
            );
            ensure!(
                profile.settings.len() <= 200
                    && profile.settings.iter().all(|(key, value)| {
                        SETTINGS.iter().any(|def| def.key == key) && !value.is_empty() && value.len() <= 64
                    }),
                "The settings profile {name} holds a setting the game does not have"
            );
        }
        Ok(())
    }
}

pub fn validate_runner_target(path: &Path) -> Result<()> {
    let resolved = path.canonicalize().ok();
    check_runner_names(path, resolved.as_deref())
}

fn check_runner_names(path: &Path, resolved: Option<&Path>) -> Result<()> {
    const LAUNCHER: &str =
        "That is the Moonshine app itself. Check the Moonshine core in Settings → Folders.";
    for candidate in std::iter::once(path).chain(resolved) {
        if let Some(name) = candidate.file_name() {
            ensure!(
                !name.eq_ignore_ascii_case(GAME_EXE),
                "Check the Moonshine core in Settings → Folders."
            );
            ensure!(
                !name.eq_ignore_ascii_case("Moonshine.exe")
                    && !name.eq_ignore_ascii_case("larp-launcher.exe"),
                LAUNCHER
            );
        }
    }
    if let Some(given) = resolved
        && let Ok(current) = env::current_exe().and_then(|p| p.canonicalize())
    {
        ensure!(given != current, LAUNCHER);
    }
    Ok(())
}

pub fn validate_path(key: &str, path: &Path) -> Result<()> {
    match key {
        "gameDir" => {
            ensure!(
                absolute(path)?.join(GAME_EXE).is_file(),
                "Select the folder containing {GAME_EXE}"
            );
        }
        "larpExe" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
                "Check the Moonshine core in Settings → Folders."
            );
            validate_runner_target(path)?;
        }
        "dataDir" => {
            data_dir(path)?;
        }
        "cacheDir" => {
            writable_dir(path)?;
        }
        "modsDir" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a mods folder"
            );
        }
        "shaderReplace" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a shader replacement folder"
            );
        }
        "bindings" | "mfgUnlocker" => {
            let ext = if key == "bindings" { "ini" } else { "dll" };
            ensure!(
                path.as_os_str().is_empty()
                    || (absolute(path)?.is_file()
                        && path
                            .extension()
                            .is_some_and(|given| given.eq_ignore_ascii_case(ext))),
                "Select an existing .{ext} file"
            );
        }
        _ => anyhow::bail!("Unknown path field"),
    }
    Ok(())
}

#[cfg(any(windows,test))]
pub fn migrate_core_exe(paths: &mut Paths, beside: Option<&Path>) -> bool {
    let is_legacy_name = paths
        .larp_exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("larp.exe") || n.eq_ignore_ascii_case("vodka.exe"));
    if is_legacy_name
        && let Some(parent) = paths.larp_exe.parent()
    {
        let sibling = parent.join("moonshine-runtime.exe");
        if sibling.is_file() {
            paths.larp_exe = sibling;
            return true;
        }
    }
    if (paths.larp_exe.as_os_str().is_empty() || !paths.larp_exe.is_file())
        && let Some(dir) = beside
    {
        let beside_runtime = dir.join("moonshine-runtime.exe");
        if beside_runtime.is_file() {
            paths.larp_exe = beside_runtime;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_profiles_keep_only_named_picture_options_and_known_settings() {
        let profile = |name: &str| SettingsProfile {
            name: name.into(),
            launch: serde_json::json!({ "console": "series-s", "resolution": "1920x1080" })
                .as_object()
                .unwrap()
                .clone(),
            settings: [("texture_detail".to_string(), "2 levels down".to_string())].into(),
        };
        let mut config = Config { settings_profiles: vec![profile("City"), profile("Recording")], ..Config::default() };
        assert!(config.validate_settings_profiles().is_ok());
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"settingsProfiles\""));
        assert_eq!(serde_json::from_str::<Config>(&json).unwrap().settings_profiles, config.settings_profiles);
        assert_eq!(serde_json::from_str::<Config>("{}").unwrap().settings_profiles, Vec::new());

        config.settings_profiles[1].name = "city".into();
        assert!(config.validate_settings_profiles().is_err());
        config.settings_profiles[1].name = " Padded".into();
        assert!(config.validate_settings_profiles().is_err());
        config.settings_profiles[1].name = "Recording".into();
        config.settings_profiles[1].launch.insert("gameDir".into(), "C:/elsewhere".into());
        assert!(config.validate_settings_profiles().is_err());
        config.settings_profiles[1] = profile("Recording");
        config.settings_profiles[1].settings.insert("not_a_setting".into(), "on".into());
        assert!(config.validate_settings_profiles().is_err());
        config.settings_profiles = (0..=MOST_PROFILES).map(|n| profile(&format!("Set {n}"))).collect();
        assert!(config.validate_settings_profiles().is_err());
    }

    #[test]
    fn runner_check_uses_both_selected_and_resolved_names() {
        let alias = Path::new("custom-runner.exe");
        let game = Path::new(GAME_EXE);
        let launcher = Path::new("Moonshine.exe");
        assert!(check_runner_names(alias, Some(game)).is_err());
        assert!(check_runner_names(game, Some(alias)).is_err());
        assert!(check_runner_names(alias, Some(launcher)).is_err());
        assert!(check_runner_names(launcher, None).is_err());
        assert!(check_runner_names(alias, Some(Path::new("moonshine-runtime.exe"))).is_ok());
    }

    #[test]
    fn playstation_input_migrates_the_checkbox_and_round_trips_one_choice() {
        use PlayStationInput::{Auto, Native, Sdl};
        for (json, expected) in [
            (r#"{}"#, Auto),
            (r#"{"launch":{}}"#, Auto),
            (r#"{"launch":{"dsPreferNative":false}}"#, Auto),
            (r#"{"launch":{"dsPreferNative":true}}"#, Native),
            (r#"{"launch":{"dsPreferNative":true,"dsInput":"sdl"}}"#, Sdl),
            (r#"{"launch":{"dsInput":"auto","dsPreferNative":true}}"#, Auto),
        ] {
            let config: Config = serde_json::from_str(json).unwrap();
            assert_eq!(config.launch.ds_input, expected);
        }
        let mut config = Config::default();
        config.launch.ds_triggers = false;
        config.launch.ds_haptics = false;
        config.launch.ds_trigger_strength = "weak".into();
        config.launch.ds_lightbar = "amber".into();
        for (mode, value) in [(Native, "native"), (Sdl, "sdl"), (Auto, "auto")] {
            config.launch.ds_input = mode;
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            assert_eq!(saved["launch"]["dsInput"], value);
            assert!(saved["launch"].get("dsPreferNative").is_none());
            assert_eq!(serde_json::from_value::<Config>(saved).unwrap(), config);
        }
    }

    #[test]
    fn old_configs_keep_full_preparation_and_modes_round_trip() {
        let mut config: Config = serde_json::from_str(r#"{"launch": {"lazyPipelines": true}}"#).unwrap();
        assert_eq!(config.launch.prepare_mode, "full");
        for mode in ["fast", "balanced", "full"] {
            config.launch.prepare_mode = mode.into();
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            assert_eq!(saved["launch"]["prepareMode"], mode);
            let restored = serde_json::from_value::<Config>(saved).unwrap();
            assert_eq!(restored.launch.prepare_mode, mode);
            assert!(restored.launch.lazy_pipelines);
        }
        config.launch.prepare_mode = "unsupported".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn dlss_int8_defaults_to_off_and_validates_modes() {
        let mut config: Config =
            serde_json::from_str(r#"{"launch": {"dlssPreset": "K"}}"#).unwrap();
        assert_eq!(config.launch.dlss_int8, "off");
        for mode in [
            "off",
            "auto-precision",
            "auto-performance",
            "m-int8",
            "m-perf",
            "l-int8",
            "l-perf",
        ] {
            config.launch.dlss_int8 = mode.into();
            config.validate().unwrap();
        }
        config.launch.dlss_int8 = "unsupported".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose a supported DLSS INT8 mode"
        );
    }

    #[test]
    fn launcher_language_follows_windows_unless_explicitly_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher-config.json");
        for (json, expected) in [
            ("{}", "auto"),
            (r#"{"language":"en"}"#, "en"),
            (r#"{"language":"ar"}"#, "ar"),
            (r#"{"language":"ja"}"#, "ja"),
            (r#"{"language":"unknown"}"#, "auto"),
        ] {
            fs::write(&path, json).unwrap();
            let config = Config::load(dir.path()).unwrap();
            assert_eq!(config.language, expected);
            assert_eq!(config.launch.game_language, "auto");
            config.validate().unwrap();
        }
    }

    #[test]
    fn loads_a_config_saved_with_a_utf8_bom() {
        // Windows PowerShell and older Notepad write UTF-8 with a byte order mark.
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            "\u{feff}{\"language\":\"de\",\"launch\":{\"console\":\"series-x\"}}",
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.launch.console, "series-x");
    }

    #[test]
    fn kept_pipelines_default_off_and_bad_saved_values_fall_back() {
        let mut config: Config = serde_json::from_str(r#"{"launch": {}}"#).unwrap();
        assert_eq!(config.launch.keep_pipelines, "off");
        for mode in ["off", "base", "all"] {
            config.launch.keep_pipelines = mode.into();
            config.validate().unwrap();
        }
        config.launch.keep_pipelines = "1".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose Off, Base or All for kept pipelines."
        );
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            r#"{"launch": {"keepPipelines": "everything", "frameQueue": 9, "menuFps": 7, "amdGlass": "yes"}}"#,
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.launch.keep_pipelines, "off");
        assert_eq!(loaded.launch.frame_queue, 0);
        assert_eq!(loaded.launch.menu_fps, 0);
        assert_eq!(loaded.launch.amd_glass, "auto");
    }

    #[test]
    fn migrates_legacy_rt_off_to_hardware() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            r#"{"launch": {"rt": "off"}}"#,
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.launch.rt, "hardware");
    }

    #[test]
    fn the_old_default_themes_move_to_moonlight_once_and_a_chosen_one_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("launcher-config.json");
        for old in [
            r#"{"theme": {"preset": "ember", "colors": {}}}"#,
            r#"{"theme": {"preset": "memez", "colors": {}}, "themeMigrated": true}"#,
            r#"{"theme": {"preset": "doomsday", "colors": {}}, "themeMigrated": true, "doomsdayTheme": true}"#,
            r#"{"theme": {"preset": "moonshine", "colors": {}}, "themeMigrated": true, "moonshineTheme": true}"#,
        ] {
            fs::write(&file, old).unwrap();
            let loaded = Config::load(dir.path()).unwrap();
            assert_eq!(loaded.theme.preset, "moonlight", "{old}");
            assert!(loaded.theme_migrated && loaded.moonshine_theme && loaded.moonlight_theme);
        }
        let mut chosen = Config::load(dir.path()).unwrap();
        for preset in ["obsidian", "moonshine"] {
            chosen.theme.preset = preset.into();
            chosen.save(dir.path()).unwrap();
            assert_eq!(Config::load(dir.path()).unwrap().theme.preset, preset);
        }
        for kept in [
            r#"{"theme": {"preset": "paper", "colors": {}}}"#,
            r##"{"theme": {"preset": "ember", "colors": {"accent": "#123456"}}}"##,
            r#"{"theme": {"preset": "ember", "colors": {}}, "themeMigrated": true}"#,
            r##"{"theme": {"preset": "moonshine", "colors": {"accent": "#123456"}}, "moonshineTheme": true}"##,
        ] {
            fs::write(&file, kept).unwrap();
            let loaded = Config::load(dir.path()).unwrap();
            assert_ne!(loaded.theme.preset, "moonlight", "{kept}");
            assert!(loaded.moonlight_theme);
        }
    }

    #[test]
    fn the_loading_screen_comes_back_once_and_a_later_skip_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("launcher-config.json");
        fs::write(&file, r#"{"launch": {"skipIntro": true}}"#).unwrap();
        let mut loaded = Config::load(dir.path()).unwrap();
        assert!(!loaded.launch.skip_intro && loaded.loading_screen_shown);
        loaded.launch.skip_intro = true;
        loaded.save(dir.path()).unwrap();
        assert!(Config::load(dir.path()).unwrap().launch.skip_intro);
    }

    #[test]
    fn an_unknown_layout_falls_back_to_the_default_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("launcher-config.json");
        fs::write(&file, r#"{"appearance": {"layout": "focus", "density": "compact"}}"#).unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!((loaded.appearance.layout.as_str(), loaded.appearance.density.as_str()), ("focus", "compact"));
        assert!(loaded.appearance.banner_art);
        assert_eq!(loaded.appearance.open_on, "play");
        for layout in ["", "grid"] {
            fs::write(&file, format!(r#"{{"appearance": {{"layout": "{layout}"}}}}"#)).unwrap();
            assert_eq!(Config::load(dir.path()).unwrap().appearance, Appearance::default(), "{layout}");
        }
        let odd = Config {
            appearance: Appearance { open_on: "Logs".into(), ..Default::default() },
            ..Default::default()
        };
        assert!(odd.validate().is_err());
    }

    #[test]
    fn migrates_legacy_larp_exe_to_runtime_exe() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("larp.exe");
        let runtime = dir.path().join("moonshine-runtime.exe");
        fs::write(&legacy, b"old").unwrap();
        fs::write(&runtime, b"new").unwrap();
        let mut paths = Paths {
            larp_exe: legacy,
            ..Paths::default()
        };
        assert!(migrate_core_exe(&mut paths, None));
        assert_eq!(paths.larp_exe, runtime);

        let vodka = dir.path().join("vodka.exe");
        fs::write(&vodka, b"old").unwrap();
        paths.larp_exe = vodka;
        assert!(migrate_core_exe(&mut paths, None));
        assert_eq!(paths.larp_exe, runtime);
    }

    #[test]
    fn config_round_trips_paths_launch_and_palette() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::initial(dir.path());
        config.launch.resolution = "2560x1440".into();
        config.launch.card_budget = Some(6144);
        config.theme.preset = "paper".into();
        config
            .theme
            .colors
            .insert("accent".into(), "#333333".into());
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        config
            .theme
            .colors
            .insert("accent".into(), "#xyzxyz".into());
        assert!(config.save(dir.path()).is_err());
        assert_eq!(
            Config::load(dir.path()).unwrap().theme.colors["accent"],
            "#333333"
        );
    }

    #[cfg(windows)]
    #[test]
    fn existing_subdir_finds_portable_folders_only_when_present() {
        let install = tempfile::tempdir().unwrap();
        fs::create_dir(install.path().join("cache")).unwrap();
        fs::write(install.path().join("data"), b"").unwrap();

        assert_eq!(
            crate::platform::existing_subdir(install.path(), "cache"),
            Some(install.path().join("cache"))
        );
        assert_eq!(
            crate::platform::existing_subdir(install.path(), "data"),
            None,
            "a file is not a folder"
        );
        assert_eq!(crate::platform::existing_subdir(install.path(), "missing"), None);
        assert_eq!(
            crate::platform::existing_subdir(Path::new(""), "src"),
            None,
            "an unset directory never resolves against the working directory"
        );
    }
}
