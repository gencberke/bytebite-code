//! What an OpenCode Session reports about a model (GEN-302 slice 5). Its
//! efforts exist only once the model is set, and the model listing of
//! `opencode models` carries neither efforts nor display names, so the
//! adapter passes both on for the engine to learn (owner decision 3, D-74).
use bytebite_code_acp::ConfigOption;
use bytebite_code_provider::protocol::ProviderEvent;

/// The effort OpenCode offers for "the model's own default" (observed).
const DEFAULT_EFFORT: &str = "default";

/// The report for `model` from the model and effort options the Session
/// holds just after the model was set: the efforts it offers, in the order
/// listed, with OpenCode's own `default` as the default (or, if a model ever
/// lacks it, the effort the model starts at), and the display name of every
/// listed model. `None` unless the model option shows `model` current.
pub(crate) fn report(
    model: &str,
    models: Option<&ConfigOption>,
    effort: Option<&ConfigOption>,
) -> Option<ProviderEvent> {
    let models = models.filter(|option| option.current == model)?;
    let efforts: Vec<String> = effort
        .into_iter()
        .flat_map(|option| option.values.iter().map(|choice| choice.value.clone()))
        .collect();
    let default_effort = effort.and_then(|option| {
        option
            .values
            .iter()
            .find(|choice| choice.value == DEFAULT_EFFORT)
            .map(|choice| choice.value.clone())
            .or_else(|| Some(option.current.clone()))
    });
    let labels = models
        .values
        .iter()
        .map(|choice| (choice.value.clone(), choice.name.clone()))
        .collect();
    Some(ProviderEvent::ModelOptionsReported {
        model: model.into(),
        efforts,
        default_effort,
        labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_acp::ConfigValue;

    fn option(id: &str, current: &str, values: &[(&str, &str)]) -> ConfigOption {
        ConfigOption {
            id: id.into(),
            category: None,
            current: current.into(),
            values: values
                .iter()
                .map(|(value, name)| ConfigValue {
                    value: (*value).into(),
                    name: (*name).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_model_reports_its_efforts_with_opencodes_default_and_every_label() {
        // As 2.4.2 reported them after the free model was set (GEN-288).
        let models = option(
            "model",
            "opencode/deepseek-v4.1-flash-free",
            &[
                (
                    "opencode/deepseek-v4.1-flash-free",
                    "opencode/DeepSeek V4.1 Flash Free",
                ),
                ("opencode/big-pickle", "opencode/Big Pickle"),
            ],
        );
        let effort = option(
            "effort",
            "low",
            &[
                ("low", "Low"),
                ("high", "High"),
                ("max", "Max"),
                ("default", "Default"),
            ],
        );
        let Some(ProviderEvent::ModelOptionsReported {
            model,
            efforts,
            default_effort,
            labels,
        }) = report(
            "opencode/deepseek-v4.1-flash-free",
            Some(&models),
            Some(&effort),
        )
        else {
            panic!("no report");
        };
        assert_eq!(model, "opencode/deepseek-v4.1-flash-free");
        assert_eq!(efforts, ["low", "high", "max", "default"]);
        assert_eq!(default_effort.as_deref(), Some("default"));
        assert_eq!(labels["opencode/big-pickle"], "opencode/Big Pickle");

        // A model without an effort option reports none; a model option for
        // another model reports nothing.
        let plain = option("model", "opencode/big-pickle", &[]);
        assert!(matches!(
            report("opencode/big-pickle", Some(&plain), None),
            Some(ProviderEvent::ModelOptionsReported { efforts, default_effort: None, .. })
                if efforts.is_empty()
        ));
        assert!(report("opencode/deepseek-v4.1-flash-free", Some(&plain), None).is_none());
    }
}
