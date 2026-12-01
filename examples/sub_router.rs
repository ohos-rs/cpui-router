//! Sub-router example mirroring `gpui-router`'s `sub_router` example.
//!
//! The top-level router delegates `/settings` and `/settings/*` to `settings_router`, which
//! mounts its own `Routes::new().basename("/settings")` with isolated match state.

use cpui::{App, Options, Ui};
use cpui_router::prelude::*;

struct SubRouterApp;

impl App for SubRouterApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        provide(ui, |ui| {
            ui.column().fill().p(20).gap(12).children(|ui| {
                ui.title("Sub-Router Example");
                ui.text(
                    "The top-level router delegates /settings/* to a nested Settings router \
                     mounted with basename(\"/settings\").",
                )
                .muted();

                ui.row().gap(6).children(|ui| {
                    NavLink::new("/", "Home").show(ui);
                    NavLink::new("/about", "About").show(ui);
                    NavLink::new("/settings", "Settings").show(ui);
                    NavLink::new("/settings/security", "Settings Security").show(ui);
                    NavLink::new("/nothing-here", "Global 404").show(ui);
                });
                ui.separator();

                Routes::new()
                    .basename("/")
                    .child(Route::new().index().element(|ui| {
                        ui.heading("Home");
                    }))
                    .child(Route::new().path("about").element(|ui| {
                        ui.heading("About");
                    }))
                    .child(Route::new().path("settings/*").element(settings_router))
                    .child(Route::new().path("*").element(|ui| {
                        ui.card().children(|ui| {
                            ui.heading("Global 404");
                            Link::new("/", "Back home").primary().show(ui);
                        });
                    }))
                    .show(ui);
            });
        });
    }
}

fn settings_router(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("Settings Sub-Router");
        ui.row().gap(6).children(|ui| {
            NavLink::new("/settings", "Overview").end(true).small().show(ui);
            NavLink::new("/settings/profile", "Profile").small().show(ui);
            NavLink::new("/settings/security", "Security").small().show(ui);
            NavLink::new("/settings/billing", "Billing").small().show(ui);
            NavLink::new("/settings/unknown", "Local 404").small().show(ui);
        });
        ui.separator();

        Routes::new()
            .basename("/settings")
            .child(Route::new().index().element(|ui| {
                ui.text("Settings overview handled by the nested sub-router.");
            }))
            .child(Route::new().path("profile").element(|ui| {
                ui.text("Profile settings page.");
            }))
            .child(Route::new().path("security").element(|ui| {
                ui.text("Security settings page.");
            }))
            .child(Route::new().path("billing").element(|ui| {
                ui.text("Billing settings page.");
            }))
            .child(Route::new().path("*").element(|ui| {
                ui.column().gap(8).children(|ui| {
                    ui.text("Route not found inside Settings sub-router.");
                    Link::new("/settings", "Back to settings overview").outline().small().show(ui);
                });
            }))
            .show(ui);

        // Outer tree match is restored after the nested `Routes` finishes.
        if let Some(outer_pattern) = use_pattern(ui) {
            ui.text(format_args!(
                "Outer route pattern preserved: {outer_pattern}"
            ))
            .text_sm()
            .muted();
        }
    });
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(
        Options::new("cpui-router — Sub-Router").size(680, 440),
        SubRouterApp,
    )
}
