//! Two private profiles share one Skill directory. Only the first owns it.
use super::*;
use bytebite_code_checkpoint::folder_link;
use bytebite_code_provider::extensions::SkillRules;
use std::{fs, path::Path};

#[derive(Clone)]
struct Profile(PathBuf, &'static [ExtensionSource]);

#[async_trait]
impl Provider for Profile {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn extension_home(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn extension_sources(&self) -> &'static [ExtensionSource] {
        self.1
    }

    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        panic!("Skill access must not start a runtime")
    }
}

const OWNER: &[ExtensionSource] = &[ExtensionSource(
    Location::Profile,
    "skills",
    Format::SkillHome,
)];
fn absent(path: &Path) {
    let error = path.symlink_metadata().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

fn guard(text: &str, name: &str, deny: bool) -> Result<Option<String>, &'static str> {
    assert_eq!(name, "demo");
    let mut file: Value = serde_json::from_str(text).map_err(|_| "invalid fixture")?;
    if (file[name] == "deny") == deny {
        return Ok(None);
    }
    if deny {
        // A new deny must be prepared before the shared link exists.
        absent(Path::new(file["link"].as_str().unwrap()));
        if file["refuse"] == true {
            return Err("deny unavailable");
        }
        file[name] = json!("deny");
    } else {
        file.as_object_mut().unwrap().remove(name);
    }
    Ok(Some(file.to_string()))
}

const WRITER: ConfigWriter = ConfigWriter {
    kind: WriterKind::Servers,
    identity: None,
    edit: |_, _, _| Err("expected a guarded edit"),
    skill_rules: Some(SkillRules::GuardedNames {
        read: |text| {
            let file: Value = serde_json::from_str(text).ok()?;
            let denied = (file["demo"] == "deny").then(|| ("demo".into(), false));
            Some(denied.into_iter().collect())
        },
        guard,
    }),
};
const CONFIG: Format = Format::Config(|_| Some(vec![]), Some(WRITER));
const READER: &[ExtensionSource] = &[
    ExtensionSource(Location::Profile, "skills", Format::SkillDirectory),
    ExtensionSource(Location::Profile, "opencode.json", CONFIG),
    ExtensionSource(Location::Project, "project.json", CONFIG),
    ExtensionSource(Location::Profile, "other", Format::SkillDirectory),
];

fn plan(engine: &Engine, link: bool) -> (ExtensionChange, Vec<(String, String)>) {
    let files = engine.extension_inventory().unwrap().files;
    let home = files.iter().find(|f| f.owners == ["owner"]).unwrap();
    let config = files.iter().find(|f| f.source == "opencode.json").unwrap();
    let from = if link {
        files.iter().find(|f| f.library).unwrap()
    } else {
        home
    };
    assert_eq!(from.entries.len(), 1);
    let name = from.entries[0].name.clone();
    let revision = from.entries[0].skill.as_ref().unwrap().revision.clone();
    let edit = if link {
        ExtensionEdit::LinkSkill {
            directory: from.id.clone(),
            name,
            revision,
        }
    } else {
        ExtensionEdit::UnlinkSkill { name, revision }
    };
    let change = ExtensionChange {
        id: home.id.clone(),
        revision: home.revision.clone(),
        edit,
        proposal: None,
    };
    let guards = vec![(config.id.clone(), config.revision.clone())];
    (change, guards)
}

fn change(engine: &Engine, link: bool) -> Result<Option<String>, String> {
    let (change, guards) = plan(engine, link);
    engine.change_skill_access(vec![change], guards)
}

