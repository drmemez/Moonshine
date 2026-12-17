use super::*;
use crate::Launcher;
use crate::save_import::commands::{change, read};
use sha2::{Digest, Sha256};
use tauri::State;

fn title(data_dir: &Path) -> Result<PathBuf> {
    Ok(crate::config::data_dir(data_dir)?.join(TITLE))
}

fn root(data_dir: &Path) -> Result<PathBuf> {
    crate::config::data_dir(data_dir)
}

#[tauri::command]
pub(crate) async fn save_editor_status(data_dir: PathBuf) -> crate::Reply<Status> {
    read(move || status(&root(&data_dir)?)).await
}

#[tauri::command]
pub(crate) async fn save_editor_fetch_key(data_dir: PathBuf) -> crate::Reply<()> {
    read(move || {
        let keys = fetch_key()?;
        keys::store(&root(&data_dir)?, &keys)
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_editor_load_key(data_dir: PathBuf, path: PathBuf) -> crate::Reply<()> {
    read(move || {
        let meta = fs::metadata(&path)?;
        ensure!(meta.len() <= 256 * 1024, "That file is too big to be the save key file.");
        let keys = keys::parse(&fs::read(&path)?)?;
        keys::store(&root(&data_dir)?, &keys)
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_editor_forget_key(data_dir: PathBuf) -> crate::Reply<()> {
    read(move || keys::remove(&root(&data_dir)?)).await
}

#[tauri::command]
pub(crate) async fn list_editable_saves(data_dir: PathBuf) -> crate::Reply<Vec<EditableSave>> {
    read(move || list(&title(&data_dir)?)).await
}

#[tauri::command]
pub(crate) async fn read_save_for_edit(data_dir: PathBuf, id: String) -> crate::Reply<serde_json::Value> {
    read(move || super::read(&root(&data_dir)?, &title(&data_dir)?, &id)).await
}

#[tauri::command]
pub(crate) async fn save_editor_catalog(data_dir: PathBuf) -> crate::Reply<serde_json::Value> {
    read(move || engine::Engine::locate(&root(&data_dir)?)?.call(serde_json::json!({"op": "catalog"}))).await
}

#[tauri::command]
pub(crate) async fn plan_save_edits(
    data_dir: PathBuf,
    id: String,
    actions: Vec<String>,
    options: serde_json::Value,
) -> crate::Reply<serde_json::Value> {
    read(move || plan(&root(&data_dir)?, &title(&data_dir)?, &id, actions, options)).await
}

#[tauri::command]
pub(crate) async fn apply_save_edits(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    id: String,
    steps: serde_json::Value,
) -> crate::Reply<Applied> {
    change(state, EDIT_BUSY, move || apply(&root(&data_dir)?, &title(&data_dir)?, &id, steps)).await
}

#[tauri::command]
pub(crate) async fn copy_save_to_slot(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    id: String,
    target: String,
) -> crate::Reply<Vec<EditableSave>> {
    change(state, EDIT_BUSY, move || {
        let title = title(&data_dir)?;
        copy_to_slot(&root(&data_dir)?, &title, &id, &target)?;
        list(&title)
    })
    .await
}

#[tauri::command]
pub(crate) async fn delete_story_save(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    id: String,
) -> crate::Reply<Vec<EditableSave>> {
    change(state, EDIT_BUSY, move || {
        let title = title(&data_dir)?;
        delete_save(&title, &id)?;
        list(&title)
    })
    .await
}

#[tauri::command]
pub(crate) async fn read_save_story(data_dir: PathBuf, game_dir: PathBuf, id: String) -> crate::Reply<StoryView> {
    read(move || story_view(&root(&data_dir)?, &title(&data_dir)?, &game_dir, &id)).await
}

/// `skip`: pass the mission up next instead of making `mission` up next.
#[tauri::command]
pub(crate) async fn set_save_story(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    game_dir: PathBuf,
    id: String,
    mission: String,
    skip: bool,
    sides: Option<bool>,
) -> crate::Reply<StoryMoved> {
    let how = if skip { crate::story::Move::Skip } else { crate::story::Move::To };
    let sides = sides.unwrap_or(false);
    change(state, EDIT_BUSY, move || set_story(&root(&data_dir)?, &title(&data_dir)?, &game_dir, &id, &mission, how, sides))
        .await
}

#[tauri::command]
pub(crate) async fn new_story_save(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    game_dir: PathBuf,
    name: String,
    mission: String,
    sides: bool,
    full_world: Option<bool>,
) -> crate::Reply<Vec<crate::save_import::profiles::Profile>> {
    let full = full_world.unwrap_or(false);
    change(state, EDIT_BUSY, move || new_save(&root(&data_dir)?, &title(&data_dir)?, &game_dir, &name, &mission, sides, full)).await
}

#[tauri::command]
pub(crate) async fn list_save_sections(data_dir: PathBuf, id: String) -> crate::Reply<Vec<values::SectionInfo>> {
    read(move || values::sections(&root(&data_dir)?, &title(&data_dir)?, &id)).await
}

#[tauri::command]
pub(crate) async fn find_save_values(
    data_dir: PathBuf,
    id: String,
    section: Option<usize>,
    query: String,
    offset: usize,
) -> crate::Reply<values::Page> {
    read(move || values::values(&root(&data_dir)?, &title(&data_dir)?, &id, section, &query, offset)).await
}

#[tauri::command]
pub(crate) async fn set_save_values(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    id: String,
    edits: Vec<values::ValueEdit>,
) -> crate::Reply<values::ValuesSaved> {
    change(state, EDIT_BUSY, move || values::set_values(&root(&data_dir)?, &title(&data_dir)?, &id, edits)).await
}

#[tauri::command]
pub(crate) async fn list_story_points(data_dir: PathBuf, game_dir: PathBuf) -> crate::Reply<points::Timeline> {
    read(move || points::timeline(&root(&data_dir)?, &title(&data_dir)?, &game_dir)).await
}

#[tauri::command]
pub(crate) async fn import_story_points(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    path: PathBuf,
) -> crate::Reply<usize> {
    change(state, EDIT_BUSY, move || points::import(&title(&data_dir)?, &path)).await
}

#[tauri::command]
pub(crate) async fn remove_story_point(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    id: String,
) -> crate::Reply<Vec<points::Point>> {
    change(state, EDIT_BUSY, move || {
        let title = title(&data_dir)?;
        points::remove(&title, &id)?;
        points::list(&title)
    })
    .await
}

/// A new profile that starts at a story point. It is created inactive, like
/// any new profile; the player switches to it when ready.
#[tauri::command]
pub(crate) async fn start_profile_from_point(
    state: State<'_, Launcher>,
    data_dir: PathBuf,
    id: String,
    name: String,
) -> crate::Reply<Vec<crate::save_import::profiles::Profile>> {
    change(state, EDIT_BUSY, move || {
        let title = title(&data_dir)?;
        crate::save_import::profiles::create_with(&title, &name, |saves| points::fill(&title, &id, saves))
    })
    .await
}

const EDIT_BUSY: &str = "Close the game before editing saves.";

/// The one network request the save editor makes, and only on a click.
fn fetch_key() -> Result<keys::Keys> {
    use std::io::Read;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Moonshine")
        .build()?;
    let response = client
        .get(keys::SOURCE_URL)
        .send()
        .context("Could not reach GitHub. Check your connection, or load the file yourself.")?;
    if !response.status().is_success() {
        bail!("GitHub answered {}. Load the file yourself instead.", response.status());
    }
    let mut body = Vec::new();
    response.take(keys::MAX_FILE + 1).read_to_end(&mut body)?;
    let digest = format!("{:x}", Sha256::digest(&body));
    ensure!(
        digest == keys::SOURCE_SHA256,
        "The downloaded file is not the expected one, so it was not used."
    );
    keys::parse(&body)
}
