//! GPUI views for the status bar's Usage, Provider updates and Resources
//! popovers. The outer popover surface, opening/closing, watch commands and
//! minute clock belong to the shell; these panels render the actual states,
//! send the commands their refresh and action buttons own, and read every
//! value from the live model.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dispatch::Dispatch;
use bytebite_code_contracts::{Command, ProviderUpdateState};
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, Pixels, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, px, relative,
};
use gpui_component::{Icon, IconName, Sizable};

use crate::connection::Model;
use crate::theme::Palette;
use crate::usage::limits::{self, ProviderUsage, UsageMeter, UsageWindow};
use crate::usage::resources;
use crate::usage::updates::{self, UpdateEntry};

#[cfg(target_os = "macos")]
const MONO_FONT: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONO_FONT: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONO_FONT: &str = "monospace";

static COMMAND_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static EXPANDED_PROVIDERS: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();

fn expanded_providers() -> &'static Mutex<BTreeSet<String>> {
    EXPANDED_PROVIDERS.get_or_init(|| Mutex::new(BTreeSet::new()))
}

fn is_expanded(provider: &str) -> bool {
    expanded_providers()
        .lock()
        .map(|expanded| expanded.contains(provider))
        .unwrap_or(false)
}

fn toggle_expanded(provider: &str) {
    let mut expanded = expanded_providers()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !expanded.remove(provider) {
        expanded.insert(provider.to_owned());
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as f64)
        .unwrap_or(0.0)
}

fn command_id(prefix: &str) -> String {
    let sequence = COMMAND_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let millis = now_ms() as u64;
    format!("native-{prefix}-{millis}-{sequence}")
}

fn send_command(cx: &mut App, dispatch: &Dispatch, command: Command) {
    let dispatch = dispatch.clone();
    cx.background_executor()
        .spawn(async move {
            dispatch.send_wait(command).await;
        })
        .detach();
}

fn xs_size(p: Palette) -> Pixels {
    px((p.ui_size - 2.0).max(9.0))
}

fn row_size(p: Palette) -> Pixels {
    px(p.ui_size)
}

fn button_text_size(p: Palette) -> Pixels {
    row_size(p)
}

#[derive(Clone, Copy)]
enum ButtonKind {
    Default,
    Outline,
    Ghost,
}

fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
    color: Hsla,
    disabled: bool,
    p: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let mut button = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.))
        .rounded_lg()
        .text_color(color)
        .child(Icon::new(icon).with_size(px(14.)).text_color(color));
    if disabled {
        button = button.opacity(0.5);
    } else {
        button = button
            .cursor_pointer()
            .hover(|style| style.bg(p.hover))
            .on_click(on_click);
    }
    button.role(Role::Button).aria_label(label)
}

fn text_button(
    id: impl Into<ElementId>,
    text: &'static str,
    kind: ButtonKind,
    disabled: bool,
    p: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut button = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(28.))
        .px(px(12.))
        .gap(px(6.))
        .rounded_lg()
        .text_size(button_text_size(p))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.to_owned());
    button = match kind {
        ButtonKind::Default => button.bg(p.accent).text_color(p.accent_text),
        ButtonKind::Outline => button
            .bg(p.background)
            .text_color(p.foreground)
            .border_1()
            .border_color(p.border),
        ButtonKind::Ghost => button.text_color(p.foreground),
    };
    if disabled {
        button = button.opacity(0.5);
    } else {
        button = (match kind {
            ButtonKind::Default => button
                .cursor_pointer()
                .hover(|style| style.bg(p.accent.opacity(0.9))),
            ButtonKind::Outline | ButtonKind::Ghost => {
                button.cursor_pointer().hover(|style| style.bg(p.hover))
            }
        })
        .on_click(on_click);
    }
    button.role(Role::Button).aria_label(text)
}

fn status_icon(icon: IconName, color: Hsla) -> Icon {
    Icon::new(icon).with_size(px(14.)).text_color(color)
}

fn balance_bar(left: f64, p: Palette) -> Div {
    let share = limits::percent(left) as f32 / 100.0;
    div()
        .h(px(6.))
        .rounded_full()
        .bg(p.foreground.opacity(0.10))
        .child(
            div()
                .h(px(6.))
                .w(relative(share))
                .rounded_full()
                .bg(p.foreground.opacity(0.75)),
        )
}

