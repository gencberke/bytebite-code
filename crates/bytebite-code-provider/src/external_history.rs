//! The adapter reads one already-open transcript. It has no authority to
//! discover files, start a provider or admit a Session.
use serde::{
    Deserialize,
    de::{DeserializeOwned, SeqAccess, Visitor},
};
use std::{
    fmt,
    io::{BufRead, Read},
    path::PathBuf,
};

const MAX_RECORDS: usize = 100_000;
const MAX_INPUT: u64 = 4 * 1024 * 1024 * 1024;
const MAX_HISTORY: usize = 32 * 1024 * 1024;
const MAX_MESSAGES: usize = 200;

/// Closed failure categories. Never put transcript content into an error.
#[derive(Debug, PartialEq, Eq)]
pub enum HistoryError {
    Unreadable,
    Malformed,
    TooLarge,
    Ambiguous,
    Unsupported,
    NoConversation,
}

pub struct Transcript<'a> {
    pub input: &'a mut dyn BufRead,
    pub file_stem: &'a str,
    pub modified_ms: i64,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Author {
    User,
    Assistant,
}

pub struct HistoryMessage {
    pub author: Author,
    pub text: String,
    pub timestamp_ms: i64,
}

pub struct ExternalHistory {
    pub settled: bool,
    pub conversation_id: String,
    pub workspace: PathBuf,
    pub title: Option<String>,
    pub model: Option<String>,
    pub messages: Vec<HistoryMessage>,
    pub omitted: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TranscriptLayout {
    Codex,
    Claude,
}

/// Incomplete metadata is enough to exclude an unrelated file. The full
/// decoder is still authoritative for all matching or uncertain candidates.
#[derive(Default)]
pub struct HistoryHeader {
    pub workspace: Option<String>,
    pub conversation_id: Option<String>,
}

pub struct HistoryReader {
    pub layout: TranscriptLayout,
    /// Inspect a single metadata record without decoding any user content.
    pub header: fn(&[u8], &str) -> Result<HistoryHeader, HistoryError>,
    pub decode: fn(Transcript<'_>) -> Result<ExternalHistory, HistoryError>,
}

/// Bound the read before allocation, including a final line without a newline.
/// The caller projects only fields belonging to its provider's record format.
pub fn read_records<T: DeserializeOwned>(
    input: &mut dyn BufRead,
    mut accept: impl FnMut(T) -> Result<(), HistoryError>,
) -> Result<(), HistoryError> {
    let mut remaining = MAX_INPUT;
    let mut line = Vec::new();
    for index in 0..=MAX_RECORDS {
        line.clear();
        let limit = remaining.min(MAX_HISTORY as u64);
        let count = input
            .take(limit + 1)
            .read_until(b'\n', &mut line)
            .map_err(|_| HistoryError::Unreadable)?;
        if count == 0 {
            return Ok(());
        }
        if index == MAX_RECORDS || count as u64 > limit {
            return Err(HistoryError::TooLarge);
        }
        remaining -= count as u64;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        accept(serde_json::from_slice(&line).map_err(|_| HistoryError::Malformed)?)?;
    }
    Err(HistoryError::TooLarge)
}

/// Both formats encode content as a string or a sequence of typed blocks.
/// Skip nontext payloads in the JSON decoder, including tool return values.
#[derive(Default)]
pub struct MessageText(pub String);
impl<'de> Deserialize<'de> for MessageText {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct Content;
        impl<'de> Visitor<'de> for Content {
            type Value = MessageText;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("text or content blocks")
            }
            fn visit_str<E>(self, text: &str) -> Result<MessageText, E> {
                Ok(MessageText(text.trim().to_owned()))
            }
            fn visit_unit<E>(self) -> Result<MessageText, E> {
                Ok(MessageText::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut blocks: A) -> Result<MessageText, A::Error> {
                #[derive(Deserialize)]
                struct Block {
                    #[serde(rename = "type")]
                    kind: String,
                    text: Option<String>,
                }
                let mut output = String::new();
                while let Some(block) = blocks.next_element::<Block>()? {
                    if !matches!(block.kind.as_str(), "text" | "input_text" | "output_text") {
                        continue;
                    }
                    if let Some(text) = block
                        .text
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if !output.is_empty() {
                            output.push('\n');
                        }
                        output.push_str(text);
                    }
                }
                Ok(MessageText(output))
            }
        }
        decoder.deserialize_any(Content)
    }
}

