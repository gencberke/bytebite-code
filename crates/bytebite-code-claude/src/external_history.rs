use bytebite_code_provider::{
    external_history::{
        Author, ExternalHistory, History, HistoryError, HistoryHeader, HistoryMessage, MessageText,
        Transcript, read_records,
    },
    usage_history::parse_timestamp_ms,
};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    session_id: Option<String>,
    cwd: Option<String>,
    timestamp: Option<String>,
    is_sidechain: Option<bool>,
    is_meta: Option<bool>,
    is_compact_summary: Option<bool>,
    ai_title: Option<String>,
    custom_title: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    stop_reason: Option<String>,
    model: Option<String>,
    #[serde(default)]
    content: MessageText,
}

pub(super) fn header(line: &[u8], file_stem: &str) -> Result<HistoryHeader, HistoryError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Location {
        cwd: Option<String>,
        is_sidechain: Option<bool>,
        is_meta: Option<bool>,
        is_compact_summary: Option<bool>,
    }
    let location: Location = serde_json::from_slice(line).map_err(|_| HistoryError::Malformed)?;
    if location.is_sidechain == Some(true)
        || location.is_meta == Some(true)
        || location.is_compact_summary == Some(true)
    {
        return Ok(HistoryHeader::default());
    }
    // The full reader requires a canonical UUID stem and checks every
    // record against it. Use the same case normalization for exclusion.
    Ok(HistoryHeader {
        workspace: location.cwd,
        conversation_id: Some(file_stem.to_ascii_lowercase()),
    })
}

pub(super) fn read(source: Transcript<'_>) -> Result<ExternalHistory, HistoryError> {
    let id = Uuid::parse_str(source.file_stem).map_err(|_| HistoryError::Malformed)?;
    if id.is_nil() || !id.to_string().eq_ignore_ascii_case(source.file_stem) {
        return Err(HistoryError::Malformed);
    }
    let mut history = History::default();
    history.identify(&id.to_string())?;
    let mut rename = None;
    let mut settled = false;
    read_records(source.input, |record: Record| {
        if record.is_sidechain == Some(true)
            || record.is_meta == Some(true)
            || record.is_compact_summary == Some(true)
        {
            return Ok(());
        }
        if let Some(value) = record.session_id
            && Uuid::parse_str(&value).ok() != Some(id)
        {
            return Err(HistoryError::Ambiguous);
        }
        if let Some(cwd) = record.cwd {
            history.locate(&cwd)?;
        }
        if let Some(title) = record.custom_title {
            rename = Some(title.trim().to_owned()).filter(|t| !t.is_empty());
        }
        if let Some(title) = record.ai_title.filter(|v| !v.trim().is_empty()) {
            history.title = Some(title.trim().to_owned());
        }
        history.check_budget(rename.as_ref().map_or(0, String::len))?;
        let author = match record.kind.as_str() {
            "user" => Author::User,
            "assistant" => Author::Assistant,
            _ => return Ok(()),
        };
        // Text before a tool call is not the final answer. A later user or
        // tool-result record reopens the turn even if it has no visible text.
        settled = false;
        let Some(message) = record.message else {
            return Ok(());
        };
        if let Some(model) = message
            .model
            .filter(|s| !s.trim().is_empty() && s.trim() != "<synthetic>")
        {
            history.model = Some(model.trim().to_owned());
        }
        history.check_budget(rename.as_ref().map_or(0, String::len) + message.content.0.len())?;
        if message.content.0.is_empty() {
            return Ok(());
        }
        settled = author == Author::Assistant && message.stop_reason.as_deref() == Some("end_turn");
        history.push(HistoryMessage {
            author,
            text: message.content.0,
            timestamp_ms: record
                .timestamp
                .as_deref()
                .and_then(parse_timestamp_ms)
                .unwrap_or(source.modified_ms),
        })
    })?;
    history.title = rename.or(history.title);
    let mut result = history.finish()?;
    result.settled = settled;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_provider::Provider;
    use serde_json::json;

    const ID: &str = "1b31ea46-ec4d-4e40-97b8-60f2526046f4";

    fn decode(stem: &str, data: &str) -> Result<ExternalHistory, HistoryError> {
        let provider = crate::ClaudeProvider::new("unused".into());
        let reader = provider.external_history_reader().unwrap();
        (reader.decode)(Transcript {
            input: &mut data.as_bytes(),
            file_stem: stem,
            modified_ms: 42,
        })
    }

    fn request() -> String {
        json!({"type":"user","cwd":std::env::temp_dir(),"sessionId":ID,"message":{"content":"first"}}).to_string()
    }

    #[test]
    fn external_history_excludes_private_records_and_keeps_manual_rename() {
        let data = [
            request(),
            r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}"#.into(),
            r#"{"type":"user","isSidechain":true,"sessionId":"child","message":{"content":"child"}}"#.into(),
            r#"{"type":"user","isCompactSummary":true,"message":{"content":"summary"}}"#.into(),
            r#"{"type":"assistant","message":{"model":"chosen","content":[{"type":"text","text":"shown"},{"type":"tool_use","text":"private"}]}}"#.into(),
            r#"{"type":"assistant","message":{"model":"  <synthetic>  ","content":[]}}"#.into(),
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"private"}]}}"#.into(),
            r#"{"type":"custom-title","customTitle":"My title"}"#.into(),
            r#"{"type":"ai-title","aiTitle":"Automatic"}"#.into(),
        ].join("\n");
        let history = decode(ID, &data).unwrap();
        assert_eq!(history.conversation_id, ID);
        assert_eq!(history.title.as_deref(), Some("My title"));
        assert_eq!(history.model.as_deref(), Some("chosen"));
        assert_eq!(history.messages.len(), 2);
        assert_eq!(history.messages[1].text, "shown");
        assert_eq!(history.messages[1].author, Author::Assistant);
        assert_eq!(history.omitted, 0);
    }

    #[test]
    fn external_history_preserves_first_request_and_reports_gap() {
        let mut rows = vec![request()];
        for index in 1..=205 {
            rows.push(
                json!({"type":"assistant","message":{"content":index.to_string()}}).to_string(),
            );
        }
        let history = decode(ID, &rows.join("\n")).unwrap();
        assert_eq!(history.messages.len(), 200);
        assert_eq!(history.messages[0].text, "first");
        assert_eq!(history.messages[1].text, "7");
        assert_eq!(history.messages[199].text, "205");
        assert_eq!(history.omitted, 6);
    }

    #[test]
    fn external_history_refuses_mixed_sessions_and_workspaces() {
        assert_eq!(
            decode("not-a-uuid", &request()).err(),
            Some(HistoryError::Malformed)
        );
        assert_eq!(
            decode("bbb16ff0-2fec-470f-b326-3d0c6d693894", &request()).err(),
            Some(HistoryError::Ambiguous)
        );
        let other = json!({"type":"user","cwd":std::env::temp_dir().join("other"),"message":{"content":"other"}});
        assert_eq!(
            decode(ID, &format!("{}\n{other}", request())).err(),
            Some(HistoryError::Ambiguous)
        );
    }
}
