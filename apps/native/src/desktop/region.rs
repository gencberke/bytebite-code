//! Parts of the window that keep their last frame. GPUI builds the whole
//! window for every frame, except the views it was asked to cache. Regions
//! stand beside each other: a cached view that is drawn again also draws
//! every cached view inside it.
use super::*;
use std::cell::{Cell, RefCell};

type Draw<T, A> = fn(&mut T, &A, &mut Window, &mut Context<T>) -> AnyElement;

pub(super) struct Region<T, A> {
    owner: WeakEntity<T>,
    draw: Draw<T, A>,
    /// What the window around it passes in. Another value draws it again,
    /// even where nothing notified it.
    args: RefCell<Option<A>>,
    /// The last frame drew its content as part of the view around it, so a
    /// notice of this one reaches no view of the window.
    pub(super) is_inline: Cell<bool>,
    fit: Option<std::rc::Rc<Fit>>,
    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) renders: u64,
}

/// The size of a region that its content decides. GPUI cannot measure a
/// cached view, so one that changed is laid out with the window around it and
/// keeps the size that it got.
#[derive(Default)]
struct Fit {
    size: Cell<Option<Size<Pixels>>>,
    window: Cell<(Size<Pixels>, f32)>,
    changed: Cell<bool>,
    measured: Cell<bool>,
}

/// The part of a region that moves the window. The region says where the part
/// is, and the window mounts it beside the region.
#[derive(Default)]
pub(super) struct DragArea {
    bounds: std::rc::Rc<Cell<Option<Bounds<Pixels>>>>,
    /// A press in the area that has not moved yet.
    pressed: std::rc::Rc<Cell<bool>>,
}

/// The parts of the title bar that move the window in every layout.
#[derive(Default)]
pub(super) struct TitleDrag {
    pub(super) edge: DragArea,
    pub(super) connection: DragArea,
    pub(super) notice: DragArea,
    pub(super) empty: DragArea,
    pub(super) setup: DragArea,
    /// Beside the window controls of Windows and Linux.
    pub(super) controls: DragArea,
    pub(super) above_panes: DragArea,
}

impl DragArea {
    pub(super) fn place(&self) -> Div {
        let area = self.bounds.clone();
        fill()
            .h_full()
            .child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, _, _, _| ()).size_full())
    }

    /// Belongs after the region, which can move the area in the same frame.
    pub(super) fn mount(&self) -> impl IntoElement + use<> {
        self.mount_over(self.bounds.clone())
    }

    /// The same for a part that another view placed.
    pub(super) fn mount_over(
        &self,
        area: std::rc::Rc<Cell<Option<Bounds<Pixels>>>>,
    ) -> impl IntoElement + use<> {
        let pressed = self.pressed.clone();
        canvas(
            move |_, window, _| {
                area.get()
                    .map(|bounds| window.insert_hitbox(bounds, HitboxBehavior::Normal))
            },
            move |_, hitbox, window, _| {
                if let Some(hitbox) = hitbox {
                    moves_window(hitbox, pressed, window);
                }
            },
        )
        .absolute()
        .size_0()
    }

    /// Fills a part of the title bar that always stands at the same place.
    pub(super) fn fixed(&self) -> impl IntoElement + use<> {
        let pressed = self.pressed.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| moves_window(hitbox, pressed, window),
        )
        .size_full()
    }
}

/// Windows moves the window by its control areas. On macOS and Linux the app
/// owns the title bar and has to do it.
fn moves_window(hitbox: Hitbox, pressed: std::rc::Rc<Cell<bool>>, window: &mut Window) {
    #[cfg(not(target_os = "windows"))]
    {
        let (area, held) = (hitbox.clone(), pressed.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            let here = area.is_hovered(window);
            held.set(here && event.click_count == 1);
            if here && event.click_count == 2 {
                if cfg!(target_os = "macos") {
                    window.titlebar_double_click();
                } else {
                    window.zoom_window();
                }
            }
        });
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
            let moving = event.pressed_button == Some(MouseButton::Left);
            if phase == DispatchPhase::Bubble && pressed.take() && moving {
                window.start_window_move();
            }
        });
    }
    #[cfg(target_os = "windows")]
    let _ = pressed;
    window.insert_window_control_hitbox(WindowControlArea::Drag, hitbox);
}

/// Keeps the last frame of a view, or draws it with the frame around it.
pub(super) fn show<V: Render>(
    view: &Entity<V>,
    style: StyleRefinement,
    keep: bool,
    _: &Window,
) -> AnyElement {
    if keep {
        return view.clone().cached(style).into_any_element();
    }
    let mut place = div().flex().flex_col();
    place.style().refine(&style);
    place.child(view.clone()).into_any_element()
}

impl<T: 'static, A: PartialEq + 'static> Region<T, A> {
    /// Fills the place it is given.
    pub(super) fn new(cx: &mut Context<T>, draw: Draw<T, A>) -> Entity<Self> {
        let owner = cx.weak_entity();
        cx.new(|_| Self {
            owner,
            draw,
            args: Default::default(),
            is_inline: Default::default(),
            fit: None,
            #[cfg(all(test, feature = "driver", target_os = "macos"))]
            renders: 0,
        })
    }

