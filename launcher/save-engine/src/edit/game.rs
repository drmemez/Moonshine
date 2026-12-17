//! What the editor reads from the player's own game install: names from the
//! game's text table and the lists areas build from its data files. Nothing
//! read here is stored with Moonshine; each list is built once per run.

use std::any::Any;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result};

use crate::gamedata::{self, Archive, Exe, cipher::Ciphers};
use crate::story::text::Text;

const DATA: &str = "data.rpf";
const TEXT_ARCHIVE: u64 = 0x8410_e9bb_60b9_8d7e;
const TEXT_FILE: u64 = 0x0691_1816_43ba_ce08;

type Built = Arc<dyn Any + Send + Sync>;

pub struct Game {
    dir: Option<PathBuf>,
    text: OnceLock<Option<Text>>,
    built: Mutex<HashMap<&'static str, Built>>,
}

fn opened() -> &'static Mutex<HashMap<Option<PathBuf>, Arc<Game>>> {
    static OPENED: OnceLock<Mutex<HashMap<Option<PathBuf>, Arc<Game>>>> = OnceLock::new();
    OPENED.get_or_init(Default::default)
}

impl Game {
    /// The game at `dir`, shared by every call in this run. Without a
    /// folder, only what the save itself holds is available.
    pub fn open(dir: Option<&Path>) -> Arc<Game> {
        let key = dir.map(Path::to_path_buf);
        let mut all = opened().lock().unwrap();
        all.entry(key.clone())
            .or_insert_with(|| Arc::new(Game { dir: key, text: OnceLock::new(), built: Mutex::new(HashMap::new()) }))
            .clone()
    }

    pub fn dir(&self) -> Result<&Path> {
        self.dir.as_deref().context("Moonshine needs the game folder for this; set it on the Play page.")
    }

    /// A file inside a nested archive of the game: `archive` (a path under
    /// the game folder), then each nested archive by name hash, then `file`.
    pub fn read(&self, archive: &str, chain: &[u64], file: u64) -> Result<Vec<u8>> {
        gamedata::read_nested(self.dir()?, archive, chain, file)
    }

    /// Opens an archive for listing or several reads.
    pub fn with_archive<T>(&self, archive: &str, f: impl FnOnce(&Archive) -> Result<T>) -> Result<T> {
        let game = self.dir()?;
        let exe = Exe::open(&gamedata::exe_path(game))?;
        let ciphers = Ciphers::load(&exe)?;
        let a = Archive::open(&ciphers, &game.join(archive)).with_context(|| format!("opening {archive}"))?;
        f(&a)
    }

    /// The game's English text, when the game folder is known and readable.
    pub fn text(&self) -> Option<&Text> {
        self.text
            .get_or_init(|| {
                let raw = self.read(DATA, &[TEXT_ARCHIVE], TEXT_FILE).ok()?;
                Text::parse(&raw).ok()
            })
            .as_ref()
    }

    /// The game's text for a label hash.
    pub fn label(&self, hash: u32) -> Option<&str> {
        self.text()?.get(hash)
    }

    /// A list built from the game files once per run and kept.
    pub fn built<T: Any + Send + Sync>(&self, key: &'static str, make: impl FnOnce(&Game) -> Result<T>) -> Result<Arc<T>> {
        if let Some(b) = self.built.lock().unwrap().get(key) {
            return b.clone().downcast::<T>().map_err(|_| anyhow::anyhow!("{key} was built as another type"));
        }
        let made: Arc<T> = Arc::new(make(self)?);
        self.built.lock().unwrap().insert(key, made.clone());
        Ok(made)
    }
}
