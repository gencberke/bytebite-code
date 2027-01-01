//! What the panel needs from the window's model. Reading the model while
//! drawing would draw the panel again with every event, so these are copies.
use super::{Context, Entity, Inspector};
use crate::connection::Model;
use bytebite_code_contracts::{EDITOR_SETTING_KEY, EditorPreference, EngineEvent, EngineUpdate};

/// Provider instance, its provider, and the names of its models by id.
type Listed = (String, String, Vec<(String, String)>);

#[derive(Default)]
pub(super) struct Shared {
    model: Option<Entity<Model>>,
    editor: EditorPreference,
    models: Vec<Listed>,
}

impl Shared {
    fn read(&mut self, cx: &Context<Inspector>) {
        let Some(model) = self.model.as_ref().map(|model| model.read(cx)) else {
            return;
        };
        self.editor = model
            .setting(EDITOR_SETTING_KEY)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default();
        self.models = model
            .snapshot
            .provider_checks
            .iter()
            .filter_map(|check| {
                let models = check
                    .availability
                    .as_ref()
                    .map(|available| &available.models)
                    .or_else(|| Some(&check.last_successful_catalog.as_ref()?.models))?;
                let names = models
                    .iter()
                    .map(|model| (model.id.clone(), model.label.clone()))
                    .collect();
                Some((
                    check.provider_instance.clone(),
                    check.provider.clone(),
                    names,
                ))
            })
            .collect();
    }

    /// "Open in VS Code", as the beta names the editor of the button.
    pub(super) fn open_label(&self) -> &'static str {
        match self.editor {
            EditorPreference::System => "Open in the default app",
            EditorPreference::Vscode => "Open in VS Code",
            EditorPreference::Cursor => "Open in Cursor",
        }
    }

    /// Another instance of the same provider also names a model. An id that no
    /// catalog lists shows as itself.
    pub(super) fn model_label(&self, instance: &str, id: &str) -> String {
        let named = |names: &[(String, String)]| {
            names
                .iter()
                .find(|(model, _)| model == id)
                .map(|(_, label)| label.clone())
        };
        let own = self.models.iter().find(|(name, ..)| name == instance);
        own.and_then(|(_, _, names)| named(names))
            .or_else(|| {
                let (_, provider, _) = own?;
                self.models
                    .iter()
                    .filter(|(_, other, _)| other == provider)
                    .find_map(|(_, _, names)| named(names))
            })
            .unwrap_or_else(|| id.to_owned())
    }
}

impl Inspector {
    pub(super) fn share(&mut self, model: &Entity<Model>, cx: &Context<Self>) {
        self.shared.model = Some(model.clone());
        self.shared.read(cx);
    }

    /// Events reach the model before the panel.
    pub(super) fn shared_updates(&mut self, events: &[EngineEvent], cx: &mut Context<Self>) {
        let affected = events.iter().any(|event| match &event.update {
            EngineUpdate::SettingChanged { setting } => setting.key == EDITOR_SETTING_KEY,
            EngineUpdate::SettingRemoved { key } => key == EDITOR_SETTING_KEY,
            EngineUpdate::ProviderCheckChanged { .. }
            | EngineUpdate::ProviderCheckRemoved { .. } => true,
            _ => false,
        });
        if affected {
            self.shared.read(cx);
            cx.notify();
        }
    }
}
