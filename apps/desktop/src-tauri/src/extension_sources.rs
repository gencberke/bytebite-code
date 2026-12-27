//! Public sources for extensions, asked only when the user searches one. The
//! request carries the typed text or repository and nothing about this computer.
use crate::background_worker;
use bytebite_code_contracts::{RegistrySearch, RegistryServer, RepositorySkill, SkillRepository};
use bytebite_code_engine::{Engine, NewSkillFile};
use bytebite_code_provider::extensions::valid_server;
use serde::Deserialize;
use std::{path::PathBuf, time::Duration};
use tauri::State;

const REGISTRY: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";
const API: &str = "https://api.github.com/repos";
const RAW: &str = "https://raw.githubusercontent.com";
const MAX_FILES: usize = 200;
const MAX_SKILL: u64 = 10 * 1024 * 1024;
const MAX_SKILLS: usize = 200;
const DOWNLOADS: usize = 8;

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("ByteBite-Code")
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "The connection could not be prepared.".into())
}

async fn read(
    request: reqwest::RequestBuilder,
    limit: u64,
    source: &str,
) -> Result<Vec<u8>, String> {
    let offline = || format!("Could not reach {source}. Check your connection and try again.");
    let mut response = request.send().await.map_err(|_| offline())?;
    match response.status().as_u16() {
        200 => (),
        403 | 429 => {
            return Err(format!(
                "{source} limits requests for now. Try again later."
            ));
        }
        404 => return Err(format!("{source} has nothing public at this address.")),
        _ => return Err(offline()),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| offline())? {
        if (bytes.len() + chunk.len()) as u64 > limit {
            return Err(format!("{source} sent more than the app accepts."));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[derive(Deserialize)]
struct Listing {
    servers: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    server: Server,
}
#[derive(Deserialize)]
struct Server {
    name: String,
    title: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    remotes: Vec<Remote>,
}
#[derive(Deserialize)]
struct Remote {
    #[serde(rename = "type")]
    kind: String,
    url: String,
    #[serde(default)]
    headers: Vec<serde_json::Value>,
}

/// The registry checks the namespace: a domain in reverse, or a GitHub account.
fn publisher(name: &str) -> Option<String> {
    let namespace = name.split_once('/')?.0;
    if let Some(account) = namespace.strip_prefix("io.github.") {
        return Some(format!("github.com/{account}"));
    }
    let parts: Vec<_> = namespace.split('.').rev().collect();
    (parts.len() > 1).then(|| parts.join("."))
}

fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

fn offered(bytes: &[u8]) -> Option<RegistrySearch> {
    let listing: Listing = serde_json::from_slice(bytes).ok()?;
    let mut result = RegistrySearch {
        servers: Vec::new(),
        unsupported: 0,
    };
    for Entry { server } in listing.servers {
        let remote = server.remotes.iter().find(|remote| {
            remote.kind == "streamable-http"
                && remote.headers.is_empty()
                && remote.url.is_ascii()
                && valid_server("server", &remote.url)
        });
        match (publisher(&server.name), remote) {
            (Some(publisher), Some(remote)) => result.servers.push(RegistryServer {
                name: clean(server.title.as_deref().unwrap_or(&server.name), 80),
                publisher: clean(&publisher, 120),
                description: clean(&server.description, 300),
                url: remote.url.clone(),
            }),
            _ => result.unsupported += 1,
        }
    }
    Some(result)
}

#[tauri::command]
pub async fn search_server_registry(query: String) -> Result<RegistrySearch, String> {
    let query = query.trim();
    if query.is_empty() || query.len() > 100 {
        return Err("Search with a shorter name.".into());
    }
    let mut url = reqwest::Url::parse(REGISTRY).expect("a fixed address");
    url.query_pairs_mut()
        .append_pair("search", query)
        .append_pair("version", "latest")
        .append_pair("limit", "50");
    let bytes = read(client()?.get(url), 4 * 1024 * 1024, "The MCP Registry").await?;
    offered(&bytes).ok_or_else(|| "The MCP Registry sent an answer the app cannot read.".into())
}

#[derive(Deserialize)]
struct Tree {
    #[serde(default)]
    truncated: bool,
    tree: Vec<Node>,
}
#[derive(Deserialize)]
struct Node {
    path: String,
    mode: String,
    #[serde(default)]
    size: u64,
}

/// `owner/name`, with an optional branch or tag and folder from a GitHub link.
#[derive(Debug, PartialEq)]
struct Repository {
    name: String,
    reference: String,
    folder: String,
}

fn segment(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && !matches!(text, "." | "..")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn repository(text: &str) -> Option<Repository> {
    let text = text.trim().trim_end_matches('/');
    let text = text.strip_prefix("https://github.com/").unwrap_or(text);
    let mut parts = text.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    let (reference, folder) = match parts.next() {
        None => ("HEAD", String::new()),
        Some("tree") => (parts.next()?, parts.collect::<Vec<_>>().join("/")),
        Some(_) => return None,
    };
    // GitHub also serves a fork's commits here, so a commit does not prove whose it is.
    if reference.len() >= 7 && reference.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let folders = folder.is_empty() || folder.split('/').all(segment);
    (segment(owner) && segment(name) && segment(reference) && folders).then(|| Repository {
        name: format!("{owner}/{name}"),
        reference: reference.into(),
        folder,
    })
}

fn within<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    if folder.is_empty() {
        return Some(path);
    }
    path.strip_prefix(folder)?.strip_prefix('/')
}

/// A repository's published Skills live in `skills`. Other copies are for its own agents.
fn skills(tree: &Tree, folder: &str, repository: &str) -> Vec<RepositorySkill> {
    let paths = || {
        tree.tree.iter().filter_map(|node| {
            let inside = within(&node.path, folder)?;
            let place = inside
                .strip_suffix("SKILL.md")
                .filter(|place| place.is_empty() || place.ends_with('/'))?;
            Some((
                inside,
                &node.path[..node.path.len() - "SKILL.md".len()],
                place,
            ))
        })
    };
    let published = paths().any(|(inside, ..)| inside.starts_with("skills/"));
    let mut found: Vec<_> = paths()
        .filter(|(inside, _, _)| {
            if published {
                inside.starts_with("skills/")
            } else {
                !inside
                    .split('/')
                    .any(|part| part.starts_with('.') || part == "node_modules")
            }
        })
        .map(|(_, path, _)| path.trim_end_matches('/'))
        .map(|path| RepositorySkill {
            name: path
                .rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| repository.rsplit('/').next().unwrap_or(repository))
                .into(),
            path: path.into(),
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
    found.truncate(MAX_SKILLS);
    found
}

async fn tree(name: &str, commit: &str) -> Result<Tree, String> {
    let bytes = read(
        client()?.get(format!("{API}/{name}/git/trees/{commit}?recursive=1")),
        32 * 1024 * 1024,
        "GitHub",
    )
    .await?;
    let tree: Tree =
        serde_json::from_slice(&bytes).map_err(|_| "GitHub sent an answer the app cannot read.")?;
    if tree.truncated {
        return Err(
            "This repository is too large to list. Download the Skill and choose its folder."
                .into(),
        );
    }
    Ok(tree)
}

#[tauri::command]
pub async fn find_repository_skills(repository: String) -> Result<SkillRepository, String> {
    let source = self::repository(&repository)
        .ok_or("Enter a repository as owner/name, or a link to one of its branches.")?;
    let commit = read(
        client()?
            .get(format!(
                "{API}/{}/commits/{}",
                source.name, source.reference
            ))
            .header("Accept", "application/vnd.github.sha"),
        1024,
        "GitHub",
    )
    .await?;
    let commit = String::from_utf8(commit)
        .ok()
        .filter(|commit| commit_id(commit))
        .ok_or("GitHub sent an answer the app cannot read.")?;
    let tree = tree(&source.name, &commit).await?;
    Ok(SkillRepository {
        skills: skills(&tree, &source.folder, &source.name),
        repository: source.name,
        commit,
    })
}

fn commit_id(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Files of one Skill, or why it cannot be added whole.
fn skill_files<'a>(tree: &'a Tree, path: &str) -> Result<Vec<(&'a Node, &'a str)>, String> {
    let mut files = Vec::new();
    let mut size = 0;
    for node in &tree.tree {
        let Some(inside) = within(&node.path, path) else {
            continue;
        };
        match node.mode.as_str() {
            "040000" => continue,
            "100644" | "100755" => (),
            _ => {
                return Err("This Skill contains links. Download it and choose its folder.".into());
            }
        }
        size += node.size;
        files.push((node, inside));
        if files.len() > MAX_FILES || size > MAX_SKILL {
            return Err("This Skill is too large. Download it and choose its folder.".into());
        }
    }
    Ok(files)
}

/// Download one listed Skill at the reviewed commit into the app's library.
#[tauri::command]
pub async fn add_repository_skill(
    engine: State<'_, Engine>,
    repository: String,
    commit: String,
    path: String,
) -> Result<String, String> {
    let (name, files) = download(&repository, &commit, &path).await?;
    let engine = engine.inner().clone();
    background_worker::run("Skill library failed", move || {
        engine.add_skill_files(&name, &files)
    })
    .await?
}

async fn download(
    repository: &str,
    commit: &str,
    path: &str,
) -> Result<(String, Vec<NewSkillFile>), String> {
    let source = self::repository(repository)
        .filter(|source| source.reference == "HEAD" && commit_id(commit))
        .ok_or("Search the repository again.")?;
    let tree = tree(&source.name, commit).await?;
    let skill = skills(&tree, "", &source.name)
        .into_iter()
        .chain(skills(&tree, path, &source.name))
        .find(|skill| skill.path == path)
        .ok_or("Search the repository again.")?;
    let client = client()?;
    let mut waiting = Vec::new();
    for (node, inside) in skill_files(&tree, path)? {
        let mut url = reqwest::Url::parse(RAW).expect("a fixed address");
        url.path_segments_mut()
            .expect("a fixed address")
            .extend(source.name.split('/'))
            .push(commit)
            .extend(node.path.split('/'));
        let (request, size) = (client.get(url), node.size);
        let (path, executable) = (inside.to_owned(), node.mode == "100755");
        waiting.push(async move {
            let bytes = read(request, size, "GitHub").await?;
            if bytes.len() as u64 != size {
                return Err("A file changed while it was downloaded. Try again.".to_owned());
            }
            Ok(NewSkillFile {
                path,
                bytes,
                executable,
            })
        });
    }
    let mut files = Vec::new();
    let mut running = tokio::task::JoinSet::new();
    let mut waiting = waiting.into_iter();
    // Dropping the set on a failure stops the other downloads.
    for next in waiting.by_ref().take(DOWNLOADS) {
        running.spawn(next);
    }
    while let Some(file) = running.join_next().await {
        files.push(file.map_err(|_| "The download stopped. Try again.")??);
        if let Some(next) = waiting.next() {
            running.spawn(next);
        }
    }
    Ok((skill.name, files))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addable_servers_are_offered_with_their_checked_publisher() {
        let result = offered(
            br#"{"servers":[
            {"server":{"name":"io.elevenlabs/mcp","title":"ElevenLabs","description":"Speech","remotes":[{"type":"streamable-http","url":"https://api.us.elevenlabs.io/v1/mcp"}]}},
            {"server":{"name":"io.github.someone/elevenlabs","remotes":[{"type":"streamable-http","url":"https://example.org/mcp"}]}},
            {"server":{"name":"io.github.someone/keyed","remotes":[{"type":"streamable-http","url":"https://example.org/mcp","headers":[{"name":"Authorization"}]}]}},
            {"server":{"name":"io.github.someone/query","remotes":[{"type":"streamable-http","url":"https://example.org/?tools=a"}]}},
            {"server":{"name":"io.github.someone/local"}}
        ]}"#,
        )
        .unwrap();
        let shown: Vec<_> = result
            .servers
            .iter()
            .map(|s| (s.name.as_str(), s.publisher.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("ElevenLabs", "elevenlabs.io"),
                ("io.github.someone/elevenlabs", "github.com/someone")
            ]
        );
        assert_eq!(result.unsupported, 3);
    }

    #[test]
    fn repositories_are_read_from_names_and_links() {
        let named = |text: &str| repository(text).map(|r| (r.name, r.reference, r.folder));
        let expect = |a: &str, b: &str, c: &str| Some((a.into(), b.into(), c.into()));
        assert_eq!(named("a/b"), expect("a/b", "HEAD", ""));
        assert_eq!(
            named("https://github.com/a/b.git/"),
            expect("a/b", "HEAD", "")
        );
        assert_eq!(
            named("https://github.com/a/b/tree/main/skills/x"),
            expect("a/b", "main", "skills/x")
        );
        for refused in [
            "a",
            "a/..",
            "https://example.org/a/b",
            "a/b/tree/main/../x",
            "a/b?x=1",
            "a/b/tree/08a1959f/skills",
        ] {
            assert_eq!(named(refused), None, "{refused}");
        }
    }

    fn tree(paths: &[(&str, &str)]) -> Tree {
        Tree {
            truncated: false,
            tree: paths
                .iter()
                .map(|(path, mode)| Node {
                    path: (*path).into(),
                    mode: (*mode).into(),
                    size: 1,
                })
                .collect(),
        }
    }

    #[test]
    fn published_skills_come_first_and_links_are_refused() {
        let file = "100644";
        let listed = tree(&[
            (".claude/skills/own/SKILL.md", file),
            ("scripts/fixture/SKILL.md", file),
            ("skills/review/SKILL.md", file),
            ("skills/review/run.sh", "100755"),
            ("skills/reviewer/SKILL.md", file),
            ("skills/linked/SKILL.md", file),
            ("skills/linked/notes", "120000"),
        ]);
        let names: Vec<_> = skills(&listed, "", "a/b")
            .into_iter()
            .map(|s| s.path)
            .collect();
        assert_eq!(names, ["skills/linked", "skills/review", "skills/reviewer"]);
        let files = skill_files(&listed, "skills/review").unwrap();
        assert_eq!(
            files.iter().map(|(_, path)| *path).collect::<Vec<_>>(),
            ["SKILL.md", "run.sh"]
        );
        assert!(skill_files(&listed, "skills/linked").is_err());
        let whole = tree(&[("SKILL.md", file), (".agents/skills/own/SKILL.md", file)]);
        let whole = skills(&whole, "", "a/b");
        assert_eq!((whole.len(), whole[0].name.as_str()), (1, "b"));
    }

    /// Reads public services. Run by hand: `cargo test … -- --ignored`.
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn public_sources_answer_in_the_expected_shape() {
        let found = search_server_registry("elevenlabs".into()).await.unwrap();
        assert!(found.servers.iter().any(|s| s.publisher == "elevenlabs.io"));
        let listed = find_repository_skills("heygen-com/hyperframes".into())
            .await
            .unwrap();
        assert!(listed.skills.iter().any(|s| s.path == "skills/hyperframes"));
        let (name, files) = download(&listed.repository, &listed.commit, "skills/hyperframes")
            .await
            .unwrap();
        assert_eq!(name, "hyperframes");
        assert!(
            files
                .iter()
                .any(|f| f.path == "SKILL.md" && !f.bytes.is_empty())
        );
    }
}
