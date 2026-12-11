//! Router hooks and programmatic navigation handles, mirroring `gpui-router` and React Router.

use std::collections::BTreeMap;

use cpui::Ui;

use crate::location::{Location, Match, NavigationType, Params, Relative, split_target};
use crate::matcher::match_single_pattern;
use crate::search::SearchParams;
use crate::state::{Blocker, Router, require_active_router};

/// Programmatic navigation controller returned by [`use_navigate`].
///
/// Mirrors React Router's `navigate` and `gpui-router`'s `Navigator`:
///
/// | React Router | `Navigator` |
/// | --- | --- |
/// | `navigate(to)` | [`Navigator::push`] |
/// | `navigate(to, { replace: true })` | [`Navigator::replace`] |
/// | `navigate(-1)` | [`Navigator::back`] |
/// | `navigate(1)` | [`Navigator::forward`] |
/// | `navigate(delta)` | [`Navigator::go`] |
///
/// Every navigation automatically calls `ui.request_repaint()` so CPUI updates the view without
/// manual redraw scheduling.
pub struct Navigator<'u, 'a> {
    ui: &'u mut Ui<'a>,
    router: Router,
    relative: Relative,
    location_state: Option<BTreeMap<String, String>>,
}

impl Navigator<'_, '_> {
    /// Sets how relative targets are resolved (default [`Relative::Route`]).
    pub fn relative(&mut self, relative: Relative) -> &mut Self {
        self.relative = relative;
        self
    }

    /// Attaches key-value metadata to subsequent [`push`](Self::push) or
    /// [`replace`](Self::replace) calls, stored on [`Location::state`] and restored on
    /// [`back`](Self::back) / [`forward`](Self::forward).
    pub fn state<I, K, V>(&mut self, state: I) -> &mut Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.location_state = Some(state.into_iter().map(|(k, v)| (k.into(), v.into())).collect());
        self
    }

    /// Pushes `to` onto the history stack.
    ///
    /// Returns `true` if navigation completed, or `false` if intercepted by [`use_blocker`].
    pub fn push(&mut self, to: impl AsRef<str>) -> bool {
        let moved = self.router.navigate_target(
            to.as_ref(),
            self.relative,
            self.location_state.clone(),
            false,
        );
        if moved || self.router.has_pending_block() {
            self.ui.request_repaint();
        }
        moved
    }

    /// Replaces the current history entry with `to`.
    ///
    /// Returns `true` if navigation completed, or `false` if intercepted by [`use_blocker`].
    pub fn replace(&mut self, to: impl AsRef<str>) -> bool {
        let moved = self.router.navigate_target(
            to.as_ref(),
            self.relative,
            self.location_state.clone(),
            true,
        );
        if moved || self.router.has_pending_block() {
            self.ui.request_repaint();
        }
        moved
    }

    /// Moves backward one entry in history, like `navigate(-1)`.
    ///
    /// Does nothing and returns `false` when already at the oldest entry or when blocked.
    pub fn back(&mut self) -> bool {
        self.go(-1)
    }

    /// Moves forward one entry in history, like `navigate(1)`.
    ///
    /// Does nothing and returns `false` when at the newest entry or when blocked.
    pub fn forward(&mut self) -> bool {
        self.go(1)
    }

    /// Moves `delta` entries in history (negative for back, positive for forward).
    ///
    /// Returns `true` if the location changed.
    pub fn go(&mut self, delta: isize) -> bool {
        let moved = self.router.go(delta);
        if moved || self.router.has_pending_block() {
            self.ui.request_repaint();
        }
        moved
    }

    /// Returns whether moving backward in history is possible.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.router.can_go_back()
    }

    /// Returns whether moving forward in history is possible.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.router.can_go_forward()
    }

    /// Handles system Back and Forward inputs ([`Ui::back_pressed`] and [`Ui::forward_pressed`])
    /// from mouse side buttons or navigation keys, moving one step in history when pressed.
    ///
    /// Returns `true` if the location changed.
    pub fn handle_system_nav(&mut self) -> bool {
        if self.ui.back_pressed() {
            self.back()
        } else if self.ui.forward_pressed() {
            self.forward()
        } else {
            false
        }
    }
}

/// Updates the query string of the current location, returned by [`use_set_search_params`].
///
/// # Examples
///
/// ```
/// use cpui_router::{Route, Routes, use_search_params, use_set_search_params};
///
/// cpui::doctest::show(|ui| {
///     Routes::new()
///         .child(Route::new().index().element(|ui| {
///             if ui.button("Page 2").clicked() {
///                 let next = use_search_params(ui).set("page", "2");
///                 use_set_search_params(ui).push(next);
///             }
///         }))
///         .show(ui);
/// });
/// ```
pub struct SearchParamsSetter<'u, 'a> {
    ui: &'u mut Ui<'a>,
    router: Router,
}

impl SearchParamsSetter<'_, '_> {
    /// Navigates to the same pathname and hash with `params` as the query string, pushing a new
    /// history entry.
    pub fn push(&mut self, params: SearchParams) -> bool {
        let moved = self.router.update_search_params(params, false);
        if moved || self.router.has_pending_block() {
            self.ui.request_repaint();
        }
        moved
    }

