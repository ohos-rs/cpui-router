//! Route definitions, mirroring React Router's `<Route>` and `gpui-router`'s `Route`.

use std::fmt;

use cpui::Ui;

use crate::matcher::RouteMeta;
use crate::outlet::{ChildOutlet, Layout};

type ElementFn = Box<dyn FnOnce(&mut Ui<'_>)>;
type RenderFn<S> = Box<dyn FnOnce(&mut S, &mut Ui<'_>)>;
type LayoutClosure<S> = Box<dyn FnOnce(&mut S, &mut Ui<'_>, ChildOutlet<S>)>;

pub(crate) enum RouteView<S> {
    None,
    Element(ElementFn),
    Render(RenderFn<S>),
    Layout(Box<dyn Layout<S>>),
    LayoutFn(LayoutClosure<S>),
}

impl<S> RouteView<S> {
    pub(crate) fn is_some(&self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Creates a new [`Route`] (helper matching `gpui-router::route`).
#[must_use]
pub fn route<S>() -> Route<S> {
    Route::new()
}

/// Configures a route pattern, view, and optional nested child routes.
///
/// Must be attached to a [`Routes`](crate::Routes) tree via [`Routes::child`](crate::Routes::child)
/// or [`Routes::children`](crate::Routes::children).
///
/// The type parameter `S` defaults to `()` for stateless routes. For stateful CPUI apps, pass
/// `&mut self` to [`Routes::show_with`](crate::Routes::show_with) and configure views with
/// [`Route::render`]. Static pages inside a stateful tree can still use [`Route::element`].
///
/// # Path syntax
///
/// Both React Router and `matchit` spellings are supported:
/// - Static segments: `"about"`, `"settings/profile"`
/// - Dynamic parameters: `"users/:id"` or `"users/{id}"`
/// - Optional segments: `"docs/:page?"` or `"docs/{page?}"`
/// - Splat / catch-all: `"*"`, `"files/*"`, or `"{*not_match}"`
/// - Index route: `.index()` (matches the parent path exactly)
/// - Pathless layout/group: omit `.path(...)` and `.index()`
///
/// # Examples
///
/// ```
/// use cpui_router::{Outlet, Route, Routes};
///
/// cpui::doctest::show(|ui| {
///     Routes::new()
///         .child(
///             Route::new()
///                 .path("/")
///                 .element(|ui| {
///                     ui.heading("App");
///                     Outlet::new().show(ui);
///                 })
///                 .children([
///                     Route::new().index().element(|ui| {
///                         ui.text("Home");
///                     }),
///                     Route::new().path("users/:id").element(|ui| {
///                         ui.text("User");
///                     }),
///                     Route::new().path("*").element(|ui| {
///                         ui.text("404");
///                     }),
///                 ]),
///         )
///         .show(ui);
/// });
/// ```
pub struct Route<S = ()> {
    pub(crate) id: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) is_index: bool,
    pub(crate) case_sensitive: Option<bool>,
    pub(crate) view: RouteView<S>,
    pub(crate) routes: Vec<Route<S>>,
}

impl<S> Default for Route<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> fmt::Debug for Route<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Route")
            .field("id", &self.id)
            .field("path", &self.path)
            .field("is_index", &self.is_index)
            .field("case_sensitive", &self.case_sensitive)
            .field("has_view", &self.view.is_some())
            .field("children", &self.routes.len())
            .finish()
    }
}

impl<S> Route<S> {
    /// Creates an empty route with no path and no view.
    #[must_use]
    pub fn new() -> Self {
        Self {
            id: None,
            path: None,
            is_index: false,
            case_sensitive: None,
            view: RouteView::None,
            routes: Vec::new(),
        }
    }

    /// Assigns an optional route identifier, exposed on [`Match::id`](crate::Match::id) by
    /// [`use_matches`](crate::use_matches).
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the path pattern for this route.
    ///
    /// # Panics
    ///
    /// Panics if [`Route::index`] was already set on this route.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        assert!(
            !self.is_index,
            "Route index and path cannot be set at the same time"
        );
        self.path = Some(path.into());
        self
    }

    /// Marks this route as an index route that matches its parent path exactly.
    ///
    /// # Panics
    ///
    /// Panics if [`Route::path`] was already set on this route.
    #[must_use]
    pub fn index(mut self) -> Self {
        assert!(
            self.path.is_none(),
            "Route index and path cannot be set at the same time"
        );
        self.is_index = true;
        self
    }

    /// Overrides case sensitivity for this route and its descendants.
    ///
    /// By default routes inherit the enclosing [`Routes::case_sensitive`](crate::Routes::case_sensitive)
    /// setting (`false`, matching React Router).
    #[must_use]
    pub fn case_sensitive(mut self, case_sensitive: bool) -> Self {
        self.case_sensitive = Some(case_sensitive);
        self
    }

    /// Sets a stateless view closure (`|ui| ...`) rendered lazily when this route matches.
    ///
    /// Works on both stateless (`Routes<()>`) and stateful (`Routes<S>`) route trees.
    ///
    /// # Panics
    ///
    /// Panics if a view (`element`, `render`, or `layout`) was already set on this route.
    #[must_use]
    pub fn element(mut self, f: impl FnOnce(&mut Ui<'_>) + 'static) -> Self {
        assert!(
            !self.view.is_some(),
            "Route element and layout cannot be set at the same time"
        );
        self.view = RouteView::Element(Box::new(f));
        self
    }

    /// Sets a stateful view closure (`|state, ui| ...`) rendered lazily when this route matches.
    ///
    /// Taking `(&mut S, &mut Ui<'_>)` matches CPUI's `App::ui(&mut self, ui: &mut Ui<'_>)`
    /// signature, so `App` methods can be passed directly (e.g. `.render(MyApp::home)`).
    ///
    /// Use this with [`Routes::show_with`](crate::Routes::show_with) to pass `&mut self` (your
    /// CPUI `App`) into route pages without borrow-checker conflicts between sibling routes.
    ///
    /// # Panics
    ///
    /// Panics if a view (`element`, `render`, or `layout`) was already set on this route.
    #[must_use]
    pub fn render(mut self, f: impl FnOnce(&mut S, &mut Ui<'_>) + 'static) -> Self {
        assert!(
            !self.view.is_some(),
            "Route element and layout cannot be set at the same time"
        );
        self.view = RouteView::Render(Box::new(f));
        self
    }

    /// Sets a typed [`Layout`] wrapper for this route, mirroring `gpui-router`'s `Route::layout`.
    ///
    /// # Panics
    ///
    /// Panics if a view (`element`, `render`, or `layout`) was already set on this route.
    #[must_use]
    pub fn layout(mut self, layout: impl Layout<S> + 'static) -> Self {
        assert!(
            !self.view.is_some(),
            "Route element and layout cannot be set at the same time"
        );
        self.view = RouteView::Layout(Box::new(layout));
        self
    }

    /// Sets a stateful layout closure (`|state, ui, outlet| ...`) receiving an explicit
    /// [`ChildOutlet<S>`].
    ///
    /// Taking `(&mut S, &mut Ui<'_>, ChildOutlet<S>)` lets methods on your `App` struct be passed
    /// directly (e.g. `.layout_with(MyApp::shell)`).
    ///
    /// # Panics
    ///
    /// Panics if a view (`element`, `render`, or `layout`) was already set on this route.
    #[must_use]
    pub fn layout_with(
        mut self,
        f: impl FnOnce(&mut S, &mut Ui<'_>, ChildOutlet<S>) + 'static,
    ) -> Self {
        assert!(
            !self.view.is_some(),
            "Route element and layout cannot be set at the same time"
        );
        self.view = RouteView::LayoutFn(Box::new(f));
        self
    }

    /// Appends a nested child [`Route`].
    ///
    /// The matched child renders inside this route's [`Outlet`](crate::Outlet) (or
    /// [`ChildOutlet`] when using [`Route::layout`] / [`Route::layout_with`]). A route with
    /// children and no view of its own renders its matched child directly as a transparent group.
    #[must_use]
    pub fn child(mut self, child: Route<S>) -> Self {
        self.routes.push(child);
        self
    }

    /// Appends multiple nested child [`Route`]s.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Route<S>>) -> Self {
        self.routes.extend(children);
        self
    }
}

impl Route<()> {
    /// Sets a stateless layout closure that receives an explicit [`ChildOutlet`].
    ///
    /// # Panics
    ///
    /// Panics if a view (`element`, `render`, or `layout`) was already set on this route.
    #[must_use]
    pub fn layout_fn(self, f: impl FnOnce(&mut Ui<'_>, ChildOutlet<()>) + 'static) -> Self {
        self.layout_with(move |(), ui, outlet| f(ui, outlet))
    }
}

impl<S> RouteMeta for Route<S> {
    fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    fn is_index(&self) -> bool {
        self.is_index
    }

    fn has_view(&self) -> bool {
        self.view.is_some()
    }

    fn case_sensitive(&self) -> Option<bool> {
        self.case_sensitive
    }

    fn child_count(&self) -> usize {
        self.routes.len()
    }

    fn child_meta(&self, index: usize) -> &dyn RouteMeta {
        &self.routes[index]
    }
}

#[cfg(test)]
mod tests {
    use super::Route;
    use crate::outlet::{ChildOutlet, Layout};
    use cpui::Ui;

    struct StubLayout;

    impl Layout for StubLayout {
        fn render(self: Box<Self>, _ui: &mut Ui<'_>, _state: &mut (), _outlet: ChildOutlet<()>) {}
    }

    #[test]
    fn route_keeps_children_with_or_without_view() {
        let with_view =
            Route::<()>::new().element(|_| {}).child(Route::new().index().element(|_| {}));
        assert_eq!(with_view.routes.len(), 1);

        let group = Route::<()>::new()
            .child(Route::new().index().element(|_| {}))
            .child(Route::new().path("about").element(|_| {}));
        assert_eq!(group.routes.len(), 2);
    }

    #[test]
    #[should_panic(expected = "element and layout cannot be set at the same time")]
    fn element_after_layout_panics() {
        let _ = Route::<()>::new().layout(StubLayout).element(|_| {});
    }

    #[test]
    #[should_panic(expected = "element and layout cannot be set at the same time")]
    fn layout_after_element_panics() {
        let _ = Route::<()>::new().element(|_| {}).layout(StubLayout);
    }

    #[test]
    #[should_panic(expected = "index and path cannot be set at the same time")]
    fn index_after_path_panics() {
        let _ = Route::<()>::new().path("about").index();
    }

    #[test]
    #[should_panic(expected = "index and path cannot be set at the same time")]
    fn path_after_index_panics() {
        let _ = Route::<()>::new().index().path("about");
    }
}