fn provider_heading(
    provider: &str,
    plan: Option<&str>,
    p: Palette,
    fill: bool,
    colors: bool,
) -> Div {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .min_w(px(0.))
        .text_size(row_size(p))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.foreground)
        .child(crate::provider_mark::provider_mark(provider, colors, p))
        .child(div().truncate().child(provider.to_owned()));
    if let Some(plan) = plan.filter(|plan| !plan.is_empty()) {
        row = row.child(
            div()
                .truncate()
                .min_w(px(0.))
                .flex_initial()
                .text_size(xs_size(p))
                .font_weight(FontWeight::NORMAL)
                .text_color(p.muted)
                .child(plan.to_owned()),
        );
    }
    if fill {
        row = row.flex_1();
    }
    row
}

pub(crate) fn usage_panel(model: &Model, p: Palette, dispatch: &Dispatch) -> AnyElement {
    let usage = limits::view(&model.snapshot, now_ms());
    let mut header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .h(px(36.))
        .pr(px(6.))
        .pl(px(12.))
        .text_size(xs_size(p))
        .child(
            div()
                .text_size(row_size(p))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
                .child("Lowest remaining".to_owned()),
        );
    if let Some(updated) = &usage.updated_label {
        header = header.child(div().ml_auto().text_color(p.muted).child(updated.clone()));
    }
    let dispatch_refresh = dispatch.clone();
    let refresh = icon_button(
        ("usage-refresh", 0usize),
        IconName::RotateCw,
        "Refresh usage limits",
        p.muted,
        false,
        p,
        move |_, _, cx| {
            send_command(
                cx,
                &dispatch_refresh,
                Command::RefreshUsageLimits {
                    command_id: command_id("usage-refresh"),
                    provider_instance: None,
                },
            );
        },
    );
    let refresh = if usage.updated_label.is_some() {
        refresh
    } else {
        refresh.ml_auto()
    };
    header = header.child(refresh);

    let body = if usage.providers.is_empty() {
        div()
            .px(px(12.))
            .pb(px(12.))
            .text_color(p.muted)
            .child(limits::no_provider_limits_label().to_owned())
            .into_any_element()
    } else {
        let mut list = div().mx(px(4.)).flex().flex_col();
        let colors = crate::theme::appearance_from_settings(&model.settings).provider_colors;
        for (index, entry) in usage.providers.iter().enumerate() {
            list = list.child(provider_balance(index, entry, p, colors));
        }
        list.into_any_element()
    };

    div()
        .id(("usage-panel", 0usize))
        .role(Role::Dialog)
        .aria_label("Usage limits")
        .flex()
        .flex_col()
        .w(px(336.))
        .overflow_y_scroll()
        .text_size(xs_size(p))
        .text_color(p.foreground)
        .child(header)
        .child(body)
        .into_any_element()
}

