//! Match products by opaque identities. Identical labels alone never merge
//! deployments or transfer a Project declaration to a profile.
use super::operations::{accepts_servers, change};
use super::*;
use std::collections::HashMap;

pub(super) struct Product {
    pub name: String,
    pub search_name: String,
    pub kind: ExtensionKind,
    pub entries: Vec<(usize, usize)>,
}

pub(super) fn label(name: &str) -> &str {
    name.rsplit_once("--bb-")
        .filter(|(_, id)| id.len() == 16 && id.bytes().all(|v| v.is_ascii_hexdigit()))
        .map_or(name, |(name, _)| name)
}

pub(super) fn group(inventory: &ExtensionInventory) -> Vec<Product> {
    let mut products: Vec<Product> = Vec::new();
    let mut groups = HashMap::new();
    for (f, file) in inventory.files.iter().enumerate() {
        for (e, item) in file.entries.iter().enumerate() {
            if file.writer == Some(ExtensionWriter::ProjectPlugins)
                && item.kind == ExtensionKind::McpServer
            {
                continue;
            }
            let id = match item.kind {
                ExtensionKind::McpServer => item.endpoint.as_ref().map(|s| format!("server/{s}")),
                ExtensionKind::Skill if file.project_id.is_none() => {
                    item.skill.as_ref().map(|s| format!("skill/{}", s.origin))
                }
                _ => None,
            };
            let index = id
                .map(|id| *groups.entry(id).or_insert(products.len()))
                .unwrap_or(products.len());
            if let Some(product) = products.get_mut(index) {
                product.entries.push((f, e));
            } else {
                let name = if item.kind == ExtensionKind::McpServer {
                    item.service
                        .as_ref()
                        .and_then(|id| discovery::DIRECTORY.iter().find(|v| v.0 == id).map(|v| v.1))
                        .unwrap_or_else(|| label(&item.name))
                } else {
                    &item.name
                };
                products.push(Product {
                    name: name.to_owned(),
                    search_name: name.to_lowercase(),
                    kind: item.kind,
                    entries: vec![(f, e)],
                });
            }
        }
    }
    products.sort_by(|a, b| {
        library::kind_order(a.kind)
            .cmp(&library::kind_order(b.kind))
            .then_with(|| a.search_name.cmp(&b.search_name))
    });
    products
}

/// Where the same product stands in a newer list, by any declaration it keeps.
pub(super) fn position(
    product: &Product,
    inventory: &ExtensionInventory,
    products: &[Product],
    next: &ExtensionInventory,
) -> Option<usize> {
    let declarations = |product: &Product, inventory: &ExtensionInventory| {
        let entries = product.entries.iter();
        entries
            .map(|&(f, e)| {
                let file = &inventory.files[f];
                (file.id.clone(), file.entries[e].name.clone())
            })
            .collect::<BTreeSet<_>>()
    };
    let old = declarations(product, inventory);
    products.iter().position(|candidate| {
        candidate.kind == product.kind && !declarations(candidate, next).is_disjoint(&old)
    })
}

/// What a row of a product's page stands for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// A declaration in one configuration file.
    Item,
    /// A harness that could use the product and does not have it.
    Absent,
    /// A harness and the shared Skill folder it reads.
    Reader,
    /// A setting with more than two states beside the declaration.
    Rule,
}

pub(super) struct Access {
    pub part: Part,
    pub project: Option<String>,
    pub readers: Vec<String>,
    pub source: String,
    pub status: String,
    /// The state that a switch shows.
    pub on: Option<bool>,
    /// The choices of a rule in order. Its status is the current one.
    pub options: &'static [&'static str],
    pub choices: Vec<(&'static str, Review)>,
}

const PLUGIN_RULES: &[&str] = &["Use profile setting", "On", "Off"];
const SKILL_RULES: &[&str] = &["Use harness rules", "On", "Off"];
const SERVER_RULES: &[&str] = &["Use Claude rules", "Block"];

/// The question of the dialog that confirms an action.
fn question(action: &str, name: &str) -> String {
    match action {
        "Turn on" | "On" => format!("Enable {name}?"),
        "Turn off" | "Off" => format!("Disable {name}?"),
        "Remove from library" => format!("Remove {name} from the library?"),
        "Add and enable" => format!("Add {name}?"),
        action if action.starts_with("Use ") => format!("Remove preference for {name}?"),
        action => format!("{action} {name}?"),
    }
}

