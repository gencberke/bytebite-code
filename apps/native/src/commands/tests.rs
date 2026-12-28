use super::*;
use bytebite_code_contracts::{
    ProviderCommandKind as Kind, ProviderCommandSource, WorkspaceMentionIndex,
};

fn entry(kind: Kind, name: &str) -> ProviderCommand {
    ProviderCommand {
        name: name.into(),
        kind,
        description: None,
        argument_hint: None,
        source: ProviderCommandSource::Project,
        plugin: None,
        skill_path: (kind == Kind::Skill).then(|| format!("skills/{name}/SKILL.md")),
        user_invocation_only: kind == Kind::Skill,
    }
}

#[::core::prelude::v1::test]
fn command_positions_and_skill_identity_survive_unicode_edits() {
    assert!(Token::at("open /src/lib", 13).is_none());
    assert!(Token::at("å", 1).is_none());
    let target = Target {
        instance: "agent-a".into(),
        workspace: "/worktree".into(),
        ..Target::default()
    };
    let raw = with_session_reference("hé /ré after", "s:1").unwrap();
    let at = "hé /ré".len();
    let token = Token::at(&raw, at).unwrap();
    assert!(
        token
            .replace(
                &raw,
                &Choice::Entry(entry(Kind::Command, "review")),
                &target
            )
            .is_none()
    );
    let CommandsEvent::Replace {
        text,
        cursor_byte,
        skill: Some(skill),
        ..
    } = token
        .replace(
            &raw,
            &Choice::Entry(entry(Kind::Skill, "révision")),
            &target,
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(split_session_references(&text), ("hé  after", vec!["s:1"]));
    assert_eq!(&text[..cursor_byte], "hé ");
    assert_eq!(
        (
            skill.name.as_str(),
            skill.workspace.as_str(),
            skill.provider_instance.as_str()
        ),
        ("révision", "/worktree", "agent-a")
    );
    assert!(skill.user_invocation_only);
    assert_eq!(skill.path.as_deref(), Some("skills/révision/SKILL.md"));
}

#[::core::prelude::v1::test]
fn file_mentions_rank_leaf_and_encode_the_literal_path_once() {
    let files = Files::new(WorkspaceMentionIndex {
        files: vec![
            "notes/index".into(),
            "a/old-notes".into(),
            "a/notes.md".into(),
        ],
        folders: vec!["b/notes".into()],
        partial: false,
    });
    let items = files.matches("NOTES");
    assert!(matches!(&items[0],Choice::File{path,folder:true} if path=="b/notes"));
    assert!(matches!(&items[1],Choice::File{path,..} if path=="a/notes.md"));
    let raw = "read @x now";
    let token = Token::at(raw, 7).unwrap();
    let item = Choice::File {
        path: "a b/ü[%3A](1)?#.md".into(),
        folder: false,
    };
    let CommandsEvent::Replace {
        text, cursor_byte, ..
    } = token.replace(raw, &item, &Target::default()).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        text,
        r"read [ü\[%3A\](1)?#.md](a%20b/%C3%BC%5B%253A%5D%281%29%3F%23.md) now"
    );
    assert_eq!(&text[cursor_byte..], "now");
}

#[::core::prelude::v1::test]
fn a_changed_skill_cannot_inherit_enter_from_a_removed_choice() {
    let mut choices = Choices::default();
    let old = entry(Kind::Skill, "review");
    choices.replace(vec![Choice::Entry(old.clone())], false);
    let mut new = old;
    new.source = ProviderCommandSource::Plugin;
    choices.replace(vec![Choice::Entry(new)], true);
    assert_eq!(choices.active, None);
    choices.step(true);
    assert_eq!(choices.active, Some(0));
    choices.replace(vec![Choice::Retry], true);
    assert_eq!(choices.active, None);
}

#[::core::prelude::v1::test]
fn references_only_parse_complete_trailing_paragraphs() {
    let literal = "[[read_session session_id=\"one\"]]\n\nmore";
    let once = with_session_reference(literal, "two").unwrap();
    assert!(with_session_reference(&once, "two").is_none());
    assert!(with_session_reference(&once, "malformed\"]]").is_none());
    let both = with_session_reference(&once, "three").unwrap();
    assert_eq!(
        split_session_references(&both),
        (literal, vec!["two", "three"])
    );
}
