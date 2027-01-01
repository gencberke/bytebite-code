//! Extension changes an agent proposes (GEN-386). The agent only reads names and
//! leaves one proposal per Session. The user decides on a card, and an approved
//! change takes the same reviewed path as one made on the Extensions page.
use super::*;
use crate::State;
use crate::agent_calls::{caller_not_active, endpoint_error, invalid, working_turn};
use crate::agent_credentials::AcceptedCredential;
use bytebite_code_contracts::agent_calls::{
    AgentCallFailure, AgentExtensions, AgentServer, AgentServerUse, ExtensionsAction,
    ExtensionsCall,
};
use bytebite_code_contracts::{
    AddedBy, EngineUpdate, EntityUpdate, ExtensionProposal, ExtensionWriter, ProposedChange,
    ProposedEntry, ServerAction, Setting,
};
use bytebite_code_provider::extensions::{endpoint, valid_server};
use bytebite_code_provider::redact_agent_credentials;
use std::collections::BTreeMap;

/// Which agent proposed a server, by the server's unique ID. No address or file.
const ADDED_BY: &str = "extensions.addedBy";
const LISTED_SERVERS: usize = 100;
const REASON_CHARACTERS: usize = 300;

fn label(name: &str) -> &str {
    name.split_once("--bb-").map_or(name, |(label, _)| label)
}

impl Engine {
    pub(crate) async fn agent_extensions(
        &self,
        credential: &AcceptedCredential,
        mut call: ExtensionsCall,
    ) -> Result<AgentExtensions, AgentCallFailure> {
        let named = call.harnesses.take();
        let (instance, project, harnesses) = self
            .locked(credential, move |_, state, scope| {
                let turn = working_turn(state, &scope.session_id)?;
                let summary = &state.sessions[&scope.session_id].summary;
                if summary.side_chat_parent_id.is_some() || summary.delegated_by.is_some() {
                    return Err(invalid(
                        "Only a main Session can propose extensions. Report the need in your result.",
                    ));
                }
                if turn.compaction.is_some() {
                    return Err(caller_not_active());
                }
                // Agents also say "codex" for the instances of that provider.
                let harnesses = named.map(|names| {
                    let instances = state.providers.instance_ids();
                    let mut chosen: Vec<String> = Vec::new();
                    for name in names {
                        let mut found: Vec<_> = instances
                            .iter()
                            .filter(|id| {
                                !instances.contains(&name)
                                    && state.providers.adapter(id).is_some_and(|provider| {
                                        provider.descriptor().name.eq_ignore_ascii_case(&name)
                                    })
                            })
                            .cloned()
                            .collect();
                        if found.is_empty() {
                            found.push(name);
                        }
                        found.retain(|id| !chosen.contains(id));
                        chosen.extend(found);
                    }
                    chosen
                });
                Ok((
                    scope.provider_instance.clone(),
                    summary.project_id.clone(),
                    harnesses,
                ))
            })
            .await?;
        call.harnesses = harnesses;
        // Files are read without the engine lock.
        let engine = self.clone();
        let inventory = tokio::task::spawn_blocking(move || engine.extension_inventory())
            .await
            .map_err(|_| endpoint_error())?
            .map_err(|_| endpoint_error())?;
        if call.action == ExtensionsAction::List {
            return Ok(listed(&inventory, project.as_deref()));
        }
        let change = proposed(&inventory, &instance, &call)?;
        let reason = call
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|reason| !reason.is_empty())
            .map(|reason| {
                redact_agent_credentials(reason)
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(REASON_CHARACTERS)
                    .collect()
            });
        self.locked(credential, move |engine, state, scope| {
            let turn = working_turn(state, &scope.session_id)?;
            if state
                .declined_extensions
                .get(&scope.session_id)
                .is_some_and(|(declined, change_declined)| {
                    *declined == turn.id
                        && change_declined.iter().any(|old| same_change(old, &change))
                })
            {
                return Err(invalid(
                    "The user declined this change in this Turn. Continue without it.",
                ));
            }
            let proposal = ExtensionProposal {
                id: uuid::Uuid::new_v4().to_string(),
                session_id: scope.session_id.clone(),
                provider_instance: scope.provider_instance.clone(),
                reason,
                change,
            };
            state.live_mut(&scope.session_id).extension_proposal = Some(proposal);
            engine.publish_proposal(state, &scope.session_id);
            Ok(AgentExtensions::Proposed {
                status: "waiting_for_user".into(),
                next: "The user decides on a card in this Session. Nothing has changed yet, and no result is sent to you. Say what you proposed and end your Turn or continue other work. An added server loads in new Sessions.".into(),
            })
        })
        .await
    }

    fn publish_proposal(&self, state: &mut State, session_id: &str) {
        let proposal = state
            .live(session_id)
            .and_then(|live| live.extension_proposal.clone())
            .map(Box::new);
        self.publish_projection(
            state,
            EngineUpdate::ExtensionProposalChanged {
                session_id: session_id.into(),
                proposal,
            },
        );
    }

    /// The user finished with the card. A newer proposal stays.
    pub fn resolve_extension_proposal(
        &self,
        session_id: &str,
        proposal_id: &str,
        accepted: bool,
    ) -> Result<(), String> {
        let mut state = self.0.lock_state()?;
        let taken = state
            .update_live(session_id, |live| {
                live.extension_proposal
                    .take_if(|proposal| proposal.id == proposal_id)
            })
            .flatten();
        let Some(proposal) = taken else {
            return Ok(());
        };
        let turn = state
            .sessions
            .get(session_id)
            .and_then(|session| session.detail.turns.last())
            .map(|turn| turn.id.clone());
        if !accepted && let Some(turn) = turn {
            let declined = state
                .declined_extensions
                .entry(session_id.into())
                .or_default();
            if declined.0 != turn {
                *declined = (turn, Vec::new());
            }
            declined.1.push(proposal.change);
        }
        self.publish_proposal(&mut state, session_id);
        Ok(())
    }

    pub(super) fn added_by(&self) -> BTreeMap<String, AddedBy> {
        self.0
            .lock_state()
            .ok()
            .map(|state| saved(&state))
            .unwrap_or_default()
    }

    /// The agent whose live proposal this is.
    pub(super) fn proposing_agent(&self, id: &str) -> Option<AddedBy> {
        let state = self.0.lock_state().ok()?;
        state.live.iter().find_map(|(session, live)| {
            live.extension_proposal
                .as_ref()
                .filter(|proposal| proposal.id == id)?;
            let summary = &state.sessions.get(session)?.summary;
            Some(AddedBy {
                provider: summary.provider.clone(),
                session: summary.title.clone(),
            })
        })
    }

    /// Record the agent behind an approved addition, and forget a removed server.
    pub(super) fn remember_agent(
        &self,
        agent: Option<AddedBy>,
        added: Option<String>,
        removed: Option<String>,
    ) -> Result<(), String> {
        let mut state = self.0.lock_state()?;
        let mut names = saved(&state);
        let mut changed = removed.is_some_and(|name| names.remove(&name).is_some());
        if let (Some(agent), Some(name)) = (agent, added) {
            names.insert(name, agent);
            changed = true;
        }
        if changed && let Ok(value) = serde_json::to_value(names) {
            let setting = Setting {
                key: ADDED_BY.into(),
                value,
            };
            // The server is already in place. Losing this note changes nothing else.
            self.transition(
                &mut state,
                vec![EntityUpdate::SettingChanged { setting }],
                None,
                true,
            );
        }
        Ok(())
    }
}

