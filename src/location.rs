//! URL-like locations, dynamic route parameters, route matches, and path resolution helpers.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// How a relative navigation target is resolved, mirroring React Router's `relative` option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Relative {
    /// Resolve against the route that renders the link or hook (`relative="route"` in React
    /// Router). A leading `..` climbs one matched route.
    #[default]
    Route,
    /// Resolve against the current pathname (`relative="path"` in React Router). A leading `..`
    /// climbs one path segment.
    Path,
}

/// How the current location was reached, mirroring React Router's `useNavigationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NavigationType {
    /// The initial location, or a move through history via `back`, `forward`, or `go`.
    #[default]
    Pop,
    /// A new entry was pushed onto the history stack.
    Push,
    /// The current history entry was replaced.
    Replace,
}

/// A URL-like location tracked by the router.
///
/// Mirrors React Router's `Location` and `gpui-router`'s `Location`:
/// - `pathname` is always normalized (leading `/`, no duplicate `/`, no trailing `/` except `/`).
/// - `search` includes the leading `?` when non-empty.
/// - `hash` includes the leading `#` when non-empty.
/// - `key` uniquely identifies a history entry (`"default"` for the initial entry).
/// - `state` carries optional navigation key-value metadata restored by `back`/`forward`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    /// Normalized URL pathname, always beginning with `/`.
    pub pathname: String,
    /// The query string including the leading `?`, or empty. Routes only match `pathname`.
    pub search: String,
    /// The fragment including the leading `#`, or empty.
    pub hash: String,
    /// A unique key per history entry; `"default"` for the initial entry.
    pub key: String,
    /// Optional key-value data carried by the navigation that produced this location.
    pub state: Option<BTreeMap<String, String>>,
}

impl Default for Location {
    fn default() -> Self {
        Self {
            pathname: String::from("/"),
            search: String::new(),
            hash: String::new(),
            key: String::from("default"),
            state: None,
        }
    }
}

impl Location {
    /// Parses a URL-like target into a `Location`, normalizing its pathname and splitting any
    /// `?search` query and `#hash` fragment.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_router::Location;
    ///
    /// let loc = Location::parse("/users/42?tab=posts#top");
    /// assert_eq!(loc.pathname, "/users/42");
    /// assert_eq!(loc.search, "?tab=posts");
    /// assert_eq!(loc.hash, "#top");
    /// assert_eq!(loc.key, "default");
    /// ```
    #[must_use]
    pub fn parse(to: impl AsRef<str>) -> Self {
        let (pathname, search, hash) = split_target(to.as_ref());
        Self {
            pathname: normalize_pathname(pathname),
            search,
            hash,
            key: String::from("default"),
            state: None,
        }
    }

    /// Returns the value stored under `key` in [`Location::state`], if present.
    #[must_use]
    pub fn state_get(&self, key: &str) -> Option<&str> {
        self.state.as_ref().and_then(|map| map.get(key)).map(String::as_str)
    }

    /// Returns the full serialized path: `pathname + search + hash`.
    #[must_use]
    pub fn full_path(&self) -> String {
        let mut out =
            String::with_capacity(self.pathname.len() + self.search.len() + self.hash.len());
        out.push_str(&self.pathname);
        out.push_str(&self.search);
        out.push_str(&self.hash);
        out
    }

    /// Returns whether two locations refer to the same `(pathname, search, hash)` URL target.
    #[must_use]
    pub fn same_target(&self, other: &Self) -> bool {
        self.pathname == other.pathname && self.search == other.search && self.hash == other.hash
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}{}", self.pathname, self.search, self.hash)
    }
}

/// Dynamic parameters extracted from a matched route pattern (such as `:id`, `{id}`, or `*`).
///
/// # Examples
///
/// ```
/// use cpui_router::Params;
///
/// let mut params = Params::new();
/// params.insert("id", "42");
/// assert_eq!(params.get("id"), Some("42"));
/// assert_eq!(params.parse::<u32>("id"), Some(Ok(42)));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Params {
    entries: BTreeMap<String, String>,
}

