//! The accessibility nodes of a view that is drawn again from the last frame.
//!
//! Such a view is not prepainted, so nothing builds its nodes. They are the
//! ones that finished between the start and the end of its last prepaint, and
//! are taken from the tree that the last frame sent.

use super::{A11y, A11yActionListener};
use crate::{Bounds, FocusId, Pixels, Window};
use accesskit::{Action, NodeId};
use gpui_util::collections::FxHashMap;
use std::{mem, ops::Range};

/// What the last frame knew about its nodes besides the tree it sent.
#[derive(Default)]
pub(super) struct LastFrame {
    /// Whether the last frame built a tree. An older one shows other views.
    built: bool,
    depths: Vec<usize>,
    bounds: FxHashMap<NodeId, Bounds<Pixels>>,
    focus_ids: FxHashMap<NodeId, FocusId>,
    listeners: FxHashMap<NodeId, Vec<(Action, A11yActionListener)>>,
}

impl A11y {
    /// Whether this frame needs nodes that the last frame did not build, so
    /// that no view can be drawn again from it.
    pub(crate) fn needs_full_frame(&self) -> bool {
        self.is_active() && !self.last_frame.built
    }

    pub(super) fn keep_last_frame(&mut self) {
        let last = &mut self.last_frame;
        mem::swap(&mut last.bounds, &mut self.node_bounds);
        mem::swap(&mut last.focus_ids, &mut self.focus_ids);
        mem::swap(&mut last.listeners, &mut self.action_listeners);
        mem::swap(&mut last.depths, &mut self.nodes.depths);
    }

    pub(crate) fn frame_ended(&mut self, built: bool) {
        self.last_frame.built = built;
    }

    /// The position in the tree being built, for a view to know its nodes by.
    pub(crate) fn node_index(&self) -> usize {
        self.nodes.all_nodes.len()
    }

    /// Adds the nodes at `range` of the last tree to the node that is open.
    fn replay(&mut self, range: Range<usize>) -> Option<Replayed> {
        let last = &mut self.last_frame;
        let nodes = self
            .debug
            .last_tree_update
            .as_ref()?
            .nodes
            .get(range.clone())?;
        let depths = last.depths.get(range)?;
        // The outermost nodes hang off a node that is still open. What is
        // inside them is complete.
        let outermost = depths.iter().copied().min()?;
        let open = self.nodes.ids_stack.len();
        let mut replayed = Replayed {
            focusable: Vec::new(),
            active_descendant: None,
        };
        for ((id, node), depth) in nodes.iter().zip(depths) {
            let id = *id;
            if !self.nodes.can_push(id) {
                continue;
            }
            if *depth == outermost
                && let Some(parent) = self.nodes.nodes_stack.last_mut()
            {
                parent.push_child(id);
            }
            self.nodes.all_nodes.push((id, node.clone()));
            self.nodes.depths.push(depth - outermost + open);
            if let Some(bounds) = last.bounds.remove(&id) {
                self.node_bounds.insert(id, bounds);
            }
            if let Some(focus) = last.focus_ids.remove(&id) {
                replayed.focusable.push((id, focus));
            }
            if let Some(listeners) = last.listeners.remove(&id) {
                self.action_listeners.insert(id, listeners);
            }
            if self.debug.last_active_descendant == Some(id) {
                replayed.active_descendant = Some(id);
            }
            #[cfg(debug_assertions)]
            if let Some(info) = self.debug.last_node_info.get(&id) {
                self.nodes.node_info.insert(id, info.clone());
            }
        }
        Some(replayed)
    }
}

struct Replayed {
    focusable: Vec<(NodeId, FocusId)>,
    active_descendant: Option<NodeId>,
}