#[derive(Default)]
pub struct History {
    pub conversation_id: Option<String>,
    pub workspace: Option<PathBuf>,
    pub title: Option<String>,
    pub model: Option<String>,
    messages: Vec<HistoryMessage>,
    bytes: usize,
}

impl History {
    pub fn identify(&mut self, id: &str) -> Result<(), HistoryError> {
        let id = id.trim();
        if id.is_empty() || id.len() > 512 || id.contains(char::is_control) {
            return Err(HistoryError::Malformed);
        }
        match &self.conversation_id {
            Some(previous) if previous != id => return Err(HistoryError::Ambiguous),
            None => self.conversation_id = Some(id.to_owned()),
            _ => {}
        }
        Ok(())
    }

    pub fn locate(&mut self, cwd: &str) -> Result<(), HistoryError> {
        let path = PathBuf::from(cwd);
        if !path.is_absolute() || cwd.contains('\0') {
            return Err(HistoryError::Malformed);
        }
        if self.workspace.as_ref().is_some_and(|existing| {
            !bytebite_code_contracts::path_spelling::same_path(existing, &path)
        }) {
            return Err(HistoryError::Ambiguous);
        }
        self.workspace = Some(path);
        Ok(())
    }

    /// Include adapter-owned pending prompts, titles and turn identifiers
    /// in the same limit as messages that have already been accepted.
    pub fn check_budget(&self, pending_bytes: usize) -> Result<(), HistoryError> {
        let used = self.bytes
            + self.title.as_ref().map_or(0, String::len)
            + self.model.as_ref().map_or(0, String::len)
            + self.conversation_id.as_ref().map_or(0, String::len)
            + self.workspace.as_ref().map_or(0, |p| p.as_os_str().len());
        if pending_bytes > MAX_HISTORY.saturating_sub(used) || used > MAX_HISTORY {
            return Err(HistoryError::TooLarge);
        }
        Ok(())
    }

    pub fn push(&mut self, message: HistoryMessage) -> Result<(), HistoryError> {
        self.check_budget(message.text.len())?;
        self.bytes += message.text.len();
        self.messages.push(message);
        Ok(())
    }

    pub fn finish(mut self) -> Result<ExternalHistory, HistoryError> {
        self.check_budget(0)?;
        let first_user = self
            .messages
            .iter()
            .position(|m| m.author == Author::User)
            .ok_or(HistoryError::NoConversation)?;
        let omitted = self.messages.len().saturating_sub(MAX_MESSAGES);
        if omitted > 0 {
            if first_user < omitted {
                let first = self.messages.remove(first_user);
                self.messages.drain(..omitted);
                self.messages.insert(0, first);
            } else {
                self.messages.drain(..omitted);
            }
        }
        Ok(ExternalHistory {
            settled: false,
            conversation_id: self.conversation_id.ok_or(HistoryError::NoConversation)?,
            workspace: self.workspace.ok_or(HistoryError::NoConversation)?,
            model: self.model,
            title: self.title,
            messages: self.messages,
            omitted,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_history_bounds_blank_input_and_refuses_read_failures() {
        let mut blank =
            std::io::BufReader::new(std::io::repeat(b'\n').take(MAX_RECORDS as u64 + 1));
        assert_eq!(
            read_records::<serde::de::IgnoredAny>(&mut blank, |_| Ok(())),
            Err(HistoryError::TooLarge)
        );

        struct Failing;
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("sensitive source name"))
            }
        }
        let mut input = std::io::BufReader::new((&b"{}\n"[..]).chain(Failing));
        let mut count = 0;
        let result = read_records::<serde::de::IgnoredAny>(&mut input, |_| {
            count += 1;
            Ok(())
        });
        assert_eq!(count, 1);
        assert_eq!(result, Err(HistoryError::Unreadable));
    }
    #[test]
    fn external_history_counts_metadata_and_pending_records_in_the_same_limit() {
        let mut history = History::default();
        history.identify("source").unwrap();
        history.title = Some("name".to_owned());
        history.model = Some("model".to_owned());
        history
            .push(HistoryMessage {
                author: Author::User,
                text: "hello".to_owned(),
                timestamp_ms: 1,
            })
            .unwrap();
        let available = MAX_HISTORY - "sourcenamemodelhello".len();
        assert_eq!(history.check_budget(available), Ok(()));
        assert_eq!(
            history.check_budget(available + 1),
            Err(HistoryError::TooLarge)
        );
    }
}
