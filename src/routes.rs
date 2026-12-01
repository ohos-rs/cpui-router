//! Route tree evaluation and rendering, mirroring React Router's `<Routes>` and `gpui-router`'s
//! `Routes`.

use std::collections::VecDeque;
use std::fmt;

use cpui::Ui;

use crate::location::{Params, normalize_pathname};
use crate::matcher::match_route_tree;
use crate::outlet::{ChildOutlet, with_outlet_scope};
use crate::route::{Route, RouteView};
use crate::state::{Router, push_active_router, push_render_route, resolve_or_create_router};

/// Creates a new [`Routes`] tree (helper matching `gpui-router`).
#[must_use]
pub fn routes<S>() -> Routes<S> {
    Routes::new()
}

/// Evaluates a tree of [`Route`]s against the active router's location and renders the best match.
///
/// When rendered inside [`provide`](crate::provide), [`Router::scope`], or an outer `Routes`
/// (sub-router), `Routes` automatically reuses that router. When rendered standalone without an
/// outer scope, `Routes` lazily stores a per-window [`Router`] inside CPUI's window state via
/// `ui.local_mut`, initialized at [`Routes::basename`].
///
/// Nested `Routes` trees (sub-routers) isolate their match chain, parameters, and matched pattern
/// in a nested render frame and restore the outer tree's match state when they return.
///
/// # Examples
///
/// ```
/// use cpui_router::{Route, Routes};
///
/// cpui::doctest::show(|ui| {
///     Routes::new()
///         .basename("/")
///         .child(Route::new().index().element(|ui| {
///             ui.heading("Home");
///         }))
///         .child(Route::new().path("about").element(|ui| {
///             ui.heading("About");
///         }))
///         .child(Route::new().path("*").element(|ui| {
///             ui.heading("Not Found");
///         }))
///         .show(ui);
/// });
/// ```
pub struct Routes<S = ()> {
    basename: String,
    router: Option<Router>,
    case_sensitive: bool,
    routes: Vec<Route<S>>,
}

impl<S> Default for Routes<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> fmt::Debug for Routes<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Routes")
            .field("basename", &self.basename)
            .field("explicit_router", &self.router.is_some())
            .field("case_sensitive", &self.case_sensitive)
            .field("routes", &self.routes.len())
            .finish()
    }
}

impl<S> Routes<S> {
    /// Creates an empty route tree matching under `"/"`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            basename: String::from("/"),
            router: None,
            case_sensitive: false,
            routes: Vec::new(),
        }
    }

    /// Sets the base path prefix for all routes in this tree (default `"/"`).
    ///
    /// Useful for mounting a sub-router under a prefix such as `"/settings"`.
    #[must_use]
    pub fn basename(mut self, basename: impl Into<String>) -> Self {
        self.basename = normalize_pathname(basename.into());
        self
    }

    /// Binds this route tree to an explicit [`Router`] handle instead of inheriting from the
    /// enclosing scope or CPUI window state.
    #[must_use]
    pub fn router(mut self, router: &Router) -> Self {
        self.router = Some(router.clone());
        self
    }

    /// Configures default case sensitivity for path matching in this tree (default `false`,
    /// matching React Router and [`NavLink`](crate::NavLink)).
    #[must_use]
    pub fn case_sensitive(mut self, case_sensitive: bool) -> Self {
        self.case_sensitive = case_sensitive;
        self
    }

    /// Adds a top-level [`Route`] to this tree.
    #[must_use]
    pub fn child(mut self, child: Route<S>) -> Self {
        self.routes.push(child);
        self
    }

    /// Adds multiple top-level [`Route`]s to this tree.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Route<S>>) -> Self {
        self.routes.extend(children);
        self
    }

    /// Matches the current location and renders the winning route branch, passing `state` to
    /// stateful [`Route::render`] / [`Route::layout`] / [`Route::layout_with`] closures.
    ///
    /// Returns `true` if a route matched, or `false` if nothing matched.
    ///
    /// # Panics
    ///
    /// Panics if any route pattern in the tree has invalid syntax or if two non-nested routes
    /// declare conflicting duplicate patterns.
    pub fn show_with(mut self, ui: &mut Ui<'_>, state: &mut S) -> bool
    where
        S: 'static,
    {
        let router = match self.router.take() {
            Some(explicit) => explicit,
            None => resolve_or_create_router(ui, &self.basename),
        };

        let _active_guard = push_active_router(router.clone());
        let _tree_guard = router.enter_tree_scope();

        let pathname = normalize_pathname(router.pathname());
        let Some(matched) =
            match_route_tree(&self.routes, &self.basename, &pathname, self.case_sensitive)
        else {
            router.apply_match(pathname, None, Params::new(), Vec::new());
            return false;
        };

        let indices = matched.indices;
        let match_slots = matched.match_slots;
        let key_pairs: Vec<Option<(String, String)>> = match_slots
            .iter()
            .map(|slot| {
                slot.map(|idx| {
                    let m = &matched.matches[idx];
                    (m.pattern.clone(), m.pathname.clone())
                })
            })
            .collect();

        router.apply_match(
            pathname,
            Some(matched.pattern),
            matched.params,
            matched.matches,
        );

        let chain = extract_chain(self.routes, &indices, &match_slots, key_pairs);
        let root_outlet = into_outlet(chain);
        root_outlet.show_with(ui, state);
        true
    }
}

