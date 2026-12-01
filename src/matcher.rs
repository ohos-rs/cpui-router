//! Route path pattern compilation, validation, scoring, and recursive branch matching.
//!
//! Supports both React Router syntax (`users/:id`, `docs/:page?`, `*`) and `matchit` syntax
//! (`users/{id}`, `docs/{page?}`, `{*splat}`), ranked using React Router v6/v7 specificity rules.

use std::collections::HashMap;

use crate::location::{Match, Params, join_paths, normalize_pathname, same_path};
use crate::search::percent_decode;

const STATIC_SCORE: i32 = 10;
const OPTIONAL_STATIC_PRESENT_SCORE: i32 = 9;
const DYNAMIC_SCORE: i32 = 3;
const OPTIONAL_DYNAMIC_PRESENT_SCORE: i32 = 2;
const INDEX_BONUS: i32 = 2;
const OPTIONAL_ABSENT_SCORE: i32 = 1;
const SPLAT_PENALTY: i32 = -2;

/// A single compiled segment of a route pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Segment {
    Static(String),
    OptionalStatic(String),
    Param(String),
    OptionalParam(String),
    Splat { name: String, expose_star: bool },
}

/// A compiled, validated route pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompiledPattern {
    pub(crate) raw: String,
    pub(crate) segments: Vec<Segment>,
}

/// Result of matching a single pattern against a pathname.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatternMatch {
    pub(crate) score: i32,
    pub(crate) params: Params,
    /// For each pattern segment index `i`, how many pathname segments had been consumed after
    /// matching segment `i` (inclusive), plus any `(name, value)` params captured at step `i`.
    step_path_ends: Vec<usize>,
    step_params: Vec<Vec<(String, String)>>,
}

impl CompiledPattern {
    /// Compiles and validates a normalized route path pattern.
    ///
    /// Panics with context naming the offending path if the syntax is malformed.
    pub(crate) fn compile(path: &str) -> Self {
        let normalized = normalize_pathname(path);
        let mut segments = Vec::new();

        if normalized != "/" {
            let parts: Vec<&str> = normalized[1..].split('/').collect();
            let total = parts.len();

            for (index, &segment) in parts.iter().enumerate() {
                let is_last = index + 1 == total;
                let parsed = parse_segment(&normalized, segment, is_last);
                segments.push(parsed);
            }
        }

        Self {
            raw: normalized,
            segments,
        }
    }

    /// Canonical structural signature used to detect conflicting sibling route paths.
    pub(crate) fn canonical_signature(&self, case_sensitive: bool) -> String {
        if self.segments.is_empty() {
            return String::from("/");
        }

        let mut sig = String::new();
        for segment in &self.segments {
            sig.push('/');
            match segment {
                Segment::Static(lit) => {
                    if case_sensitive {
                        sig.push_str(lit);
                    } else {
                        sig.push_str(&lit.to_ascii_lowercase());
                    }
                }
                Segment::OptionalStatic(lit) => {
                    if case_sensitive {
                        sig.push_str(lit);
                    } else {
                        sig.push_str(&lit.to_ascii_lowercase());
                    }
                    sig.push('?');
                }
                Segment::Param(_) => sig.push_str("{:}"),
                Segment::OptionalParam(_) => sig.push_str("{:?}"),
                Segment::Splat { .. } => sig.push_str("{*}"),
            }
        }
        sig
    }

    /// Matches this compiled pattern against a normalized `pathname`.
    pub(crate) fn match_pathname(
        &self,
        pathname: &str,
        case_sensitive: bool,
    ) -> Option<PatternMatch> {
        let path_segments: Vec<&str> = if pathname == "/" {
            Vec::new()
        } else {
            pathname[1..].split('/').collect()
        };

        let mut step_path_ends = vec![0; self.segments.len()];
        let mut step_params: Vec<Vec<(String, String)>> = vec![Vec::new(); self.segments.len()];

        let score = match_recursive(
            &self.segments,
            0,
            &path_segments,
            0,
            case_sensitive,
            &mut step_path_ends,
            &mut step_params,
        )?;

        let mut params = Params::new();
        for group in &step_params {
            for (k, v) in group {
                params.insert(k.clone(), v.clone());
            }
        }

        Some(PatternMatch {
            score,
            params,
            step_path_ends,
            step_params,
        })
    }
}

