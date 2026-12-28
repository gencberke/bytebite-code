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
mod resources;
mod ui;
mod updates;

use async_channel::Sender;
use bytebite_code_contracts::Command;
use gpui::{AnyElement, App, Window};

use crate::connection::Model;
use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Usage,
    Updates,
    Resources,
}

/// The inner content of one status bar popover.
pub fn panel(
    which: Panel,
    model: &Model,
    p: Palette,
    dispatch: Sender<Command>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let _ = window;
    match which {
        Panel::Usage => ui::usage_panel(model, p, &dispatch, cx),
        Panel::Updates => ui::updates_panel(model, p, &dispatch, cx),
        Panel::Resources => ui::resources_panel(model, p, &dispatch, cx),
    }
}

/// The accessible label of one status bar icon, in the installed beta's words.
pub fn label(which: Panel, model: &Model) -> String {
    match which {
        Panel::Usage => "Usage".into(),
        Panel::Updates => updates::label(&updates::view(&model.snapshot)),
        Panel::Resources => {
            let view = model.resources.as_deref().map(resources::view);
            resources::label(view.as_ref())
        }
    }
}
