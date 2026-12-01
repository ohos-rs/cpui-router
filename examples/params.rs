//! Dynamic parameters, optional segments, search parameters, location state, redirects,
//! and unsaved-changes blocking with `use_blocker`.

use cpui::{App, Options, Ui};
use cpui_router::prelude::*;

struct ParamsApp {
    router: Router,
    draft: String,
    dirty: bool,
    logged_in: bool,
}

impl Default for ParamsApp {
    fn default() -> Self {
        Self {
            router: Router::at("/docs"),
            draft: String::from("Edit this text to test the route blocker."),
            dirty: false,
            logged_in: false,
        }
    }
}

impl ParamsApp {
    fn editor(&mut self, ui: &mut Ui<'_>) {
        let blocker = use_blocker(ui, self.dirty);
        if blocker.is_blocked() {
            ui.open_dialog("unsaved_nav");
        }

        let confirm = ui
            .alert_dialog("unsaved_nav", "Discard unsaved changes?")
            .description("You have unsaved edits. Leave this page anyway?")
            .confirm("Leave")
            .danger();
        if confirm.confirmed() {
            self.dirty = false;
            blocker.proceed(ui);
        } else if !ui.is_dialog_open("unsaved_nav") && blocker.is_blocked() {
            blocker.reset(ui);
        }

        ui.card().children(|ui| {
            ui.row().w_fill().gap(8).children(|ui| {
                ui.heading("Editor (Route Guard Demo)");
                if self.dirty {
                    ui.badge("Unsaved");
                }
            });
            if ui.text_input(&mut self.draft).multiline(4).changed() {
                self.dirty = true;
            }
            ui.row().gap(8).children(|ui| {
                if ui.button("Save").primary().disabled(!self.dirty).clicked() {
                    self.dirty = false;
                }
                ui.text("Try clicking another tab while Unsaved is shown.").muted();
            });
        });
    }

    fn protected(&mut self, ui: &mut Ui<'_>) {
        if !self.logged_in {
            Redirect::to("/login").replace(true).state([("returnTo", "/admin")]).show(ui);
            return;
        }
        ui.card().children(|ui| {
            ui.heading("Admin Panel");
            if ui.button("Sign out").outline().clicked() {
                self.logged_in = false;
            }
        });
    }

    fn login(&mut self, ui: &mut Ui<'_>) {
        let loc = use_location(ui);
        let return_to = loc.state_get("returnTo").unwrap_or("/docs").to_owned();
        ui.card().children(|ui| {
            ui.heading("Sign In");
            ui.text(format_args!("After signing in, redirects to: {return_to}")).muted();
            if ui.button("Sign in").primary().clicked() {
                self.logged_in = true;
                use_navigate(ui).replace(&return_to);
            }
        });
    }
}

fn docs_page(ui: &mut Ui<'_>) {
    let params = use_params(ui);
    let search = use_search_params(ui);
    let page = params.get("page").unwrap_or("index");
    let query = search.get("q").unwrap_or("").to_owned();
    let nav_type = use_navigation_type(ui);

    ui.card().children(|ui| {
        ui.heading(format_args!("Docs: {page}"));
        ui.text(format_args!("NavigationType: {nav_type:?}")).muted();
        ui.row().gap(6).children(|ui| {
            NavLink::new("/docs", "Overview").end(true).small().show(ui);
            NavLink::new("/docs/getting-started", "Getting Started").small().show(ui);
            NavLink::new("/docs/hooks", "Hooks").small().show(ui);
        });
        ui.row().gap(6).children(|ui| {
            ui.text(format_args!("Search filter (?q): \"{query}\"")).muted();
            if ui.button("Filter: router").outline().small().clicked() {
                let next = search.clone().set("q", "router");
                use_set_search_params(ui).push(next);
            }
            if ui.button("Clear filter").ghost().small().clicked() {
                let next = search.clone().delete("q");
                use_set_search_params(ui).replace(next);
            }
        });
    });
}

impl App for ParamsApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let router = self.router.clone();
        router.scope(ui, |ui| {
            ui.column().fill().p(20).gap(12).children(|ui| {
                ui.row().gap(6).children(|ui| {
                    NavLink::new("/docs", "Docs").show(ui);
                    NavLink::new("/editor", "Editor").show(ui);
                    NavLink::new("/admin", "Admin").show(ui);
                });
                ui.separator();

                Routes::new()
                    .child(Route::new().path("docs/:page?").element(docs_page))
                    .child(Route::new().path("editor").render(ParamsApp::editor))
                    .child(Route::new().path("admin").render(ParamsApp::protected))
                    .child(Route::new().path("login").render(ParamsApp::login))
                    .child(Route::new().path("*").element(|ui| {
                        Redirect::to("/docs").replace(true).show(ui);
                    }))
                    .show_with(ui, self);
            });
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(
        Options::new("cpui-router — Params, Search & Blocker").size(680, 440),
        ParamsApp::default(),
    )
}
