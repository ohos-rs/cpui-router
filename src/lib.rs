//! Declarative routing for [CPUI](cpui) applications, inspired by `gpui-router` and React Router.
//!
//! `cpui-router` adapts React Router v6/v7 and `gpui-router`'s familiar primitives (`Routes`,
//! `Route`, `Outlet`, `Link`, `NavLink`, `Redirect`, and `use_*` hooks) to CPUI's immediate-mode
//! architecture:
//!
//! - **Zero global setup**: each CPUI window gets its own isolated router state automatically via
//!   [`provide`] or standalone [`Routes::show`], or you can own a [`Router`] explicitly on your
//!   `cpui::App` struct (and even clone it to background threads alongside `cpui::Waker`).
//! - **Immediate-mode `&mut self` ergonomics**: use [`Routes::show`] with [`Route::element`] for
//!   stateless pages, or [`Routes::show_with`] with [`Route::render`] to pass `&mut self` cleanly
//!   without borrow-checker conflicts across sibling routes.
//! - **Full React Router matching**: static segments, `:id` / `{id}` dynamic parameters,
//!   `:page?` / `{page?}` optional segments, `*` / `{*splat}` catch-alls, index routes, pathless
//!   layouts, nested sub-routers (`basename`), and relative target resolution (`Relative::Route`
//!   and `Relative::Path`).
//! - **History & guards**: bounded history stack (`push`, `replace`, `back`, `forward`, `go`),
//!   `Location::state`, `SearchParams`, `use_navigation_type`, `use_matches`, `use_match`, and
//!   `use_blocker`.
//!
//! # Quick start
//!
//! ```
//! use cpui::Ui;
//! use cpui_router::prelude::*;
//!
//! fn layout(ui: &mut Ui<'_>) {
//!     ui.column().fill().p(16).gap(12).children(|ui| {
//!         ui.row().gap(4).children(|ui| {
//!             NavLink::new("/", "Home").show(ui);
//!             NavLink::new("/about", "About").show(ui);
//!             NavLink::new("/users/42", "User 42").show(ui);
//!         });
//!         outlet(ui);
//!     });
//! }
//!
//! cpui::doctest::show(|ui| {
//!     Routes::new()
//!         .child(
//!             Route::new()
//!                 .path("/")
//!                 .element(layout)
//!                 .children([
//!                     Route::new().index().element(|ui| {
//!                         ui.heading("Home");
//!                     }),
//!                     Route::new().path("about").element(|ui| {
//!                         ui.heading("About");
//!                     }),
//!                     Route::new().path("users/:id").element(|ui| {
//!                         let params = use_params(ui);
//!                         let id = params.get("id").unwrap_or("?");
//!                         ui.heading(format_args!("User #{id}"));
//!                     }),
//!                     Route::new().path("*").element(|ui| {
//!                         ui.heading("Not Found");
//!                     }),
//!                 ]),
//!         )
//!         .show(ui);
//! });
//! ```

mod hooks;
mod link;
mod location;
mod matcher;
mod outlet;
mod redirect;
mod route;
mod routes;
mod search;
mod state;

pub use hooks::{
    Navigator, SearchParamsSetter, use_blocker, use_location, use_match, use_match_with,
    use_matches, use_navigate, use_navigation_type, use_params, use_pattern, use_resolved_path,
    use_resolved_path_with, use_router, use_search_params, use_set_search_params,
};
pub use link::{Link, NavLink, is_active_path, link, nav_link};
pub use location::{Location, Match, NavigationType, Params, Relative};
pub use outlet::{ChildOutlet, Layout, Outlet, has_outlet, outlet, outlet_with};
pub use redirect::{Navigate, Redirect};
pub use route::{Route, route};
pub use routes::{Routes, routes};
pub use search::SearchParams;
pub use state::{
    Blocker, BlockerState, DEFAULT_MAX_HISTORY, Router, RouterState, provide, provide_at,
    try_router,
};

/// Common router imports bundled for convenience (`use cpui_router::prelude::*;`).
pub mod prelude {
    pub use crate::{
        Blocker, BlockerState, ChildOutlet, Layout, Link, Location, Match, NavLink, Navigate,
        NavigationType, Navigator, Outlet, Params, Redirect, Relative, Route, Router, RouterState,
        Routes, SearchParams, SearchParamsSetter, has_outlet, link, nav_link, outlet, outlet_with,
        provide, provide_at, route, routes, use_blocker, use_location, use_match, use_match_with,
        use_matches, use_navigate, use_navigation_type, use_params, use_pattern, use_resolved_path,
        use_resolved_path_with, use_router, use_search_params, use_set_search_params,
    };
}
