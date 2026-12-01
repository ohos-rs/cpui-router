//! Router runtime state, history stack, navigation blocking, and scoped thread-local tracking.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpui::Ui;

use crate::location::{
    Location, Match, NavigationType, Params, Relative, normalize_pathname, resolve_from,
    split_target,
};
use crate::search::SearchParams;

/// Default maximum number of history entries retained by a [`Router`].
pub const DEFAULT_MAX_HISTORY: usize = 100;

/// Panic message used when a hook or link runs outside any router scope.
const NO_ACTIVE_ROUTER: &str = "cpui_router: no active router in scope; wrap your UI with \
    `cpui_router::provide(ui, |ui| ...)` or `router.scope(ui, |ui| ...)`, \
    or render hooks inside `Routes::show`";

static NEXT_LOCATION_KEY: AtomicU64 = AtomicU64::new(1);

fn next_location_key() -> String {
    NEXT_LOCATION_KEY.fetch_add(1, Ordering::Relaxed).to_string()
}

/// Snapshot of a router's state, including location, active match chain, parameters, and history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouterState {
    /// The current location.
    pub location: Location,
    /// The route pattern that matched the current location, if any.
    pub matched_pattern: Option<String>,
    /// Dynamic parameters extracted from the current match.
    pub params: Params,
    /// Parsed query string kept in sync with [`Location::search`].
    pub search_params: SearchParams,
    /// Matched routes from root to leaf for the current location.
    pub matches: Vec<Match>,
    /// Index into `matches` of the deepest rendered route, used as fallback for relative targets.
    pub current_route: Option<usize>,
    /// Navigation history entries, oldest first.
    pub history: Vec<Location>,
    /// Index of `location` inside `history`.
    pub history_index: usize,
    /// How the current location was reached.
    pub navigation_type: NavigationType,
}

impl Default for RouterState {
    fn default() -> Self {
        Self::at("/")
    }
}

impl RouterState {
    /// Creates a new state initialized at `initial`.
    #[must_use]
    pub fn at(initial: impl AsRef<str>) -> Self {
        let location = Location::parse(initial);
        let search_params = SearchParams::parse(&location.search);
        Self {
            history: vec![location.clone()],
            history_index: 0,
            location,
            matched_pattern: None,
            params: Params::new(),
            search_params,
            matches: Vec::new(),
            current_route: None,
            navigation_type: NavigationType::Pop,
        }
    }

    /// Creates a state pre-populated with history `entries` positioned at `initial_index`.
    ///
    /// If `entries` is empty, defaults to a single `"/"` entry. `initial_index` is clamped to
    /// the valid range of `entries`.
    #[must_use]
    pub fn with_entries<I, S>(entries: I, initial_index: usize) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut history: Vec<Location> = entries
            .into_iter()
            .enumerate()
            .map(|(idx, entry)| {
                let mut loc = Location::parse(entry);
                if idx > 0 {
                    loc.key = next_location_key();
                }
                loc
            })
            .collect();

        if history.is_empty() {
            history.push(Location::default());
        }

        let history_index = initial_index.min(history.len() - 1);
        let location = history[history_index].clone();
        let search_params = SearchParams::parse(&location.search);

        Self {
            location,
            matched_pattern: None,
            params: Params::new(),
            search_params,
            matches: Vec::new(),
            current_route: None,
            history,
            history_index,
            navigation_type: NavigationType::Pop,
        }
    }

    /// Returns whether moving backward in history is possible.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    /// Returns whether moving forward in history is possible.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    /// Resolves `to` relative to `render_route` (or the deepest matched route) and this state.
    pub(crate) fn resolve_target(
        &self,
        render_route: Option<usize>,
        to: &str,
        relative: Relative,
    ) -> String {
        let (path, search, hash) = split_target(to);

        if path.starts_with('/') {
            return format!("{}{search}{hash}", normalize_pathname(path));
        }

        let (resolved_rel, from) = match relative {
            Relative::Path => (path.to_owned(), self.location.pathname.clone()),
            Relative::Route => {
                let mut route = render_route.or(self.current_route);
                let mut segments: Vec<&str> = path.split('/').collect();

                while segments.first() == Some(&"..") {
                    segments.remove(0);
                    route = match route {
                        Some(index) if index > 0 => Some(index - 1),
                        _ => None,
                    };
                }

                let from = route
                    .and_then(|index| self.matches.get(index))
                    .map(|matched| matched.pathname.clone())
                    .unwrap_or_else(|| String::from("/"));

                (segments.join("/"), from)
            }
        };

        let pathname = normalize_pathname(resolve_from(&resolved_rel, &from));
        format!("{pathname}{search}{hash}")
    }
}

