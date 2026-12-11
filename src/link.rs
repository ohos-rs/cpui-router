//! Declarative navigation links (`Link` and `NavLink`) built on CPUI's native widgets.

use std::collections::BTreeMap;
use std::fmt::Display;

use cpui::accesskit::Role;
use cpui::{ButtonVariant, CursorIcon, IconSource, Response, Sizing, Style, Ui, Widget};

use crate::hooks::use_navigate;
use crate::location::{Relative, is_child_path, normalize_pathname, same_path, split_target};
use crate::state::require_active_router;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ControlSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// Helper creating a [`Link`] targeting `to` with display text `label`.
#[must_use]
pub fn link(to: impl Into<String>, label: impl Display) -> Link {
    Link::new(to, label)
}

/// Helper creating a [`NavLink`] targeting `to` with display text `label`.
#[must_use]
pub fn nav_link(to: impl Into<String>, label: impl Display) -> NavLink {
    NavLink::new(to, label)
}

/// A clickable link widget that navigates to another route, mirroring React Router's `<Link>`
/// and `gpui-router`'s `Link`.
///
/// Renders as a native CPUI link button by default (with keyboard focus, pointer cursor, and
/// ARIA `Link` role). Use [`Link::children`] to wrap arbitrary custom CPUI content in a clickable
/// link container.
///
/// # Examples
///
/// ```
/// use cpui_router::{Link, Route, Routes};
///
/// cpui::doctest::show(|ui| {
///     Routes::new()
///         .child(Route::new().index().element(|ui| {
///             Link::new("/about", "About us").show(ui);
///             ui.add(Link::new("/settings", "Settings").outline()).tooltip("Open settings");
///         }))
///         .show(ui);
/// });
/// ```
#[derive(Clone, Debug)]
pub struct Link {
    to: String,
    label: String,
    relative: Relative,
    state: Option<BTreeMap<String, String>>,
    replace: bool,
    variant: ButtonVariant,
    size: ControlSize,
    icon: Option<IconSource>,
    icon_end: Option<IconSource>,
    width: Option<Sizing>,
    disabled: bool,
    container_style: Option<Style>,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            to: String::new(),
            label: String::new(),
            relative: Relative::Route,
            state: None,
            replace: false,
            variant: ButtonVariant::Link,
            size: ControlSize::Medium,
            icon: None,
            icon_end: None,
            width: None,
            disabled: false,
            container_style: None,
        }
    }
}

impl Link {
    /// Creates a link navigating to `to` with visible text `label`.
    #[must_use]
    pub fn new(to: impl Into<String>, label: impl Display) -> Self {
        Self {
            to: to.into(),
            label: label.to_string(),
            ..Self::default()
        }
    }

    /// Creates a link navigating to `to` without a preset text label (for chaining `.label(...)`
    /// or `.children(ui, |ui| ...)`).
    #[must_use]
    pub fn to(to: impl Into<String>) -> Self {
        Self {
            to: to.into(),
            ..Self::default()
        }
    }

    /// Sets the link's text label.
    #[must_use]
    pub fn label(mut self, label: impl Display) -> Self {
        self.label = label.to_string();
        self
    }

    /// Sets how relative targets are resolved (default [`Relative::Route`]).
    #[must_use]
    pub fn relative(mut self, relative: Relative) -> Self {
        self.relative = relative;
        self
    }

    /// Attaches key-value metadata to [`Location::state`](crate::Location::state) on navigation.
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

    /// Replaces the current history entry instead of pushing a new one (default `false`).
    #[must_use]
    pub fn replace(mut self, replace: bool) -> Self {
        self.replace = replace;
        self
    }

    /// Sets the CPUI [`ButtonVariant`] used by [`Link::show`] (default [`ButtonVariant::Link`]).
    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Uses [`ButtonVariant::Primary`].
    #[must_use]
    pub fn primary(self) -> Self {
        self.variant(ButtonVariant::Primary)
    }

