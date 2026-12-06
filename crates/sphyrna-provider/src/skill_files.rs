//! Skill folders on disk (GEN-75). Discovery only marks which entries of a
//! provider's own list are Skills and supplies their file and source; the
//! running provider decides which entries exist.
use std::path::{Path, PathBuf};

/// One `<root>/<folder>/SKILL.md` and what its front matter says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillFile {
    pub name: String,
    pub path: PathBuf,
    /// `disable-model-invocation: true`: only the user may start it.
    pub user_invocation_only: bool,
    /// `user-invocable: false`: the user may not start it.
    pub hidden_from_user: bool,
}

const MAX_SKILLS: usize = 1_000;
const MAX_FRONT_MATTER_BYTES: u64 = 64 * 1024;

/// The Skills directly under `root`, sorted by name. A folder without a
/// readable `SKILL.md` is skipped; a missing root has none.
pub fn skills_in(root: &Path) -> Vec<SkillFile> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut skills: Vec<SkillFile> = entries
        .filter_map(Result::ok)
        .take(MAX_SKILLS)
        .filter_map(|entry| {
            let path = entry.path().join("SKILL.md");
            let folder = entry.file_name().to_string_lossy().into_owned();
            read_skill(&path, &folder)
        })
        .collect();
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

fn read_skill(path: &Path, folder: &str) -> Option<SkillFile> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let text = if metadata.len() > MAX_FRONT_MATTER_BYTES {
        use std::io::Read;
        let mut buffer = vec![0; MAX_FRONT_MATTER_BYTES as usize];
        let read = std::fs::File::open(path).ok()?.read(&mut buffer).ok()?;
        buffer.truncate(read);
        String::from_utf8_lossy(&buffer).into_owned()
    } else {
        std::fs::read_to_string(path).ok()?
    };
    let front = front_matter(&text);
    let field = |key: &str| front.and_then(|front| scalar(front, key));
    let name = field("name")
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| folder.to_owned());
    Some(SkillFile {
        name,
        path: path.to_path_buf(),
        user_invocation_only: field("disable-model-invocation")
            .as_deref()
            .and_then(boolean)
            == Some(true),
        hidden_from_user: field("user-invocable").as_deref().and_then(boolean) == Some(false),
    })
}

fn front_matter(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    let end = rest.find("\n---")?;
    Some(&rest[..end])
}

/// A top-level `key: value` line, unquoted.
fn scalar(front: &str, key: &str) -> Option<String> {
    front.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?;
        let value = value.split(" #").next().unwrap_or_default().trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value);
        Some(value.to_owned())
    })
}

/// YAML 1.1 booleans, as Claude Code accepts them.
fn boolean(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "y" | "1" => Some(true),
        "false" | "no" | "off" | "n" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_names_and_flags_a_skill_and_a_folder_name_is_the_fallback() {
        let root = tempfile::tempdir().unwrap();
        let write = |folder: &str, body: &str| {
            std::fs::create_dir_all(root.path().join(folder)).unwrap();
            std::fs::write(root.path().join(folder).join("SKILL.md"), body).unwrap();
        };
        write(
            "review",
            "---\nname: code-review\ndescription: x\ndisable-model-invocation: yes\n---\nBody",
        );
        write("plain", "No front matter");
        write("agent-only", "---\nuser-invocable: false\n---\n");
        std::fs::create_dir_all(root.path().join("empty")).unwrap();
        let skills = skills_in(root.path());
        let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
        assert_eq!(names, ["agent-only", "code-review", "plain"]);
        assert!(skills[1].user_invocation_only);
        assert!(skills[0].hidden_from_user);
        assert!(!skills[2].user_invocation_only && !skills[2].hidden_from_user);
        assert!(skills_in(&root.path().join("missing")).is_empty());
    }
}