/// Snapshot of per-tree matching fields saved when entering a nested [`Routes`](crate::Routes).
#[derive(Clone, Default)]
struct RenderFrame {
    matches: Vec<Match>,
    params: Params,
    matched_pattern: Option<String>,
    current_route: Option<usize>,
}

/// Status of a navigation blocker returned by [`use_blocker`](crate::use_blocker).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlockerState {
    /// No navigation is currently blocked.
    #[default]
    Unblocked,
    /// A navigation attempt was intercepted and is waiting for [`Blocker::proceed`] or
    /// [`Blocker::reset`].
    Blocked,
}

#[derive(Clone, Debug)]
enum PendingNavigation {
    Push(Location),
    Replace(Location),
    Go(isize),
}

#[derive(Clone, Debug, Default)]
struct BlockerData {
    enabled: bool,
    seen_pass: u64,
    pending: Option<(PendingNavigation, Location)>,
}

/// Controls a navigation blocked by [`use_blocker`](crate::use_blocker).
///
/// Mirrors React Router's `useBlocker`: when [`Blocker::is_blocked`] is `true`, present a
/// confirmation UI and call either [`Blocker::proceed`] to complete the navigation or
/// [`Blocker::reset`] to stay on the current route.
#[derive(Clone, Debug)]
pub struct Blocker {
    state: BlockerState,
    location: Option<Location>,
    router: Router,
}

impl Blocker {
    /// Returns the current blocker status.
    #[must_use]
    pub fn state(&self) -> BlockerState {
        self.state
    }

    /// Returns whether a navigation is currently blocked.
    #[must_use]
    pub fn is_blocked(&self) -> bool {
        self.state == BlockerState::Blocked
    }

    /// Returns the destination [`Location`] of the blocked navigation, if any.
    #[must_use]
    pub fn location(&self) -> Option<&Location> {
        self.location.as_ref()
    }

    /// Completes the blocked navigation and requests a redraw of `ui`.
    pub fn proceed(&self, ui: &mut Ui<'_>) {
        if self.router.proceed_blocked() {
            ui.request_repaint();
        }
    }

    /// Cancels the blocked navigation, stays on the current route, and requests a redraw of `ui`.
    pub fn reset(&self, ui: &mut Ui<'_>) {
        if self.router.reset_blocked() {
            ui.request_repaint();
        }
    }
}

struct RouterInner {
    state: RouterState,
    max_history: usize,
    render_frames: Vec<RenderFrame>,
    render_pass: u64,
    blocker: BlockerData,
}

impl RouterInner {
    fn new(state: RouterState, max_history: usize) -> Self {
        Self {
            state,
            max_history: max_history.max(1),
            render_frames: Vec::new(),
            render_pass: 0,
            blocker: BlockerData::default(),
        }
    }

    fn is_blocker_armed(&self) -> bool {
        self.blocker.enabled && self.blocker.seen_pass + 1 >= self.render_pass
    }

    fn set_location(&mut self, location: Location) {
        self.state.search_params = SearchParams::parse(&location.search);
        self.state.location = location;
    }

    fn push_unchecked(&mut self, mut location: Location) {
        location.key = next_location_key();
        self.state.navigation_type = NavigationType::Push;
        self.state.history.truncate(self.state.history_index + 1);
        self.state.history.push(location.clone());

        if self.state.history.len() > self.max_history {
            let excess = self.state.history.len() - self.max_history;
            self.state.history.drain(..excess);
        }

        self.state.history_index = self.state.history.len() - 1;
        self.set_location(location);
    }

    fn replace_unchecked(&mut self, mut location: Location) {
        location.key = next_location_key();
        self.state.navigation_type = NavigationType::Replace;

        match self.state.history.get_mut(self.state.history_index) {
            Some(current) => *current = location.clone(),
            None => {
                self.state.history.push(location.clone());
                self.state.history_index = self.state.history.len() - 1;
            }
        }

        self.set_location(location);
    }

    fn go_target_index(&self, delta: isize) -> Option<usize> {
        if delta == 0 {
            return None;
        }
        let target = self.state.history_index as isize + delta;
        if target < 0 || (target as usize) >= self.state.history.len() {
            return None;
        }
        Some(target as usize)
    }