fn parse_segment(full_path: &str, segment: &str, is_last: bool) -> Segment {
    if segment == "*" {
        if !is_last {
            panic!(
                "invalid route path {full_path:?}: splat segment `*` must appear at the end of the path"
            );
        }
        return Segment::Splat {
            name: String::from("splat"),
            expose_star: true,
        };
    }

    if let Some(inner) = segment.strip_prefix("{*").and_then(|rest| rest.strip_suffix('}')) {
        if !is_last {
            panic!(
                "invalid route path {full_path:?}: splat segment `{segment}` must appear at the end of the path"
            );
        }
        validate_param_name(full_path, inner);
        return Segment::Splat {
            name: inner.to_owned(),
            expose_star: false,
        };
    }

    if let Some(rest) = segment.strip_prefix(':') {
        if let Some(name) = rest.strip_suffix('?') {
            validate_param_name(full_path, name);
            return Segment::OptionalParam(name.to_owned());
        }
        validate_param_name(full_path, rest);
        return Segment::Param(rest.to_owned());
    }

    if let Some(inner) = segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
        if let Some(name) = inner.strip_suffix('?') {
            validate_param_name(full_path, name);
            return Segment::OptionalParam(name.to_owned());
        }
        validate_param_name(full_path, inner);
        return Segment::Param(inner.to_owned());
    }

    if segment.contains('{') || segment.contains('}') {
        panic!("invalid route path {full_path:?}: malformed brace syntax in segment {segment:?}");
    }

    if let Some(lit) = segment.strip_suffix('?') {
        if lit.is_empty() {
            panic!("invalid route path {full_path:?}: empty optional segment `?`");
        }
        return Segment::OptionalStatic(lit.to_owned());
    }

    Segment::Static(segment.to_owned())
}

fn validate_param_name(full_path: &str, name: &str) {
    if name.is_empty() || name.contains(['/', '{', '}', ':', '*', '?']) {
        panic!("invalid route path {full_path:?}: invalid parameter name {name:?}");
    }
}

type StepParams = Vec<Vec<(String, String)>>;
type BranchMatch = (i32, Vec<usize>, StepParams);