    /// Uses [`ButtonVariant::Secondary`].
    #[must_use]
    pub fn secondary(self) -> Self {
        self.variant(ButtonVariant::Secondary)
    }

    /// Uses [`ButtonVariant::Outline`].
    #[must_use]
    pub fn outline(self) -> Self {
        self.variant(ButtonVariant::Outline)
    }

    /// Uses [`ButtonVariant::Ghost`].
    #[must_use]
    pub fn ghost(self) -> Self {
        self.variant(ButtonVariant::Ghost)
    }

    /// Uses [`ButtonVariant::Danger`].
    #[must_use]
    pub fn danger(self) -> Self {
        self.variant(ButtonVariant::Danger)
    }

    /// Renders the link at CPUI's small button size.
    #[must_use]
    pub fn small(mut self) -> Self {
        self.size = ControlSize::Small;
        self
    }

    /// Renders the link at CPUI's large button size.
    #[must_use]
    pub fn large(mut self) -> Self {
        self.size = ControlSize::Large;
        self
    }

    /// Shows `icon` (an [`IconName`](cpui::IconName) or [`&Bitmap`](cpui::Bitmap)) before the
    /// link text.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Shows `icon` (an [`IconName`](cpui::IconName) or [`&Bitmap`](cpui::Bitmap)) after the link
    /// text.
    #[must_use]
    pub fn icon_end(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon_end = Some(icon.into());
        self
    }

    /// Sets an explicit width for the button link.
    #[must_use]
    pub fn w(mut self, width: impl Into<Sizing>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Stretches the button link to fill available horizontal space.
    #[must_use]
    pub fn w_fill(self) -> Self {
        self.w(Sizing::FILL)
    }

    /// Disables pointer and keyboard interaction when `true`.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sets the container [`Style`] used by [`Link::children`].
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.container_style = Some(style);
        self
    }

    /// Renders the link as a CPUI button and navigates when clicked or activated via keyboard.
    ///
    /// # Panics
    ///
    /// Panics if called outside a router scope.
    pub fn show(self, ui: &mut Ui<'_>) -> Response {
        let router = require_active_router();
        let resolved = router.resolve(&self.to, self.relative);

        let mut btn = ui
            .button(&self.label)
            .variant(self.variant)
            .aria_role(Role::Link)
            .disabled(self.disabled);
        match self.size {
            ControlSize::Small => btn = btn.small(),
            ControlSize::Medium => {}
            ControlSize::Large => btn = btn.large(),
        }
        if let Some(icon) = self.icon {
            btn = btn.icon(icon);
        }
        if let Some(icon_end) = self.icon_end {
            btn = btn.icon_end(icon_end);
        }
        if let Some(width) = self.width {
            btn = btn.w(width);
        }

        let response = btn.response();
        if response.hovered() && !self.disabled {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if response.clicked() {
            navigate_resolved(ui, resolved, self.state, self.replace);
        }
        response
    }

    /// Renders arbitrary custom CPUI content inside a clickable link container and navigates when
    /// clicked.
    ///
    /// # Panics
    ///
    /// Panics if called outside a router scope.
    pub fn children<R>(self, ui: &mut Ui<'_>, f: impl FnOnce(&mut Ui<'_>) -> R) -> (R, Response) {
        let router = require_active_router();
        let resolved = router.resolve(&self.to, self.relative);
        let style = self.container_style.unwrap_or_else(Style::row);

        let (result, response) =
            ui.container(style).disabled(self.disabled).children_with_response(f);

        if response.hovered() && !self.disabled {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if response.clicked() {
            navigate_resolved(ui, resolved, self.state, self.replace);
        }
        (result, response)
    }
}

impl Widget for Link {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        Link::show(self, ui)
    }
}

