//! Status bar Usage, Provider updates and Resources popovers (GEN-44, GEN-80,
//! GEN-113, GEN-137, GEN-146), ported from the installed beta's source:
//! `components/status-bar/{provider-usage,provider-update,resource-usage}-indicator.tsx`,
//! `components/usage/{lowest-balances,usage-limits-wording}.ts*`,
//! `screens/{usage-limits-mapping,provider-mapping,resource-usage-mapping}.ts`.
//!
//! The shell owns the status bar icons, popover surfaces, opening/closing, the
//! watch commands and the minute clock. This module projects the live model
//! and renders each popover's inner content, its refresh/action buttons and
//! their busy and actual states. It sends only the commands those inner
//! controls own through the supplied dispatch channel.

mod instances;
pub(crate) mod limits;
pub use limits::UsageView;
mod resources;
mod ui;
pub(crate) use ui::installer_output;
pub(crate) use updates::{outdated_update_label, update_impact};
mod updates;
pub use updates::UpdatedNotice;

use crate::dispatch::{StatusAction, StatusRequests};
use gpui::{AnyElement, App, Div, Entity, Stateful};

use crate::connection::Model;
use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Usage,
    Updates,
    Resources,
}

/// Both surfaces share admission, including before the next redraw.
pub fn submit(requests: &Entity<StatusRequests>, action: StatusAction, cx: &mut App) -> bool {
    requests.update(cx, |requests, cx| {
        let sent = requests.submit(action);
        cx.notify();
        sent
    })
}

/// The inner content of one status bar popover.
pub fn panel(
    which: Panel,
    awaiting_sample: bool,
    model: &Model,
    p: Palette,
    requests: &Entity<StatusRequests>,
    cx: &App,
    session_button: impl Fn(&str, &str) -> Stateful<Div>,
) -> AnyElement {
    match which {
        Panel::Usage => ui::usage_panel(model, p, requests, cx),
        Panel::Updates => ui::updates_panel(model, p, requests, cx),
        Panel::Resources => ui::resources_panel(model, awaiting_sample, p, session_button),
    }
}

/// The accessible label of one status bar icon, in the installed beta's words.
pub fn label(which: Panel, model: &Model, awaiting_sample: bool) -> String {
    match which {
        Panel::Usage => "Usage".into(),
        Panel::Updates => updates::label(&updates::view(&model.snapshot)),
        Panel::Resources => {
            resources::label(model.resources.as_deref().filter(|_| !awaiting_sample))
        }
    }
}
