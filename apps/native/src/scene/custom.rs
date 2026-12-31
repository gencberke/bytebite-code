//! Only enumerated JSON files from the profile are eligible. A saved scene name
//! is a lookup key, never a path or a command.
use super::{
    definition::{SceneDefinition, parse_scene},
    shapes::ShapeSheet,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::Path,
    sync::{Arc, OnceLock},
};

const MAX_FILES: usize = 50;
const MAX_BYTES: u64 = 256 * 1024;

pub struct Drawing {
    pub definition: SceneDefinition,
    pub sheet: OnceLock<ShapeSheet>,
    text: String,
}

#[derive(Default)]
pub struct Catalog {
    pub names: Vec<(String, String)>,
    pub drawings: BTreeMap<String, Arc<Drawing>>,
    pub problems: Vec<String>,
}

pub fn directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || linked(&metadata) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.is_symlink()
}

fn names(folder: &Path) -> io::Result<BTreeSet<String>> {
    let mut result = BTreeSet::new();
    match directory(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(result),
        other => other?,
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') || !name.ends_with(".json") || !entry.file_type()?.is_file() {
            continue;
        }
        result.insert(name);
        if result.len() > MAX_FILES {
            result.pop_last();
        }
    }
    Ok(result)
}

fn read(folder: &Path, name: &str) -> io::Result<String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    directory(folder)?;
    let file = options.open(folder.join(name))?;
    let info = file.metadata()?;
    if !info.is_file() || linked(&info) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    Ok(text)
}

impl Catalog {
    /// Whether both list the same scenes and problems. `load` keeps the drawing of an unchanged
    /// file.
    pub fn same(&self, other: &Self) -> bool {
        self.names == other.names
            && self.problems == other.problems
            && self
                .drawings
                .values()
                .zip(other.drawings.values())
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub fn load(&self, folder: &Path) -> Self {
        let mut next = Self::default();
        let Ok(files) = names(folder) else {
            next.problems
                .push("The scenes folder could not be read.".into());
            return next;
        };
        for file in files {
            match self.drawing(folder, &file) {
                Ok(drawing) => {
                    let label = drawing
                        .definition
                        .name
                        .as_deref()
                        .unwrap_or_else(|| file.strip_suffix(".json").unwrap_or(&file))
                        .to_owned();
                    next.names.push((file.clone(), label));
                    next.drawings.insert(file, drawing);
                }
                Err(error) => next.problems.push(format!(
                    "{file}: {}",
                    error.chars().take(200).collect::<String>()
                )),
            }
        }
        next
    }

    fn drawing(&self, folder: &Path, file: &str) -> Result<Arc<Drawing>, String> {
        let text = read(folder, file).map_err(|_| "could not be read as text")?;
        if text.len() as u64 > MAX_BYTES {
            return Err("is larger than 256 KB".into());
        }
        if let Some(known) = self
            .drawings
            .get(file)
            .filter(|drawing| drawing.text == text)
        {
            return Ok(known.clone());
        }
        Ok(Arc::new(Drawing {
            definition: parse_scene(&text)?,
            text,
            sheet: OnceLock::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const OCEAN: &str = include_str!("../../../desktop/src/components/brand/scenes/ocean.json");

    #[test]
    fn checks_data_and_reloads_only_changed_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        fs::write(folder.join("good.json"), OCEAN).unwrap();
        fs::write(folder.join(".hidden.json"), OCEAN).unwrap();
        fs::write(
            folder.join("large.json"),
            " ".repeat(MAX_BYTES as usize + 1),
        )
        .unwrap();
        fs::write(folder.join("bad.json"), "alert(1)").unwrap();
        let catalog = Catalog::default().load(folder);
        assert_eq!(catalog.names.len(), 1);
        assert_eq!(catalog.problems.len(), 2);
        let again = catalog.load(folder);
        assert!(again.same(&catalog));
        assert!(Arc::ptr_eq(
            &catalog.drawings["good.json"],
            &again.drawings["good.json"]
        ));
        let mut scene: serde_json::Value = serde_json::from_str(OCEAN).unwrap();
        scene["cast"][0]["course"]["period"] = serde_json::json!(0);
        fs::write(folder.join("good.json"), scene.to_string()).unwrap();
        let broken = again.load(folder);
        assert!(broken.drawings.is_empty() && !broken.same(&again));
    }

    #[cfg(unix)]
    #[test]
    fn skips_links_and_never_reads_a_linked_directory() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        fs::write(folder.join("target"), OCEAN).unwrap();
        symlink(folder.join("target"), folder.join("borrowed.json")).unwrap();
        assert!(Catalog::default().load(folder).names.is_empty());
        symlink(folder, folder.join("scenes")).unwrap();
        assert!(
            !Catalog::default()
                .load(&folder.join("scenes"))
                .problems
                .is_empty()
        );
    }
}
