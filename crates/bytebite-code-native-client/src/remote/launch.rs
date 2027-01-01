//! Only host projections can authorize a model choice. Launch profiles never configure the source.
use super::{Peer, Remote, SessionView};
use bytebite_code_contracts::{
    ModelSelection, PERSISTENT_EFFORT, RemoteAgentCall as Call, RemoteAgentReply as Reply,
    RemoteHarness, RemoteModelCatalog as Catalog, automatic_effort,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub revision: String,
    pub harness: Option<String>,
    pub selection: ModelSelection,
}

impl Choice {
    // Reuse the existing atomic template comparison. A plain revision is
    // the older, implicit host default. A malformed choice never matches it.
    pub fn encode(&self) -> String {
        serde_json::json!(self).to_string()
    }

    pub fn read(review: Option<&str>) -> Option<Self> {
        serde_json::from_str(review?).ok()
    }
}

#[derive(Clone, Default)]
pub struct Catalogs {
    pub profiles: Arc<Vec<RemoteHarness>>,
    pub expanded: bool,
}

fn valid(c: &Catalog, session: &str, provider: &str) -> bool {
    c.session_id == session
        && !c.revision.is_empty()
        && c.revision.len() <= 256
        && c.provider == provider
        && c.selection.provider == provider
}

fn selectable(c: &Catalog, choice: &ModelSelection) -> bool {
    c.editable
        && choice.provider == c.provider
        && c.models.iter().chain(&c.hidden_models).any(|m| {
            m.id == choice.model
                && choice.effort.as_ref().is_none_or(|e| m.efforts.contains(e))
                && choice.modes.iter().all(|mode| m.modes.contains(mode))
        })
}

impl Catalogs {
    fn from_reply(
        reply: Reply,
        session: &str,
        provider: &str,
        revision: &str,
        expanded: bool,
    ) -> Option<Self> {
        let profiles = match reply {
            Reply::Models { catalog } if !expanded => vec![RemoteHarness {
                name: provider.into(),
                provider: provider.into(),
                current: true,
                failure: None,
                catalog: Some(*catalog),
            }],
            Reply::LaunchProviders {
                revision: r,
                providers,
            } if expanded && r == revision => providers,
            _ => return None,
        };
        let mut seen = std::collections::HashSet::new();
        if profiles.iter().filter(|p| p.current).count() != 1
            || profiles.iter().any(|p| {
                if p.current && (p.provider != provider || p.catalog.is_none()) {
                    return true;
                }
                p.catalog.as_ref().is_some_and(|c| {
                    !valid(c, session, &p.provider)
                        || (c.revision == revision) != p.current
                        || !seen.insert(c.revision.clone())
                })
            })
        {
            return None;
        }
        Some(Self {
            profiles: Arc::new(profiles),
            expanded,
        })
    }

    pub fn source(&self) -> Option<&Catalog> {
        self.profiles.iter().find(|p| p.current)?.catalog.as_ref()
    }

    pub fn allows_change(&self, session: &str, revision: &str, selection: &ModelSelection) -> bool {
        self.source().is_some_and(|c| {
            c.session_id == session
                && c.revision == revision
                && c.selection != *selection
                && selectable(c, selection)
        })
    }

    // The host stages MessageBlock against the source before Start resolves
    // an alternate profile. Both providers must accept private message files.
    fn supports_files(&self, choice: Option<&Choice>) -> bool {
        self.source()
            .is_some_and(|c| c.supports_attachments == Some(true))
            && choice.is_none_or(|value| {
                self.target(value)
                    .is_some_and(|c| c.supports_attachments == Some(true))
            })
    }

    pub fn target(&self, choice: &Choice) -> Option<&Catalog> {
        if self.source()?.revision != choice.revision {
            return None;
        }
        let profile = self.profiles.iter().find(|p| match &choice.harness {
            Some(token) => !p.current && p.catalog.as_ref().is_some_and(|c| c.revision == *token),
            None => p.current,
        })?;
        profile
            .catalog
            .as_ref()
            .filter(|c| selectable(c, &choice.selection))
    }
}

impl SessionView {
    /// What a new Session starts with before the user picks: the source's model
    /// without the modes and the Persistent effort that stay in the source.
    pub fn launch_selection(&self) -> ModelSelection {
        let summary = &self.control.summary;
        let mut selection = summary
            .next_model_selection
            .as_ref()
            .unwrap_or(&summary.latest_model_selection)
            .clone();
        selection.modes.clear();
        if selection.effort.as_deref() == Some(PERSISTENT_EFFORT) {
            let listed = self
                .catalogs
                .source()
                .and_then(|c| c.models.iter().find(|m| m.id == selection.model));
            selection.effort = listed
                .and_then(|m| automatic_effort(m.default_effort.as_deref(), &m.efforts))
                .map(str::to_owned);
        }
        selection
    }