impl Access {
    fn skill_edit(
        &mut self,
        action: &'static str,
        name: &str,
        note: &str,
        changes: Vec<ExtensionChange>,
        guards: Vec<(String, String)>,
    ) {
        if guards.is_empty() {
            self.edit(action, name, note, changes);
            return;
        }
        self.choices.push((
            action,
            Review {
                title: question(action, name),
                note: note.into(),
                operation: Operation::SharedSkill { changes, guards },
            },
        ));
    }

    fn edit(
        &mut self,
        action: &'static str,
        name: &str,
        note: &str,
        changes: Vec<ExtensionChange>,
    ) {
        self.choices.push((
            action,
            Review {
                title: question(action, name),
                note: note.into(),
                operation: Operation::Edit(changes, None),
            },
        ));
    }

    /// The choice that a press on the switch makes.
    pub fn toggle(&self) -> Option<&(&'static str, Review)> {
        let wanted: &[&str] = match self.on? {
            // Without an off setting, turning a server off removes its entry.
            true => &["Turn off", "Remove"],
            false => &["Turn on", "Add and enable"],
        };
        wanted
            .iter()
            .find_map(|name| self.choices.iter().find(|(action, _)| action == name))
    }
}

fn rule(file: &ExtensionFile, id: &str, name: &str) -> Option<bool> {
    let rules = file.skill_rules.as_ref()?;
    rules
        .get(id)
        .or_else(|| rules.get(&format!("name:{name}")))
        .or_else(|| rules.get("name:*"))
        .copied()
}