#[tokio::test]
async fn unlink_after_reopen_only_removes_the_apps_unchanged_deny_for_that_skill() {
    let _editing = EDITING.lock().await;
    for case in ["owned", "preexisting", "edited", "namesake"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let profile = root.join("profile");
        let config = profile.join("opencode.json");
        let link = profile.join("skills/demo");
        let skill = root.join("demo");
        for path in ["profile/skills", "workspace", "store", "demo"] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        fs::write(skill.join("SKILL.md"), "Original").unwrap();
        let mut initial = json!({"link": link, "unrelated": "deny"});
        if case == "preexisting" {
            initial["demo"] = json!("deny");
            // An existing deny need not change, even if a second path
            // would prevent an automatic name-wide permission edit.
            fs::create_dir_all(profile.join("other/demo")).unwrap();
            fs::write(profile.join("other/demo/SKILL.md"), "Other").unwrap();
        }
        fs::write(&config, initial.to_string()).unwrap();
        let open = || {
            let mut providers =
                ProviderRegistry::new("owner", Arc::new(Profile(profile.clone(), OWNER))).unwrap();
            providers
                .register("reader", Arc::new(Profile(profile.clone(), READER)))
                .unwrap();
            Engine::open_with_registry(root.join("workspace"), providers, root.join("store"))
        };
        let engine = open();
        engine.add_skill_folder(&skill).unwrap();
        if case == "owned" {
            // A stale review cannot revive an owner or ignore a reader
            // that was removed from the app after the inventory was loaded.
            let (target, _) = plan(&engine, true);
            for removed in ["reader", "owner"] {
                engine
                    .0
                    .lock_state()
                    .unwrap()
                    .providers
                    .set_removed([removed.into()]);
                assert!(
                    engine.change_extension(target.clone()).is_err(),
                    "{removed}"
                );
                absent(&link);
            }
            engine.0.lock_state().unwrap().providers.set_removed([]);

            // An unguarded review is valid only while the other reader still
            // has the same Skill under this name outside the shared home.
            let other = profile.join("other/demo");
            fs::create_dir_all(other.parent().unwrap()).unwrap();
            folder_link::create(&other, &skill).unwrap();
            let (already_visible, _) = plan(&engine, true);
            engine.change_extension(already_visible.clone()).unwrap();
            folder_link::remove(&link).unwrap();
            folder_link::remove(&other).unwrap();
            assert!(engine.change_extension(already_visible).is_err());
            absent(&link);
            assert_eq!(fs::read_to_string(&config).unwrap(), initial.to_string());

            let mut blocked = initial.clone();
            blocked["refuse"] = json!(true);
            fs::write(&config, blocked.to_string()).unwrap();
            assert!(change(&engine, true).is_err());
            absent(&link);
            assert_eq!(fs::read_to_string(&config).unwrap(), blocked.to_string());
            fs::write(&config, initial.to_string()).unwrap();
            let project = root.join("project");
            fs::create_dir(&project).unwrap();
            let local = project.join("project.json");
            fs::write(&local, blocked.to_string()).unwrap();
            assert!(
                engine
                    .dispatch(Command::AddProject {
                        command_id: "add-project".into(),
                        folder: project.to_string_lossy().into(),
                    })
                    .accepted
            );
            assert!(change(&engine, true).is_err());
            absent(&link);
            assert_eq!(fs::read_to_string(&config).unwrap(), initial.to_string());
            assert_eq!(fs::read_to_string(&local).unwrap(), blocked.to_string());
            fs::remove_file(local).unwrap();
        }
        assert_eq!(change(&engine, true).unwrap(), None);
        assert_eq!(link.canonicalize().unwrap(), skill.canonicalize().unwrap());
        let mut denied = initial.clone();
        denied["demo"] = json!("deny");
        assert_eq!(fs::read_to_string(&config).unwrap(), denied.to_string());
        engine.shutdown().await;
        drop(engine);

        if case == "edited" {
            denied["manual"] = json!(true);
            fs::write(&config, denied.to_string()).unwrap();
        } else if case == "namesake" {
            let other = root.join("other/demo");
            fs::create_dir_all(&other).unwrap();
            fs::write(other.join("SKILL.md"), "Other").unwrap();
            folder_link::remove(&link).unwrap();
            folder_link::create(&link, &other).unwrap();
        }
        let engine = open();
        let warning = change(&engine, false).unwrap();
        absent(&link);
        let expected = if case == "owned" {
            assert_eq!(warning, None);
            initial
        } else {
            denied
        };
        let actual = fs::read_to_string(&config).unwrap();
        assert_eq!(actual, expected.to_string(), "{case}");
        let original = fs::read_to_string(skill.join("SKILL.md")).unwrap();
        assert_eq!(original, "Original");
        engine.shutdown().await;
    }
}
