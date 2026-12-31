use super::prepared_statements::PreparedStatements;
use bytebite_code_contracts::ApprovalRequest;
use rusqlite::{Connection, OptionalExtension};

pub(super) const PREFIX_BYTES: usize = 512;

fn prefix(text: &str) -> &str {
    // The same bounded prefix is available for both live and saved Items.
    let mut end = text.len().min(PREFIX_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub(super) fn line(text: &str) -> Option<String> {
    let prefix = prefix(text);
    let mut preview = String::new();
    let mut space = false;
    for ch in prefix.chars() {
        if ch.is_whitespace() {
            space = !preview.is_empty();
        } else if !ch.is_control() {
            if preview.len() + ch.len_utf8() + usize::from(space) > 160 {
                break;
            }
            if space {
                preview.push(' ');
                space = false;
            }
            preview.push(ch);
        }
    }
    (!preview.is_empty()).then_some(preview)
}

/// Whether [`line`] already broke at its 160-byte cap for `text`, so appending
/// more text cannot change the preview line. Avoids allocating the line.
pub(super) fn saturated(text: &str) -> bool {
    let mut length = 0_usize;
    let mut nonempty = false;
    let mut space = false;
    for ch in prefix(text).chars() {
        if ch.is_whitespace() {
            space = nonempty;
        } else if !ch.is_control() {
            let added = ch.len_utf8() + usize::from(space);
            if length + added > 160 {
                return true;
            }
            if space {
                length += 1;
                space = false;
            }
            length += ch.len_utf8();
            nonempty = true;
        }
    }
    length == 160
}

#[cfg(test)]
mod tests {
    use super::{line, saturated};

    #[test]
    fn saturated_tracks_line_cap_without_allocation() {
        let exact = "a".repeat(160);
        assert_eq!(line(&exact).unwrap().len(), 160);
        assert!(saturated(&exact));
        assert!(!saturated(&"a".repeat(159)));
        // The line breaks before a multibyte scalar that would pass 160 bytes.
        let over = format!("{}🙂", "a".repeat(159));
        assert_eq!(line(&over).unwrap(), "a".repeat(159));
        assert!(saturated(&over));
        assert!(!saturated("short reply"));
    }
}

pub(super) fn request(request: &ApprovalRequest) -> String {
    if let Some(question) = request
        .question
        .as_ref()
        .and_then(|value| value.questions.first())
    {
        return line(&question.prompt).unwrap_or_else(|| "Needs answer".into());
    }
    if request.is_command
        && let Some(command) = line(&request.subject)
    {
        return line(&format!("Wants to run {command}")).expect("command preview has a prefix");
    }
    line(&request.title).unwrap_or_else(|| "Needs approval".into())
}

pub(super) fn saved(db: &Connection, session_id: &str) -> Result<Option<String>, String> {
    let previews: Option<[Option<String>; 4]> = db
        .query_row_prepared(
            "SELECT
              CASE WHEN turn.status='\"failed\"' AND length(CAST(error.preview AS BLOB))<=512 THEN error.preview END,
              CASE WHEN length(CAST(reply.preview AS BLOB))<=512 THEN reply.preview END,
              CASE WHEN length(CAST(prompt.preview AS BLOB))<=512 THEN prompt.preview END,
              CASE WHEN length(CAST(message.header AS BLOB))<=262144 AND json_valid(message.header)
                   THEN substr(json_extract(message.header,'$.attachments[0].name'),1,512) END
             FROM paging_turns AS turn
             LEFT JOIN paging_texts AS error ON error.session_id=turn.session_id
                AND error.owner_id=turn.id AND error.field='error'
             LEFT JOIN paging_texts AS reply ON reply.session_id=turn.session_id
                AND reply.owner_id=turn.final_item_id AND reply.field='text'
             LEFT JOIN paging_texts AS prompt ON prompt.session_id=turn.session_id
                AND prompt.owner_id=turn.user_item_id AND prompt.field='text'
             LEFT JOIN paging_items AS message ON message.id=turn.user_item_id
             WHERE turn.session_id=?1
               -- An automatic compaction that has not failed keeps the preview before it (GEN-73).
               AND NOT (turn.status<>'\"failed\"' AND json_valid(turn.header)
                        AND coalesce(json_extract(turn.header,'$.compaction'),'')
                            IN ('onReturn','beforeCacheExpires'))
             ORDER BY turn.position DESC LIMIT 1",
            [session_id],
            |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?]),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(previews.and_then(|previews| previews.into_iter().flatten().find_map(|text| line(&text))))
}
