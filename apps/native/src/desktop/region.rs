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

/// The part of a region that moves the window. A reused frame has no window
/// controls, so the region only says where the part is, and the window mounts
/// it beside the region in every frame.
#[derive(Default)]
pub(super) struct DragArea(std::rc::Rc<Cell<Option<Bounds<Pixels>>>>);

impl DragArea {
    pub(super) fn place(&self) -> Div {
        let area = self.0.clone();
        fill()
            .h_full()
            .child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, _, _, _| ()).size_full())
    }

    /// Belongs after the region, which can move the area in the same frame.
    pub(super) fn mount(&self) -> impl IntoElement + use<> {
        let area = self.0.clone();
        canvas(
            move |_, window, _| {
                area.get()
                    .map(|bounds| window.insert_hitbox(bounds, HitboxBehavior::Normal))
            },
            |_, hitbox, window, _| {
                if let Some(hitbox) = hitbox {
                    window.insert_window_control_hitbox(WindowControlArea::Drag, hitbox);
                }
            },
        )
        .absolute()
        .size_0()
    }
}

/// Keeps the last frame of a view, or draws it with the frame around it.
pub(super) fn show<V: Render>(
    view: &Entity<V>,
    style: StyleRefinement,
    keep: bool,
    window: &Window,
) -> AnyElement {
    // A reused frame has no accessibility nodes, and a screen reader would lose
    // everything in it. This is not only a screen reader: on macOS any program
    // that asks for an element turns it on until the window closes.
    if keep && !window.is_a11y_active() {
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
        let next = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        };
        let renders =
            |cx: &gpui::VisualTestContext| view.read_with(cx, |view, cx| view.0.read(cx).0);
        next(cx);
        let kept = renders(cx);
        next(cx);
        assert_eq!(renders(cx), kept);

        cx.simulate_accessibility_activation();
        for _ in 0..3 {
            next(cx);
            let tree = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            assert!(tree.contains("Kept label"), "{tree}");
        }
    }
}
