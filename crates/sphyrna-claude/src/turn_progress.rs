use serde_json::Value;
use sphyrna_contracts::{
    TaskStatus, TokenCounts, TurnContextUsage, TurnTask, TurnTasks, TurnUsage, TurnUsageCoverage,
    TurnUsageScope, TurnUsageSource,
};
use sphyrna_provider::protocol::ProviderEvent;
use std::collections::HashMap;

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

#[derive(Default)]
pub struct Usage {
    context: Option<TurnContextUsage>,
    model: Option<String>,
}

impl Usage {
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
                max_tokens: None,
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
        let mut context = self.context?;
        let model = self.model.as_ref()?;
        context.max_tokens =
            count(&result["modelUsage"][model]["contextWindow"]).filter(|limit| *limit > 0);
        context.max_tokens?;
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