fn provider_balance(index: usize, entry: &ProviderUsage, p: Palette, colors: bool) -> AnyElement {
    let provider = entry.provider.clone();
    let expanded = is_expanded(&provider);
    let mut lowest: Option<(&UsageWindow, &UsageMeter)> = None;
    for window in &entry.windows {
        for meter in &window.meters {
            if lowest.is_none_or(|(_, best)| meter.left < best.left) {
                lowest = Some((window, meter));
            }
        }
    }

    let mut section = div()
        .id(("usage-provider-section", index))
        .aria_label(provider.clone())
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(p.border);

    let Some((window, meter)) = lowest else {
        return section
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .px(px(12.))
                    .py(px(12.))
                    .child(provider_heading(
                        &entry.provider,
                        entry.plan.as_deref(),
                        p,
                        false,
                        colors,
                    ))
                    .child(
                        div().text_color(p.muted).child(
                            entry
                                .unavailable
                                .clone()
                                .unwrap_or_else(|| "No plan limits for this account.".into()),
                        ),
                    ),
            )
            .into_any_element();
    };
    section = section.py(px(4.));

    let top = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .child(provider_heading(
            &entry.provider,
            entry.plan.as_deref(),
            p,
            true,
            colors,
        ))
        .child(
            div()
                .flex_none()
                .text_size(row_size(p))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
                .child(format!("{}% left", limits::percent(meter.left))),
        )
        .child(
            Icon::new(if expanded {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .with_size(px(16.))
            .text_color(p.muted),
        );

    let mut row = div()
        .id(("usage-provider", index))
        .flex()
        .flex_col()
        .items_stretch()
        .gap(px(8.))
        .px(px(12.))
        .py(px(12.))
        .rounded_lg()
        .cursor_pointer()
        .hover(|style| style.bg(p.hover))
        .child(top);
    if !expanded {
        let mut parts: Vec<&str> = Vec::new();
        if !window.label.is_empty() {
            parts.push(window.label.as_str());
        }
        if let Some(label) = meter.label.as_deref().filter(|label| !label.is_empty()) {
            parts.push(label);
        }
        let mut meta = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .text_size(xs_size(p))
            .text_color(p.muted)
            .child(div().min_w(px(0.)).truncate().child(parts.join(" · ")));
        let right = if let Some(reset) = &meter.reset_label {
            format!("Refills in {reset}")
        } else if meter.awaiting_refresh {
            limits::awaiting_refresh_label().to_owned()
        } else {
            String::new()
        };
        if !right.is_empty() {
            meta = meta.child(div().flex_none().child(right));
        }
        row = row.child(balance_bar(meter.left, p).w_full()).child(meta);
    }
    let toggle_name = provider.clone();
    row = row.on_click(move |_, _, cx| {
        toggle_expanded(&toggle_name);
        cx.refresh_windows();
    });
    section = section.child(row.role(Role::Button).aria_label(provider.clone()));
    if let Some(unavailable) = &entry.unavailable {
        section = section.child(
            div()
                .px(px(12.))
                .pb(px(8.))
                .text_size(xs_size(p))
                .text_color(p.muted)
                .child(unavailable.clone()),
        );
    }
    if expanded {
        let mut details = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .px(px(12.))
            .pb(px(12.))
            .text_size(xs_size(p));
        for window in &entry.windows {
            let mut column = div().flex().flex_col().gap(px(8.));
            let mut heading = div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
                .child(window.label.clone());
            if window
                .meters
                .iter()
                .any(|meter| meter.reset_label.is_some())
            {
                heading = heading.child(
                    div()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.muted)
                        .child("Refills in".to_owned()),
                );
            }
            column = column.child(heading);
            for meter in &window.meters {
                let label = meter
                    .label
                    .clone()
                    .unwrap_or_else(|| limits::all_models_label().to_owned());
                let percent = limits::percent(meter.left);
                let reset = meter.reset_label.clone().unwrap_or_else(|| "—".into());
                column = column.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .w(px(64.))
                                .flex_none()
                                .truncate()
                                .text_color(p.foreground)
                                .child(label),
                        )
                        .child(balance_bar(meter.left, p).flex_1())
                        .child(
                            div()
                                .w(px(32.))
                                .flex_none()
                                .text_right()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.foreground)
                                .child(format!("{percent}%")),
                        )
                        .child(
                            div()
                                .w(px(56.))
                                .flex_none()
                                .text_right()
                                .text_color(p.muted)
                                .child(reset),
                        ),
                );
            }
            details = details.child(column);
        }
        section = section.child(details);
    }
    section.into_any_element()
}