impl Params {
    /// Creates an empty parameter map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces a parameter value.
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(name.into(), value.into());
    }

    /// Returns the value of parameter `name`, if present.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries.get(name).map(String::as_str)
    }

    /// Parses the parameter `name` into `T` via [`FromStr`].
    ///
    /// Returns `None` if the parameter is absent, or `Some(Err(..))` if parsing fails.
    #[must_use]
    pub fn parse<T: FromStr>(&self, name: &str) -> Option<Result<T, T::Err>> {
        self.get(name).map(str::parse)
    }

    /// Returns the splat value captured by `*` (checking `"*"`, then `"splat"`).
    #[must_use]
    pub fn splat(&self) -> Option<&str> {
        self.get("*").or_else(|| self.get("splat"))
    }

    /// Returns whether `name` is present.
    #[must_use]
    pub fn contains_key(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// Returns whether no parameters were captured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of captured parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Iterates over `(name, value)` pairs in sorted key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Removes all parameters.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

impl<K, V> FromIterator<(K, V)> for Params
where
    K: Into<String>,
    V: Into<String>,
{
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let entries = iter.into_iter().map(|(k, v)| (k.into(), v.into())).collect();
        Self { entries }
    }
}

impl<K, V> Extend<(K, V)> for Params
where
    K: Into<String>,
    V: Into<String>,
{
    fn extend<T: IntoIterator<Item = (K, V)>>(&mut self, iter: T) {
        self.entries.extend(iter.into_iter().map(|(k, v)| (k.into(), v.into())));
    }
}

impl IntoIterator for Params {
    type Item = (String, String);
    type IntoIter = std::collections::btree_map::IntoIter<String, String>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

/// A route that matched the current location, ordered from root to leaf.
///
/// Returned by [`use_matches`](crate::use_matches) (for breadcrumbs and route inspection) and
/// [`use_match`](crate::use_match).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Optional route identifier set with [`Route::id`](crate::Route::id).
    pub id: Option<String>,
    /// The route pattern, for example `/users/:id`.
    pub pattern: String,
    /// The concrete pathname matched by this route, for example `/users/42`.
    pub pathname: String,
    /// Dynamic parameters captured up to this route.
    pub params: Params,
}

/// Normalizes a pathname: trims whitespace, guarantees a leading `/`, collapses repeated `/`
/// separators, and strips trailing `/` except for the root path `/`.
#[must_use]
pub(crate) fn normalize_pathname(pathname: impl AsRef<str>) -> String {
    let pathname = pathname.as_ref().trim();
    if pathname.is_empty() {
        return String::from("/");
    }

    let mut normalized = String::with_capacity(pathname.len() + 1);
    if !pathname.starts_with('/') {
        normalized.push('/');
    }

    let mut prev_slash = normalized.ends_with('/');
    for ch in pathname.chars() {
        if ch == '/' {
            if !prev_slash {
                normalized.push('/');
                prev_slash = true;
            }
        } else {
            normalized.push(ch);
            prev_slash = false;
        }
    }

    while normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }

    normalized
}

/// Splits a target string into `(pathname, search, hash)`.
///
/// The returned `search` retains its leading `?` and `hash` retains its leading `#` when present.
pub(crate) fn split_target(to: &str) -> (&str, String, String) {
    let (rest, hash) = match to.split_once('#') {
        Some((rest, hash)) => (rest, format!("#{hash}")),
        None => (to, String::new()),
    };
    let (pathname, search) = match rest.split_once('?') {
        Some((pathname, search)) => (pathname, format!("?{search}")),
        None => (rest, String::new()),
    };

    (pathname, search, hash)
}

/// Joins a parent `base` path with a child `path` segment and normalizes the result.
pub(crate) fn join_paths(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return normalize_pathname(base);
    }
    normalize_pathname(format!("{base}/{trimmed}"))
}

