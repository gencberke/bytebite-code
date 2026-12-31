use bytebite_code_contracts::{TaskStatus, TurnTask, TurnTasks};

/// An agent's checklist as the Turn's tasks, without its blank steps. Which
/// words mean which status is the agent's.
pub fn task_list<'a>(steps: impl Iterator<Item = (&'a str, TaskStatus)>) -> TurnTasks {
    let steps = steps
        .filter(|(text, _)| !text.trim().is_empty())
        .take(TurnTasks::MAX_STEPS)
        .enumerate()
        .map(|(index, (text, status))| TurnTask {
            id: format!("step-{index}"),
            text: text[..text.floor_char_boundary(512)].into(),
            status,
        })
        .collect();
    TurnTasks {
        explanation: None,
        steps,
    }
}
