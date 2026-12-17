//! Reads data straight out of the player's own game files: the RPF9 archives
//! and the binary metadata inside them. Nothing read here is stored or shipped
//! with Moonshine; the cipher tables come from the player's own executable.

pub(crate) mod cipher;
pub(crate) mod exe;
pub(crate) mod pso;
pub(crate) mod rpf;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub(crate) use exe::Exe;
pub(crate) use rpf::Archive;

pub(crate) const EXE_NAME: &str = "game_scarlett_master.exe";

/// The game executable inside a game folder.
pub(crate) fn exe_path(game: &Path) -> PathBuf {
    game.join(EXE_NAME)
}

/// Opens `archive` (a path under the game folder), then each nested archive in
/// `chain` by name hash, and reads the file `file` from the innermost one.
pub(crate) fn read_nested(game: &Path, archive: &str, chain: &[u64], file: u64) -> Result<Vec<u8>> {
    let exe = Exe::open(&exe_path(game))?;
    let ciphers = cipher::Ciphers::load(&exe)?;
    let mut a = Archive::open(&ciphers, &game.join(archive))
        .with_context(|| format!("opening {archive}"))?;
    for &h in chain {
        a = a.nested(h).with_context(|| format!("opening archive {h:016x} in {archive}"))?;
    }
    a.read(file).with_context(|| format!("reading {file:016x} from {archive}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORY: &str = "pack/story000/story000.rpf";
    const SCRIPT: &str = "pack/story000/story000_script.rpf";
    const FLOW_ARCHIVE: u64 = 0x98b2_64c8_80a6_3667;
    const FLOW_GRAPH: u64 = 0xa47f_f4c9_87bc_8103;
    const CONTENT_ARCHIVE: u64 = 0x7f57_d08a_a7bc_5701;
    const CONTENT_DB: u64 = 0x2df2_f920_4443_fc32;

    fn game() -> Option<PathBuf> {
        std::env::var_os("MOONSHINE_GAME_DIR").map(PathBuf::from)
    }

    #[test]
    #[ignore = "needs the game files (MOONSHINE_GAME_DIR)"]
    fn reads_the_story_graph_from_the_game() {
        let Some(game) = game() else { return };
        let db = read_nested(&game, SCRIPT, &[CONTENT_ARCHIVE], CONTENT_DB).unwrap();
        assert_eq!(db.len(), 672_576);
        let raw = read_nested(&game, STORY, &[FLOW_ARCHIVE], FLOW_GRAPH).unwrap();
        let doc = pso::Doc::parse(&raw).unwrap();
        let root = doc.root(0xbddc_5950).unwrap();
        let nodes = root["e492ee45"].as_object().unwrap();
        assert_eq!(nodes.len(), 13_339);
        let mut links = 0;
        for n in nodes.values() {
            for ab in n["d9000d42"]["dfa67420"].as_object().unwrap().values() {
                for side in ["50c89589", "d8cbfcd9"] {
                    for id in ab[side].as_array().unwrap() {
                        assert!(nodes.contains_key(&id.to_string()), "dangling link {id}");
                        links += 1;
                    }
                }
            }
        }
        assert_eq!(links, 21_351);
    }
}
