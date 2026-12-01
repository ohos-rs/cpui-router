//! Route outlets and the [`Layout`] trait for nested routing.

use std::any::Any;
use std::cell::RefCell;

use cpui::Ui;

type OutletRenderer<S> = Box<dyn FnOnce(&mut Ui<'_>, &mut S)>;

thread_local! {
    /// Type-erased `ChildOutlet<S>` for the route whose element/render closure is currently running.
    static SCOPED_OUTLET: RefCell<Option<Box<dyn Any>>> = const { RefCell::new(None) };
}

/// An explicit handle to the matched child route, passed to [`Layout::render`],
/// [`Route::layout_fn`](crate::Route::layout_fn), and
/// [`Route::layout_with`](crate::Route::layout_with).
pub struct ChildOutlet<S = ()> {
    renderer: Option<OutletRenderer<S>>,
}

impl<S> Default for ChildOutlet<S> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<S> std::fmt::Debug for ChildOutlet<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChildOutlet")
            .field("present", &self.renderer.is_some())
            .finish()
    }
}

impl<S> ChildOutlet<S> {
    /// Creates an empty outlet that renders nothing.
    #[must_use]
    pub fn empty() -> Self {
        Self { renderer: None }
    }

    pub(crate) fn from_fn(f: impl FnOnce(&mut Ui<'_>, &mut S) + 'static) -> Self {
        Self {
            renderer: Some(Box::new(f)),
        }
    }

    /// Returns whether a child route matched for this outlet.
    #[must_use]
    pub fn is_present(&self) -> bool {
        self.renderer.is_some()
    }

    /// Renders the matched child route with `state`, returning `true` if a child rendered.
    pub fn show_with(self, ui: &mut Ui<'_>, state: &mut S) -> bool {
        if let Some(renderer) = self.renderer {
            renderer(ui, state);
            true
        } else {
            false
        }
    }
}

impl ChildOutlet<()> {
    /// Renders the matched child route for stateless routes (`S = ()`), returning `true` if a
    /// child rendered.
    pub fn show(self, ui: &mut Ui<'_>) -> bool {
        self.show_with(ui, &mut ())
    }
}

/// A typed layout wrapper for nested routes, mirroring `gpui-router`'s `Layout` trait.
///
/// Use [`Route::layout`](crate::Route::layout) when shared chrome benefits from its own struct
/// and fields. For simpler layouts, a parent [`Route::element`](crate::Route::element) or
/// [`Route::render`](crate::Route::render) calling [`outlet`] / [`outlet_with`] is usually more
/// concise.
///
/// # Examples
///
/// ```
/// use cpui::Ui;
/// use cpui_router::{ChildOutlet, Layout, Route, Routes};
///
/// struct Shell {
///     title: &'static str,
/// }
///
/// impl Layout for Shell {
///     fn render(self: Box<Self>, ui: &mut Ui<'_>, _state: &mut (), outlet: ChildOutlet<()>) {
///         ui.column().gap(8).children(|ui| {
///             ui.heading(self.title);
///             outlet.show(ui);
///         });
///     }
/// }
///
/// cpui::doctest::show(|ui| {
///     Routes::new()
///         .child(
///             Route::new()
///                 .layout(Shell { title: "App" })
///                 .child(Route::new().index().element(|ui| {
///                     ui.text("Home");
///                 })),
///         )
///         .show(ui);
/// });
/// ```
pub trait Layout<S = ()> {
    /// Renders the layout chrome and places `outlet` where the matched child route should appear.
    fn render(self: Box<Self>, ui: &mut Ui<'_>, state: &mut S, outlet: ChildOutlet<S>);
}

/// Makes `child` available to the first [`Outlet`] invoked while `f` executes, restoring any
/// outer route's outlet on drop (including on panic).
pub(crate) fn with_outlet_scope<S: 'static, R>(child: ChildOutlet<S>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Box<dyn Any>>);

    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            SCOPED_OUTLET.with(|slot| *slot.borrow_mut() = previous);
        }
    }

    let next: Option<Box<dyn Any>> = if child.is_present() {
        Some(Box::new(child))
    } else {
        None
    };

    let previous = SCOPED_OUTLET.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), next));
    let _restore = Restore(previous);
    f()
}

