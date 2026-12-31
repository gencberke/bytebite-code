//! Tauri binds the shared catalog to the local Skill library.
use crate::background_worker;
use bytebite_code_contracts::{RegistrySearch, SkillRepository};
use bytebite_code_desktop_platform::extension_sources;
use bytebite_code_engine::Engine;
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub async fn search_server_registry(query: String) -> Result<RegistrySearch, String> {
    extension_sources::search_server_registry(query).await
}

#[tauri::command]
pub async fn find_repository_skills(repository: String) -> Result<SkillRepository, String> {
    extension_sources::find_repository_skills(repository).await
}

/// Download one listed Skill at the reviewed commit into the app's library.
#[tauri::command]
pub async fn add_repository_skill(
    engine: State<'_, Engine>,
    repository: String,
    commit: String,
    path: String,
) -> Result<String, String> {
    let (name, files) = extension_sources::download(&repository, &commit, &path).await?;
    let engine = engine.inner().clone();
    background_worker::run("Skill library failed", move || {
        engine.add_skill_files(&name, &files)
    })
    .await?
}

/// Add the folder the user picked in the system dialog.
#[tauri::command]
pub async fn add_skill_folder(engine: State<'_, Engine>, folder: String) -> Result<String, String> {
    let engine = engine.inner().clone();
    background_worker::run("Skill library failed", move || {
        engine.add_skill_folder(&PathBuf::from(folder))
    })
    .await?
}