    fn go_unchecked(&mut self, delta: isize) -> bool {
        let Some(target) = self.go_target_index(delta) else {
            return false;
        };
        self.state.history_index = target;
        let location = self.state.history[target].clone();
        self.state.navigation_type = NavigationType::Pop;
        self.set_location(location);
        true
    }

    fn push_checked(&mut self, location: Location) -> bool {
        if self.is_blocker_armed() && !self.state.location.same_target(&location) {
            self.blocker.pending = Some((PendingNavigation::Push(location.clone()), location));
            return false;
        }
        self.blocker.pending = None;
        self.push_unchecked(location);
        true
    }

    fn replace_checked(&mut self, location: Location) -> bool {
        if self.is_blocker_armed() && !self.state.location.same_target(&location) {
            self.blocker.pending = Some((PendingNavigation::Replace(location.clone()), location));
            return false;
        }
        self.blocker.pending = None;
        self.replace_unchecked(location);
        true
    }

    fn go_checked(&mut self, delta: isize) -> bool {
        let Some(target_idx) = self.go_target_index(delta) else {
            return false;
        };
        let target_loc = self.state.history[target_idx].clone();
        if self.is_blocker_armed() && !self.state.location.same_target(&target_loc) {
            self.blocker.pending = Some((PendingNavigation::Go(delta), target_loc));
            return false;
        }
        self.blocker.pending = None;
        self.go_unchecked(delta)
    }
}

/// A cloneable, thread-safe handle to a router instance.
///
/// Cloning a `Router` is cheap (an atomic reference-count increment) and points to the same
/// underlying navigation state. You can:
///
/// - Own a `Router` inside your `cpui::App` struct and activate it via [`Router::scope`] or
///   [`Routes::router`](crate::Routes::router).
/// - Let [`provide`](crate::provide) or standalone [`Routes::show`](crate::Routes::show) manage
///   a per-window `Router` automatically inside CPUI's window context.
/// - Clone a `Router` into a background thread alongside [`cpui::Waker`] to navigate after async
///   or blocking work finishes.
///
/// # Examples
///
/// ```
/// use cpui_router::Router;
///
/// let router = Router::at("/home");
/// router.push("/users/42?tab=posts");
/// assert_eq!(router.pathname(), "/users/42");
/// assert_eq!(router.search_params().get("tab"), Some("posts"));
///
/// assert!(router.back());
/// assert_eq!(router.pathname(), "/home");
/// ```
#[derive(Clone)]
pub struct Router {
    inner: Arc<Mutex<RouterInner>>,
}

impl std::fmt::Debug for Router {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.lock();
        f.debug_struct("Router")
            .field("location", &inner.state.location)
            .field("history_index", &inner.state.history_index)
            .field("history_len", &inner.state.history.len())
            .finish()
    }
}

impl Default for Router {
    fn default() -> Self {
        Self::new()
    }
}

impl Router {
    /// Creates a router starting at `"/"`.
    #[must_use]
    pub fn new() -> Self {
        Self::at("/")
    }

