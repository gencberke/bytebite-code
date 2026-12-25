//! The user's own New session scenes: JSON files in one fixed folder of the application's data
//! (D-98). The host hands over their text and never interprets it; the renderer checks each file.
use bytebite_code_contracts::{CustomSceneFile, CustomScenes};
use std::{fs, io::Read, path::PathBuf};
use tauri::State;

const MOST_FILES: usize = 50;
const MOST_BYTES: u64 = 256 * 1024;
const UNAVAILABLE: &str = "The scenes folder is unavailable.";

/// The folder, or nothing when the application's data directory could not be located.
pub(crate) struct SceneFolder(pub(crate) Option<PathBuf>);

#[tauri::command]
pub(crate) async fn read_custom_scenes(
    folder: State<'_, SceneFolder>,
) -> Result<CustomScenes, String> {
    let folder = folder.0.clone().ok_or(UNAVAILABLE)?;
    crate::background_worker::run(UNAVAILABLE, move || read(folder)).await?
}

#[tauri::command]
pub(crate) async fn open_scenes_folder(folder: State<'_, SceneFolder>) -> Result<(), String> {
    let folder = folder.0.clone().ok_or(UNAVAILABLE)?;
    let created = folder.clone();
    crate::background_worker::run(UNAVAILABLE, move || fs::create_dir_all(created))
        .await?
        .map_err(|_| "The scenes folder could not be created.")?;
    crate::folder_window::open(folder).await
}

/// The folder's JSON files by name. A folder nobody has made yet holds none. Links and anything
/// else that is not an ordinary file are passed over.
fn read(folder: PathBuf) -> Result<CustomScenes, String> {
    let mut names = match fs::read_dir(&folder) {
        Ok(entries) => entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.') && name.ends_with(".json"))
            .collect::<Vec<_>>(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return Err("The scenes folder could not be read.".into()),
    };
    names.sort();
    names.truncate(MOST_FILES);
    let files = names
        .into_iter()
        .map(|file| {
            let (text, error) = match text(folder.join(&file)) {
                Ok(text) => (text, None),
                Err(error) => (String::new(), Some(error)),
            };
            CustomSceneFile { file, text, error }
        })
        .collect();
    Ok(CustomScenes {
        folder: folder.to_string_lossy().into_owned(),
        files,
    })
}

fn text(path: PathBuf) -> Result<String, String> {
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(MOST_BYTES + 1).read_to_string(&mut text))
        .map_err(|_| "could not be read as text")?;
    if text.len() as u64 > MOST_BYTES {
        return Err("is larger than 256 KB".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_folders_own_json_files_are_read_and_a_large_one_is_refused() {
        let root = std::env::temp_dir().join(format!("bytebite-scenes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = root.join("scenes");
        assert!(read(folder.clone()).unwrap().files.is_empty());

        fs::create_dir_all(folder.join("folder.json")).unwrap();
        fs::write(root.join("secret.json"), "secret").unwrap();
        fs::write(folder.join("b.json"), "{}").unwrap();
        fs::write(folder.join("notes.txt"), "no").unwrap();
        fs::write(folder.join(".hidden.json"), "no").unwrap();
        fs::write(folder.join("a.json"), vec![b' '; MOST_BYTES as usize + 1]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("secret.json"), folder.join("link.json")).unwrap();

        let files = read(folder).unwrap().files;
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            files,
            [
                CustomSceneFile {
                    file: "a.json".into(),
                    text: String::new(),
                    error: Some("is larger than 256 KB".into()),
                },
                CustomSceneFile {
                    file: "b.json".into(),
                    text: "{}".into(),
                    error: None,
                }
            ]
        );
    }
}
