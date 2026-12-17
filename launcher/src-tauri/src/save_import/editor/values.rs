//! Every value in a story save, for the editor's All values view: browse the
//! sections, find values by name or by what they hold, and change any one of
//! them in place.

use super::*;
use crate::story::jsav::{game_float, Jsav, Step};
use serde_json::Value;

/// Sections whose meaning is known; the rest are shown by their id.
const NAMES: &[(u32, &str)] = &[
    (0x0635_cbd9, "Stats"),
    (0xd985_1844, "Story flow"),
    (0x8496_351d, "Story tags"),
    (0x5299_e475, "Completion records"),
];

/// The most rows one page sends to the view.
const PAGE: usize = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionInfo {
    index: usize,
    id: String,
    name: Option<&'static str>,
    values: usize,
    size: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    section: usize,
    path: Vec<Step>,
    kind: &'static str,
    value: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    total: usize,
    offset: usize,
    rows: Vec<Row>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueEdit {
    section: usize,
    path: Vec<Step>,
    /// What the player typed; checked against the kind of value it replaces.
    value: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValuesSaved {
    save: Option<EditableSave>,
    backup: String,
    changed: usize,
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "text",
        Value::Array(_) => "list",
        Value::Object(_) => "group",
    }
}

fn leaves(v: &Value) -> usize {
    match v {
        Value::Object(m) => m.values().map(leaves).sum(),
        Value::Array(a) => a.iter().map(leaves).sum(),
        _ => 1,
    }
}

fn open(data_dir: &Path, title: &Path, id: &str) -> Result<Jsav> {
    let (_, jsav, _) = open_jsav(data_dir, title, id)?;
    Jsav::parse(jsav)
}

pub(super) fn sections(data_dir: &Path, title: &Path, id: &str) -> Result<Vec<SectionInfo>> {
    let jsav = open(data_dir, title, id)?;
    jsav.section_ids()
        .into_iter()
        .enumerate()
        .map(|(index, (hash, size))| {
            Ok(SectionInfo {
                index,
                id: format!("{hash:08x}"),
                name: NAMES.iter().find(|(h, _)| *h == hash).map(|(_, n)| *n),
                values: leaves(&jsav.section_at(index)?),
                size,
            })
        })
        .collect()
}

/// What a search matches: a number matches equal numbers; any text matches
/// a key or a text value that contains it.
struct Query {
    text: String,
    number: Option<f64>,
}

impl Query {
    fn new(q: &str) -> Self {
        let text = q.trim().to_lowercase();
        let number = text.replace([',', '_'], "").parse::<f64>().ok();
        Self { text, number }
    }

    fn hits(&self, path: &[Step], v: &Value) -> bool {
        if self.text.is_empty() {
            return true;
        }
        let in_path = || {
            path.iter().any(|s| match s {
                Step::Key(k) => k.to_lowercase().contains(&self.text),
                Step::Index(_) => false,
            })
        };
        match v {
            Value::Number(n) => self.number.is_some_and(|q| n.as_f64().is_some_and(|x| (x - q).abs() < 1e-6)) || in_path(),
            Value::String(s) => s.to_lowercase().contains(&self.text) || in_path(),
            Value::Bool(b) => self.text == b.to_string() || in_path(),
            _ => in_path(),
        }
    }
}

fn walk(v: &Value, section: usize, path: &mut Vec<Step>, q: &Query, page: &mut Page, limit: usize) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                path.push(Step::Key(k.clone()));
                walk(x, section, path, q, page, limit);
                path.pop();
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                path.push(Step::Index(i));
                walk(x, section, path, q, page, limit);
                path.pop();
            }
        }
        _ if q.hits(path, v) => {
            if page.total >= page.offset && page.rows.len() < limit {
                page.rows.push(Row { section, path: path.clone(), kind: kind(v), value: v.clone() });
            }
            page.total += 1;
        }
        _ => {}
    }
}

/// One page of the values in `section` (or every section) that match `query`.
pub(super) fn values(
    data_dir: &Path,
    title: &Path,
    id: &str,
    section: Option<usize>,
    query: &str,
    offset: usize,
) -> Result<Page> {
    let jsav = open(data_dir, title, id)?;
    let q = Query::new(query);
    let mut page = Page { total: 0, offset, rows: Vec::new() };
    let count = jsav.section_ids().len();
    let list: Vec<usize> = match section {
        Some(i) => {
            ensure!(i < count, "The save section is gone.");
            vec![i]
        }
        None => (0..count).collect(),
    };
    for i in list {
        walk(&jsav.section_at(i)?, i, &mut Vec::new(), &q, &mut page, PAGE);
    }
    Ok(page)
}

