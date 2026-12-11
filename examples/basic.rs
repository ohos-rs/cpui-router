//! Basic top-bar routing example, mirroring `gpui-router`'s `basic` example.

use cpui::{App, IconName, Options, Ui};
use cpui_router::prelude::*;

struct BasicApp;

impl App for BasicApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        provide(ui, |ui| {
            use_navigate(ui).handle_system_nav();
            ui.column().fill().p(20).gap(16).children(|ui| {
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.title("cpui-router Basic");
                    ui.spacer();
                    let nav_back = use_navigate(ui).can_go_back();
                    if ui
                        .button("Back")
                        .icon(IconName::ArrowLeft)
                        .outline()
                        .small()
                        .disabled(!nav_back)
                        .clicked()
                    {
                        use_navigate(ui).back();
                    }
                    let nav_fwd = use_navigate(ui).can_go_forward();
                    if ui
                        .button("Forward")
                        .icon(IconName::ArrowRight)
                        .outline()
                        .small()
                        .disabled(!nav_fwd)
                        .clicked()
                    {
                        use_navigate(ui).forward();
                    }
                });

                top_nav(ui);
                ui.separator();

                Routes::new()
                    .basename("/")
                    .child(Route::new().index().element(home))
                    .child(Route::new().path("about").element(about))
                    .child(Route::new().path("dashboard").element(dashboard))
                    .child(Route::new().path("{*not_match}").element(not_found))
                    .show(ui);
            });
        });
    }
}

fn top_nav(ui: &mut Ui<'_>) {
    ui.row().gap(6).children(|ui| {
        NavLink::new("/", "Home").icon(IconName::Home).show(ui);
        NavLink::new("/about", "About").icon(IconName::Info).show(ui);
        NavLink::new("/dashboard", "Dashboard").show(ui);
        NavLink::new("/nothing-here", "Not Match").show(ui);
    });
}

fn home(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("Home");
        ui.text("Welcome to cpui-router! Click any navigation tab above to switch routes.")
            .muted();
    });
}

fn about(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("About");
        ui.text("A declarative routing library for CPUI inspired by gpui-router and React Router.")
            .muted();
    });
}

fn dashboard(ui: &mut Ui<'_>) {
    ui.card().children(|ui| {
        ui.heading("Dashboard");
        let loc = use_location(ui);
        ui.text(format_args!(
            "Current pathname: {} (key: {})",
            loc.pathname, loc.key
        ))
        .muted();
    });
}

fn not_found(ui: &mut Ui<'_>) {
    let params = use_params(ui);
    let unmatched = params.get("not_match").unwrap_or("");
    ui.card().children(|ui| {
        ui.heading("Nothing to see here!");
        ui.text(format_args!("No route matched \"/{unmatched}\".")).muted();
        Link::new("/", "Go to the home page").primary().show(ui);
    });
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("cpui-router — Basic").size(640, 420), BasicApp)
}
