//! Installed searches match a single declaration, even when one product
//! groups several projects or accounts. Management keeps the whole product.
use super::*;

#[derive(Default, PartialEq)]
pub(super) struct LibraryFilter {
    // None includes every project. An empty ID selects only profile defaults.
    pub project: Option<String>,
    pub harness: Option<String>,
    pub kind: Option<ExtensionKind>,
}

pub(super) struct CommandOpening {
    pub project: String,
    pub harness: String,
    pub missed: Option<String>,
}

pub(super) fn kind_name(kind: ExtensionKind) -> &'static str {
    match kind {
        ExtensionKind::McpServer => "MCP server",
        ExtensionKind::Plugin => "Plugin",
        ExtensionKind::Skill => "Skill",
    }
}

pub(super) fn kind_order(kind: ExtensionKind) -> usize {
    match kind {
        ExtensionKind::Plugin => 0,
        ExtensionKind::McpServer => 1,
        ExtensionKind::Skill => 2,
    }
}

// Share the potentially long list of accounts across all entries in a file.
// This index lives only as long as the inventory it describes.
pub(super) struct SearchFile {
    target: String,
    entries: Vec<String>,
}

impl SearchFile {
    pub fn new(file: &ExtensionFile, scope: &str, readers: impl Iterator<Item = String>) -> Self {
        let readers = readers.collect::<Vec<_>>().join(", ");
        Self {
            target: format!("{} {scope} · {readers}", file.source).to_lowercase(),
            entries: file
                .entries
                .iter()
                .map(|e| format!("{} {}", e.name, kind_name(e.kind)).to_lowercase())
                .collect(),
        }
    }

    fn contains(&self, index: usize, query: &str) -> bool {
        let entry = &self.entries[index];
        entry.contains(query)
            || self.target.contains(query)
            || query.match_indices(' ').any(|(i, _)| {
                entry.ends_with(&query[..i]) && self.target.starts_with(&query[i + 1..])
            })
    }
}

impl LibraryFilter {
    pub fn matches(
        &self,
        file: &ExtensionFile,
        index: usize,
        product: &Product,
        query: &str,
        search: &SearchFile,
    ) -> bool {
        self.kind.is_none_or(|kind| kind == product.kind)
            && self
                .project
                .as_ref()
                .is_none_or(|id| file.project_id.as_ref().is_none_or(|project| project == id))
            && self
                .harness
                .as_ref()
                .is_none_or(|id| file.instances.contains(id))
            && (query.is_empty()
                || product.search_name.contains(query)
                || search.contains(index, query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_project_includes_defaults_but_keeps_account_and_kind_constraints() {
        let mut file: ExtensionFile = serde_json::from_value(serde_json::json!({
            "id": "source", "instances": ["work"], "source": "config.toml",
            "revision": "r", "owners": [], "library": false,
            "entries": [{"kind":"mcpServer", "name":"issues", "plain":false}]
        }))
        .unwrap();
        let mut filter = LibraryFilter {
            project: Some("app".into()),
            harness: Some("work".into()),
            kind: Some(ExtensionKind::McpServer),
        };
        let products = access::group(&ExtensionInventory {
            files: vec![file.clone()],
            ..Default::default()
        });
        let search = SearchFile::new(
            &file,
            "Profile defaults",
            std::iter::once("Codex · Team".into()),
        );
        let matches = |filter: &LibraryFilter, file: &ExtensionFile, query: &str| {
            filter.matches(file, 0, &products[0], query, &search)
        };
        assert!(matches(&filter, &file, "mcp server"));
        assert!(matches(&filter, &file, "server config.toml"));
        assert!(matches(&filter, &file, "team"));
        file.project_id = Some("other".into());
        assert!(!matches(&filter, &file, "issues"));
        file.project_id = Some("app".into());
        assert!(matches(&filter, &file, "config.toml"));
        filter.project = Some(String::new());
        assert!(!matches(&filter, &file, ""));
        file.project_id = None;
        filter.harness = Some("personal".into());
        assert!(!matches(&filter, &file, "team"));
        filter.harness = None;
        filter.kind = Some(ExtensionKind::Skill);
        assert!(!matches(&filter, &file, "mcp server"));
    }
}
