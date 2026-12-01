//! Declarative redirects during rendering, mirroring React Router's `<Navigate>` and
//! `gpui-router`'s `Redirect`.

use std::collections::BTreeMap;

use cpui::Ui;

use crate::hooks::use_navigate;
use crate::location::{Location, Relative};
use crate::state::require_active_router;

/// React Router v6/v7 name alias for [`Redirect`].
pub type Navigate = Redirect;

/// Navigates to another location while rendering, mirroring React Router's `<Navigate>` and
/// `gpui-router`'s `Redirect`.
///
/// A redirect compares the resolved target `(pathname, search, hash)` against the current
/// location and only navigates when they differ, preventing duplicate navigations or loops on
/// re-renders.
///
/// # Examples
///
/// ```
/// use cpui_router::{Redirect, Route, Routes};
///
/// let logged_in = false;
/// cpui::doctest::show(move |ui| {
///     Routes::new()
///         .child(Route::new().index().element(move |ui| {
///             if logged_in {
///                 ui.text("Dashboard");
///             } else {
///                 Redirect::to("/login").replace(true).show(ui);
///             }
///         }))
///         .child(Route::new().path("login").element(|ui| {
///             ui.heading("Sign in");
///         }))
///         .show(ui);
/// });
/// ```
#[derive(Clone, Debug)]
pub struct Redirect {
    to: String,
    replace: bool,
    relative: Relative,
    state: Option<BTreeMap<String, String>>,
}

impl Redirect {
    /// Creates a redirect targeting `to` (which may be relative and include `?search` / `#hash`).
    #[must_use]
    pub fn to(to: impl Into<String>) -> Self {
        Self {
            to: to.into(),
            replace: false,
            relative: Relative::Route,
            state: None,
        }
    }

    /// Replaces the current history entry instead of pushing a new one (default `false`).
    #[must_use]
    pub fn replace(mut self, replace: bool) -> Self {
        self.replace = replace;
        self
    }

    /// Controls how relative targets are resolved (default [`Relative::Route`]).
    #[must_use]
    pub fn relative(mut self, relative: Relative) -> Self {
        self.relative = relative;
        self
    }

    /// Attaches key-value metadata to the destination [`Location::state`].
    #[must_use]
    pub fn state<I, K, V>(mut self, state: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.state = Some(state.into_iter().map(|(k, v)| (k.into(), v.into())).collect());
        self
    }

    /// Performs the redirect if not already at the target location, requesting a CPUI repaint.
    ///
    /// Returns `true` if a navigation was triggered.
    ///
    /// # Panics
    ///
    /// Panics if called outside a router scope.
    pub fn show(self, ui: &mut Ui<'_>) -> bool {
        let router = require_active_router();
        let resolved = router.resolve(&self.to, self.relative);
        let target = Location::parse(&resolved);
        let current = router.location();

        if current.same_target(&target) {
            return false;
        }

        let mut nav = use_navigate(ui);
        nav.relative(self.relative);
        if let Some(state) = self.state {
            nav.state(state);
        }
        if self.replace {
            nav.replace(resolved)
        } else {
            nav.push(resolved)
        }
    }
}
