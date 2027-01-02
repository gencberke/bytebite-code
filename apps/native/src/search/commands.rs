//! Window commands are bound to the project, session and turn shown when
//! the palette opened. The host rechecks these identities before acting.
use crate::preferences::Page;
use bytebite_code_contracts::{AppearanceMode, Project, SessionSummary};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    Waiting(String),
    NewSession,
    Project(String),
    AddProject,
    Stop(String),
    Find,
    Changes,
    Files,
    Rename,
    Pin(bool),
    Unread(bool),
    Fork(String),
    Promote(String),
    CopySession,
    CopyThread(String),
    Archive,
    Delete,
    Settings(Option<Page>),
    Theme(AppearanceMode),
    ToggleSidebar,
    Sidebar(bool),
    Shortcuts,
}

impl PaletteAction {
    /// A peer reader has no authority to act on the parked local editor.
    pub fn window_command(&self) -> bool {
        matches!(
            self,
            Self::Settings(_)
                | Self::Theme(_)
                | Self::ToggleSidebar
                | Self::Sidebar(_)
                | Self::Shortcuts
        )
    }
}

#[derive(Clone, Debug)]
pub(super) struct Spec {
    pub action: PaletteAction,
    pub label: String,
    pub detail: String,
    pub keywords: &'static str,
    pub icon: &'static str,
    pub shortcut: Option<String>,
    pub suggested: bool,
}

impl Spec {
    fn new(
        action: PaletteAction,
        label: impl Into<String>,
        icon: &'static str,
        keywords: &'static str,
    ) -> Self {
        use PaletteAction::*;
        let key = match &action {
            Waiting(_) => "J",
            NewSession => "N",
            Find => "F",
            Settings(None) => ",",
            ToggleSidebar => "B",
            Sidebar(false) => "1",
            Sidebar(true) => "2",
            Shortcuts => "/",
            _ => "",
        };
        let mac = cfg!(target_os = "macos");
        let shortcut = match &action {
            Changes => Some(if mac { "⇧⌘D" } else { "Ctrl+Shift+D" }.into()),
            Stop(_) => Some("Esc Esc".into()),
            _ if key.is_empty() => None,
            _ => Some(format!("{}{key}", if mac { "⌘" } else { "Ctrl+" })),
        };
        let suggested = matches!(
            action,
            Waiting(_) | NewSession | AddProject | Settings(None) | Shortcuts
        );
        Self {
            action,
            label: label.into(),
            detail: String::new(),
            keywords,
            icon,
            shortcut,
            suggested,
        }
    }
    fn detail(mut self, detail: &str) -> Self {
        self.detail = detail.into();
        self
    }
}