impl Extensions {
    pub(super) fn items<'a>(
        &'a self,
        product: &'a Product,
    ) -> impl Iterator<Item = (&'a ExtensionFile, &'a LocalExtension)> {
        product.entries.iter().map(|&(f, e)| {
            let file = &self.inventory.files[f];
            (file, &file.entries[e])
        })
    }

    /// A setting of this profile keeps the Skill off.
    pub(super) fn skill_off(&self, id: &str, entry: &LocalExtension) -> bool {
        let Some(skill) = &entry.skill else {
            return false;
        };
        let rules = self.inventory.files.iter().find(|f| {
            f.project_id.is_none()
                && f.instances.iter().any(|reader| reader == id)
                && f.skill_rules.is_some()
        });
        rules.and_then(|f| rule(f, &skill.id, &entry.name)) == Some(false)
    }

    fn place(&self, file: &ExtensionFile, part: Part) -> Access {
        Access {
            part,
            project: file.project_id.clone(),
            readers: file.instances.clone(),
            source: file.source.clone(),
            status: String::new(),
            on: None,
            options: &[],
            choices: vec![],
        }
    }

    pub(super) fn access(&self, product: &Product) -> Vec<Access> {
        let mut rows = vec![];
        for (file, item) in self.items(product) {
            let mut status = match item.enabled {
                Some(true) => "On",
                Some(false) => "Off",
                None if file.library => "In library",
                None if item.skill.as_ref().is_some_and(|s| s.linked) => "Linked",
                None => "Harness decides",
            }
            .to_owned();
            if let Some(version) = &item.version {
                status.push_str(&format!(" · {version}"));
            }
            let mut row = self.place(file, Part::Item);
            row.status = status;
            row.on = item.enabled;
            let shared_plugin = item.kind == ExtensionKind::Plugin
                && file.project_id.is_some()
                && file.instances.len() > 1;
            if let Some(enabled) = item.enabled
                && file.writer.is_some()
                && (!shared_plugin || enabled)
            {
                row.edit(
                    if enabled { "Turn off" } else { "Turn on" },
                    &item.name,
                    "This changes the native configuration for all readers of this file.",
                    vec![change(
                        file,
                        ExtensionEdit::SetEnabled {
                            extension: item.kind,
                            name: item.name.clone(),
                            enabled: !enabled,
                        },
                    )],
                );
            }
            if item.kind == ExtensionKind::McpServer {
                if let Some(by) = self.inventory.added_by.get(&item.name) {
                    row.status
                        .push_str(&format!(" · Added by {} in {}", by.provider, by.session));
                }
                if file.project_id.is_none()
                    && item.endpoint.is_some()
                    && let Some(instance) = file
                        .instances
                        .iter()
                        .find(|p| self.inventory.sign_in.contains(p))
                {
                    row.choices.push((
                        "Sign in",
                        Review {
                            title: format!("Sign in to {}?", product.name),
                            note: format!("{} will open your browser and keep the credentials. Leaving this page stops sign-in.", self.profile(instance)),
                            operation: Operation::SignIn {
                                request: ServerSignIn {
                                    instance: instance.clone(),
                                    id: file.id.clone(),
                                    name: item.name.clone(),
                                },
                                revision: file.revision.clone(),
                            },
                        },
                    ));
                }
                if accepts_servers(file) {
                    row.on = Some(item.enabled.unwrap_or(true));
                    row.edit("Remove", &item.name, "This removes the server from this configuration, including its local settings.", vec![change(file, ExtensionEdit::RemoveServer { name: item.name.clone() })]);
                }
            }
            if let Some(skill) = &item.skill
                && file.library
                && file.writer.is_some()
            {
                row.edit(
                    "Remove from library",
                    &item.name,
                    if skill.linked {
                        "Only the library link will be removed. Your folder stays in place."
                    } else {
                        "The app will delete its downloaded copy after checking that no harness uses it."
                    },
                    vec![change(file, ExtensionEdit::RemoveSkill { name: item.name.clone(), revision: skill.revision.clone() })],
                );
            }
            rows.push(row);
            if item.kind == ExtensionKind::Skill && file.project_id.is_none() {
                continue;
            }
            for dest in &self.inventory.files {
                if dest.writer.is_none()
                    || !dest.instances.iter().any(|p| file.instances.contains(p))
                {
                    continue;
                }
                let mut row = self.place(dest, Part::Rule);
                if file.writer == Some(ExtensionWriter::ProjectServers)
                    && item.kind == ExtensionKind::McpServer
                    && dest.writer == Some(ExtensionWriter::ProjectPlugins)
                    && file.project_id.is_some()
                    && dest.project_id == file.project_id
                {
                    let blocked = dest
                        .entries
                        .iter()
                        .any(|d| d.kind == item.kind && d.name == item.name);
                    row.options = SERVER_RULES;
                    row.status = SERVER_RULES[usize::from(blocked)].into();
                    row.edit(
                        if blocked { "Use Claude rules" } else { "Block" },
                        &item.name,
                        "This changes the local Project rejection. Claude may connect immediately if another rule allows it.",
                        vec![change(
                            dest,
                            ExtensionEdit::BlockServer {
                                declaration: file.id.clone(),
                                source_revision: file.revision.clone(),
                                name: item.name.clone(),
                                blocked: !blocked,
                            },
                        )],
                    );
                } else if item.kind == ExtensionKind::Plugin
                    && file.project_id.is_none()
                    && item.enabled.is_some()
                    && item.name.contains('@')
                    && matches!(
                        file.writer,
                        Some(ExtensionWriter::Codex | ExtensionWriter::ProfilePlugins)
                    )
                    && dest.project_id.is_some()
                    && matches!(
                        dest.writer,
                        Some(ExtensionWriter::Codex | ExtensionWriter::ProjectPlugins)
                    )
                {
                    let setting = dest
                        .entries
                        .iter()
                        .find(|d| d.kind == item.kind && d.name == item.name)
                        .and_then(|d| d.enabled);
                    row.options = PLUGIN_RULES;
                    row.status = state(setting, PLUGIN_RULES[0]).into();
                    for (action, enabled) in [
                        ("Use profile setting", None),
                        ("On", Some(true)),
                        ("Off", Some(false)),
                    ] {
                        if setting == enabled || (enabled == Some(true) && dest.instances.len() > 1)
                        {
                            continue;
                        }
                        row.edit(
                            action,
                            &item.name,
                            "Project settings affect every profile reading this file.",
                            vec![change(
                                dest,
                                ExtensionEdit::ProjectPlugin {
                                    profile: file.id.clone(),
                                    profile_revision: file.revision.clone(),
                                    name: item.name.clone(),
                                    enabled,
                                },
                            )],
                        );
                    }
                } else if let Some(skill) = &item.skill
                    && dest.project_id.is_none()
                    && dest.skill_rules.is_some()
                {
                    let setting = rule(dest, &skill.id, &item.name);
                    row.options = SKILL_RULES;
                    row.status = state(setting, SKILL_RULES[0]).into();
                    for (action, enabled) in [
                        ("Use harness rules", None),
                        ("On", Some(true)),
                        ("Off", Some(false)),
                    ] {
                        if setting != enabled {
                            row.edit(
                                action,
                                &item.name,
                                skill_note(dest),
                                vec![change(
                                    dest,
                                    ExtensionEdit::SkillRule {
                                        directory: file.id.clone(),
                                        name: item.name.clone(),
                                        revision: skill.revision.clone(),
                                        enabled,
                                    },
                                )],
                            );
                        }
                    }
                } else {
                    continue;
                }
                rows.push(row);
            }
        }
        if product.kind == ExtensionKind::Skill {
            self.skill_access(product, &mut rows);
        }
        if product.kind == ExtensionKind::McpServer {
            self.server_copies(product, &mut rows);
        }
        rows
    }

    fn server_copies(&self, product: &Product, rows: &mut Vec<Access>) {
        let Some((origin, server)) = self
            .items(product)
            .find(|(_, item)| item.endpoint.is_some() && item.plain)
        else {
            return;
        };
        let name = label(&server.name)
            .chars()
            .take(40)
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>();
        for dest in self.inventory.files.iter().filter(|d| accepts_servers(d)) {
            if self.items(product).any(|(f, _)| f.id == dest.id) {
                continue;
            }
            let mut row = self.place(dest, Part::Absent);
            row.status = "Not added".into();
            row.on = Some(false);
            row.edit(
                "Add and enable",
                &name,
                &format!("Copy the plain address from {}. The server can receive data sent to its tools. Claude may connect immediately if a prior rule allows it.", self.target(origin)),
                vec![change(
                    dest,
                    ExtensionEdit::CopyServer {
                        declaration: origin.id.clone(),
                        source_revision: origin.revision.clone(),
                        server: server.name.clone(),
                        name: name.clone(),
                        enabled: true,
                    },
                )],
            );
            rows.push(row);
        }
    }

    fn skill_access(&self, product: &Product, rows: &mut Vec<Access>) {
        let entries = self.items(product).collect::<Vec<_>>();
        let Some(&(source, entry)) = entries.first() else {
            return;
        };
        if source.project_id.is_some() {
            return;
        }
        let Some(skill) = &entry.skill else {
            return;
        };
        let homes = self
            .inventory
            .files
            .iter()
            .filter(|f| {
                f.writer == Some(ExtensionWriter::Skills) && f.project_id.is_none() && !f.library
            })
            .collect::<Vec<_>>();
        let profiles = homes
            .iter()
            .flat_map(|h| &h.owners)
            .chain(entries.iter().flat_map(|(f, _)| &f.instances))
            .collect::<BTreeSet<_>>();
        let rule_of = |id: &str| {
            self.inventory.files.iter().find(|f| {
                f.project_id.is_none()
                    && f.instances.iter().any(|reader| reader == id)
                    && f.skill_rules.is_some()
            })
        };
        let off =
            |id: &String| rule_of(id).and_then(|f| rule(f, &skill.id, &entry.name)) == Some(false);
        let uses = |id: &String| !off(id) && entries.iter().any(|(f, _)| f.instances.contains(id));
        let set = |f: &ExtensionFile, enabled| {
            change(
                f,
                ExtensionEdit::SkillRule {
                    directory: source.id.clone(),
                    name: entry.name.clone(),
                    revision: skill.revision.clone(),
                    enabled,
                },
            )
        };
        for id in profiles {
            let own = entries
                .iter()
                .filter(|(f, _)| f.instances.contains(id))
                .copied()
                .collect::<Vec<_>>();
            let places = own
                .iter()
                .map(|(f, _)| f.source.as_str())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            let mut row = Access {
                part: Part::Reader,
                project: None,
                readers: vec![id.clone()],
                source: places.clone(),
                status: if uses(id) {
                    format!("Reads {places}")
                } else if own.is_empty() {
                    "Not added".into()
                } else {
                    let rules = rule_of(id).map_or("its settings", |f| f.source.as_str());
                    format!("Off in {rules}")
                },
                on: Some(uses(id)),
                options: &[],
                choices: vec![],
            };
            if uses(id) {
                let removable = own.len() < entries.len()
                    && own.iter().all(|(f, item)| {
                        f.writer == Some(ExtensionWriter::Skills)
                            && item.skill.as_ref().is_some_and(|s| s.linked)
                            && f.instances.iter().all(|p| p == id || off(p))
                    });
                if removable {
                    let mut own = own;
                    let mut guards = Vec::new();
                    let mut note = if self.scope.removed.iter().any(|id| id == "opencode") {
                        "Remove the harness links. The original Skill and any OpenCode permissions stay in place."
                    } else {
                        "Remove the harness links. The original Skill folder stays in place."
                    };
                    if id != "opencode"
                        && let Some(index) = own.iter().position(|(home, _)| {
                            home.instances.iter().any(|reader| reader == "opencode")
                        })
                        && let Some(config) = rule_of("opencode").filter(|f| f.writer.is_some())
                    {
                        // Release the protective deny only after every link is gone.
                        let shared = own.remove(index);
                        own.push(shared);
                        guards.push((config.id.clone(), config.revision.clone()));
                        note = "Remove the harness links and only the temporary OpenCode permission ByteBite can verify. Other permissions and the original Skill folder stay in place.";
                    }
                    let edits = own
                        .iter()
                        .filter_map(|(f, item)| {
                            Some(change(
                                f,
                                ExtensionEdit::UnlinkSkill {
                                    name: item.name.clone(),
                                    revision: item.skill.as_ref()?.revision.clone(),
                                },
                            ))
                        })
                        .collect();
                    row.status = format!("Linked in {places}");
                    row.skill_edit("Turn off", &entry.name, note, edits, guards);
                } else if let Some(dest) = rule_of(id).filter(|f| f.writer.is_some()) {
                    row.edit(
                        "Turn off",
                        &entry.name,
                        skill_note(dest),
                        vec![set(dest, Some(false))],
                    );
                } else {
                    row.status = format!(
                        "Always on. {} has no setting to turn this off",
                        self.profile(id)
                    );
                }
            } else {
                let mut changes = vec![];
                let mut guards = Vec::new();
                let mut note = String::new();
                if own.is_empty() {
                    let Some(home) = homes.iter().find(|home| home.owners.contains(id)) else {
                        continue;
                    };
                    // A shared directory must not silently grant another reader access.
                    let mut blocked = false;
                    for other in home
                        .instances
                        .iter()
                        .filter(|p| *p != id && !uses(p) && (p.as_str() == "opencode" || !off(p)))
                    {
                        if let Some(dest) = rule_of(other).filter(|f| f.writer.is_some()) {
                            if other == "opencode" {
                                guards.push((dest.id.clone(), dest.revision.clone()));
                            } else {
                                changes.push(set(dest, Some(false)));
                            }
                            note.push_str(&format!(
                                "Keep {} off first. {} ",
                                self.profile(other),
                                skill_note(dest)
                            ));
                        } else {
                            blocked = true;
                        }
                    }
                    if blocked {
                        row.status = "Shared folder. Another harness cannot be kept off.".into();
                        rows.push(row);
                        continue;
                    }
                    note.push_str("Link the Skill folder into the harness. ");
                }
                if off(id) {
                    let Some(dest) = rule_of(id).filter(|f| f.writer.is_some()) else {
                        continue;
                    };
                    let enabled = (rule(dest, "", "*") == Some(false)).then_some(true);
                    changes.push(set(dest, enabled));
                    note.push_str(skill_note(dest));
                }
                if own.is_empty()
                    && let Some(home) = homes.iter().find(|home| home.owners.contains(id))
                {
                    changes.push(change(
                        home,
                        ExtensionEdit::LinkSkill {
                            directory: source.id.clone(),
                            name: entry.name.clone(),
                            revision: skill.revision.clone(),
                        },
                    ));
                }
                if !changes.is_empty() {
                    row.skill_edit("Turn on", &entry.name, &note, changes, guards);
                }
            }
            rows.push(row);
        }
    }
}

fn skill_note(dest: &ExtensionFile) -> &'static str {
    if dest.writer == Some(ExtensionWriter::Codex) {
        "This profile rule follows this exact Skill file."
    } else {
        "The rule covers every Skill with this name in this profile, across all Projects."
    }
}

fn state(setting: Option<bool>, default: &str) -> &str {
    match setting {
        Some(true) => "On",
        Some(false) => "Off",
        None => default,
    }
}
