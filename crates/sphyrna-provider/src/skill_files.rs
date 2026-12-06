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

/// At most `limit` bytes of a regular file, read from the one opened handle.
pub fn read_bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn read_skill(path: &Path, folder: &str) -> Option<SkillFile> {
    // A link is followed, as the providers follow it; the listed path stays
    // the one inside the root.
    let bytes = read_bounded(path, MAX_FRONT_MATTER_BYTES)?;
    let text = String::from_utf8_lossy(&bytes);
    let front = front_matter(&text);
    let field = |key: &str| front.as_deref().and_then(|front| scalar(front, key));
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

fn is_fence(line: &str) -> bool {
    line.trim_end() == "---"
}

/// The lines between a first-line `---` and the next line that is only
/// `---`; a byte order mark and trailing spaces are allowed.
fn front_matter(text: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    if !is_fence(lines.next()?) {
        return None;
    }
    let mut front = Vec::new();
    for line in lines {
        if is_fence(line) {
            return Some(front.join("\n"));
        }
        front.push(line);
    }
    None
}

/// A top-level `key: value` line. A quoted value ends at its closing quote;
/// an unquoted one at a ` #` comment.
fn scalar(front: &str, key: &str) -> Option<String> {
    front.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        for quote in ['"', '\''] {
            if let Some(rest) = value.strip_prefix(quote) {
                return Some(rest.split(quote).next().unwrap_or_default().to_owned());
            }
        }
        Some(
            value
                .split(" #")
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned(),
        )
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

    #[test]
    fn front_matter_allows_a_mark_and_spaces_and_needs_its_own_closing_line() {
        let read = |text: &str| front_matter(text).map(|front| scalar(&front, "name"));
        assert_eq!(
            read("\u{feff}---  \r\nname: marked\r\n---  \r\nBody"),
            Some(Some("marked".into()))
        );
        // `---more` does not close the front matter, and a body rule is not
        // front matter when the file does not open with one.
        let front = front_matter("---\nname: a\n---more\nuser-invocable: false\n---\n");
        assert_eq!(
            front
                .and_then(|front| scalar(&front, "user-invocable"))
                .as_deref(),
            Some("false")
        );
        assert_eq!(read("Body\n---\nname: rule\n---\n"), None);
        assert_eq!(read("---\nname: open\n"), None);
        // A quoted value keeps a ` #` inside its quotes.
        let front = front_matter("---\nname: \"c# #1\" # comment\nflag: on # yes\n---\n").unwrap();
        assert_eq!(scalar(&front, "name").as_deref(), Some("c# #1"));
        assert_eq!(scalar(&front, "flag").as_deref(), Some("on"));
    }

    #[test]
    fn a_long_skill_file_is_read_only_up_to_its_bound() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("SKILL.md");
        std::fs::write(&path, vec![b'x'; 100_000]).unwrap();
        assert_eq!(read_bounded(&path, 1_024).unwrap().len(), 1_024);
        assert!(read_bounded(root.path(), 1_024).is_none());
    }
}