pub(crate) fn updates_panel(
    model: &Model,
    p: Palette,
    dispatch: &Dispatch,
    _cx: &mut App,
) -> AnyElement {
    let view = updates::view(&model.snapshot);
    let colors = crate::theme::appearance_from_settings(&model.settings).provider_colors;
    let checking = updates::checking(&view);
    let busy = updates::busy(&view);
    let message = updates::check_message(&view);
    let runnable = updates::runnable(&view);
    let retry_instances = updates::retry_instances(&view);
    let dismiss_instances = updates::dismiss_instances(&view);

    let dispatch_refresh = dispatch.clone();
    let refresh = icon_button(
        ("updates-refresh", 0usize),
        if checking {
            IconName::LoaderCircle
        } else {
            IconName::RotateCw
        },
        "Refresh provider updates",
        p.muted,
        busy,
        p,
        move |_, _, cx| {
            send_command(
                cx,
                &dispatch_refresh,
                Command::RefreshProviderUpdates {
                    command_id: command_id("updates-refresh"),
                },
            );
        },
    );
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .pr(px(6.))
        .pl(px(12.))
        .pt(px(6.))
        .child(
            div()
                .text_size(xs_size(p))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child("Provider updates".to_owned()),
        )
        .child(refresh);

    let mut root = div()
        .id(("updates-panel", 0usize))
        .role(Role::Dialog)
        .aria_label("Provider updates")
        .flex()
        .flex_col()
        .gap(px(12.))
        .w(px(320.))
        .pb(px(12.))
        .text_size(xs_size(p))
        .text_color(p.foreground);
    root = root.child(header);
    if !message.is_empty() {
        root = root.child(div().px(px(12.)).text_color(p.muted).child(message));
    }

    let Some(state) = updates::indicator_state(&view) else {
        return root.into_any_element();
    };
    let settled = matches!(
        state,
        ProviderUpdateState::Failed | ProviderUpdateState::Outdated
    );
    let updating = updates::updating(&view);

    let first: Vec<(usize, &UpdateEntry)> = view
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            if settled {
                matches!(
                    entry.state,
                    ProviderUpdateState::Failed | ProviderUpdateState::Outdated
                )
            } else {
                true
            }
        })
        .collect();
    if !first.is_empty() {
        root = root.child(update_entries(first, p, colors));
    }

    if settled {
        let mut actions = div().flex().flex_row().flex_wrap().gap(px(8.)).px(px(12.));
        if !retry_instances.is_empty() {
            let kind = if runnable.is_empty() {
                ButtonKind::Default
            } else {
                ButtonKind::Outline
            };
            let dispatch_retry = dispatch.clone();
            let ids = retry_instances;
            actions = actions.child(text_button(
                ("updates-retry", 0usize),
                "Try again",
                kind,
                busy,
                p,
                move |_, _, cx| {
                    for instance in &ids {
                        send_command(
                            cx,
                            &dispatch_retry,
                            Command::UpdateProviders {
                                command_id: command_id("updates-retry"),
                                provider_instance: Some(instance.clone()),
                            },
                        );
                    }
                },
            ));
        }
        let dispatch_dismiss = dispatch.clone();
        let ids = dismiss_instances;
        actions = actions.child(text_button(
            ("updates-dismiss", 0usize),
            "Dismiss",
            ButtonKind::Ghost,
            busy,
            p,
            move |_, _, cx| {
                for instance in &ids {
                    send_command(
                        cx,
                        &dispatch_dismiss,
                        Command::DismissProviderUpdate {
                            command_id: command_id("updates-dismiss"),
                            provider_instance: instance.clone(),
                        },
                    );
                }
            },
        ));
        root = root.child(actions);

        let remaining: Vec<(usize, &UpdateEntry)> = view
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                !matches!(
                    entry.state,
                    ProviderUpdateState::Failed | ProviderUpdateState::Outdated
                )
            })
            .collect();
        if !remaining.is_empty() {
            root = root.child(update_entries(remaining, p, colors));
        }
    }

    let mut footer = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(12.))
        .text_size(xs_size(p));
    let mut has_footer = false;
    if state == ProviderUpdateState::Updating && runnable.is_empty() {
        let names: Vec<&str> = updating
            .iter()
            .map(|entry| entry.provider_name.as_str())
            .collect();
        footer = footer.child(
            div()
                .text_color(p.muted)
                .child(updates::update_impact(names)),
        );
        has_footer = true;
    }
    if state == ProviderUpdateState::Updated {
        footer = footer.child(
            div()
                .text_color(p.muted)
                .child("New messages use the updated version.".to_owned()),
        );
        has_footer = true;
    }
    if !runnable.is_empty() {
        let dispatch_update = dispatch.clone();
        let button = text_button(
            ("updates-all", 0usize),
            "Update all",
            ButtonKind::Default,
            busy,
            p,
            move |_, _, cx| {
                send_command(
                    cx,
                    &dispatch_update,
                    Command::UpdateProviders {
                        command_id: command_id("updates-all"),
                        provider_instance: None,
                    },
                );
            },
        )
        .w_full();
        let names: Vec<&str> = runnable
            .iter()
            .map(|entry| entry.provider_name.as_str())
            .collect();
        footer = footer.child(
            div().flex().flex_col().gap(px(8.)).child(button).child(
                div()
                    .text_color(p.muted)
                    .child(updates::update_impact(names)),
            ),
        );
        has_footer = true;
    }
    if has_footer {
        root = root.child(footer);
    }
    root.into_any_element()
}

fn update_entries(entries: Vec<(usize, &UpdateEntry)>, p: Palette, colors: bool) -> Div {
    let mut list = div().flex().flex_col().gap(px(16.)).px(px(12.));
    for (index, entry) in entries {
        list = list.child(update_entry(index, entry, p, colors));
    }
    list
}