/// Whether the user already answered this, whatever the agent calls it now.
fn same_change(declined: &ProposedChange, next: &ProposedChange) -> bool {
    use ProposedChange::{AddServer, ChangeServer};
    match (declined, next) {
        (AddServer { url: old, .. }, AddServer { url, .. }) => endpoint(old) == endpoint(url),
        (
            ChangeServer {
                action: old,
                entries: before,
                ..
            },
            ChangeServer {
                action, entries, ..
            },
        ) => old == action && entries.iter().all(|entry| before.contains(entry)),
        _ => false,
    }
}

fn saved(state: &State) -> BTreeMap<String, AddedBy> {
    state
        .settings
        .get(ADDED_BY)
        .and_then(|setting| serde_json::from_value(setting.value.clone()).ok())
        .unwrap_or_default()
}

fn servers(
    inventory: &ExtensionInventory,
) -> impl Iterator<Item = (&ExtensionFile, &LocalExtension)> {
    inventory.files.iter().flat_map(|file| {
        file.entries
            .iter()
            // A rejection list names servers that another file declares.
            .filter(|entry| {
                entry.kind == ExtensionKind::McpServer
                    && file.writer != Some(ExtensionWriter::ProjectPlugins)
            })
            .map(move |entry| (file, entry))
    })
}