    /// Creates a router starting at `initial` (which may include `?search` and `#hash`).
    #[must_use]
    pub fn at(initial: impl AsRef<str>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RouterInner::new(
                RouterState::at(initial),
                DEFAULT_MAX_HISTORY,
            ))),
        }
    }

    /// Creates a router pre-populated with history `entries` starting at `initial_index`, similar
    /// to React Router's `MemoryRouter` (`initialEntries` and `initialIndex`).
    #[must_use]
    pub fn with_entries<I, S>(entries: I, initial_index: usize) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self {
            inner: Arc::new(Mutex::new(RouterInner::new(
                RouterState::with_entries(entries, initial_index),
                DEFAULT_MAX_HISTORY,
            ))),
        }
    }

    /// Configures the maximum number of history entries kept by this router (minimum `1`).
    #[must_use]
    pub fn with_max_history(self, max_history: usize) -> Self {
        {
            let mut inner = self.lock();
            inner.max_history = max_history.max(1);
            if inner.state.history.len() > inner.max_history {
                let excess = inner.state.history.len() - inner.max_history;
                inner.state.history.drain(..excess);
                inner.state.history_index = inner.state.history_index.saturating_sub(excess);
            }
        }
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, RouterInner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Runs `f` with this router active in scope, so all hooks, [`Link`](crate::Link)s,
    /// [`NavLink`](crate::NavLink)s, [`Redirect`](crate::Redirect)s, and [`Routes`](crate::Routes)
    /// inside `f` use this router.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_router::{Route, Router, Routes};
    ///
    /// let router = Router::at("/about");
    /// cpui::doctest::show(move |ui| {
    ///     router.scope(ui, |ui| {
    ///         Routes::new()
    ///             .child(Route::new().path("about").element(|ui| {
    ///                 ui.text("About");
    ///             }))
    ///             .show(ui);
    ///     });
    /// });
    /// ```
    pub fn scope<R>(&self, ui: &mut Ui<'_>, f: impl FnOnce(&mut Ui<'_>) -> R) -> R {
        let _guard = push_active_router(self.clone());
        f(ui)
    }

    /// Returns a full snapshot of the current [`RouterState`].
    #[must_use]
    pub fn snapshot(&self) -> RouterState {
        self.lock().state.clone()
    }

    /// Returns the current [`Location`].
    #[must_use]
    pub fn location(&self) -> Location {
        self.lock().state.location.clone()
    }

    /// Returns the current normalized pathname.
    #[must_use]
    pub fn pathname(&self) -> String {
        self.lock().state.location.pathname.clone()
    }

    /// Returns the matched route pattern for the current location, if any.
    #[must_use]
    pub fn pattern(&self) -> Option<String> {
        self.lock().state.matched_pattern.clone()
    }

    /// Returns the dynamic parameters of the current match.
    #[must_use]
    pub fn params(&self) -> Params {
        self.lock().state.params.clone()
    }

    /// Returns the matched route chain from root to leaf.
    #[must_use]
    pub fn matches(&self) -> Vec<Match> {
        self.lock().state.matches.clone()
    }

    /// Returns the parsed query parameters of the current location.
    #[must_use]
    pub fn search_params(&self) -> SearchParams {
        self.lock().state.search_params.clone()
    }

    /// Returns how the current location was reached.
    #[must_use]
    pub fn navigation_type(&self) -> NavigationType {
        self.lock().state.navigation_type
    }

    /// Returns whether the history has an earlier entry to move back to.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.lock().state.can_go_back()
    }

    /// Returns whether the history has a newer entry to move forward to.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.lock().state.can_go_forward()
    }

    /// Returns the number of entries currently in the history stack.
    #[must_use]
    pub fn history_len(&self) -> usize {
        self.lock().state.history.len()
    }

    /// Returns the zero-based index of the current location within history.
    #[must_use]
    pub fn history_index(&self) -> usize {
        self.lock().state.history_index
    }

    /// Returns a clone of the history entries, oldest first.
    #[must_use]
    pub fn history(&self) -> Vec<Location> {
        self.lock().state.history.clone()
    }

    /// Pushes `to` onto the history stack, resolving relative targets against the current route.
    ///
    /// Returns `true` if navigation completed, or `false` if intercepted by an active blocker.
    pub fn push(&self, to: impl AsRef<str>) -> bool {
        self.navigate_target(to.as_ref(), Relative::Route, None, false)
    }

    /// Replaces the current history entry with `to`, resolving relative targets against the
    /// current route.
    ///
    /// Returns `true` if navigation completed, or `false` if intercepted by an active blocker.
    pub fn replace(&self, to: impl AsRef<str>) -> bool {
        self.navigate_target(to.as_ref(), Relative::Route, None, true)
    }

    /// Replaces the current path directly (alias of [`Router::replace`], mirroring
    /// `gpui-router`'s `RouterState::with_path`).
    pub fn with_path(&self, to: impl AsRef<str>) -> &Self {
        let _ = self.replace(to);
        self
    }

    /// Moves backward one entry in history. Returns `true` if the location changed.
    pub fn back(&self) -> bool {
        self.go(-1)
    }

    /// Moves forward one entry in history. Returns `true` if the location changed.
    pub fn forward(&self) -> bool {
        self.go(1)
    }

    /// Moves `delta` steps in history (negative for back, positive for forward).
    ///
    /// Returns `true` if the location changed, or `false` if out of bounds or blocked.
    pub fn go(&self, delta: isize) -> bool {
        self.lock().go_checked(delta)
    }

    pub(crate) fn navigate_target(
        &self,
        to: &str,
        relative: Relative,
        state: Option<BTreeMap<String, String>>,
        replace: bool,
    ) -> bool {
        let render_route = current_render_route();
        let mut inner = self.lock();
        let target = inner.state.resolve_target(render_route, to, relative);
        let mut location = Location::parse(target);
        location.state = state;
        if replace {
            inner.replace_checked(location)
        } else {
            inner.push_checked(location)
        }
    }

    pub(crate) fn resolve(&self, to: &str, relative: Relative) -> String {
        let render_route = current_render_route();
        let inner = self.lock();
        inner.state.resolve_target(render_route, to, relative)
    }

    pub(crate) fn update_search_params(&self, params: SearchParams, replace: bool) -> bool {
        let mut inner = self.lock();
        let mut location = inner.state.location.clone();
        location.search = params.to_search();
        if replace {
            inner.replace_checked(location)
        } else {
            inner.push_checked(location)
        }
    }

    pub(crate) fn sync_blocker(&self, should_block: bool) -> Blocker {
        let mut inner = self.lock();
        let pass = inner.render_pass;
        inner.blocker.enabled = should_block;
        inner.blocker.seen_pass = pass;
        if !should_block {
            inner.blocker.pending = None;
        }
        let (state, location) = match &inner.blocker.pending {
            Some((_, loc)) => (BlockerState::Blocked, Some(loc.clone())),
            None => (BlockerState::Unblocked, None),
        };
        drop(inner);

        Blocker {
            state,
            location,
            router: self.clone(),
        }
    }

    fn proceed_blocked(&self) -> bool {
        let mut inner = self.lock();
        let Some((pending, _)) = inner.blocker.pending.take() else {
            return false;
        };
        inner.blocker.enabled = false;
        match pending {
            PendingNavigation::Push(loc) => {
                inner.push_unchecked(loc);
                true
            }
            PendingNavigation::Replace(loc) => {
                inner.replace_unchecked(loc);
                true
            }
            PendingNavigation::Go(delta) => inner.go_unchecked(delta),
        }
    }

    fn reset_blocked(&self) -> bool {
        let mut inner = self.lock();
        inner.blocker.pending.take().is_some()
    }

    /// Enters a `Routes` render frame, returning a panic-safe guard that restores the outer
    /// frame on exit for nested sub-routers.
    pub(crate) fn enter_tree_scope(&self) -> TreeScopeGuard {
        let mut inner = self.lock();
        let is_outermost = inner.render_frames.is_empty();
        if is_outermost {
            inner.render_pass = inner.render_pass.wrapping_add(1);
            if !inner.is_blocker_armed() {
                inner.blocker.enabled = false;
                inner.blocker.pending = None;
            }
        }

        let saved = RenderFrame {
            matches: std::mem::take(&mut inner.state.matches),
            params: std::mem::take(&mut inner.state.params),
            matched_pattern: inner.state.matched_pattern.take(),
            current_route: inner.state.current_route.take(),
        };
        inner.render_frames.push(saved);

        TreeScopeGuard {
            router: self.clone(),
        }
    }

    fn leave_tree_scope(&self) {
        let mut inner = self.lock();
        let Some(frame) = inner.render_frames.pop() else {
            return;
        };

        // Only restore when leaving a nested `Routes` tree; the outermost tree keeps the
        // match chain it recorded so sibling/post-render hooks can inspect it.
        if !inner.render_frames.is_empty() {
            inner.state.matches = frame.matches;
            inner.state.params = frame.params;
            inner.state.matched_pattern = frame.matched_pattern;
            inner.state.current_route = frame.current_route;
        }
    }

    /// Writes the matched branch's pattern, parameters, and full match chain into state.
    pub(crate) fn apply_match(
        &self,
        pathname: String,
        pattern: Option<String>,
        params: Params,
        matches: Vec<Match>,
    ) {
        let mut inner = self.lock();
        inner.state.location.pathname = pathname;
        inner.state.matched_pattern = pattern;
        inner.state.params = params;
        inner.state.current_route = matches.len().checked_sub(1);
        inner.state.matches = matches;
    }

    /// Returns whether the router currently has a pending blocked navigation.
    pub(crate) fn has_pending_block(&self) -> bool {
        self.lock().blocker.pending.is_some()
    }
}