    /// Replaces the current history entry with the same pathname and hash and `params` as the
    /// query string.
    pub fn replace(&mut self, params: SearchParams) -> bool {
        let moved = self.router.update_search_params(params, true);
        if moved || self.router.has_pending_block() {
            self.ui.request_repaint();
        }
        moved
    }
}

/// Returns a cloneable [`Router`] handle for the active router scope.
///
/// Useful when spawning background work with [`cpui::Ui::waker`]: clone the router into the
/// worker thread, call `router.push("/done")`, and wake the UI with `waker.wake()`.
///
/// # Panics
///
/// Panics if called outside a router scope (`provide`, `Router::scope`, or `Routes::show`).
#[must_use]
pub fn use_router(_ui: &Ui<'_>) -> Router {
    require_active_router()
}

/// Returns a [`Navigator`] for programmatic navigation in the active router.
///
/// # Panics
///
/// Panics if called outside a router scope.
pub fn use_navigate<'u, 'a>(ui: &'u mut Ui<'a>) -> Navigator<'u, 'a> {
    let router = require_active_router();
    Navigator {
        ui,
        router,
        relative: Relative::Route,
        location_state: None,
    }
}

/// Returns the current [`Location`], mirroring React Router's `useLocation`.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_location(_ui: &Ui<'_>) -> Location {
    require_active_router().location()
}

/// Returns how the current location was reached, mirroring React Router's `useNavigationType`.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_navigation_type(_ui: &Ui<'_>) -> NavigationType {
    require_active_router().navigation_type()
}

/// Returns the route pattern that matched the current location (for example `"/users/:id"`), if
/// any.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_pattern(_ui: &Ui<'_>) -> Option<String> {
    require_active_router().pattern()
}

/// Returns the dynamic route parameters of the current match, mirroring React Router's
/// `useParams`.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_params(_ui: &Ui<'_>) -> Params {
    require_active_router().params()
}

/// Returns the matched routes from root to leaf, mirroring React Router's `useMatches`.
///
/// Every entry carries its optional `id`, `pattern`, concrete `pathname`, and cumulative `params`,
/// making it directly usable for breadcrumbs and active route inspection.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_matches(_ui: &Ui<'_>) -> Vec<Match> {
    require_active_router().matches()
}

/// Tests whether `pattern` matches the current pathname, mirroring React Router's `useMatch`.
///
/// Relative patterns resolve against the currently rendering route (like `Relative::Route`),
/// matching is case-insensitive by default, and query strings are ignored. Use
/// [`use_match_with`] to control relative resolution or case sensitivity.
///
/// # Panics
///
/// Panics if called outside a router scope or if `pattern` has invalid route syntax.
#[must_use]
pub fn use_match(ui: &Ui<'_>, pattern: &str) -> Option<Match> {
    use_match_with(ui, pattern, Relative::Route, false)
}

/// Like [`use_match`], with explicit [`Relative`] resolution and `case_sensitive` control.
///
/// # Panics
///
/// Panics if called outside a router scope or if `pattern` has invalid route syntax.
#[must_use]
pub fn use_match_with(
    _ui: &Ui<'_>,
    pattern: &str,
    relative: Relative,
    case_sensitive: bool,
) -> Option<Match> {
    let router = require_active_router();
    let resolved = router.resolve(pattern, relative);
    let (resolved_pattern, _, _) = split_target(&resolved);
    let pathname = router.pathname();

    match_single_pattern(resolved_pattern, &pathname, case_sensitive).map(|params| Match {
        id: None,
        pattern: resolved_pattern.to_owned(),
        pathname,
        params,
    })
}

/// Resolves a target path `to` against the current route (`Relative::Route`), mirroring React
/// Router's `useResolvedPath`.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_resolved_path(ui: &Ui<'_>, to: &str) -> Location {
    use_resolved_path_with(ui, to, Relative::Route)
}

/// Like [`use_resolved_path`], with an explicit [`Relative`] mode.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_resolved_path_with(_ui: &Ui<'_>, to: &str, relative: Relative) -> Location {
    let router = require_active_router();
    Location::parse(router.resolve(to, relative))
}

/// Returns the parsed query string of the current location, mirroring the read half of React
/// Router's `useSearchParams`.
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_search_params(_ui: &Ui<'_>) -> SearchParams {
    require_active_router().search_params()
}

/// Returns a [`SearchParamsSetter`] for updating the query string of the current location.
///
/// # Panics
///
/// Panics if called outside a router scope.
pub fn use_set_search_params<'u, 'a>(ui: &'u mut Ui<'a>) -> SearchParamsSetter<'u, 'a> {
    let router = require_active_router();
    SearchParamsSetter { ui, router }
}

/// Guards against leaving the current route while `should_block` is `true`, mirroring React
/// Router's `useBlocker`.
///
/// While active, any navigation to a different target is intercepted and held until the UI calls
/// [`Blocker::proceed`] or [`Blocker::reset`].
///
/// # Panics
///
/// Panics if called outside a router scope.
#[must_use]
pub fn use_blocker(_ui: &Ui<'_>, should_block: bool) -> Blocker {
    require_active_router().sync_blocker(should_block)
}
