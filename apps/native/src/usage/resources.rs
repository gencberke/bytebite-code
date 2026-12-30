//! Resource usage view from the engine's latest sample (`screens/resource-usage-mapping.ts`
//! and `components/status-bar/resource-usage-indicator.tsx`).

use bytebite_code_contracts::{ResourceCoverage, ResourceFigures, ResourceUsageSample};

use crate::usage::instances::display_name;

const MB: f64 = 1024.0 * 1024.0;
const GB: f64 = 1024.0 * MB;

#[derive(Clone, Debug)]
pub(crate) struct ResourceView {
    pub cpu_label: Option<String>,
    pub memory_label: String,
    pub sessions: Vec<ResourceSessionRow>,
    pub runtimes: Vec<ResourceRuntimeRow>,
    pub unread_processes: Option<u32>,
    pub read_error: Option<String>,
    pub separate_previews_excluded: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ResourceSessionRow {
    pub id: String,
    pub title: String,
    pub provider: String,
    pub cpu_label: Option<String>,
    pub memory_label: String,
}

#[derive(Clone, Debug)]
pub(crate) struct ResourceRuntimeRow {
    pub provider: String,
    pub sessions: Vec<String>,
    pub cpu_label: Option<String>,
    pub memory_label: String,
}

/// One sample as the status bar readout shows it. A runtime with one Session
/// is that Session's row; one several Sessions share is a single runtime row.
pub(crate) fn view(sample: &ResourceUsageSample) -> ResourceView {
    let mut sessions = Vec::new();
    let mut runtimes = Vec::new();
    for row in &sample.rows {
        let provider = display_name(&row.provider);
        let (cpu_label, memory_label) = figures(&row.figures);
        if row.sessions.len() == 1 {
            if let Some(only) = row.sessions.first() {
                sessions.push(ResourceSessionRow {
                    id: only.session_id.clone(),
                    title: only.title.clone(),
                    provider,
                    cpu_label,
                    memory_label,
                });
                continue;
            }
        }
        runtimes.push(ResourceRuntimeRow {
            provider,
            sessions: row
                .sessions
                .iter()
                .map(|session| session.title.clone())
                .collect(),
            cpu_label,
            memory_label,
        });
    }
    let (cpu_label, memory_label) = match &sample.total {
        Some(total) => {
            let (cpu, memory) = figures(total);
            (cpu, memory)
        }
        None => (None, String::new()),
    };
    ResourceView {
        cpu_label,
        memory_label,
        sessions,
        runtimes,
        unread_processes: match sample.coverage {
            ResourceCoverage::Partial { unread } => Some(unread),
            ResourceCoverage::Complete => None,
        },
        read_error: sample.error.clone(),
        // In process-only mode the runtime samples the host PID alongside
        // the providers. The native window shares that PID with the engine.
        separate_previews_excluded: !sample.window_counted,
    }
}

fn figures(value: &ResourceFigures) -> (Option<String>, String) {
    (
        cpu_label(value.cpu_percent),
        memory_label(value.memory_bytes),
    )
}

/// Memory as Activity Monitor writes it: whole megabytes, gigabytes with one decimal.
pub(crate) fn memory_label(bytes: f64) -> String {
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else {
        format!("{} MB", (bytes / MB).round() as i64)
    }
}

/// CPU as a percent of one core; absent until measured, never 0% for lack of a reading.
pub(crate) fn cpu_label(percent: Option<f64>) -> Option<String> {
    percent.map(|value| format!("{}%", value.round() as i64))
}

/// The accessible label of the Resources status bar icon.
pub(crate) fn label(sample: Option<&ResourceUsageSample>) -> String {
    let Some(sample) = sample else {
        return "Resource usage".into();
    };
    let Some(total) = sample.total.as_ref().filter(|_| sample.error.is_none()) else {
        return "Resource usage could not be read".into();
    };
    let (cpu, memory) = figures(total);
    match cpu {
        None => format!("Resource usage: memory {memory}, CPU not measured yet"),
        Some(cpu) => format!("Resource usage: CPU {cpu}, memory {memory}"),
    }
}

/// Sampling status and coverage under the process rows.
pub(crate) fn notes(view: &ResourceView) -> Vec<String> {
    if view.read_error.is_some() {
        return Vec::new();
    }
    let mut notes = Vec::new();
    if view.cpu_label.is_none() {
        notes.push("CPU shows after the next reading.".to_owned());
    }
    if let Some(unread) = view.unread_processes.filter(|unread| *unread > 0) {
        let processes = if unread == 1 {
            "1 process".to_owned()
        } else {
            format!("{unread} processes")
        };
        notes.push(format!(
            "{processes} could not be read, so these figures may be low."
        ));
    }
    if view.separate_previews_excluded {
        notes.push("The desktop is included. Separate preview processes are excluded.".to_owned());
    }
    notes
}
