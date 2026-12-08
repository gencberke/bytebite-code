use serde_json::Value;
use sphyrna_contracts::{
    TaskStatus, TokenCounts, TurnContextUsage, TurnTask, TurnTasks, TurnUsage, TurnUsageCoverage,
    TurnUsageScope, TurnUsageSource,
};
use sphyrna_provider::protocol::ProviderEvent;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub fn root(frame: &Value) -> bool {
    frame.get("parent_tool_use_id").is_some_and(Value::is_null)
}

fn count(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

fn counts(value: &Value) -> Option<TokenCounts> {
    let uncached = count(&value["input_tokens"]);
    let cached = count(&value["cache_read_input_tokens"]);
    let created = count(&value["cache_creation_input_tokens"]);
    let output = count(&value["output_tokens"]);
    let contribution = |key: &str, known: Option<u32>| {
        if value[key].is_null() { Some(0) } else { known }
    };
    let input_tokens = uncached
        .and_then(|input| input.checked_add(contribution("cache_read_input_tokens", cached)?))
        .and_then(|input| input.checked_add(contribution("cache_creation_input_tokens", created)?));
    let reasoning = count(&value["output_tokens_details"]["thinking_tokens"]);
    let counts = TokenCounts {
        input_tokens,
        output_tokens: output,
        cached_input_tokens: cached,
        cache_creation_input_tokens: created,
        reasoning_output_tokens: reasoning.filter(|n| output.is_some_and(|output| *n <= output)),
    };
    counts.is_valid().then_some(counts)
}

/// The context window size Claude reported for each requested model. Claude names it only in
/// a Turn's final result, so the sizes outlive the Turn: later Turns show how full the window is
/// from their first reply instead of only after they end. Keys are the requested selection, not
/// the reply's model name, because context variants (`[1m]`) reply under the same name.
#[derive(Clone, Default)]
pub struct ContextWindows(Arc<Mutex<HashMap<String, u32>>>);

impl ContextWindows {
    fn get(&self, model: &str) -> Option<u32> {
        self.0.lock().unwrap().get(model).copied()
    }

    fn remember(&self, model: &str, window: u32) {
        self.0.lock().unwrap().insert(model.into(), window);
    }
}

/// The result's `modelUsage` entry for the model that replied. Its key can carry a context
/// suffix (`claude-opus-5-5[1m]`); a lone entry is the model of a single-model Turn.
fn reported_window(result: &Value, model: &str) -> Option<u32> {
    let usage = result["modelUsage"].as_object()?;
    let entry = usage
        .get(model)
        .or_else(|| {
            usage.iter().find_map(|(key, entry)| {
                (key.split('[').next() == Some(model)
                    || entry["canonicalModel"].as_str() == Some(model))
                .then_some(entry)
            })
        })
        .or_else(|| (usage.len() == 1).then(|| usage.values().next()).flatten())?;
    count(&entry["contextWindow"]).filter(|limit| *limit > 0)
}

pub struct Usage {
    context: Option<TurnContextUsage>,
    model: Option<String>,
    requested: String,
    windows: ContextWindows,
}

impl Usage {
    /// `requested` is the Turn's selected model, including any context variant.
    pub fn new(windows: ContextWindows, requested: &str) -> Self {
        Self {
            context: None,
            model: None,
            requested: requested.into(),
            windows,
        }
    }

    pub fn assistant(&mut self, message: &Value) -> Option<ProviderEvent> {
        let model = message["model"].as_str()?;
        if model == "<synthetic>" {
            return None;
        }
        let counts = counts(&message["usage"])?;
        counts.input_tokens?;
        // Assistant messages can be repeated by block. This is a replacement report.
        self.context = counts
            .input_tokens
            .zip(counts.output_tokens)
            .and_then(|(input, output)| input.checked_add(output))
            .map(|used_tokens| TurnContextUsage {
                used_tokens,
                max_tokens: self.windows.get(&self.requested),
            });
        self.model = Some(model.into());
        Some(ProviderEvent::UsageUpdated {
            usage: Some(TurnUsage {
                counts,
                coverage: TurnUsageCoverage::Partial,
                source: TurnUsageSource::ClaudeAssistantReports,
                scope: TurnUsageScope::MainAgent,
            }),
            context: self.context,
        })
    }

    pub fn reported_context_window(&self, result: &Value) -> Option<ProviderEvent> {
        let model = self.model.as_ref()?;
        let window = reported_window(result, model)?;
        self.windows.remember(&self.requested, window);
        let mut context = self.context?;
        if context.max_tokens == Some(window) {
            return None;
        }
        context.max_tokens = Some(window);
        Some(ProviderEvent::UsageUpdated {
            usage: None,
            context: Some(context),
        })
    }
}

/// Resumed native CLI results may include earlier conversation work. The adapter
/// does not treat those cumulative values as usage of the current Turn.
pub fn result_usage(result: &Value, fresh: bool, completed: bool) -> Option<TurnUsage> {
    if !fresh {
        return None;
    }
    let counts = counts(&result["usage"])?;
    if !completed
        && [
            counts.input_tokens,
            counts.output_tokens,
            counts.cached_input_tokens,
            counts.cache_creation_input_tokens,
        ]
        .into_iter()
        .flatten()
        .all(|count| count == 0)
    {
        return None;
    }
    let coverage = if completed && counts.input_tokens.is_some() && counts.output_tokens.is_some() {
        TurnUsageCoverage::Complete
    } else {
        TurnUsageCoverage::Partial
    };
    Some(TurnUsage {
        counts,
        coverage,
        source: TurnUsageSource::ClaudeResult,
        scope: TurnUsageScope::MainAgent,
    })
}

/// The usage of a Turn that went on into a waiting steer's turn. Claude states a result's
/// `usage` per turn of a streaming-input session (its `modelUsage` and cost are the running
/// totals), so the Turn's usage is the sum over its results. A count one result lacks leaves
/// the sum partial.
pub fn summed_usage(earlier: Option<TurnUsage>, later: Option<TurnUsage>) -> Option<TurnUsage> {
    let (earlier, later) = match (earlier, later) {
        (Some(earlier), Some(later)) => (earlier, later),
        (Some(one), None) | (None, Some(one)) => {
            return Some(TurnUsage {
                coverage: TurnUsageCoverage::Partial,
                ..one
            });
        }
        (None, None) => return None,
    };
    let mut whole = earlier.coverage == TurnUsageCoverage::Complete
        && later.coverage == TurnUsageCoverage::Complete;
    let mut add = |a: Option<u32>, b: Option<u32>| match (a, b) {
        (Some(a), Some(b)) => a.checked_add(b),
        (None, None) => None,
        (Some(one), None) | (None, Some(one)) => {
            whole = false;
            Some(one)
        }
    };
    let (a, b) = (earlier.counts, later.counts);
    let counts = TokenCounts {
        input_tokens: add(a.input_tokens, b.input_tokens),
        output_tokens: add(a.output_tokens, b.output_tokens),
        cached_input_tokens: add(a.cached_input_tokens, b.cached_input_tokens),
        cache_creation_input_tokens: add(
            a.cache_creation_input_tokens,
            b.cache_creation_input_tokens,
        ),
        reasoning_output_tokens: add(a.reasoning_output_tokens, b.reasoning_output_tokens),
    };
    let usage = TurnUsage {
        counts,
        coverage: if whole {
            TurnUsageCoverage::Complete
        } else {
            TurnUsageCoverage::Partial
        },
        ..later
    };
    usage.is_valid().then_some(usage)
}

#[derive(Default)]
pub struct Tasks {
    current: Option<TurnTasks>,
    pending: HashMap<String, (String, Value)>,
}

impl Tasks {
    pub fn start(&mut self, id: &str, name: &str, input: &Value) -> Option<ProviderEvent> {
        match name {
            "TodoWrite" => {
                let todos = input["todos"].as_array()?;
                if todos.len() > TurnTasks::MAX_STEPS {
                    return None;
                }
                let steps = todos
                    .iter()
                    .enumerate()
                    .map(|(index, todo)| {
                        Some(TurnTask {
                            id: format!("todo-{}", index + 1),
                            text: todo["content"].as_str()?.into(),
                            status: task_status(&todo["status"])?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                self.replace(steps)
            }
            "TaskCreate" | "TaskUpdate" | "TaskList" => {
                if id.len() <= 80 && self.pending.len() < TurnTasks::MAX_STEPS {
                    let field = |key: &str, max_bytes| {
                        input[key].as_str().filter(|text| text.len() <= max_bytes)
                    };
                    let input = serde_json::json!({
                        "subject": field("subject", 512),
                        "taskId": field("taskId", 80),
                        "status": field("status", 16),
                    });
                    self.pending.insert(id.into(), (name.into(), input));
                }
                None
            }
            _ => None,
        }
    }

    pub fn result(
        &mut self,
        id: &str,
        success: bool,
        content: &Value,
        structured: Option<&Value>,
    ) -> Option<ProviderEvent> {
        let (tool, input) = self.pending.remove(id)?;
        if !success {
            return None;
        }
        let result = structured.unwrap_or(content);
        if result["success"] == false {
            return None;
        }
        let mut steps = self
            .current
            .as_ref()
            .map(|tasks| tasks.steps.clone())
            .unwrap_or_default();
        match tool.as_str() {
            "TaskList" => {
                let tasks = result["tasks"].as_array()?;
                if tasks.len() > TurnTasks::MAX_STEPS {
                    return None;
                }
                steps = tasks
                    .iter()
                    .map(|task| {
                        Some(TurnTask {
                            id: task["id"].as_str()?.into(),
                            text: task["subject"].as_str()?.into(),
                            status: task_status(&task["status"])?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
            }
            "TaskCreate" => {
                let task = &result["task"];
                let confirmed = content
                    .as_str()
                    .and_then(|text| text.strip_prefix("Task #"))
                    .and_then(|text| text.split_once(" created successfully: "));
                let id = task["id"]
                    .as_str()
                    .or_else(|| confirmed.map(|(id, _)| id))?;
                let text = task["subject"]
                    .as_str()
                    .or_else(|| confirmed.map(|(_, text)| text))
                    .or_else(|| input["subject"].as_str())?;
                if let Some(existing) = steps.iter_mut().find(|step| step.id == id) {
                    existing.text = text.into();
                } else {
                    steps.push(TurnTask {
                        id: id.into(),
                        text: text.into(),
                        status: TaskStatus::Pending,
                    });
                }
            }
            "TaskUpdate" => {
                let id = input["taskId"]
                    .as_str()
                    .or_else(|| result["taskId"].as_str())?;
                let textual_ack = content
                    .as_str()
                    .and_then(|text| text.strip_prefix("Updated task #"))
                    .and_then(|text| text.strip_prefix(id))
                    .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(' '));
                if result["success"] != true && !textual_ack {
                    return None;
                }
                let index = steps.iter().position(|task| task.id == id)?;
                if input["status"] == "deleted" {
                    steps.remove(index);
                } else {
                    let step = &mut steps[index];
                    if let Some(text) = input["subject"].as_str() {
                        step.text = text.into();
                    }
                    if let Some(status) = task_status(&input["status"]) {
                        step.status = status;
                    }
                }
            }
            _ => return None,
        }
        self.replace(steps)
    }

    fn replace(&mut self, steps: Vec<TurnTask>) -> Option<ProviderEvent> {
        let tasks = TurnTasks {
            explanation: None,
            steps,
        };
        if !tasks.is_valid() || self.current.as_ref() == Some(&tasks) {
            return None;
        }
        self.current = Some(tasks.clone());
        Some(ProviderEvent::TasksUpdated { tasks })
    }
}

fn task_status(value: &Value) -> Option<TaskStatus> {
    match value.as_str()? {
        "pending" => Some(TaskStatus::Pending),
        "in_progress" => Some(TaskStatus::InProgress),
        "completed" => Some(TaskStatus::Completed),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reply(model: &str) -> Value {
        json!({"model": model, "usage": {"input_tokens": 100, "output_tokens": 20}})
    }

    fn context(event: Option<ProviderEvent>) -> Option<TurnContextUsage> {
        match event? {
            ProviderEvent::UsageUpdated { context, .. } => context,
            _ => None,
        }
    }

    fn settle(usage: &Usage, key: &str, window: u32) -> Option<u32> {
        let result = json!({"modelUsage": {key: {"contextWindow": window}}});
        context(usage.reported_context_window(&result))?.max_tokens
    }

    #[test]
    fn a_turn_continued_into_a_steer_sums_its_results_usage() {
        let first = json!({"usage":{"input_tokens":3,"output_tokens":2,
            "cache_read_input_tokens":10,"cache_creation_input_tokens":0}});
        let second = json!({"usage":{"input_tokens":5,"output_tokens":4,
            "cache_read_input_tokens":20,"cache_creation_input_tokens":1}});
        let summed = summed_usage(
            result_usage(&first, true, true),
            result_usage(&second, true, true),
        )
        .unwrap();
        assert_eq!(summed.counts.input_tokens, Some(13 + 26));
        assert_eq!(summed.counts.output_tokens, Some(6));
        assert_eq!(summed.counts.cached_input_tokens, Some(30));
        assert_eq!(summed.coverage, TurnUsageCoverage::Complete);
        // A later result without usage leaves only part of the Turn counted.
        let part = summed_usage(result_usage(&first, true, true), None).unwrap();
        assert_eq!(part.coverage, TurnUsageCoverage::Partial);
        assert_eq!(summed_usage(None, None), None);
    }

    #[test]
    fn a_later_turn_knows_the_window_from_its_first_reply() {
        let windows = ContextWindows::default();
        let mut first = Usage::new(windows.clone(), "opus[1m]");
        let opening = context(first.assistant(&reply("claude-opus-5-5"))).unwrap();
        assert_eq!(opening.max_tokens, None);
        assert_eq!(
            settle(&first, "claude-opus-5-5[1m]", 1_000_000),
            Some(1_000_000)
        );

        let mut next = Usage::new(windows, "opus[1m]");
        let opening = context(next.assistant(&reply("claude-opus-5-5"))).unwrap();
        assert_eq!(opening.used_tokens, 120);
        assert_eq!(opening.max_tokens, Some(1_000_000));
    }

    #[test]
    fn alternating_context_variants_keep_their_own_window() {
        let windows = ContextWindows::default();
        let mut extended = Usage::new(windows.clone(), "opus[1m]");
        extended.assistant(&reply("claude-opus-5-5"));
        settle(&extended, "claude-opus-5-5[1m]", 1_000_000);

        // The standard variant replies under the same model name.
        let mut standard = Usage::new(windows.clone(), "opus");
        let opening = context(standard.assistant(&reply("claude-opus-5-5"))).unwrap();
        assert_eq!(opening.max_tokens, None);
        assert_eq!(settle(&standard, "claude-opus-5-5", 200_000), Some(200_000));

        for (requested, window) in [("opus[1m]", 1_000_000), ("opus", 200_000)] {
            let mut usage = Usage::new(windows.clone(), requested);
            let opening = context(usage.assistant(&reply("claude-opus-5-5"))).unwrap();
            assert_eq!(opening.max_tokens, Some(window), "{requested}");
        }
    }
}