fn match_recursive(
    pattern: &[Segment],
    pat_idx: usize,
    path: &[&str],
    path_idx: usize,
    case_sensitive: bool,
    step_path_ends: &mut [usize],
    step_params: &mut [Vec<(String, String)>],
) -> Option<i32> {
    if pat_idx == pattern.len() {
        return (path_idx == path.len()).then_some(0);
    }

    match &pattern[pat_idx] {
        Segment::Static(lit) => {
            let seg = *path.get(path_idx)?;
            if !same_path(seg, lit, case_sensitive) {
                return None;
            }
            let rest = match_recursive(
                pattern,
                pat_idx + 1,
                path,
                path_idx + 1,
                case_sensitive,
                step_path_ends,
                step_params,
            )?;
            step_path_ends[pat_idx] = path_idx + 1;
            step_params[pat_idx].clear();
            Some(STATIC_SCORE + rest)
        }
        Segment::Param(name) => {
            let seg = *path.get(path_idx)?;
            if seg.is_empty() {
                return None;
            }
            let rest = match_recursive(
                pattern,
                pat_idx + 1,
                path,
                path_idx + 1,
                case_sensitive,
                step_path_ends,
                step_params,
            )?;
            step_path_ends[pat_idx] = path_idx + 1;
            step_params[pat_idx].clear();
            step_params[pat_idx].push((name.clone(), percent_decode(seg)));
            Some(DYNAMIC_SCORE + rest)
        }
        Segment::OptionalStatic(lit) => {
            let mut best: Option<BranchMatch> = None;

            if let Some(&seg) = path.get(path_idx)
                && same_path(seg, lit, case_sensitive)
            {
                let mut ends = step_path_ends.to_vec();
                let mut params = step_params.to_vec();
                if let Some(rest) = match_recursive(
                    pattern,
                    pat_idx + 1,
                    path,
                    path_idx + 1,
                    case_sensitive,
                    &mut ends,
                    &mut params,
                ) {
                    ends[pat_idx] = path_idx + 1;
                    params[pat_idx].clear();
                    best = Some((OPTIONAL_STATIC_PRESENT_SCORE + rest, ends, params));
                }
            }

            {
                let mut ends = step_path_ends.to_vec();
                let mut params = step_params.to_vec();
                if let Some(rest) = match_recursive(
                    pattern,
                    pat_idx + 1,
                    path,
                    path_idx,
                    case_sensitive,
                    &mut ends,
                    &mut params,
                ) {
                    let score = OPTIONAL_ABSENT_SCORE + rest;
                    if best.as_ref().is_none_or(|(best_score, _, _)| score > *best_score) {
                        ends[pat_idx] = path_idx;
                        params[pat_idx].clear();
                        best = Some((score, ends, params));
                    }
                }
            }

            let (score, ends, params) = best?;
            step_path_ends.copy_from_slice(&ends);
            for (dst, src) in step_params.iter_mut().zip(params) {
                *dst = src;
            }
            Some(score)
        }
        Segment::OptionalParam(name) => {
            let mut best: Option<BranchMatch> = None;

            if let Some(&seg) = path.get(path_idx)
                && !seg.is_empty()
            {
                let mut ends = step_path_ends.to_vec();
                let mut params = step_params.to_vec();
                if let Some(rest) = match_recursive(
                    pattern,
                    pat_idx + 1,
                    path,
                    path_idx + 1,
                    case_sensitive,
                    &mut ends,
                    &mut params,
                ) {
                    ends[pat_idx] = path_idx + 1;
                    params[pat_idx].clear();
                    params[pat_idx].push((name.clone(), percent_decode(seg)));
                    best = Some((OPTIONAL_DYNAMIC_PRESENT_SCORE + rest, ends, params));
                }
            }

            {
                let mut ends = step_path_ends.to_vec();
                let mut params = step_params.to_vec();
                if let Some(rest) = match_recursive(
                    pattern,
                    pat_idx + 1,
                    path,
                    path_idx,
                    case_sensitive,
                    &mut ends,
                    &mut params,
                ) {
                    let score = OPTIONAL_ABSENT_SCORE + rest;
                    if best.as_ref().is_none_or(|(best_score, _, _)| score > *best_score) {
                        ends[pat_idx] = path_idx;
                        params[pat_idx].clear();
                        best = Some((score, ends, params));
                    }
                }
            }

            let (score, ends, params) = best?;
            step_path_ends.copy_from_slice(&ends);
            for (dst, src) in step_params.iter_mut().zip(params) {
                *dst = src;
            }
            Some(score)
        }
        Segment::Splat { name, expose_star } => {
            let value = if path_idx >= path.len() {
                String::new()
            } else {
                path[path_idx..]
                    .iter()
                    .map(|seg| percent_decode(seg))
                    .collect::<Vec<_>>()
                    .join("/")
            };

            step_path_ends[pat_idx] = path.len();
            step_params[pat_idx].clear();
            step_params[pat_idx].push((name.clone(), value.clone()));
            if *expose_star {
                step_params[pat_idx].push((String::from("*"), value));
            }
            Some(SPLAT_PENALTY)
        }
    }
}

/// Metadata extracted from a [`Route`](crate::Route) node for matching without cloning closures.
pub(crate) trait RouteMeta {
    fn id(&self) -> Option<&str>;
    fn path(&self) -> Option<&str>;
    fn is_index(&self) -> bool;
    fn has_view(&self) -> bool;
    fn case_sensitive(&self) -> Option<bool>;
    fn child_count(&self) -> usize;
    fn child_meta(&self, index: usize) -> &dyn RouteMeta;
}