pub(super) fn commands(
    projects: &[Project],
    waiting: Option<&SessionSummary>,
    active: Option<&SessionSummary>,
    turn: Option<String>,
    fork: Option<String>,
    mode: AppearanceMode,
) -> Vec<Spec> {
    use PaletteAction::*;
    let mut list = Vec::new();
    if let Some(s) = waiting {
        list.push(
            Spec::new(
                Waiting(s.id.clone()),
                "Go to the next session that needs you",
                "bell",
                "waiting approval question attention",
            )
            .detail(&s.title),
        );
    }
    list.push(Spec::new(
        NewSession,
        "New session",
        "square-pen",
        "start chat create",
    ));
    let mut ordered: Vec<_> = projects.iter().collect();
    ordered.sort_by_key(|p| (!p.pinned, p.position));
    for p in ordered {
        list.push(Spec::new(
            Project(p.id.clone()),
            format!("New session in {}", p.name),
            "folder",
            "start chat create project",
        ));
    }
    list.push(Spec::new(
        AddProject,
        "Add project",
        "folder-plus",
        "open folder repository",
    ));
    if let Some(s) = active {
        if let Some(id) = turn {
            list.push(
                Spec::new(
                    Stop(id),
                    "Stop the running turn",
                    "stop-circle",
                    "cancel interrupt",
                )
                .detail(&s.title),
            );
        }
        list.push(Spec::new(Find, "Find in session", "search", "search text").detail(&s.title));
        list.push(Spec::new(
            Changes,
            "Show or hide changes",
            "compare",
            "diff git panel toggle",
        ));
        list.push(Spec::new(
            Files,
            "Browse files",
            "file-document",
            "open file panel explorer",
        ));
        if s.delegated_by.is_none() {
            let mut row = |action, label: &str, icon| {
                list.push(Spec::new(action, label, icon, "session").detail(&s.title))
            };
            row(Rename, "Rename", "pencil");
            row(
                Pin(!s.pinned),
                if s.pinned { "Unpin" } else { "Pin" },
                if s.pinned { "unpin" } else { "pin" },
            );
            row(
                Unread(!s.unread),
                if s.unread {
                    "Mark as read"
                } else {
                    "Mark as unread"
                },
                "mail",
            );
            if let Some(point) = fork {
                row(Fork(point), "Fork", "branch-alt");
            }
            if s.project_id.is_none() {
                row(
                    Promote(s.workspace.clone()),
                    "Make this folder a project",
                    "folder-plus",
                );
            }
            row(CopySession, "Copy session ID", "copy");
            if let Some(id) = s
                .provider_conversation_reference
                .as_ref()
                .filter(|id| !id.is_empty())
            {
                row(CopyThread(id.clone()), "Copy thread ID", "copy");
            }
            row(Archive, "Archive", "archive");
            row(Delete, "Delete…", "trash-2");
        }
    }
    list.push(Spec::new(
        Settings(None),
        "Settings",
        "settings",
        "preferences options",
    ));
    for (page, icon, keywords) in [
        (
            Page::General,
            "sliders-horizontal",
            "settings editor file links updates beta changelog diagnostics logs",
        ),
        (
            Page::Appearance,
            "palette",
            "settings theme color dark light font text size motion contrast transparency",
        ),
        (
            Page::Sidebar,
            "panel-left",
            "settings session cards layout projects activity harness icon computer name",
        ),
        (
            Page::Scene,
            "image",
            "settings appearance animation motion reduced full conversation width narrow wide ocean orbit background drawing own",
        ),
        (Page::Notifications, "bell", "settings alerts sound"),
        (
            Page::Remote,
            "globe",
            "settings environment connect computer device account pair shell terminal transfer",
        ),
        (
            Page::Sessions,
            "messages-square",
            "settings worktree title follow-up compaction permissions queue steer resume continue",
        ),
        (
            Page::Transcript,
            "eye",
            "settings tool calls thinking timeline",
        ),
        (Page::Archive, "archive", "settings"),
        (
            Page::Providers,
            "plug",
            "settings account sign in login install update codex claude antigravity agy opencode",
        ),
        (
            Page::Usage,
            "chart-column",
            "settings limits tokens cost codex claude antigravity agy opencode",
        ),
    ] {
        list.push(Spec::new(Settings(Some(page)), page.label(), icon, keywords).detail("Settings"));
    }
    for (choice, label, icon) in [
        (AppearanceMode::Light, "Use the light theme", "sun"),
        (AppearanceMode::Dark, "Use the dark theme", "moon"),
        (AppearanceMode::System, "Match the system theme", "palette"),
    ] {
        if mode != choice {
            list.push(Spec::new(
                Theme(choice),
                label,
                icon,
                "appearance mode color",
            ));
        }
    }
    list.push(Spec::new(
        ToggleSidebar,
        "Show or hide the sidebar",
        "panel-left",
        "toggle collapse",
    ));
    list.push(Spec::new(Sidebar(false), "Projects view", "folders", "sidebar").detail("Sidebar"));
    list.push(Spec::new(Sidebar(true), "Activity view", "pulse", "sidebar").detail("Sidebar"));
    list.push(Spec::new(
        Shortcuts,
        "Keyboard shortcuts",
        "question-mark-circle",
        "keys help bindings",
    ));
    list
}