/// An active-aware navigation link, mirroring React Router's `<NavLink>` and `gpui-router`'s
/// `NavLink`.
///
/// Automatically detects whether its resolved target matches the current location (supporting
/// [`NavLink::end`] exact matching and [`NavLink::case_sensitive`]):
///
/// - By default, renders a CPUI button switching from `ButtonVariant::Ghost` (inactive) to
///   `ButtonVariant::Secondary` (active), customizable via [`NavLink::variant`] and
///   [`NavLink::active_variant`].
/// - With [`NavLink::sidebar`], renders a native CPUI [`SidebarItem`](cpui::SidebarItem) with
///   smooth active highlighting, icon, optional badge, and `AriaCurrent::Page`.
/// - With [`NavLink::children`], passes `is_active: bool` into your closure and applies any
///   [`NavLink::active`] style refinement when active.
///
/// # Examples
///
/// ```
/// use cpui::IconName;
/// use cpui_router::{NavLink, Route, Routes, provide};
///
/// cpui::doctest::show(|ui| {
///     provide(ui, |ui| {
///         ui.row().gap(4).children(|ui| {
///             NavLink::new("/", "Home").show(ui);
///             NavLink::new("/settings", "Settings").icon(IconName::Settings).show(ui);
///         });
///         Routes::new()
///             .child(Route::new().index().element(|ui| {
///                 ui.text("Home");
///             }))
///             .child(Route::new().path("settings").element(|ui| {
///                 ui.text("Settings");
///             }))
///             .show(ui);
///     });
/// });
/// ```
#[derive(Clone, Debug)]
pub struct NavLink {
    link: Link,
    active_variant: ButtonVariant,
    sidebar: bool,
    badge: Option<String>,
    end: bool,
    case_sensitive: bool,
    active_style: Option<Style>,
}

impl Default for NavLink {
    fn default() -> Self {
        let link = Link {
            variant: ButtonVariant::Ghost,
            ..Link::default()
        };
        Self {
            link,
            active_variant: ButtonVariant::Secondary,
            sidebar: false,
            badge: None,
            end: false,
            case_sensitive: false,
            active_style: None,
        }
    }
}

impl NavLink {
    /// Creates an active-aware link navigating to `to` with visible text `label`.
    #[must_use]
    pub fn new(to: impl Into<String>, label: impl Display) -> Self {
        let mut nav = Self::default();
        nav.link.to = to.into();
        nav.link.label = label.to_string();
        nav
    }

    /// Creates an active-aware link navigating to `to` without a preset text label.
    #[must_use]
    pub fn to(to: impl Into<String>) -> Self {
        let mut nav = Self::default();
        nav.link.to = to.into();
        nav
    }

    /// Sets the link's text label.
    #[must_use]
    pub fn label(mut self, label: impl Display) -> Self {
        self.link = self.link.label(label);
        self
    }

    /// Sets how relative targets are resolved (default [`Relative::Route`]).
    #[must_use]
    pub fn relative(mut self, relative: Relative) -> Self {
        self.link = self.link.relative(relative);
        self
    }

    /// Attaches key-value metadata to [`Location::state`](crate::Location::state) on navigation.
    #[must_use]
    pub fn state<I, K, V>(mut self, state: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.link = self.link.state(state);
        self
    }

    /// Replaces the current history entry instead of pushing a new one (default `false`).
    #[must_use]
    pub fn replace(mut self, replace: bool) -> Self {
        self.link = self.link.replace(replace);
        self
    }

    /// When `true`, only marks the link active on an exact pathname match (mirroring React
    /// Router's `end` prop). By default (`false`), descendant paths also match on segment
    /// boundaries, except for the root path `"/"` which always requires an exact match.
    #[must_use]
    pub fn end(mut self, end: bool) -> Self {
        self.end = end;
        self
    }

    /// When `true`, active path matching is case-sensitive. Defaults to `false`, matching React
    /// Router and `gpui-router`.
    #[must_use]
    pub fn case_sensitive(mut self, case_sensitive: bool) -> Self {
        self.case_sensitive = case_sensitive;
        self
    }

