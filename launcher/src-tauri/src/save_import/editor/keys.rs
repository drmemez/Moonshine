//! The save key is not part of Moonshine. The player either lets Moonshine
//! fetch one published file (pinned by commit and SHA-256) or picks that file
//! themselves. Only the four values are kept, after they match a fingerprint
//! that reveals nothing about them. The fetched file is never run or kept.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const SOURCE_URL: &str = "https://raw.githubusercontent.com/alfizari/GTA-6-Save-decrypt/\
ea3b8f4b83cd50c49c253016258994c5e912d7a9/gta6_save_tool.py";
const SOURCE_SHA256: &str = "c3d68ab1112b276d2bb91ceab80ad757e29e5216860b111b9e23ed3574605be4";
const FINGERPRINT: &str = "b988fa760a79070220eefecbf274a5fc549f49d4d983a1d54cb6ac878ec09ebb";
const MAX_FILE: u64 = 256 * 1024;
const STORED: &str = "save-editor-key.json";

#[derive(Clone, PartialEq, Eq)]
pub struct Keys {
    pub key: [u8; 32],
    pub counter: [u8; 16],
    pub inner: [u32; 8],
    pub outer: [u32; 8],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys(..)")
    }
}

#[derive(Serialize, Deserialize)]
struct Stored {
    key: String,
    counter: String,
    inner: Vec<String>,
    outer: Vec<String>,
}

fn fingerprint(k: &Keys) -> String {
    let mut h = Sha256::new();
    h.update(b"save-garage xbox keys v1\0");
    h.update(k.key);
    h.update(k.counter);
    for w in k.inner.iter().chain(&k.outer) {
        h.update(w.to_be_bytes());
    }
    format!("{:x}", h.finalize())
}

fn hex_bytes<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim();
    if s.len() != 2 * N || !s.is_ascii() {
        return None;
    }
    let mut out = [0; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn words(list: impl IntoIterator<Item = String>) -> Option<[u32; 8]> {
    let v: Vec<u32> = list
        .into_iter()
        .map(|w| u32::from_str_radix(w.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok())
        .collect::<Option<_>>()?;
    v.try_into().ok()
}

fn from_script(text: &str) -> Option<Keys> {
    let hexval = |name: &str| {
        let re = regex::Regex::new(&format!(r#"(?m)^{name}\s*=\s*bytes\.fromhex\(\s*"([0-9a-fA-F]+)"\s*\)"#)).ok()?;
        Some(re.captures(text)?.get(1)?.as_str().to_owned())
    };
    let state = |name: &str| {
        let re = regex::Regex::new(&format!(r"(?ms)^{name}\s*=\s*\(([^)]*)\)")).ok()?;
        let body = re.captures(text)?.get(1)?.as_str().to_owned();
        let word = regex::Regex::new(r"0[xX][0-9a-fA-F]{1,8}\b").ok()?;
        words(word.find_iter(&body).map(|m| m.as_str().to_owned()))
    };
    Some(Keys {
        key: hex_bytes(&hexval("SAVE_KEY")?)?,
        counter: hex_bytes(&hexval("INITIAL_COUNTER")?)?,
        inner: state("INNER_STATE")?,
        outer: state("OUTER_STATE")?,
    })
}

/// Keys from the published script (read as text) or from Moonshine's own
/// stored copy. Either way they must match the fingerprint.
pub fn parse(data: &[u8]) -> Result<Keys> {
    ensure!(data.len() as u64 <= MAX_FILE, "That file is too big to be the save key file.");
    let text = String::from_utf8_lossy(data);
    let keys = match serde_json::from_str::<Stored>(&text) {
        Ok(s) => (|| {
            Some(Keys {
                key: hex_bytes(&s.key)?,
                counter: hex_bytes(&s.counter)?,
                inner: words(s.inner)?,
                outer: words(s.outer)?,
            })
        })(),
        Err(_) => from_script(&text),
    }
    .context("No save key was found in that file.")?;
    ensure!(
        fingerprint(&keys) == FINGERPRINT,
        "That file holds other values than the ones the game uses."
    );
    Ok(keys)
}

pub fn stored_path(data_dir: &Path) -> PathBuf {
    data_dir.join(STORED)
}

pub fn load(data_dir: &Path) -> Result<Option<Keys>> {
    match std::fs::read(stored_path(data_dir)) {
        Ok(bytes) => parse(&bytes).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("Reading the save key"),
    }
}

pub fn store(data_dir: &Path, keys: &Keys) -> Result<()> {
    let hex = |b: &[u8]| b.iter().map(|c| format!("{c:02x}")).collect::<String>();
    let stored = Stored {
        key: hex(&keys.key),
        counter: hex(&keys.counter),
        inner: keys.inner.iter().map(|w| format!("{w:08x}")).collect(),
        outer: keys.outer.iter().map(|w| format!("{w:08x}")).collect(),
    };
    let path = stored_path(data_dir);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&stored)?)?;
    std::fs::rename(&tmp, &path).context("Saving the save key")?;
    Ok(())
}

pub fn remove(data_dir: &Path) -> Result<()> {
    match std::fs::remove_file(stored_path(data_dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// The one network request the save editor makes, and only on a click.
pub fn fetch() -> Result<Keys> {
    use std::io::Read;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Moonshine")
        .build()?;
    let response = client
        .get(SOURCE_URL)
        .send()
        .context("Could not reach GitHub. Check your connection, or load the file yourself.")?;
    if !response.status().is_success() {
        bail!("GitHub answered {}. Load the file yourself instead.", response.status());
    }
    let mut body = Vec::new();
    response.take(MAX_FILE + 1).read_to_end(&mut body)?;
    let digest = format!("{:x}", Sha256::digest(&body));
    ensure!(
        digest == SOURCE_SHA256,
        "The downloaded file is not the expected one, so it was not used."
    );
    parse(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_that_do_not_match_the_fingerprint_are_refused() {
        let script = format!(
            "SAVE_KEY = bytes.fromhex(\"{}\")\nINITIAL_COUNTER = bytes.fromhex(\"{}\")\nINNER_STATE = (\n  0x1, 0x2, 0x3, 0x4,\n  0x5, 0x6, 0x7, 0x8)\nOUTER_STATE = (0x1, 0x2, 0x3, 0x4, 0x5, 0x6, 0x7, 0x8)\n",
            "11".repeat(32),
            "22".repeat(16)
        );
        let keys = from_script(&script).expect("script values parse");
        assert_eq!(keys.inner, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(keys.counter, [0x22; 16]);
        assert!(parse(script.as_bytes()).unwrap_err().to_string().contains("other values"));
        assert!(parse(b"nothing here").unwrap_err().to_string().contains("No save key"));
    }

    #[test]
    fn keys_never_show_in_debug_output() {
        let k = Keys { key: [0xAB; 32], counter: [0; 16], inner: [0; 8], outer: [0; 8] };
        assert_eq!(format!("{k:?}"), "Keys(..)");
    }
}