fn update_entry(index: usize, entry: &UpdateEntry, p: Palette, colors: bool) -> Div {
    let mut item = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .text_size(xs_size(p))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(crate::provider_mark::provider_mark(
                    &entry.provider_kind,
                    colors,
                    p,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.foreground)
                        .child(entry.provider_name.clone()),
                )
                .child(entry_status(entry, p)),
        );

    if entry.state == ProviderUpdateState::Updating {
        if let Some(output) = entry.output.as_deref() {
            item = item.child(
                div()
                    .truncate()
                    .font_family(MONO_FONT)
                    .text_color(p.muted)
                    .child(output.to_owned()),
            );
        }
    }
    if entry.state == ProviderUpdateState::Failed {
        if let Some(output) = entry.output.as_deref() {
            item = item.child(installer_output(output, p));
        }
        if let Some(current) = &entry.current_version {
            item = item.child(
                div()
                    .text_color(p.muted)
                    .child(format!("{} stays on {current}.", entry.provider_name)),
            );
        }
    }
    if entry.state == ProviderUpdateState::Outdated {
        if let Some(current) = &entry.current_version {
            item = item.child(div().text_color(p.muted).child(format!(
                "{} still reports {current} after updating.",
                entry.provider_name
            )));
        }
    }
    if matches!(
        entry.state,
        ProviderUpdateState::Updated | ProviderUpdateState::Outdated
    ) {
        if let Some(output) = entry.output.as_deref() {
            item = item.child(installer_output(output, p));
        }
    }
    if !matches!(
        entry.state,
        ProviderUpdateState::Updating | ProviderUpdateState::Updated
    ) {
        if let Some(command) = entry.command() {
            let fallback = entry.state == ProviderUpdateState::Failed
                || (entry.state == ProviderUpdateState::Outdated && entry.manual_command.is_none());
            let hint = if fallback {
                "Update it with its installer:"
            } else {
                "ByteBite Code cannot update this install. Run:"
            };
            let command_text = command.to_owned();
            let copy_text = command.to_owned();
            let copy_label = format!("Copy the {} update command", entry.provider_name);
            let copy = icon_button(
                ("updates-copy", index),
                IconName::Copy,
                copy_label,
                p.muted,
                false,
                p,
                move |_, _, cx| {
                    crate::clipboard::write(copy_text.clone(), cx);
                },
            );
            item = item.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_color(p.muted).child(hint.to_owned()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .py(px(2.))
                            .pr(px(2.))
                            .pl(px(12.))
                            .rounded_xl()
                            .bg(p.code)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .py(px(4.))
                                    .font_family(MONO_FONT)
                                    .text_color(p.foreground)
                                    .child(command_text),
                            )
                            .child(copy),
                    ),
            );
        }
    }
    item
}

fn entry_status(entry: &UpdateEntry, p: Palette) -> Div {
    let mut row = div()
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .text_size(xs_size(p))
        .text_color(p.muted);
    match entry.state {
        ProviderUpdateState::Available => {
            if let Some(current) = &entry.current_version {
                row = row.child(div().child(current.clone()));
            }
            row = row.child(div().child(" → ".to_owned())).child(
                div()
                    .text_color(p.foreground)
                    .child(entry.latest_version.clone()),
            );
        }
        ProviderUpdateState::Updating => {
            row = row
                .child(status_icon(IconName::LoaderCircle, p.muted))
                .child(div().child(format!("Updating to {}", entry.latest_version)));
        }
        ProviderUpdateState::Updated => {
            row = row
                .child(status_icon(IconName::CircleCheck, p.success))
                .child(div().child(format!("Updated to {}", entry.latest_version)));
        }
        ProviderUpdateState::Failed => {
            row = row
                .child(status_icon(IconName::CircleAlert, p.danger))
                .child(div().child(format!("Update to {} failed", entry.latest_version)));
        }
        ProviderUpdateState::Outdated => {
            let text = match &entry.current_version {
                Some(current) => format!("Still {current}"),
                None => "Version unverified".to_owned(),
            };
            row = row
                .child(status_icon(IconName::TriangleAlert, p.warning))
                .child(div().child(text));
        }
    }
    row
}

fn installer_output(output: &str, p: Palette) -> Div {
    let lines: Vec<&str> = output.split('\n').collect();
    let start = lines.len().saturating_sub(2);
    let mut pre = div()
        .flex()
        .flex_col()
        .rounded_xl()
        .bg(p.code)
        .px(px(12.))
        .py(px(8.))
        .font_family(MONO_FONT)
        .text_size(xs_size(p))
        .text_color(p.muted);
    for line in &lines[start..] {
        pre = pre.child(div().child((*line).to_owned()));
    }
    pre
}

