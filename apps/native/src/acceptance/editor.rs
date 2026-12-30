//! Hold one editor launch past a Session change, without spawning a real editor.
use super::{App, Desktop, Value, json};
use crate::inspector::EditorStatus;
use bytebite_code_contracts::{EditorOpenRequest, EditorOpenResult};

#[derive(Default)]
pub(in crate::desktop) struct EditorProbe {
    calls: usize,
    target: Value,
    release: Option<async_channel::Sender<()>>,
    pub(in crate::desktop) pending: bool,
}

impl EditorProbe {
    pub(in crate::desktop) fn launch(
        &mut self,
        request: &EditorOpenRequest,
    ) -> impl Future<Output = Result<EditorOpenResult, String>> + Send + use<> {
        self.calls += 1;
        self.target = json!([
            request.session_id,
            request.path,
            request.line,
            request.column
        ]);
        self.pending = true;
        let held = (self.calls == 1).then(|| {
            let (tx, rx) = async_channel::bounded(1);
            self.release = Some(tx);
            rx
        });
        async move {
            if let Some(rx) = held {
                let _ = rx.recv().await;
                return Err("The editor could not open this file.".into());
            }
            Ok(EditorOpenResult {
                position_forwarded: false,
                notice: None,
            })
        }
    }
}

impl Desktop {
    pub(super) fn driver_release_editor(&self) -> bool {
        self.editor_probe
            .as_ref()
            .and_then(|p| p.release.as_ref())
            .is_some_and(|tx| tx.try_send(()).is_ok())
    }

    pub(super) fn driver_editor_state(&self, cx: &App) -> Value {
        let Some(probe) = &self.editor_probe else {
            return Value::Null;
        };
        let feedback = self
            .inspector
            .read(cx)
            .visible_editor_attempt()
            .map(|a| &a.status);
        json!({
            "editor_calls": probe.calls,
            "editor_target": probe.target,
            "editor_pending": probe.pending,
            "editor_failure": matches!(feedback, Some(EditorStatus::Failed(_))),
            "editor_opening": matches!(feedback, Some(EditorStatus::Opening)),
        })
    }
}