impl Window {
    pub(crate) fn reuse_a11y_nodes(&mut self, range: Range<usize>) {
        if range.is_empty() || !self.a11y.is_active() {
            return;
        }
        let Some(replayed) = self.a11y.replay(range) else {
            debug_assert!(false, "a view was reused from a frame without its nodes");
            return;
        };
        for (node, focus) in replayed.focusable {
            self.a11y.set_focusable(node, focus);
            if focus.is_focused(self) {
                self.a11y.set_focus(node);
            }
        }
        // It was only claimed inside the focused node, and a frame after the
        // focus moved reuses nothing.
        if let Some(node) = replayed.active_descendant {
            self.a11y.nodes.set_active_descendant(node);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        self as gpui, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
        IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, StyleRefinement,
        Styled as _, TestAppContext, VisualTestContext, Window, WindowControlArea, div, px,
    };
    use accesskit::{Action, ActionRequest, NodeId, Role, TreeId, TreeUpdate};

    struct Kept {
        focus: FocusHandle,
        renders: usize,
        increments: usize,
    }

    impl Render for Kept {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.renders += 1;
            let this = cx.weak_entity();
            div()
                .id("kept")
                .role(Role::Group)
                .child(
                    div()
                        .id("list")
                        .role(Role::ListBox)
                        .track_focus(&self.focus)
                        .child(
                            div()
                                .id("item")
                                .role(Role::ListBoxOption)
                                .aria_label("Item")
                                .aria_active_descendant(),
                        ),
                )
                .child(
                    div()
                        .id("step")
                        .role(Role::SpinButton)
                        .size(px(20.))
                        .window_control_area(WindowControlArea::Drag)
                        .on_a11y_action(Action::Increment, move |_, _, cx| {
                            this.update(cx, |this, _| this.increments += 1).unwrap();
                        })
                        .a11y_synthetic_children(|builder| {
                            let id = builder.synthetic_node_id("run");
                            builder.push_child(id, accesskit::Node::new(Role::TextRun));
                        }),
                )
        }
    }

    /// What is around the kept view changes in every frame.
    struct Around(Entity<Kept>, usize);

    impl Render for Around {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size(px(60.));
            div()
                .id("around")
                .role(Role::Group)
                .children((0..self.1).map(|index| div().id(index).role(Role::Label)))
                .child(self.0.clone().cached(style))
                .child(div().id("after").role(Role::Label))
        }
    }

    /// Draws a frame and returns its tree, how many window controls it has and
    /// how often the kept view was rendered.
    fn frame(
        view: &Entity<Around>,
        before: usize,
        refresh: bool,
        cx: &mut VisualTestContext,
    ) -> (Option<TreeUpdate>, usize, usize) {
        view.update_in(cx, |view, window, cx| {
            view.1 = before;
            if refresh {
                window.refresh();
            }
            cx.notify();
        });
        cx.run_until_parked();
        let renders = view.read_with(cx, |view, cx| view.0.read(cx).renders);
        cx.update(|window, _| {
            let tree = window.a11y.debug.last_tree_update.clone();
            let controls = window.rendered_frame.window_control_hitboxes.len();
            (tree, controls, renders)
        })
    }

    fn named(tree: &TreeUpdate, role: Role) -> NodeId {
        let found = tree.nodes.iter().find(|(_, node)| node.role() == role);
        found.unwrap().0
    }

    #[gpui::test]
    fn a_view_drawn_again_from_the_last_frame_keeps_its_nodes(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Around(
                cx.new(|_| Kept {
                    focus,
                    renders: 0,
                    increments: 0,
                }),
                0,
            )
        });
        // A view kept since before the tree was asked for has no nodes yet.
        let (tree, _, renders) = frame(&view, 0, false, cx);
        assert!(tree.is_none());
        assert_eq!(frame(&view, 1, false, cx).2, renders);
        cx.simulate_accessibility_activation();

        for before in [1, 0, 2, 2] {
            let (_, _, renders) = frame(&view, 0, false, cx);
            let (replayed, controls, again) = frame(&view, before, false, cx);
            assert_eq!(again, renders);
            let kept = view.read_with(cx, |view, _| view.0.clone());
            let increments = kept.read_with(cx, |kept, _| kept.increments);
            let tree = replayed.clone().unwrap();
            cx.update(|window, cx| {
                let request = |action, role| ActionRequest {
                    action,
                    target_tree: TreeId::ROOT,
                    target_node: named(&tree, role),
                    data: None,
                };
                window.handle_a11y_action(request(Action::Increment, Role::SpinButton), cx);
                let focused = window.focus;
                window.blur(cx);
                window.handle_a11y_action(request(Action::Focus, Role::ListBox), cx);
                assert!(focused.is_some());
                assert_eq!(window.focus, focused);
            });
            assert_eq!(
                kept.read_with(cx, |kept, _| kept.increments),
                increments + 1
            );

            let (full, full_controls, all) = frame(&view, before, true, cx);
            assert!(all > again);
            assert_eq!(replayed, full);
            assert_eq!(tree.focus, named(&tree, Role::ListBoxOption));
            assert_eq!((controls, full_controls), (1, 1));
        }
    }
}