fn at<'a>(v: &'a Value, path: &[Step]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, step| match step {
        Step::Key(k) => v.get(k),
        Step::Index(i) => v.get(i),
    })
}

/// The JSON text for `typed` in place of `old`, keeping the kind of value
/// and the way the game writes it.
fn text_for(old: &Value, typed: &str) -> Result<String> {
    let typed = typed.trim();
    match old {
        Value::Bool(_) => match typed.to_lowercase().as_str() {
            "true" | "on" | "yes" | "1" => Ok("true".into()),
            "false" | "off" | "no" | "0" => Ok("false".into()),
            _ => bail!("Use true or false for this value."),
        },
        Value::Number(n) if n.is_i64() || n.is_u64() => {
            let clean = typed.replace([',', '_'], "");
            if n.is_u64() && !n.is_i64() {
                let v: u64 = clean.parse().map_err(|_| anyhow::anyhow!("This value takes a whole number."))?;
                Ok(v.to_string())
            } else {
                let v: i64 = clean.parse().map_err(|_| anyhow::anyhow!("This value takes a whole number."))?;
                Ok(v.to_string())
            }
        }
        Value::Number(_) => {
            let v: f32 = typed.replace([',', '_'], "").parse().map_err(|_| anyhow::anyhow!("This value takes a number."))?;
            ensure!(v.is_finite(), "This value takes a number.");
            Ok(game_float(v))
        }
        Value::String(_) => Ok(serde_json::to_string(typed)?),
        _ => bail!("Only single values can be changed."),
    }
}

pub(super) fn set_values(data_dir: &Path, title: &Path, id: &str, edits: Vec<ValueEdit>) -> Result<ValuesSaved> {
    ensure!(!edits.is_empty(), "There are no changes to save.");
    let (raw, jsav, keys) = open_jsav(data_dir, title, id)?;
    let header = container::parse_header(&raw)?;
    let mut jsav = Jsav::parse(jsav)?;
    let mut changed = 0;
    for edit in &edits {
        let section = jsav.section_at(edit.section)?;
        let old = at(&section, &edit.path).context("That value is not in the save.")?;
        let text = text_for(old, &edit.value)?;
        if serde_json::from_str::<Value>(&text)? == *old {
            continue;
        }
        jsav.replace_at(edit.section, &edit.path, &text)?;
        changed += 1;
    }
    ensure!(changed > 0, "Those values are already set.");
    jsav.repad();
    let asav = container::reseal(&jsav.into_bytes(), &raw, &keys, &header.title, header.percent.unwrap_or(0.0))?;
    let slot = id.rsplit('/').next().unwrap_or(id).to_owned();
    let backup = backup::snapshot(title, Reason::Edit(slot))?;
    commit(&container_of(title, id)?, &asav, &keys)?;
    let save = list(title)?.into_iter().find(|s| s.id == id);
    Ok(ValuesSaved { save, backup: backup.id, changed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_keep_their_kind() {
        assert_eq!(text_for(&serde_json::json!(5), " 1,000 ").unwrap(), "1000");
        assert_eq!(text_for(&serde_json::json!(-5), "-7").unwrap(), "-7");
        assert!(text_for(&serde_json::json!(5), "1.5").is_err());
        assert_eq!(text_for(&serde_json::json!(1.5), "2.25").unwrap(), "2.25");
        assert_eq!(text_for(&serde_json::json!(true), "off").unwrap(), "false");
        assert!(text_for(&serde_json::json!(true), "maybe").is_err());
        assert_eq!(text_for(&serde_json::json!("a"), "say \"hi\"").unwrap(), r#""say \"hi\"""#);
        assert!(text_for(&serde_json::json!([1]), "2").is_err());
        assert!(text_for(&Value::Null, "2").is_err());
    }

    #[test]
    fn searches_match_numbers_keys_and_text() {
        let q = Query::new("1,500");
        assert!(q.hits(&[], &serde_json::json!(1500)));
        assert!(!q.hits(&[], &serde_json::json!(150)));
        let q = Query::new("0x7a47");
        assert!(q.hits(&[Step::Key("$0x7a47cb05".into())], &serde_json::json!(3)));
        assert!(Query::new("").hits(&[], &serde_json::json!(null)));
        assert!(Query::new("ab").hits(&[], &serde_json::json!("xABy")));
    }
}