/// A winning matched branch from root to leaf.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MatchedBranch {
    /// Child indices along the winning path from `Routes` down to the matched leaf.
    pub(crate) indices: Vec<usize>,
    /// Matched pattern of the leaf route.
    pub(crate) pattern: String,
    /// Full set of dynamic parameters captured for the leaf route.
    pub(crate) params: Params,
    /// Per-route `Match` entries (aligned with recorded route levels).
    pub(crate) matches: Vec<Match>,
    /// For each node in `indices`, its index into `matches` (or `None` for transparent groups).
    pub(crate) match_slots: Vec<Option<usize>>,
}

struct AncestorInfo {
    id: Option<String>,
    pattern: String,
    segment_count: usize,
    record_match: bool,
}

struct Candidate {
    indices: Vec<usize>,
    ancestors: Vec<AncestorInfo>,
    compiled: CompiledPattern,
    is_index: bool,
    case_sensitive: bool,
    order: usize,
}

/// Validates and matches a tree of routes under `basename` against a normalized `pathname`.
pub(crate) fn match_route_tree<R: RouteMeta>(
    routes: &[R],
    basename: &str,
    pathname: &str,
    default_case_sensitive: bool,
) -> Option<MatchedBranch> {
    if routes.is_empty() {
        return None;
    }

    let mut candidates = Vec::new();
    let mut index_path = Vec::new();
    let mut ancestors = Vec::new();
    let mut seen_patterns: HashMap<(String, bool), Vec<Vec<usize>>> = HashMap::new();

    for (idx, route) in routes.iter().enumerate() {
        collect_candidates(
            route,
            idx,
            basename,
            default_case_sensitive,
            &mut index_path,
            &mut ancestors,
            &mut candidates,
            &mut seen_patterns,
        );
    }

    let path_segments: Vec<&str> = if pathname == "/" {
        Vec::new()
    } else {
        pathname[1..].split('/').collect()
    };

    let mut best: Option<(i32, usize, usize, &Candidate, PatternMatch)> = None;

    for candidate in &candidates {
        let Some(matched) = candidate.compiled.match_pathname(pathname, candidate.case_sensitive)
        else {
            continue;
        };

        let score = matched.score + if candidate.is_index { INDEX_BONUS } else { 0 };
        let depth = candidate.indices.len();
        let order = candidate.order;

        let is_better = match &best {
            None => true,
            Some((best_score, best_depth, best_order, _, _)) => {
                (score, depth, std::cmp::Reverse(order))
                    > (*best_score, *best_depth, std::cmp::Reverse(*best_order))
            }
        };

        if is_better {
            best = Some((score, depth, order, candidate, matched));
        }
    }

    let (_, _, _, winner, matched) = best?;

    let mut matches = Vec::new();
    let mut match_slots = Vec::with_capacity(winner.ancestors.len());

    for ancestor in &winner.ancestors {
        if !ancestor.record_match {
            match_slots.push(None);
            continue;
        }

        let consumed_end = if ancestor.segment_count == 0 {
            0
        } else {
            matched.step_path_ends.get(ancestor.segment_count - 1).copied().unwrap_or(0)
        };

        let concrete_pathname = if consumed_end == 0 {
            String::from("/")
        } else {
            format!("/{}", path_segments[..consumed_end].join("/"))
        };

        let mut level_params = Params::new();
        for group in matched.step_params.iter().take(ancestor.segment_count) {
            for (k, v) in group {
                level_params.insert(k.clone(), v.clone());
            }
        }

        let slot = matches.len();
        matches.push(Match {
            id: ancestor.id.clone(),
            pattern: ancestor.pattern.clone(),
            pathname: concrete_pathname,
            params: level_params,
        });
        match_slots.push(Some(slot));
    }

    Some(MatchedBranch {
        indices: winner.indices.clone(),
        pattern: winner.compiled.raw.clone(),
        params: matched.params,
        matches,
        match_slots,
    })
}