    /// Sets the button variant used while inactive (default [`ButtonVariant::Ghost`]).
    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.link = self.link.variant(variant);
        self
    }

    /// Sets the button variant used while active (default [`ButtonVariant::Secondary`]).
    #[must_use]
    pub fn active_variant(mut self, variant: ButtonVariant) -> Self {
        self.active_variant = variant;
        self
    }

    /// Renders this link as a native CPUI sidebar navigation item (`Ui::sidebar_item`).
    #[must_use]
    pub fn sidebar(mut self) -> Self {
        self.sidebar = true;
        self
    }

    /// Shows trailing badge text (such as an unread count) in [`sidebar`](Self::sidebar) mode.
    #[must_use]
    pub fn badge(mut self, text: impl Display) -> Self {
        self.badge = Some(text.to_string());
        self
    }

    /// Renders at CPUI's small button size.
    #[must_use]
    pub fn small(mut self) -> Self {
        self.link = self.link.small();
        self
    }

    /// Renders at CPUI's large button size.
    #[must_use]
    pub fn large(mut self) -> Self {
        self.link = self.link.large();
        self
    }

    /// Shows `icon` (an [`IconName`](cpui::IconName) or [`&Bitmap`](cpui::Bitmap)) before the
    /// label.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.link = self.link.icon(icon);
        self
    }

    /// Shows `icon` (an [`IconName`](cpui::IconName) or [`&Bitmap`](cpui::Bitmap)) after the label
    /// (in button mode).
    #[must_use]
    pub fn icon_end(mut self, icon: impl Into<IconSource>) -> Self {
        self.link = self.link.icon_end(icon);
        self
    }

    /// Sets an explicit width (in button mode).
    #[must_use]
    pub fn w(mut self, width: impl Into<Sizing>) -> Self {
        self.link = self.link.w(width);
        self
    }

    /// Stretches the link to fill available width (in button mode).
    #[must_use]
    pub fn w_fill(mut self) -> Self {
        self.link = self.link.w_fill();
        self
    }

    /// Disables pointer and keyboard interaction when `true`.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.link = self.link.disabled(disabled);
        self
    }

    /// Sets the base container [`Style`] used by [`NavLink::children`].
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.link = self.link.style(style);
        self
    }

    /// Modifies the container [`Style`] applied by [`NavLink::children`] while this link is
    /// active, mirroring `gpui-router`'s `NavLink::active`.
    #[must_use]
    pub fn active(mut self, f: impl FnOnce(Style) -> Style) -> Self {
        let base = self.link.container_style.unwrap_or_else(Style::row);
        self.active_style = Some(f(base));
        self
    }

    /// Returns whether this link currently matches the active router's location.
    ///
    /// # Panics
    ///
    /// Panics if called outside a router scope.
    #[must_use]
    pub fn is_active(&self, _ui: &Ui<'_>) -> bool {
        let router = require_active_router();
        let resolved = router.resolve(&self.link.to, self.link.relative);
        let (target_path, _, _) = split_target(&resolved);
        is_active_path(
            &router.pathname(),
            target_path,
            self.end,
            self.case_sensitive,
        )
    }

    /// Renders the navigation link and navigates when clicked or activated via keyboard.
    ///
    /// # Panics
    ///
    /// Panics if called outside a router scope.
    pub fn show(mut self, ui: &mut Ui<'_>) -> Response {
        let router = require_active_router();
        let resolved = router.resolve(&self.link.to, self.link.relative);
        let (target_path, _, _) = split_target(&resolved);
        let active = is_active_path(
            &router.pathname(),
            target_path,
            self.end,
            self.case_sensitive,
        );

        if self.sidebar {
            let mut selected = active;
            let mut item = ui.sidebar_item(&mut selected, true, &self.link.label);
            if let Some(icon) = self.link.icon {
                item = item.icon(icon);
            }
            if let Some(badge) = &self.badge {
                item = item.badge(badge);
            }
            let response = item.disabled(self.link.disabled).response();
            if response.hovered() && !self.link.disabled {
                ui.set_cursor(CursorIcon::Pointer);
            }
            if response.clicked() || response.changed() {
                navigate_resolved(ui, resolved, self.link.state, self.link.replace);
            }
            return response;
        }

        if active {
            self.link.variant = self.active_variant;
        }
        self.link.show(ui)
    }

    /// Renders custom content inside a clickable container, passing `is_active` to `f` and
    /// applying any [`NavLink::active`] style when active.
    ///
    /// # Panics
    ///
    /// Panics if called outside a router scope.
    pub fn children<R>(
        mut self,
        ui: &mut Ui<'_>,
        f: impl FnOnce(&mut Ui<'_>, bool) -> R,
    ) -> (R, Response) {
        let router = require_active_router();
        let resolved = router.resolve(&self.link.to, self.link.relative);
        let (target_path, _, _) = split_target(&resolved);
        let active = is_active_path(
            &router.pathname(),
            target_path,
            self.end,
            self.case_sensitive,
        );

        if active && let Some(active_style) = self.active_style.take() {
            self.link.container_style = Some(active_style);
        }

        self.link.children(ui, |ui| f(ui, active))
    }
}

