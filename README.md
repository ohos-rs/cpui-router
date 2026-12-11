# cpui-router

A declarative routing library for [CPUI](https://cpui.io) applications, inspired by [`gpui-router`](https://github.com/justjavac/gpui-router) and [React Router](https://reactrouter.com).

## Features

- **Declarative Route Trees**: `Routes`, `Route`, `Outlet`, `Layout`, index routes, pathless layout groups, and nested sub-routers (`basename`).
- **React Router & `matchit` Path Syntax**:
  - Static segments: `"about"`, `"settings/profile"`
  - Dynamic parameters: `"users/:id"` and `"users/{id}"`
  - Optional segments: `"docs/:page?"` and `"docs/{page?}"`
  - Wildcards / splats: `"*"`, `"files/*"`, and `"{*not_match}"` (matching parent paths too, with static & index routes always outranking splats)
- **Navigation Components**:
  - `Link` (CPUI button link, `IconSource` named/bitmap icons, custom `.children(...)` container, `.replace(true)`, `.state(...)`, `.relative(...)`)
  - `NavLink` (active-aware button, native `.sidebar()` mode with `SidebarItem`, `.active(|style| ...)`, `.end(true)`, `.case_sensitive(bool)`)
  - `Redirect` (and `Navigate` alias)
- **Full Hook Suite**:
  - `use_location(ui)`
  - `use_params(ui)`
  - `use_pattern(ui)`
  - `use_matches(ui)` (with per-level `id`, `pattern`, concrete `pathname`, and `params`)
  - `use_match(ui, pattern)` / `use_match_with(...)`
  - `use_resolved_path(ui, to)`
  - `use_search_params(ui)` & `use_set_search_params(ui)`
  - `use_navigate(ui)` (`push`, `replace`, `back`, `forward`, `go`, `can_go_back`, `can_go_forward`, `handle_system_nav`)
  - `use_navigation_type(ui)` (`Pop`, `Push`, `Replace`)
  - `use_blocker(ui, should_block)` (unsaved-changes navigation guard)
  - `use_router(ui)` (cloneable, `Send + Sync` handle for background threads + `cpui::Waker`)
- **Idiomatic CPUI Ergonomics**:
  - Zero global `init()` required: per-window state lives automatically in CPUI's window context (`provide(ui, ...)` or standalone `Routes::show(ui)`), or you can own a `Router` directly in your `App` struct.
  - Seamless `&mut self` state passing via `Routes::show_with(ui, self)` + `Route::render(MyApp::page)` + `outlet_with(ui, self)` — zero borrow-checker conflicts across sibling routes.
  - Per-route CPUI `ui.key` scoping preserves layout scroll/focus/animations while isolating child route state.
  - `#![deny(unsafe_code)]` — 100% safe Rust.

## Mapping from `gpui-router` & React Router

| React Router | `gpui-router` | `cpui-router` |
| --- | --- | --- |
| `<Routes>` | `Routes::new().children(...)` | `Routes::new().children([...]).show(ui)` / `.show_with(ui, self)` |
| `<Route path element index>` | `Route::new().path("users/:id").element(...)` | `Route::new().path("users/:id").element(\|ui\| ...)` / `.render(\|app, ui\| ...)` |
| `<Outlet />` | `Outlet::new()` | `outlet(ui)` / `outlet_with(ui, self)` / `Outlet::new().show(ui)` |
| `<Link to replace />` | `Link::new().to(...).replace(true)` | `Link::new("/about", "About").replace(true).show(ui)` |
| `<NavLink to end />` | `NavLink::new().to(...).end(true)` | `NavLink::new("/about", "About").end(true).show(ui)` |
| `<Navigate to replace />` | `Redirect::to(...).replace(true)` | `Redirect::to("/login").replace(true).show(ui)` (or `Navigate::to(...)`) |
| `useLocation()` | `use_location(cx)` | `use_location(ui)` |
| `useParams()` | `use_params(cx)` | `use_params(ui)` |
| `useMatches()` | `use_matches(cx)` | `use_matches(ui)` |
| `useMatch(pattern)` | `use_match(cx, pattern)` | `use_match(ui, pattern)` |
| `useResolvedPath(to)` | — | `use_resolved_path(ui, to)` |
| `useSearchParams()` | `use_search_params(cx)` / `use_set_search_params(w, cx)` | `use_search_params(ui)` / `use_set_search_params(ui)` |
| `useNavigate()` | `use_navigate(window, cx)` | `use_navigate(ui)` |
| `useNavigationType()` | `use_navigation_type(cx)` | `use_navigation_type(ui)` |
| `useBlocker(when)` | — | `use_blocker(ui, should_block)` |

## Quick Start

Add `cpui` and `cpui-router` to `Cargo.toml`:

```toml
[dependencies]
cpui = "0.2"
cpui-router = "0.2.0"
```

### Stateless Routes

```rust,no_run
use cpui::{App, Options, Ui};
use cpui_router::prelude::*;

struct MyApp;

impl App for MyApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        Routes::new()
            .child(
                Route::new()
                    .path("/")
                    .element(layout)
                    .children([
                        Route::new().index().element(|ui| { ui.heading("Home"); }),
                        Route::new().path("about").element(|ui| { ui.heading("About"); }),
                        Route::new().path("users/:id").element(user_page),
                        Route::new().path("*").element(|ui| { ui.heading("404 Not Found"); }),
                    ]),
            )
            .show(ui);
    }
}

fn layout(ui: &mut Ui<'_>) {
    ui.column().fill().p(16).gap(12).children(|ui| {
        ui.row().gap(6).children(|ui| {
            NavLink::new("/", "Home").show(ui);
            NavLink::new("/about", "About").show(ui);
            NavLink::new("/users/42", "User 42").show(ui);
        });
        outlet(ui);
    });
}

fn user_page(ui: &mut Ui<'_>) {
    let params = use_params(ui);
    let id = params.get("id").unwrap_or("?");
    ui.heading(format_args!("User #{id}"));
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("cpui-router"), MyApp)
}
```

### Stateful CPUI App (`&mut self`)

```rust,no_run
use cpui::{App, Ui};
use cpui_router::prelude::*;

#[derive(Default)]
struct NotesApp {
    count: u32,
}

impl NotesApp {
    fn shell(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().p(16).gap(12).children(|ui| {
            NavLink::new("/", "Home").show(ui);
            NavLink::new("/counter", "Counter").show(ui);
            outlet_with(ui, self);
        });
    }

    fn counter(&mut self, ui: &mut Ui<'_>) {
        if ui.button(format_args!("Count: {}", self.count)).primary().clicked() {
            self.count += 1;
        }
    }
}

impl App for NotesApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        Routes::new()
            .child(
                Route::new()
                    .render(NotesApp::shell)
                    .children([
                        Route::new().index().element(|ui| { ui.text("Welcome"); }),
                        Route::new().path("counter").render(NotesApp::counter),
                    ]),
            )
            .show_with(ui, self);
    }
}
```

### Background Thread Navigation

Because `Router` is `Clone + Send + Sync`, navigating from a worker thread pairs directly with `cpui::Waker`:

```rust,no_run
use cpui::Ui;
use cpui_router::use_router;

fn start_login(ui: &mut Ui<'_>) {
    if ui.button("Sign in").primary().clicked() {
        let router = use_router(ui);
        let waker = ui.waker();
        std::thread::spawn(move || {
            // perform auth work...
            router.replace("/dashboard");
            waker.wake();
        });
    }
}
```

## Examples

Run any bundled example with Cargo:

```sh
cargo run --example basic
cargo run --example nested_router
cargo run --example params
cargo run --example sub_router
```

## License

Licensed under the [Apache-2.0 License](./LICENSE).
