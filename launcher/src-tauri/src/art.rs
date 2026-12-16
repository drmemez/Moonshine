//! The game's own key art for the Play page, read from the player's game
//! folder each time. Nothing of the game ships with Moonshine.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// The Xbox package's splash, then its square tile.
const NAMES: [&str; 2] = ["xbs_splash.png", "xbs_logo_480.png"];
const LIMIT: u64 = 16 << 20;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The first PNG found, or no bytes when the folder has none.
pub fn read(game_dir: &Path) -> Vec<u8> {
    NAMES.iter().find_map(|name| png(&game_dir.join(name))).unwrap_or_default()
}

fn png(path: &Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= LIMIT && bytes.starts_with(PNG)).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_splash_first_and_only_real_pngs() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(dir.path()).is_empty());
        std::fs::write(dir.path().join("xbs_logo_480.png"), [PNG, b"tile"].concat()).unwrap();
        assert!(read(dir.path()).ends_with(b"tile"));
        std::fs::write(dir.path().join("xbs_splash.png"), b"not a png").unwrap();
        assert!(read(dir.path()).ends_with(b"tile"));
        std::fs::write(dir.path().join("xbs_splash.png"), [PNG, b"splash"].concat()).unwrap();
        assert!(read(dir.path()).ends_with(b"splash"));
    }
}
