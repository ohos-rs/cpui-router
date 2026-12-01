//! Nested layouts, stateful `App` integration (`show_with` + `outlet_with`), dynamic `:id`
//! routes, relative links, and breadcrumbs built from `use_matches`.

use cpui::{App, IconName, Options, Ui};
use cpui_router::prelude::*;

struct User {
    id: u32,
    name: String,
    role: String,
    notes: String,
}

struct NestedApp {
    users: Vec<User>,
}

impl Default for NestedApp {
    fn default() -> Self {
        Self {
            users: vec![
                User {
                    id: 1,
                    name: String::from("Ada Lovelace"),
                    role: String::from("Architect"),
                    notes: String::from("Analytical Engine pioneer."),
                },
                User {
                    id: 2,
                    name: String::from("Grace Hopper"),
                    role: String::from("Compiler Lead"),
                    notes: String::from("Built the first linker and COBOL."),
                },
                User {
                    id: 3,
                    name: String::from("Ken Thompson"),
                    role: String::from("Systems Engineer"),
                    notes: String::from("Co-created Unix and UTF-8."),
                },
            ],
        }
    }
}

impl NestedApp {
    fn shell(&mut self, ui: &mut Ui<'_>) {
        ui.row().fill().children(|ui| {
            // Left navigation sidebar.
            ui.column().w(210).h_fill().p(12).gap(4).bg_muted().children(|ui| {
                ui.sidebar_label("Workspace");
                NavLink::new("/", "Home").icon(IconName::Home).sidebar().show(ui);
                NavLink::new("/about", "About").icon(IconName::Info).sidebar().show(ui);
                NavLink::new("/users", "Users")
                    .icon(IconName::User)
                    .badge(self.users.len())
                    .sidebar()
                    .show(ui);
                ui.spacer();
                NavLink::new("/missing", "404 Demo").sidebar().show(ui);
            });

            // Main content area with breadcrumbs above the outlet.
            ui.column().fill().p(20).gap(12).children(|ui| {
                breadcrumbs(ui);
                ui.separator();
                outlet_with(ui, self);
            });
        });
    }

    fn users_layout(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().gap(12).children(|ui| {
            ui.row().w_fill().gap(8).children(|ui| {
                ui.heading("Directory");
                ui.spacer();
                // Relative link to index of `/users` resolves against `/users`.
                NavLink::new("", "All Users").end(true).small().show(ui);
                for user in &self.users {
                    NavLink::new(user.id.to_string(), &user.name).small().show(ui);
                }
            });
            outlet_with(ui, self);
        });
    }

    fn user_list(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().gap(8).children(|ui| {
            for user in &self.users {
                ui.key(user.id, |ui| {
                    ui.card().children(|ui| {
                        ui.row().w_fill().gap(8).children(|ui| {
                            ui.heading(&user.name);
                            ui.badge(&user.role);
                            ui.spacer();
                            // Relative target resolved against `/users`.
                            Link::new(user.id.to_string(), "Inspect").outline().small().show(ui);
                        });
                    });
                });
            }
        });
    }

    fn user_detail(&mut self, ui: &mut Ui<'_>) {
        let params = use_params(ui);
        let id = params.parse::<u32>("id").and_then(Result::ok);

        let Some(user) = id.and_then(|id| self.users.iter_mut().find(|u| u.id == id)) else {
            ui.card().children(|ui| {
                ui.heading("User not found");
                Link::new("..", "Back to directory").outline().show(ui);
            });
            return;
        };

        ui.card().children(|ui| {
            ui.row().w_fill().gap(8).children(|ui| {
                ui.heading(&user.name);
                ui.badge(&user.role);
                ui.spacer();
                Link::new("..", "Back to list").outline().small().show(ui);
            });
            ui.field("Editable notes").children(|ui| {
                ui.text_input(&mut user.notes).multiline(4);
            });
        });
    }
}

fn breadcrumbs(ui: &mut Ui<'_>) {
    let matches = use_matches(ui);
    ui.row().gap(6).children(|ui| {
        for (idx, matched) in matches.iter().enumerate() {
            if idx > 0 {
                ui.text("/").muted();
            }
            let label = matched.id.as_deref().unwrap_or(matched.pathname.as_str());
            Link::new(&matched.pathname, label).small().show(ui);
        }
    });
}

fn home(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("Home");
        ui.text("Select \"Users\" in the sidebar to explore nested layouts and editable state.")
            .muted();
    });
}

fn about(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("About");
        ui.text("Layouts keep sidebar state intact while child outlets swap cleanly.")
            .muted();
    });
}

fn not_found(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("404 — Not Found");
        Link::new("/", "Return Home").primary().show(ui);
    });
}

impl App for NestedApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        Routes::new()
            .child(
                Route::new().id("Root").path("/").render(NestedApp::shell).children([
                    Route::new().id("Home").index().element(home),
                    Route::new().id("About").path("about").element(about),
                    Route::new()
                        .id("Users")
                        .path("users")
                        .render(NestedApp::users_layout)
                        .children([
                            Route::new().id("Directory").index().render(NestedApp::user_list),
                            Route::new().id("Profile").path(":id").render(NestedApp::user_detail),
                        ]),
                    Route::new().id("404").path("*").element(not_found),
                ]),
            )
            .show_with(ui, self);
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(
        Options::new("cpui-router — Nested Layouts").size(760, 480),
        NestedApp::default(),
    )
}