/// Returns whether the currently rendering route has a matched child waiting to be rendered by an
/// [`Outlet`].
#[must_use]
pub fn has_outlet() -> bool {
    SCOPED_OUTLET.with(|slot| slot.borrow().is_some())
}

/// Renders the matched child of the surrounding stateless route (`S = ()`), mirroring React
/// Router's `<Outlet />` and `gpui-router`'s `Outlet::new()`.
///
/// Returns `true` if a child route was rendered, or `false` if no child matched (or if an
/// earlier outlet already rendered it).
///
/// # Panics
///
/// Panics if called inside a stateful `Routes<S>` where `S != ()`; use [`outlet_with`] instead.
pub fn outlet(ui: &mut Ui<'_>) -> bool {
    Outlet::new().show(ui)
}

/// Renders the matched child of the surrounding stateful route (`Routes<S>`), passing `state`.
///
/// Returns `true` if a child route was rendered, or `false` if no child matched (or if an
/// earlier outlet already rendered it).
///
/// # Panics
///
/// Panics if `S` does not match the state type of the enclosing [`Routes`](crate::Routes).
pub fn outlet_with<S: 'static>(ui: &mut Ui<'_>, state: &mut S) -> bool {
    Outlet::new().show_with(ui, state)
}

/// Placeholder for rendering the matched child of a parent [`Route`](crate::Route).
///
/// Only the first `Outlet` invoked within a route renders its matched child; subsequent outlets
/// in the same route (or outlets called outside a route) render nothing. Because CPUI renders
/// synchronously on the call stack, `Outlet` works both directly inside a route closure and
/// inside helper functions or custom widgets called from it.
///
/// # Examples
///
/// ```
/// use cpui::Ui;
/// use cpui_router::{Outlet, Route, Routes};
///
/// fn layout(ui: &mut Ui<'_>) {
///     ui.column().gap(8).children(|ui| {
///         ui.heading("Header");
///         Outlet::new().show(ui);
///     });
/// }
///
/// cpui::doctest::show(|ui| {
///     Routes::new()
///         .child(
///             Route::new()
///                 .element(layout)
///                 .child(Route::new().index().element(|ui| {
///                     ui.text("Welcome");
///                 })),
///         )
///         .show(ui);
/// });
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Outlet;

impl Outlet {
    /// Creates an `Outlet` handle.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Renders the matched child route for stateless routes (`S = ()`).
    ///
    /// Returns `true` if a child route rendered.
    ///
    /// # Panics
    ///
    /// Panics if the enclosing [`Routes`](crate::Routes) uses a non-`()` state type; call
    /// [`Outlet::show_with`] instead.
    pub fn show(self, ui: &mut Ui<'_>) -> bool {
        self.show_with(ui, &mut ())
    }

    /// Renders the matched child route, passing `state`.
    ///
    /// Returns `true` if a child route rendered.
    ///
    /// # Panics
    ///
    /// Panics if `S` does not match the state type of the enclosing [`Routes`](crate::Routes).
    pub fn show_with<S: 'static>(self, ui: &mut Ui<'_>, state: &mut S) -> bool {
        let taken = SCOPED_OUTLET.with(|slot| slot.borrow_mut().take());
        let Some(boxed) = taken else {
            return false;
        };

        match boxed.downcast::<ChildOutlet<S>>() {
            Ok(child) => child.show_with(ui, state),
            Err(original) => {
                // Put it back so nothing is silently lost before panicking.
                SCOPED_OUTLET.with(|slot| *slot.borrow_mut() = Some(original));
                panic!(
                    "cpui_router: Outlet state type mismatch — expected `outlet_with(ui, state)` \
                     with the same state type `S` passed to `Routes::show_with`"
                );
            }
        }
    }
}