impl Widget for NavLink {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        NavLink::show(self, ui)
    }
}

fn navigate_resolved(
    ui: &mut Ui<'_>,
    resolved: String,
    state: Option<BTreeMap<String, String>>,
    replace: bool,
) {
    let mut nav = use_navigate(ui);
    if let Some(state) = state {
        nav.state(state);
    }
    if replace {
        nav.replace(resolved);
    } else {
        nav.push(resolved);
    }
}

/// Returns whether a link targeting `to` is active for the current `pathname`.
///
/// Mirrors React Router's `<NavLink>` and `gpui-router`'s active matching rules:
/// - Both paths are normalized before comparison.
/// - The root path `"/"` is only active on an exact match.
/// - When `end` is `true`, only exact matches are active; otherwise descendants match on `/`
///   segment boundaries.
#[must_use]
pub fn is_active_path(pathname: &str, to: &str, end: bool, case_sensitive: bool) -> bool {
    let pathname = normalize_pathname(pathname);
    let to = normalize_pathname(to);

    if to == "/" || end {
        same_path(&pathname, &to, case_sensitive)
    } else {
        same_path(&pathname, &to, case_sensitive) || is_child_path(&pathname, &to, case_sensitive)
    }
}

#[cfg(test)]
mod tests {
    use super::is_active_path;

    #[test]
    fn root_nav_link_is_only_active_on_exact_root() {
        assert!(is_active_path("/", "/", false, false));
        assert!(is_active_path("", "", false, false));
        assert!(!is_active_path("/settings", "/", false, false));
    }

    #[test]
    fn nav_link_matches_descendants_by_default() {
        assert!(is_active_path(
            "/settings/profile",
            "/settings",
            false,
            false
        ));
        assert!(is_active_path(
            "/settings/profile/",
            "settings",
            false,
            false
        ));
    }

    #[test]
    fn nav_link_end_requires_exact_match() {
        assert!(is_active_path("/settings", "/settings", true, false));
        assert!(!is_active_path(
            "/settings/profile",
            "/settings",
            true,
            false
        ));
    }

    #[test]
    fn nav_link_respects_segment_boundaries() {
        assert!(!is_active_path("/users", "/user", false, false));
        assert!(!is_active_path(
            "/settings-and-more",
            "/settings",
            false,
            false
        ));
    }

    #[test]
    fn nav_link_case_sensitivity() {
        assert!(is_active_path("/About", "/about", false, false));
        assert!(is_active_path("/About/Team", "/about", false, false));
        assert!(!is_active_path("/About", "/about", false, true));
        assert!(!is_active_path("/About/Team", "/about", false, true));
    }

    #[test]
    fn nav_link_handles_multibyte_utf8_prefixes() {
        assert!(!is_active_path("/日本語", "/ab", false, false));
        assert!(is_active_path("/文档/介绍", "/文档", false, false));
    }
}