/// Panic-safe guard that leaves a `Routes` tree scope on drop.
pub(crate) struct TreeScopeGuard {
    router: Router,
}

impl Drop for TreeScopeGuard {
    fn drop(&mut self) {
        self.router.leave_tree_scope();
    }
}

struct ActiveRouterEntry {
    router: Router,
    route_stack_base: usize,
}

thread_local! {
    static ACTIVE_ROUTERS: RefCell<Vec<ActiveRouterEntry>> = const { RefCell::new(Vec::new()) };
    static RENDER_ROUTES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Panic-safe guard keeping a router on top of the active scope stack.
pub(crate) struct ActiveRouterGuard {
    _private: (),
}

impl Drop for ActiveRouterGuard {
    fn drop(&mut self) {
        ACTIVE_ROUTERS.with(|stack| {
            let entry = stack.borrow_mut().pop();
            if let Some(entry) = entry {
                RENDER_ROUTES.with(|routes| {
                    routes.borrow_mut().truncate(entry.route_stack_base);
                });
            }
        });
    }
}

pub(crate) fn push_active_router(router: Router) -> ActiveRouterGuard {
    let base = RENDER_ROUTES.with(|routes| routes.borrow().len());
    ACTIVE_ROUTERS.with(|stack| {
        stack.borrow_mut().push(ActiveRouterEntry {
            router,
            route_stack_base: base,
        });
    });
    ActiveRouterGuard { _private: () }
}

/// Returns the active [`Router`] in the current scope, if any.
#[must_use]
pub fn try_router() -> Option<Router> {
    ACTIVE_ROUTERS.with(|stack| stack.borrow().last().map(|entry| entry.router.clone()))
}

/// Returns the active [`Router`], panicking with an actionable message if none is in scope.
pub(crate) fn require_active_router() -> Router {
    try_router().unwrap_or_else(|| panic!("{NO_ACTIVE_ROUTER}"))
}

/// Obtains the active [`Router`] if one is already scoped, otherwise gets or lazily initializes
/// a per-window router stored in CPUI's `ui.local_mut` at `initial`.
pub(crate) fn resolve_or_create_router(ui: &mut Ui<'_>, initial: &str) -> Router {
    if let Some(router) = try_router() {
        return router;
    }
    ui.local_mut(
        ("cpui_router", "window_router"),
        || Router::at(initial),
        |router| router.clone(),
    )
}

/// Panic-safe guard keeping a route index on top of the render-route stack.
pub(crate) struct RenderRouteGuard {
    _private: (),
}

impl Drop for RenderRouteGuard {
    fn drop(&mut self) {
        RENDER_ROUTES.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

pub(crate) fn push_render_route(route_index: usize) -> RenderRouteGuard {
    RENDER_ROUTES.with(|stack| stack.borrow_mut().push(route_index));
    RenderRouteGuard { _private: () }
}

/// Returns the index of the route currently being rendered within the innermost active router
/// scope, if any.
pub(crate) fn current_render_route() -> Option<usize> {
    let base = ACTIVE_ROUTERS
        .with(|stack| stack.borrow().last().map_or(0, |entry| entry.route_stack_base));
    RENDER_ROUTES.with(|stack| {
        let routes = stack.borrow();
        if routes.len() > base {
            routes.last().copied()
        } else {
            None
        }
    })
}

/// Runs `f` with a per-window [`Router`] stored in CPUI's window context, starting at `"/"`.
///
/// Use this at the top of `App::ui` when navigation controls such as [`NavLink`](crate::NavLink)
/// or [`use_location`](crate::use_location) are rendered outside [`Routes`](crate::Routes).
/// Each CPUI window automatically gets its own isolated router state.
///
/// # Examples
///
/// ```
/// use cpui_router::{NavLink, Route, Routes, provide};
///
/// cpui::doctest::show(|ui| {
///     provide(ui, |ui| {
///         NavLink::new("/", "Home").show(ui);
///         NavLink::new("/about", "About").show(ui);
///         Routes::new()
///             .child(Route::new().index().element(|ui| {
///                 ui.text("Home");
///             }))
///             .child(Route::new().path("about").element(|ui| {
///                 ui.text("About");
///             }))
///             .show(ui);
///     });
/// });
/// ```
pub fn provide<R>(ui: &mut Ui<'_>, f: impl FnOnce(&mut Ui<'_>) -> R) -> R {
    provide_at(ui, "/", f)
}

/// Like [`provide`], initializing the per-window router at `initial` the first time it renders.
pub fn provide_at<R>(ui: &mut Ui<'_>, initial: &str, f: impl FnOnce(&mut Ui<'_>) -> R) -> R {
    let router = ui.local_mut(
        ("cpui_router", "window_router"),
        || Router::at(initial),
        |router| router.clone(),
    );
    router.scope(ui, f)
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_MAX_HISTORY, NavigationType, Relative, Router, push_render_route};
    use crate::location::{Match, Params};

    #[test]
    fn history_push_replace_back_forward_go() {
        let router = Router::new();
        assert_eq!(router.pathname(), "/");
        assert_eq!(router.navigation_type(), NavigationType::Pop);
        assert!(!router.can_go_back());
        assert!(!router.can_go_forward());

        router.push("/about");
        assert_eq!(router.pathname(), "/about");
        assert_eq!(router.navigation_type(), NavigationType::Push);
        assert!(router.can_go_back());
        assert!(!router.can_go_forward());

        router.push("/dashboard");
        assert_eq!(router.pathname(), "/dashboard");

        assert!(router.back());
        assert_eq!(router.pathname(), "/about");
        assert_eq!(router.navigation_type(), NavigationType::Pop);
        assert!(router.can_go_forward());

        assert!(router.back());
        assert_eq!(router.pathname(), "/");
        assert!(!router.back(), "back stops at the oldest entry");

        assert!(router.go(2));
        assert_eq!(router.pathname(), "/dashboard");
        assert!(!router.go(1));

        assert!(router.back());
        router.push("/settings");
        assert!(!router.can_go_forward(), "push drops forward entries");

        router.replace("/login");
        assert_eq!(router.pathname(), "/login");
        assert_eq!(router.navigation_type(), NavigationType::Replace);
        assert!(router.back());
        assert_eq!(router.pathname(), "/about", "replace keeps history length");
    }

    #[test]
    fn history_respects_max_cap() {
        let router = Router::new();
        for i in 0..DEFAULT_MAX_HISTORY + 4 {
            router.push(format!("/page{i}"));
        }
        assert_eq!(router.history_len(), DEFAULT_MAX_HISTORY);
        assert_eq!(router.pathname(), "/page103");

        while router.back() {}
        assert_eq!(router.pathname(), "/page4");
    }

    #[test]
    fn with_entries_sets_initial_history() {
        let router = Router::with_entries(["/", "/docs", "/docs/api"], 1);
        assert_eq!(router.pathname(), "/docs");
        assert!(router.can_go_back());
        assert!(router.can_go_forward());

        router.back();
        assert_eq!(router.pathname(), "/");
        router.go(2);
        assert_eq!(router.pathname(), "/docs/api");
    }

    #[test]
    fn relative_target_resolution_route_vs_path() {
        let router = Router::at("/settings/profile");
        router.apply_match(
            "/settings/profile".to_owned(),
            Some("/settings/profile".to_owned()),
            Params::new(),
            vec![
                Match {
                    id: None,
                    pattern: "/".to_owned(),
                    pathname: "/".to_owned(),
                    params: Params::new(),
                },
                Match {
                    id: None,
                    pattern: "/settings".to_owned(),
                    pathname: "/settings".to_owned(),
                    params: Params::new(),
                },
                Match {
                    id: None,
                    pattern: "/settings/profile".to_owned(),
                    pathname: "/settings/profile".to_owned(),
                    params: Params::new(),
                },
            ],
        );

        assert_eq!(
            router.resolve("billing", Relative::Route),
            "/settings/profile/billing"
        );
        assert_eq!(router.resolve("..", Relative::Route), "/settings");
        assert_eq!(
            router.resolve("../security", Relative::Route),
            "/settings/security"
        );
        assert_eq!(router.resolve("../..", Relative::Route), "/");
        assert_eq!(router.resolve("../../../over", Relative::Route), "/over");

        // While rendering route index 1 (`/settings`), relative targets resolve against `/settings`.
        {
            let _guard = push_render_route(1);
            assert_eq!(
                router.resolve("security", Relative::Route),
                "/settings/security"
            );
            assert_eq!(router.resolve("..", Relative::Route), "/");
        }

        // Path-relative climbs pathname segments directly.
        assert_eq!(
            router.resolve("../billing", Relative::Path),
            "/settings/billing"
        );
        assert_eq!(
            router.resolve("billing", Relative::Path),
            "/settings/profile/billing"
        );
    }
}