#[allow(clippy::too_many_arguments)]
fn collect_candidates(
    route: &dyn RouteMeta,
    index: usize,
    parent_base: &str,
    inherited_case_sensitive: bool,
    index_path: &mut Vec<usize>,
    ancestors: &mut Vec<AncestorInfo>,
    candidates: &mut Vec<Candidate>,
    seen_patterns: &mut HashMap<(String, bool), Vec<Vec<usize>>>,
) {
    let case_sensitive = route.case_sensitive().unwrap_or(inherited_case_sensitive);
    let full_path = match route.path() {
        Some(path) => join_paths(parent_base, path),
        None => normalize_pathname(parent_base),
    };
    let compiled = CompiledPattern::compile(&full_path);

    index_path.push(index);
    let record_match =
        route.has_view() || route.path().is_some() || route.is_index() || route.id().is_some();
    ancestors.push(AncestorInfo {
        id: route.id().map(str::to_owned),
        pattern: compiled.raw.clone(),
        segment_count: compiled.segments.len(),
        record_match,
    });

    // Register this route as a terminal match candidate if it renders a view.
    if route.has_view() {
        let sig = compiled.canonical_signature(case_sensitive);
        let key = (sig.clone(), route.is_index());
        let existing = seen_patterns.entry(key).or_default();

        for prev_path in existing.iter() {
            if !is_ancestor_or_descendant(prev_path, index_path) {
                panic!(
                    "conflicting route paths under {full_path:?}: duplicate route pattern {sig:?}"
                );
            }
        }
        existing.push(index_path.clone());

        let order = candidates.len();
        candidates.push(Candidate {
            indices: index_path.clone(),
            ancestors: ancestors
                .iter()
                .map(|a| AncestorInfo {
                    id: a.id.clone(),
                    pattern: a.pattern.clone(),
                    segment_count: a.segment_count,
                    record_match: a.record_match,
                })
                .collect(),
            compiled,
            is_index: route.is_index(),
            case_sensitive,
            order,
        });
    }

    for child_idx in 0..route.child_count() {
        collect_candidates(
            route.child_meta(child_idx),
            child_idx,
            &full_path,
            case_sensitive,
            index_path,
            ancestors,
            candidates,
            seen_patterns,
        );
    }

    ancestors.pop();
    index_path.pop();
}

fn is_ancestor_or_descendant(a: &[usize], b: &[usize]) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// Matches a single pattern string against a normalized `pathname`, returning extracted [`Params`]
/// when it matches. Used by [`use_match`](crate::use_match).
pub(crate) fn match_single_pattern(
    pattern: &str,
    pathname: &str,
    case_sensitive: bool,
) -> Option<Params> {
    let compiled = CompiledPattern::compile(pattern);
    let normalized_pathname = normalize_pathname(pathname);
    compiled
        .match_pathname(&normalized_pathname, case_sensitive)
        .map(|matched| matched.params)
}

#[cfg(test)]
mod tests {
    use super::{CompiledPattern, RouteMeta, match_route_tree, match_single_pattern};

    struct TestRoute {
        id: Option<String>,
        path: Option<String>,
        is_index: bool,
        has_view: bool,
        case_sensitive: Option<bool>,
        children: Vec<TestRoute>,
    }

    impl TestRoute {
        fn new() -> Self {
            Self {
                id: None,
                path: None,
                is_index: false,
                has_view: false,
                case_sensitive: None,
                children: Vec::new(),
            }
        }

        fn id(mut self, id: &str) -> Self {
            self.id = Some(id.to_owned());
            self
        }

        fn path(mut self, path: &str) -> Self {
            self.path = Some(path.to_owned());
            self
        }

        fn index(mut self) -> Self {
            self.is_index = true;
            self
        }

        fn view(mut self) -> Self {
            self.has_view = true;
            self
        }

        fn case_sensitive(mut self, yes: bool) -> Self {
            self.case_sensitive = Some(yes);
            self
        }

        fn children(mut self, children: Vec<TestRoute>) -> Self {
            self.children = children;
            self
        }
    }