/// Names and places only. Another project's servers stay out.
fn listed(inventory: &ExtensionInventory, project: Option<&str>) -> AgentExtensions {
    let mut names = BTreeMap::<String, Vec<AgentServerUse>>::new();
    for (file, entry) in servers(inventory) {
        if file.project_id.is_some() && file.project_id.as_deref() != project {
            continue;
        }
        let uses = names.entry(label(&entry.name).to_lowercase()).or_default();
        uses.extend(file.instances.iter().map(|harness| AgentServerUse {
            harness: harness.clone(),
            project: file.project_id.is_some(),
            enabled: entry.enabled,
        }));
    }
    let mut harnesses: Vec<_> = inventory
        .files
        .iter()
        .filter(|file| file.project_id.is_none() && accepts_servers(file))
        .flat_map(|file| file.instances.clone())
        .collect();
    harnesses.sort();
    harnesses.dedup();
    AgentExtensions::List {
        partial: inventory.partial || names.len() > LISTED_SERVERS,
        servers: names
            .into_iter()
            .take(LISTED_SERVERS)
            .map(|(name, used_in)| AgentServer { name, used_in })
            .collect(),
        harnesses,
    }
}

fn accepts_servers(file: &ExtensionFile) -> bool {
    matches!(
        file.writer,
        Some(ExtensionWriter::Codex | ExtensionWriter::Servers | ExtensionWriter::UserServers)
    )
}

fn proposed(
    inventory: &ExtensionInventory,
    instance: &str,
    call: &ExtensionsCall,
) -> Result<ProposedChange, AgentCallFailure> {
    let name = call
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| invalid("Give the server's name."))?;
    let profile = |file: &ExtensionFile| file.project_id.is_none();
    if let Some(unknown) = call.harnesses.iter().flatten().find(|id| {
        !inventory
            .files
            .iter()
            .any(|file| profile(file) && accepts_servers(file) && file.instances.contains(id))
    }) {
        return Err(invalid(format!(
            "No harness `{}` can be changed. Use one from list.",
            unknown.chars().take(80).collect::<String>()
        )));
    }
    let action = match call.action {
        ExtensionsAction::AddServer => {
            let url = call.url.as_deref().map(str::trim).unwrap_or_default();
            if name.len() > 40
                || name.contains("--bb-")
                || !url.is_ascii()
                || !valid_server(name, url)
            {
                return Err(invalid(
                    "Give a name of up to 40 letters, digits, hyphens or underscores and an HTTPS address without credentials, query parameters or fragments. A server that needs a key or a command must be added by the user in the harness.",
                ));
            }
            let instances = call
                .harnesses
                .clone()
                .filter(|list| !list.is_empty())
                .unwrap_or_else(|| vec![instance.to_owned()]);
            let known = endpoint(url);
            let present = |id: &String| {
                servers(inventory).any(|(file, entry)| {
                    profile(file) && file.instances.contains(id) && entry.endpoint == known
                })
            };
            if instances.iter().all(present) {
                return Err(invalid(
                    "This server is already added there. Use turn_on if it is off.",
                ));
            }
            return Ok(ProposedChange::AddServer {
                name: name.into(),
                url: url.into(),
                instances,
            });
        }
        ExtensionsAction::TurnOn => ServerAction::TurnOn,
        ExtensionsAction::TurnOff => ServerAction::TurnOff,
        ExtensionsAction::Remove => ServerAction::Remove,
        ExtensionsAction::List => return Err(endpoint_error()),
    };
    let entries: Vec<_> = servers(inventory)
        .filter(|(file, entry)| {
            profile(file)
                && accepts_servers(file)
                && label(&entry.name).eq_ignore_ascii_case(name)
                && call
                    .harnesses
                    .as_ref()
                    .is_none_or(|list| list.iter().any(|id| file.instances.contains(id)))
                && match action {
                    ServerAction::TurnOn => entry.enabled == Some(false),
                    // Claude Code has no off setting. Only a removal does that.
                    ServerAction::TurnOff => entry.enabled == Some(true),
                    ServerAction::Remove => true,
                }
        })
        .map(|(file, entry)| ProposedEntry {
            file: file.id.clone(),
            name: entry.name.clone(),
        })
        .collect();
    if entries.is_empty() {
        return Err(invalid(
            "No such change is possible for that name in those profiles. Check list. Claude Code has no off setting, so propose remove there. Project entries are changed by the user.",
        ));
    }
    Ok(ProposedChange::ChangeServer {
        name: name.into(),
        action,
        entries,
    })
}