pub(crate) fn resources_panel(
    model: &Model,
    p: Palette,
    dispatch: &Dispatch,
    _cx: &mut App,
) -> AnyElement {
    let view = model.resources.as_deref().map(resources::view);
    let colors = crate::theme::appearance_from_settings(&model.settings).provider_colors;
    let mut header = div()
        .flex()
        .flex_row()
        .items_baseline()
        .justify_between()
        .gap(px(12.))
        .px(px(12.))
        .pt(px(12.))
        .pb(px(4.))
        .text_size(xs_size(p))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child("Resources".to_owned()),
        );
    if let Some(view) = &view {
        if view.read_error.is_none() {
            let summary = match &view.cpu_label {
                Some(cpu) => format!("CPU {cpu} · {}", view.memory_label),
                None => view.memory_label.clone(),
            };
            header = header.child(div().text_color(p.muted).child(summary));
        }
    }
    let mut root = div()
        .flex()
        .flex_col()
        .w(px(320.))
        .text_size(xs_size(p))
        .text_color(p.foreground)
        .child(header);
    let Some(view) = view else {
        return root.child(div().pb(px(8.))).into_any_element();
    };
    if let Some(error) = &view.read_error {
        return root
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(12.))
                    .pt(px(4.))
                    .pb(px(12.))
                    .child(
                        div()
                            .text_color(p.foreground)
                            .child("Could not read resource use. Trying again shortly.".to_owned()),
                    )
                    .child(div().text_color(p.muted).child(error.clone())),
            )
            .into_any_element();
    }
    if view.sessions.is_empty() && view.runtimes.is_empty() {
        root = root.child(
            div()
                .px(px(12.))
                .pt(px(4.))
                .pb(px(12.))
                .text_color(p.muted)
                .child("No session is running a provider process.".to_owned()),
        );
    } else {
        let mut list = div().flex().flex_col().p(px(4.)).text_size(xs_size(p));
        for (index, session) in view.sessions.iter().enumerate() {
            let dispatch_session = dispatch.clone();
            let session_id = session.id.clone();
            let row = div()
                .id(("resources-session", index))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .w_full()
                .min_w(px(0.))
                .min_h(px(28.))
                .px(px(8.))
                .py(px(4.))
                .rounded_lg()
                .cursor_pointer()
                .hover(|style| style.bg(p.hover))
                .child(crate::provider_mark::provider_mark(
                    &session.provider,
                    colors,
                    p,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(p.foreground)
                        .child(session.title.clone()),
                )
                .child(resource_figures(
                    session.cpu_label.as_deref(),
                    &session.memory_label,
                    p,
                ))
                .role(Role::Button)
                .aria_label(session.title.clone())
                .on_click(move |_, _, cx| {
                    send_command(
                        cx,
                        &dispatch_session,
                        Command::SelectSession {
                            command_id: command_id("resources-session"),
                            session_id: Some(session_id.clone()),
                        },
                    );
                });
            list = list.child(row);
        }
        for runtime in &view.runtimes {
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.))
                    .rounded_lg()
                    .px(px(8.))
                    .py(px(6.))
                    .child(div().mt(px(2.)).child(crate::provider_mark::provider_mark(
                        &runtime.provider,
                        colors,
                        p,
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(p.foreground)
                                    .child(format!("{} runtime", runtime.provider)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(p.muted)
                                    .child(runtime.sessions.join(", ")),
                            ),
                    )
                    .child(resource_figures(
                        runtime.cpu_label.as_deref(),
                        &runtime.memory_label,
                        p,
                    )),
            );
        }
        root = root.child(list);
    }
    let notes = resources::notes(&view);
    if !notes.is_empty() {
        let mut block = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .pb(px(12.))
            .text_color(p.muted);
        for note in notes {
            block = block.child(div().child(note));
        }
        root = root.child(block);
    }
    root.into_any_element()
}

fn resource_figures(cpu: Option<&str>, memory: &str, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .w(px(40.))
                .flex_none()
                .text_right()
                .text_size(xs_size(p))
                .text_color(p.muted)
                .child(cpu.map(str::to_owned).unwrap_or_else(|| "—".into())),
        )
        .child(
            div()
                .w(px(56.))
                .flex_none()
                .text_right()
                .text_size(xs_size(p))
                .text_color(p.muted)
                .child(memory.to_owned()),
        )
}