    impl RouteMeta for TestRoute {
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
            self.has_view
        }
        fn case_sensitive(&self) -> Option<bool> {
            self.case_sensitive
        }
        fn child_count(&self) -> usize {
            self.children.len()
        }
        fn child_meta(&self, index: usize) -> &dyn RouteMeta {
            &self.children[index]
        }
    }

    #[test]
    fn dynamic_segments_support_react_router_and_matchit_syntax() {
        for pat in ["users/:id", "users/{id}"] {
            let routes = vec![TestRoute::new().path(pat).view()];
            let matched = match_route_tree(&routes, "/", "/users/42", false).unwrap();
            assert_eq!(matched.pattern, format!("/{pat}"));
            assert_eq!(matched.params.get("id"), Some("42"));
        }
    }

    #[test]
    fn splat_matches_descendants_and_parent_path() {
        let routes = vec![TestRoute::new().path("files/*").view()];

        let deep = match_route_tree(&routes, "/", "/files/a/b.txt", false).unwrap();
        assert_eq!(deep.params.get("*"), Some("a/b.txt"));
        assert_eq!(deep.params.get("splat"), Some("a/b.txt"));
        assert_eq!(deep.matches[0].pathname, "/files/a/b.txt");

        let parent = match_route_tree(&routes, "/", "/files", false).unwrap();
        assert_eq!(parent.params.get("*"), Some(""));
        assert_eq!(parent.params.get("splat"), Some(""));
        assert_eq!(parent.matches[0].pathname, "/files");

        assert!(match_route_tree(&routes, "/", "/files2", false).is_none());
    }

    #[test]
    fn catch_all_star_matches_root_and_named_splat() {
        let routes = vec![TestRoute::new().path("*").view()];
        let root = match_route_tree(&routes, "/", "/", false).unwrap();
        assert_eq!(root.params.get("*"), Some(""));
        assert_eq!(root.params.get("splat"), Some(""));

        let named = vec![TestRoute::new().path("{*not_match}").view()];
        let hit = match_route_tree(&named, "/", "/a/b", false).unwrap();
        assert_eq!(hit.params.get("not_match"), Some("a/b"));
        assert_eq!(hit.params.get("*"), None);
    }

    #[test]
    fn specificity_ranking_beats_declaration_order() {
        let routes = vec![
            TestRoute::new().path("*").id("splat").view(),
            TestRoute::new().path("users/*").id("users-splat").view(),
            TestRoute::new().path("users/:id").id("user-id").view(),
            TestRoute::new().path("users/new").id("user-new").view(),
            TestRoute::new().index().id("home").view(),
        ];

        assert_eq!(
            match_route_tree(&routes, "/", "/", false).unwrap().matches[0].id.as_deref(),
            Some("home")
        );
        assert_eq!(
            match_route_tree(&routes, "/", "/users/new", false).unwrap().matches[0]
                .id
                .as_deref(),
            Some("user-new")
        );
        assert_eq!(
            match_route_tree(&routes, "/", "/users/42", false).unwrap().matches[0]
                .id
                .as_deref(),
            Some("user-id")
        );
        assert_eq!(
            match_route_tree(&routes, "/", "/users", false).unwrap().matches[0]
                .id
                .as_deref(),
            Some("users-splat")
        );
        assert_eq!(
            match_route_tree(&routes, "/", "/other", false).unwrap().matches[0]
                .id
                .as_deref(),
            Some("splat")
        );
    }

    #[test]
    fn optional_segments_match_present_and_absent_with_proper_priority() {
        let routes = vec![
            TestRoute::new().path("docs/:page?").id("opt").view(),
            TestRoute::new().path("docs/guide").id("static").view(),
        ];

        let absent = match_route_tree(&routes, "/", "/docs", false).unwrap();
        assert_eq!(absent.matches[0].id.as_deref(), Some("opt"));
        assert_eq!(absent.params.get("page"), None);
        assert_eq!(absent.matches[0].pathname, "/docs");

        let present = match_route_tree(&routes, "/", "/docs/intro", false).unwrap();
        assert_eq!(present.matches[0].id.as_deref(), Some("opt"));
        assert_eq!(present.params.get("page"), Some("intro"));
        assert_eq!(present.matches[0].pathname, "/docs/intro");

        let exact = match_route_tree(&routes, "/", "/docs/guide", false).unwrap();
        assert_eq!(exact.matches[0].id.as_deref(), Some("static"));

        // Explicit index beats omitted optional segment.
        let with_index = vec![TestRoute::new().path("docs").children(vec![
            TestRoute::new().path(":page?").id("opt").view(),
            TestRoute::new().index().id("index").view(),
        ])];
        let at_docs = match_route_tree(&with_index, "/", "/docs", false).unwrap();
        assert_eq!(at_docs.matches.last().unwrap().id.as_deref(), Some("index"));
    }

    #[test]
    fn nested_matches_capture_per_level_pathnames_and_params() {
        let routes = vec![TestRoute::new().path("/").id("root").view().children(vec![
                    TestRoute::new()
                        .path("orgs/:org")
                        .id("org")
                        .view()
                        .children(vec![
                            TestRoute::new().path("users/:id").id("user").view(),
                        ]),
                ])];

        let matched = match_route_tree(&routes, "/", "/orgs/acme/users/42", false).unwrap();
        assert_eq!(matched.indices, [0, 0, 0]);
        assert_eq!(matched.matches.len(), 3);

        assert_eq!(matched.matches[0].pathname, "/");
        assert!(matched.matches[0].params.is_empty());

        assert_eq!(matched.matches[1].pathname, "/orgs/acme");
        assert_eq!(matched.matches[1].params.get("org"), Some("acme"));
        assert_eq!(matched.matches[1].params.get("id"), None);

        assert_eq!(matched.matches[2].pathname, "/orgs/acme/users/42");
        assert_eq!(matched.matches[2].params.get("org"), Some("acme"));
        assert_eq!(matched.matches[2].params.get("id"), Some("42"));
    }

    #[test]
    fn case_sensitivity_defaults_insensitive_and_respects_override() {
        let routes = vec![
            TestRoute::new().path("about").view(),
            TestRoute::new().path("Strict").case_sensitive(true).view(),
        ];

        assert!(match_route_tree(&routes, "/", "/ABOUT", false).is_some());
        assert!(match_route_tree(&routes, "/", "/Strict", false).is_some());
        assert!(match_route_tree(&routes, "/", "/strict", false).is_none());
    }

    #[test]
    fn partial_colon_in_static_segment_stays_literal() {
        let compiled = CompiledPattern::compile("/time:now");
        assert!(compiled.match_pathname("/time:now", false).is_some());
        assert!(compiled.match_pathname("/time:later", false).is_none());
    }

    #[test]
    fn single_pattern_matching_works_for_use_match() {
        let params = match_single_pattern("users/:id", "/users/alice%20smith", false).unwrap();
        assert_eq!(params.get("id"), Some("alice smith"));
        assert!(match_single_pattern("files/*", "/files", false).is_some());
        assert!(match_single_pattern("files/*", "/files/a/b", false).is_some());
        assert!(match_single_pattern("/users/:id", "/posts/1", false).is_none());
    }

    #[test]
    #[should_panic(expected = "conflicting route paths")]
    fn duplicate_sibling_routes_panic() {
        let routes = vec![
            TestRoute::new().path("about").view(),
            TestRoute::new().path("about").view(),
        ];
        let _ = match_route_tree(&routes, "/", "/about", false);
    }

    #[test]
    #[should_panic(expected = "conflicting route paths")]
    fn duplicate_dynamic_sibling_routes_panic() {
        let routes = vec![
            TestRoute::new().path("users/:id").view(),
            TestRoute::new().path("users/{uid}").view(),
        ];
        let _ = match_route_tree(&routes, "/", "/users/1", false);
    }

    #[test]
    #[should_panic(expected = "invalid route path")]
    fn empty_param_name_panics() {
        let _ = CompiledPattern::compile("/users/:");
    }

    #[test]
    #[should_panic(expected = "invalid route path")]
    fn mid_path_splat_panics() {
        let _ = CompiledPattern::compile("/files/*/edit");
    }
}