    /// Takes the size of its content. Everything that can change the size
    /// notifies the region. A field in it notifies only itself.
    pub(super) fn fitted(cx: &mut Context<T>, draw: Draw<T, A>) -> Entity<Self> {
        let region = Self::new(cx, draw);
        region.update(cx, |region, cx| {
            region.fit = Some(Default::default());
            cx.observe_self(|region, _| {
                if let Some(fit) = &region.fit {
                    fit.changed.set(true);
                }
            })
            .detach();
        });
        region
    }

    pub(super) fn mount(
        this: &Entity<Self>,
        args: A,
        mut style: StyleRefinement,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let region = this.read(cx);
        region.is_inline.set(false);
        let mut keep = region.args.borrow().as_ref() == Some(&args);
        if !keep {
            region.args.replace(Some(args));
        }
        if let Some(fit) = &region.fit {
            let around = (window.viewport_size(), window.scale_factor());
            keep &= fit.window.replace(around) == around;
            keep &= !fit.changed.take();
            let size = fit.size.get().filter(|_| keep);
            keep = size.is_some();
            fit.measured.set(!keep);
            if let Some(size) = size {
                style.size.width.get_or_insert(size.width.into());
                style.size.height.get_or_insert(size.height.into());
            }
        }
        show(this, style, keep, window)
    }
}

impl<T: 'static, A: PartialEq + 'static> Render for Region<T, A> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(all(test, feature = "driver", target_os = "macos"))]
        {
            self.renders += 1;
        }
        let args = self.args.borrow();
        let content = args.as_ref().and_then(|args| {
            self.owner
                .update(cx, |owner, cx| (self.draw)(owner, args, window, cx))
                .ok()
        });
        let Some(content) = content else {
            return Empty.into_any_element();
        };
        let Some(fit) = self.fit.clone() else {
            return content;
        };
        let region = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .size_full()
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(size) = bounds.first().map(|bounds| bounds.size) else {
                    return;
                };
                if fit.measured.get() {
                    fit.size.set(Some(size));
                } else if fit
                    .size
                    .get()
                    .is_some_and(|last| (last.height - size.height).abs() >= px(1.))
                {
                    // Something in it grew without telling the region. The
                    // window around it makes room in the next frame.
                    let region = region.clone();
                    cx.defer(move |cx| {
                        let _ = region.update(cx, |_, cx| cx.notify());
                    });
                }
            })
            .child(div().flex_shrink_0().child(content))
            .into_any_element()
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod tests;

#[cfg(all(test, feature = "driver"))]
mod kept {
    // A glob would also import GPUI's own test attribute.
    use super::show;
    use gpui::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, Role, StatefulInteractiveElement as _, StyleRefinement, Styled as _,
        TestAppContext, Window, div, px,
    };

    struct Label(usize);
    impl Render for Label {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0 += 1;
            div()
                .id("label")
                .role(Role::Button)
                .aria_label("Kept label")
                .size_full()
        }
    }

    /// A kept view with another one in it.
    struct Nested(Entity<Label>);
    impl Render for Nested {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size(px(40.));
            div().size_full().child(show(&self.0, style, true, window))
        }
    }

    struct Around {
        nested: Entity<Nested>,
        keep: bool,
        before: usize,
    }
    impl Render for Around {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size(px(60.));
            // What is drawn before the view moves its place in the frame.
            let before = (0..self.before).map(|n| {
                let mark = div().id(n).absolute().size(px(1.));
                mark.on_click(|_, _, _| {})
            });
            let nested = show(&self.nested, style, self.keep, window);
            div().size_full().children(before).child(nested)
        }
    }

    #[gpui::test]
    fn a_view_inside_a_replayed_one_is_drawn_and_not_taken_from_another_place(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let label = cx.new(|_| Label(0));
            Around {
                nested: cx.new(|_| Nested(label)),
                keep: true,
                before: 9,
            }
        });
        let mut next = |keep: bool, before: usize| {
            view.update(cx, |view, cx| {
                (view.keep, view.before) = (keep, before);
                cx.notify();
            });
            cx.run_until_parked();
            view.read_with(cx, |view, cx| view.nested.read(cx).0.read(cx).0)
        };
        let drawn = next(false, 9);
        // The same place in the next frame needs no drawing.
        assert_eq!(next(false, 9), drawn);
        assert_eq!(next(true, 9), drawn + 1);
        assert_eq!(next(true, 0), drawn + 1);
        assert_eq!(next(false, 0), drawn + 2);
        assert_eq!(next(false, 0), drawn + 2);
    }

    struct Owner(Entity<Label>);
    impl Render for Owner {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size(px(40.));
            div().size_full().child(show(&self.0, style, true, window))
        }
    }

    #[gpui::test]
    fn a_screen_reader_keeps_what_is_in_a_region(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Owner(cx.new(|_| Label(0))));
        cx.simulate_accessibility_activation();
        let mut next = |refresh: bool| {
            view.update_in(cx, |_, window, cx| {
                if refresh {
                    window.refresh();
                }
                cx.notify();
            });
            cx.run_until_parked();
            let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
            let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
            let renders = view.read_with(cx, |view, cx| view.0.read(cx).0);
            (tree["nodes"].clone(), renders)
        };
        let (full, renders) = next(true);
        assert!(full.to_string().contains("Kept label"), "{full}");
        for _ in 0..3 {
            assert_eq!(next(false), (full.clone(), renders));
        }
        assert_eq!(next(true), (full, renders + 1));
    }
}