impl Routes<()> {
    /// Matches the current location and renders the winning stateless route branch.
    ///
    /// Returns `true` if a route matched, or `false` if nothing matched.
    ///
    /// # Panics
    ///
    /// Panics if any route pattern in the tree has invalid syntax or if two non-nested routes
    /// declare conflicting duplicate patterns.
    pub fn show(self, ui: &mut Ui<'_>) -> bool {
        self.show_with(ui, &mut ())
    }
}

struct ChainNode<S> {
    level: usize,
    view: RouteView<S>,
    match_slot: Option<usize>,
    key: Option<(String, String)>,
}

fn extract_chain<S>(
    mut current_routes: Vec<Route<S>>,
    indices: &[usize],
    match_slots: &[Option<usize>],
    key_pairs: Vec<Option<(String, String)>>,
) -> VecDeque<ChainNode<S>> {
    let mut chain = VecDeque::with_capacity(indices.len());

    for (level, (&idx, (&match_slot, key))) in
        indices.iter().zip(match_slots.iter().zip(key_pairs)).enumerate()
    {
        let route = current_routes.swap_remove(idx);
        current_routes = route.routes;
        chain.push_back(ChainNode {
            level,
            view: route.view,
            match_slot,
            key,
        });
    }

    chain
}

fn into_outlet<S: 'static>(mut chain: VecDeque<ChainNode<S>>) -> ChildOutlet<S> {
    let Some(node) = chain.pop_front() else {
        return ChildOutlet::empty();
    };
    let child_outlet = into_outlet(chain);

    ChildOutlet::from_fn(move |ui, state| {
        let render_body = |ui: &mut Ui<'_>, state: &mut S| {
            let _route_guard = node.match_slot.map(push_render_route);
            match node.view {
                RouteView::None => {
                    // Pathless/viewless transparent route group renders its matched child directly.
                    child_outlet.show_with(ui, state);
                }
                RouteView::Element(f) => {
                    with_outlet_scope(child_outlet, || f(ui));
                }
                RouteView::Render(f) => {
                    with_outlet_scope(child_outlet, || f(state, ui));
                }
                RouteView::Layout(layout) => {
                    with_outlet_scope(ChildOutlet::<()>::empty(), || {
                        layout.render(ui, state, child_outlet);
                    });
                }
                RouteView::LayoutFn(f) => {
                    with_outlet_scope(ChildOutlet::<()>::empty(), || {
                        f(state, ui, child_outlet);
                    });
                }
            }
        };

        if let Some((pattern, pathname)) = node.key {
            ui.key(("cpui_router", node.level, pattern, pathname), |ui| {
                render_body(ui, state);
            });
        } else {
            render_body(ui, state);
        }
    })
}