    pub fn files_allowed(&self, starting: bool, review: Option<&str>) -> bool {
        if starting
            && let Some(review) = review
            && review != self.revision
        {
            return Choice::read(Some(review))
                .is_some_and(|choice| self.catalogs.supports_files(Some(&choice)));
        }
        self.catalogs.supports_files(None)
    }
}

impl Remote {
    pub async fn catalogs(
        &self,
        peer: &Peer,
        session: &str,
        provider: &str,
        revision: &str,
        expanded: bool,
    ) -> Catalogs {
        let session_id = session.to_string();
        let call = if expanded && peer.profiles() {
            Call::LaunchProviders { session_id }
        } else if !expanded && peer.catalog {
            Call::Models { session_id }
        } else {
            return Catalogs::default();
        };
        self.agent(peer, call)
            .await
            .ok()
            .and_then(|r| Catalogs::from_reply(r, session, provider, revision, expanded))
            .unwrap_or_default()
    }

    pub(super) async fn confirm_target(
        &self,
        peer: &Peer,
        view: &SessionView,
        call: &Call,
        files: bool,
    ) -> bool {
        if let Call::SetModel {
            session_id,
            revision,
            selection,
            ..
        } = call
        {
            return !files
                && peer.configure_models()
                && view.control.summary.archive.is_none()
                && view.control.session_id == *session_id
                && view.revision == *revision
                && self
                    .catalogs(
                        peer,
                        session_id,
                        &view.control.summary.provider,
                        revision,
                        false,
                    )
                    .await
                    .allows_change(session_id, revision, selection);
        }
        let choice = match call {
            Call::Start {
                selection: Some(selection),
                harness_revision,
                revision,
                ..
            } => Some(Choice {
                revision: revision.clone(),
                harness: harness_revision.clone(),
                selection: selection.clone(),
            }),
            Call::Start {
                harness_revision: Some(_),
                ..
            } => return false,
            _ => None,
        };
        if choice.is_none() && !files {
            return true;
        }
        if !peer.manage() || view.control.summary.archive.is_some() {
            return false;
        }
        let profiles = choice.as_ref().is_some_and(|c| c.harness.is_some()) || !peer.catalog;
        let catalogs = self
            .catalogs(
                peer,
                &view.control.session_id,
                &view.control.summary.provider,
                &view.revision,
                profiles,
            )
            .await;
        let target = match &choice {
            Some(c) => catalogs.target(c),
            None => catalogs.source(),
        };
        target.is_some() && (!files || catalogs.supports_files(choice.as_ref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::RemoteModelOption;

    fn profile(current: bool, revision: &str) -> RemoteHarness {
        let provider = if current { "source" } else { "alternate" };
        RemoteHarness {
            name: provider.into(),
            provider: provider.into(),
            current,
            failure: None,
            catalog: Some(Catalog {
                session_id: "session".into(),
                provider: provider.into(),
                revision: revision.into(),
                selection: ModelSelection {
                    provider: provider.into(),
                    model: "shared".into(),
                    effort: None,
                    modes: vec![],
                },
                models: vec![RemoteModelOption {
                    id: "shared".into(),
                    label: "Shared".into(),
                    efforts: vec!["high".into()],
                    default_effort: None,
                    is_default: true,
                    modes: vec![],
                }],
                permission: None,
                hidden_models: vec![],
                supports_attachments: Some(!current),
                editable: true,
                reason: None,
                truncated: false,
            }),
        }
    }

    fn read(profiles: Vec<RemoteHarness>) -> Option<Catalogs> {
        Catalogs::from_reply(
            Reply::LaunchProviders {
                revision: "source-rev".into(),
                providers: profiles,
            },
            "session",
            "source",
            "source-rev",
            true,
        )
    }

    #[test]
    fn reviewed_profile_controls_attachments_and_never_falls_back_to_a_matching_model_name() {
        let source = profile(true, "source-rev");
        let alternate = profile(false, "token");
        let catalogs = read(vec![source.clone(), alternate.clone()]).unwrap();
        let mut selected = Choice {
            revision: "source-rev".into(),
            harness: Some("token".into()),
            selection: ModelSelection {
                provider: "alternate".into(),
                model: "shared".into(),
                effort: Some("high".into()),
                modes: vec![],
            },
        };
        let saved = selected.encode();
        let reopened = Choice::read(Some(&saved)).unwrap();
        // The host hid the chosen model afterwards: it still runs, unoffered.
        let mut hiding = alternate.clone();
        let catalog = hiding.catalog.as_mut().unwrap();
        catalog.hidden_models = std::mem::take(&mut catalog.models);
        let hidden = read(vec![source.clone(), hiding]).unwrap();
        assert!(hidden.target(&reopened).is_some());
        assert_eq!(catalogs.source().unwrap().supports_attachments, Some(false));
        assert_eq!(
            catalogs.target(&reopened).unwrap().supports_attachments,
            Some(true)
        );
        assert!(!catalogs.supports_files(Some(&reopened)));
        let mut capable = source.clone();
        capable.catalog.as_mut().unwrap().supports_attachments = Some(true);
        assert!(
            read(vec![capable, alternate.clone()])
                .unwrap()
                .supports_files(Some(&reopened))
        );
        selected.selection.effort = Some("unknown".into());
        assert!(catalogs.target(&selected).is_none());
        selected.selection.effort = None;
        selected.harness = None;
        assert!(catalogs.target(&selected).is_none());
        let changed = read(vec![source, profile(false, "replacement")]).unwrap();
        assert!(changed.target(&reopened).is_none());
    }

    #[test]
    fn next_turn_changes_require_the_current_editable_source_and_its_exact_session_revision() {
        let mut source = profile(true, "source-rev");
        let alternate = profile(false, "token");
        let catalogs = read(vec![source.clone(), alternate.clone()]).unwrap();
        let selection = ModelSelection {
            provider: "source".into(),
            model: "shared".into(),
            effort: Some("high".into()),
            modes: vec![],
        };
        assert!(catalogs.allows_change("session", "source-rev", &selection));
        assert!(!catalogs.allows_change("other", "source-rev", &selection));
        assert!(!catalogs.allows_change("session", "old", &selection));
        assert!(!catalogs.allows_change(
            "session",
            "source-rev",
            &ModelSelection {
                provider: "alternate".into(),
                ..selection.clone()
            }
        ));
        assert!(!catalogs.allows_change(
            "session",
            "source-rev",
            &ModelSelection {
                effort: Some("invalid".into()),
                ..selection.clone()
            }
        ));
        assert!(!catalogs.allows_change(
            "session",
            "source-rev",
            &catalogs.source().unwrap().selection
        ));
        source.catalog.as_mut().unwrap().editable = false;
        assert!(!read(vec![source, alternate]).unwrap().allows_change(
            "session",
            "source-rev",
            &selection
        ));
    }

    #[test]
    fn a_stale_composer_cannot_reserve_the_same_text_for_another_profile() {
        use crate::remote::{Draft, DraftKey, drafts::Drafts};
        let directory = tempfile::tempdir().unwrap();
        let key = DraftKey {
            starting: true,
            ..DraftKey::test_key()
        };
        let mut choice = Choice {
            revision: "reviewed".into(),
            harness: Some("first".into()),
            selection: ModelSelection {
                provider: "provider".into(),
                model: "shared".into(),
                effort: None,
                modes: vec![],
            },
        };
        let original = Draft {
            text: "message".into(),
            template_revision: Some(choice.encode()),
            attachment_set: Some("files".into()),
            ..Default::default()
        };
        let db = Drafts::open(directory.path());
        db.edit(&key, &original).unwrap();
        choice.harness = Some("second".into());
        let changed = Draft {
            template_revision: Some(choice.encode()),
            ..original.clone()
        };
        db.edit(&key, &changed).unwrap();
        drop(db);
        let db = Drafts::open(directory.path());
        let saved = db.load(&key).unwrap();
        assert_eq!(saved.attachment_set, original.attachment_set);
        assert_eq!(saved.template_revision, changed.template_revision);
        assert!(db.reserve(&key, &original, "first-send").is_err());
        db.reserve(&key, &saved, "second-send").unwrap();
    }

    #[test]
    fn a_misaddressed_or_ambiguous_projection_cannot_enable_a_profile() {
        let source = profile(true, "source-rev");
        let mut other = profile(false, "token");
        assert!(read(vec![source.clone(), other.clone(), other.clone()]).is_none());
        other.catalog.as_mut().unwrap().session_id = "different".into();
        assert!(read(vec![source, other]).is_none());
        assert!(read(vec![profile(true, "prior")]).is_none());
    }
}
