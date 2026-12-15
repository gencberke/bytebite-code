use bytebite_code_contracts::{ToolAction, ToolActionKind};

#[test]
fn target_and_intent_clip_to_240_characters_on_the_first_line() {
    let target = format!("{}🦈", "é".repeat(239));
    let intent = format!("{}界🙂", "ş".repeat(238));
    let action = ToolAction::new(
        ToolActionKind::Command,
        &format!("\u{2003}\t{target}切\t\r\nsecond line"),
        Some(&format!("\u{00a0}{intent}末 \r\nsecond line")),
    );
    assert_eq!(action.target, format!("{target}…"));
    assert_eq!(action.intent, Some(format!("{intent}…")));

    let action = ToolAction::new(
        ToolActionKind::Command,
        &format!("\u{2003}{target}\u{00a0}\r\nsecond line"),
        Some(&format!("\u{00a0}{intent}\u{2003}\r\nsecond line")),
    );
    assert_eq!(action.target, target);
    assert_eq!(action.intent, Some(intent));
}