/// Appends a relative path to `from`, resolving `.` and `..` segments.
pub(crate) fn resolve_from(path: &str, from: &str) -> String {
    let mut segments: Vec<&str> = from.trim_end_matches('/').split('/').collect();
    if segments.is_empty() || !segments[0].is_empty() {
        segments.insert(0, "");
    }

    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if segments.len() > 1 {
                    segments.pop();
                }
            }
            segment => segments.push(segment),
        }
    }

    if segments.len() > 1 {
        segments.join("/")
    } else {
        String::from("/")
    }
}

/// Compares two normalized pathnames using either exact or ASCII case-insensitive equality.
pub(crate) fn same_path(a: &str, b: &str, case_sensitive: bool) -> bool {
    if case_sensitive {
        a == b
    } else {
        a.eq_ignore_ascii_case(b)
    }
}

/// Returns whether normalized `pathname` is strictly beneath normalized `prefix` on a `/` segment
/// boundary.
pub(crate) fn is_child_path(pathname: &str, prefix: &str, case_sensitive: bool) -> bool {
    pathname.len() > prefix.len()
        && pathname.is_char_boundary(prefix.len())
        && same_path(&pathname[..prefix.len()], prefix, case_sensitive)
        && pathname.as_bytes()[prefix.len()] == b'/'
}

#[cfg(test)]
mod tests {
    use super::{
        Location, is_child_path, join_paths, normalize_pathname, resolve_from, same_path,
        split_target,
    };

    #[test]
    fn normalize_handles_empty_relative_duplicates_and_trailing_slashes() {
        assert_eq!(normalize_pathname(""), "/");
        assert_eq!(normalize_pathname("/"), "/");
        assert_eq!(normalize_pathname("////"), "/");
        assert_eq!(normalize_pathname("about"), "/about");
        assert_eq!(normalize_pathname("/about/"), "/about");
        assert_eq!(normalize_pathname("  /about/team/  "), "/about/team");
        assert_eq!(normalize_pathname("//about//team///"), "/about/team");
    }

    #[test]
    fn split_target_preserves_query_and_hash() {
        assert_eq!(
            split_target("/users/42?tab=posts&page=2#top"),
            (
                "/users/42",
                "?tab=posts&page=2".to_owned(),
                "#top".to_owned()
            )
        );
        assert_eq!(
            split_target("/docs#intro"),
            ("/docs", String::new(), "#intro".to_owned())
        );
        assert_eq!(split_target("?q=1"), ("", "?q=1".to_owned(), String::new()));
    }

    #[test]
    fn location_parse_and_full_path() {
        let loc = Location::parse("/users/42/?tab=posts#top");
        assert_eq!(loc.pathname, "/users/42");
        assert_eq!(loc.search, "?tab=posts");
        assert_eq!(loc.hash, "#top");
        assert_eq!(loc.full_path(), "/users/42?tab=posts#top");
    }

    #[test]
    fn join_and_resolve_from() {
        assert_eq!(join_paths("/", "about"), "/about");
        assert_eq!(join_paths("/app", "users/:id"), "/app/users/:id");
        assert_eq!(join_paths("/app/", ""), "/app");
        assert_eq!(
            resolve_from("../billing", "/settings/profile"),
            "/settings/billing"
        );
        assert_eq!(resolve_from("../../", "/settings/profile"), "/");
        assert_eq!(resolve_from("../../../over", "/a/b"), "/over");
    }

    #[test]
    fn path_comparison_handles_case_and_utf8() {
        assert!(same_path("/About", "/about", false));
        assert!(!same_path("/About", "/about", true));
        assert!(is_child_path("/settings/profile", "/settings", false));
        assert!(!is_child_path("/settings-extra", "/settings", false));
        assert!(!is_child_path("/日本語", "/ab", false));
    }
}
